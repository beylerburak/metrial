use super::{IssueRequest, StoredCertificate, TlsError, invalid, store};
use crate::hosting::HostingConfig;
use instant_acme::{
    Account, AuthorizationStatus, ChallengeType, Identifier, NewAccount, NewOrder, Order,
    OrderStatus, RetryPolicy,
};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

struct Challenges(Vec<PathBuf>);
impl Drop for Challenges {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}
/// nginx must already serve `<tls_dir>/challenges/` as the HTTP-01 alias on port 80
/// for all requested names. No redirect may intercept this location. The ACME
/// account is per directory URL, persisted 0600, and restored on subsequent calls.
pub async fn issue(
    cfg: &HostingConfig,
    request: &IssueRequest,
) -> Result<StoredCertificate, TlsError> {
    let names = request.domains()?;
    let root = store::prepare(&cfg.tls_dir)?;
    let _lock = store::lock(&root)?;
    let challenge_dir = root.join("challenges");
    if fs::symlink_metadata(&challenge_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("symlink challenge directory"));
    }
    fs::create_dir_all(&challenge_dir)?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&challenge_dir, fs::Permissions::from_mode(0o755))?;
    let account = account(cfg, &root, request.ca_root.as_deref()).await?;
    let identifiers = names
        .iter()
        .cloned()
        .map(Identifier::Dns)
        .collect::<Vec<_>>();
    let mut order = account.new_order(&NewOrder::new(&identifiers)).await?;
    let mut cleanup = Challenges(Vec::new());
    let mut authorizations = order.authorizations();
    while let Some(auth) = authorizations.next().await {
        let mut auth = auth?;
        match auth.status {
            AuthorizationStatus::Valid => continue,
            AuthorizationStatus::Pending => {}
            _ => return Err(invalid("ACME authorization is not pending or valid")),
        }
        let mut challenge = auth
            .challenge(ChallengeType::Http01)
            .ok_or_else(|| invalid("no HTTP-01 challenge"))?;
        let token = &challenge.token;
        if token.is_empty()
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Err(invalid("ACME challenge token"));
        }
        let path = challenge_dir.join(token);
        store::write_new(
            &path,
            challenge.key_authorization().as_str().as_bytes(),
            0o644,
        )?;
        cleanup.0.push(path);
        challenge.set_ready().await?;
    }
    // An invalid order comes back as `Ok(Invalid)` or as the CA's problem (`Err`): either way
    // name the hosts that failed validation.
    match order.poll_ready(&RetryPolicy::default()).await {
        Ok(OrderStatus::Ready) => {}
        Ok(_) => return Err(TlsError::Invalid(not_ready(&mut order).await)),
        Err(e) => {
            let why = not_ready(&mut order).await;
            return Err(TlsError::Invalid(format!("{why} ({e})")));
        }
    }
    let key = order.finalize().await?;
    let chain = order.poll_certificate(&RetryPolicy::default()).await?;
    store::save(
        &root,
        &request.domain,
        &names,
        &key,
        &chain,
        chrono::Utc::now().timestamp(),
    )
}
/// Why an order did not become ready: the names whose validation failed, with the CA's reason
/// (e.g. `www.app.example.com: DNS problem: NXDOMAIN looking up A`).
pub(super) async fn not_ready(order: &mut Order) -> String {
    let mut failures = Vec::new();
    let mut authorizations = order.authorizations();
    while let Some(auth) = authorizations.next().await {
        let Ok(mut auth) = auth else { continue };
        // The stream returns the state seen before the challenges were answered.
        let _ = auth.refresh().await;
        if matches!(
            auth.status,
            AuthorizationStatus::Valid | AuthorizationStatus::Pending
        ) {
            continue;
        }
        let name = auth.identifier().to_string();
        let detail = auth
            .challenges
            .iter()
            .find_map(|c| c.error.as_ref().and_then(|p| p.detail.clone()));
        failures.push((name, detail));
    }
    let order_detail = order.state().error.as_ref().and_then(|p| p.detail.clone());
    describe_not_ready(&failures, order_detail.as_deref())
}

/// The message for [`not_ready`] (pure, for tests).
pub(super) fn describe_not_ready(
    failures: &[(String, Option<String>)],
    order: Option<&str>,
) -> String {
    let reasons: Vec<String> = failures
        .iter()
        .map(|(name, detail)| match detail {
            Some(d) => format!("{name}: {}", d.chars().take(300).collect::<String>()),
            None => format!("{name}: validation failed"),
        })
        .collect();
    let mut out = String::from("ACME order is not ready");
    if !reasons.is_empty() {
        out.push_str(&format!(
            "; Let's Encrypt could not validate {}",
            reasons.join("; ")
        ));
        out.push_str(". Each name needs an A/AAAA record pointing to this server");
        if failures.iter().any(|(n, _)| n.starts_with("www.")) {
            out.push_str(
                " (or switch www off for the domain: metrial domain set <domain> --www off)",
            );
        }
    } else if let Some(o) = order {
        out.push_str(&format!(": {}", o.chars().take(300).collect::<String>()));
    }
    out
}

/// The ACME account for the configured directory: restored from its 0600 credentials file,
/// or registered and persisted on first use. Callers hold the state lock.
pub(super) async fn account(
    cfg: &HostingConfig,
    root: &std::path::Path,
    ca_root: Option<&std::path::Path>,
) -> Result<Account, TlsError> {
    let builder = match &ca_root {
        Some(path) => Account::builder_with_root(path)?,
        None => Account::builder()?,
    };
    let digest = Sha256::digest(cfg.acme_directory_url.as_bytes());
    let id = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let credentials_path = root.join(format!("account-{id}.json"));
    if fs::symlink_metadata(&credentials_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("symlink account"));
    }
    let temp = credentials_path.with_extension("tmp");
    if !credentials_path.exists() && temp.exists() {
        if fs::symlink_metadata(&temp)?.file_type().is_symlink() {
            return Err(invalid("symlink account temp"));
        }
        // Complete the interrupted atomic publish before contacting the CA again.
        fs::rename(&temp, &credentials_path)?;
    }
    let account = match fs::read(&credentials_path) {
        Ok(data) => {
            builder
                .from_credentials(serde_json::from_slice(&data)?)
                .await?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let contact = cfg
                .acme_contact
                .as_ref()
                .map(|email| format!("mailto:{email}"));
            let contact: Vec<&str> = contact.iter().map(String::as_str).collect();
            let (account, credentials) = builder
                .create(
                    &NewAccount {
                        contact: &contact,
                        terms_of_service_agreed: true,
                        only_return_existing: false,
                    },
                    cfg.acme_directory_url.clone(),
                    None,
                )
                .await?;
            let temp = credentials_path.with_extension("tmp");
            // A leftover temp after a crash contains credentials; preserve it rather
            // than silently creating an unbounded series of ACME accounts.
            store::write_new(&temp, &serde_json::to_vec(&credentials)?, 0o600)?;
            fs::rename(temp, &credentials_path)?;
            account
        }
        Err(e) => return Err(e.into()),
    };
    Ok(account)
}
