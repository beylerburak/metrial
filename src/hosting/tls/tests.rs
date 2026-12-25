use super::*;
use crate::hosting::HostingConfig;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use std::{fs, path::Path};

fn fixture(names: &[&str]) -> (String, String) {
    let cert =
        rcgen::generate_simple_self_signed(names.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .unwrap();
    (cert.signing_key.serialize_pem(), cert.cert.pem())
}
#[test]
fn pem_validation_and_renewal() {
    let now = chrono::Utc::now().timestamp();
    let names = vec!["example.com".into(), "www.example.com".into()];
    let (key, chain) = fixture(&["example.com", "www.example.com"]);
    let info = validate_pem(&key, &chain, &names, now).unwrap();
    assert!(!needs_renewal(&info, now));
    assert!(!needs_renewal(&info, info.expires_at - 30 * 86400));
    assert!(needs_renewal(&info, info.expires_at - 30 * 86400 + 1));
    assert!(needs_renewal(&info, info.expires_at + 1));
    let (other, unrelated) = fixture(&["other.test"]);
    assert!(validate_pem(&other, &chain, &names, now).is_err());
    assert!(validate_pem(&key, &chain, &["wrong.test".into()], now).is_err());
    assert!(validate_pem(&key, &chain, &names, info.expires_at).is_err());
    assert!(validate_pem(&key, &chain, &names, 0).is_err());
    // An unrelated certificate in the bundle is dropped.
    let info = validate_pem(&key, &(chain.clone() + &unrelated), &names, now).unwrap();
    assert_eq!(info.domains, names);
    // The info lists the certificate's SANs, not just the requested names.
    let info = validate_pem(&key, &chain, &names[..1], now).unwrap();
    assert_eq!(info.domains, names);
    assert!(validate_pem("bad", &chain, &names, now).is_err());
    assert!(validate_pem(&key, "", &names, now).is_err());
    let (key, chain) = fixture(&["*.example.com"]);
    assert!(validate_pem(&key, &chain, &["a.example.com".into()], now).is_ok());
    assert!(validate_pem(&key, &chain, &["a.b.example.com".into()], now).is_err());
    assert!(validate_pem(&key, &chain, &["example.com".into()], now).is_err());
}
#[test]
fn rendering_security_and_toggles() {
    let v = Vhost {
        domain: "example.com",
        docroot: Path::new("/site/httpdocs"),
        home: Path::new("/site"),
        logs: Path::new("/logs"),
        php_socket: Some("/run/php/site.sock"),
    };
    let cert = StoredCertificate {
        private_key: "/tls/key.pem".into(),
        fullchain: "/tls/cert.pem".into(),
        info: CertificateInfo {
            domains: vec!["example.com".into()],
            expires_at: i64::MAX,
            issuer: "Test CA".into(),
        },
    };
    let mut options = TlsOptions {
        force_https: true,
        hsts: true,
        http3: true,
        include_www: false,
        hosts: Vec::new(),
    };
    let conf = render_vhost(&v, Path::new("/tls"), Some(&cert), &options, false).unwrap();
    let (http, https) = conf.split_once("listen 443 ssl").unwrap();
    assert!(http.contains("return 308 https://example.com$request_uri"));
    assert!(!http.contains("fastcgi_pass"));
    assert!(https.contains("TLSv1.2 TLSv1.3"));
    assert!(https.contains("http2 on"));
    assert!(https.contains("listen 443 quic;"));
    assert!(!conf.contains("reuseport"));
    assert!(https.contains("Strict-Transport-Security"));
    // Uploads above nginx's 1m default reach PHP/the app on the HTTPS block (the one served).
    assert!(https.contains("client_max_body_size 256m;"));
    assert_eq!(
        conf.matches("location ^~ /.well-known/acme-challenge/")
            .count(),
        2
    );
    assert!(conf.contains("alias \"/tls/challenges/\""));
    // Both blocks (the redirecting one too) carry the symlink protection of the docroot; the
    // PHP and static locations inherit it.
    assert_eq!(
        conf.matches(r#"disable_symlinks if_not_owner "from=/site";"#)
            .count(),
        2
    );
    assert!(http.contains(r#"disable_symlinks if_not_owner "from=/site";"#));
    assert!(https.contains(r#"disable_symlinks if_not_owner "from=/site";"#));
    let suspended = render_vhost(&v, Path::new("/tls"), Some(&cert), &options, true).unwrap();
    assert!(!suspended.contains("disable_symlinks"));
    assert_eq!(suspended.matches("return 503").count(), 2);
    assert!(!suspended.contains("fastcgi_pass"));
    assert!(!suspended.contains("return 308"));
    options.hsts = false;
    options.http3 = false;
    options.force_https = false;
    let conf = render_vhost(&v, Path::new("/tls"), Some(&cert), &options, false).unwrap();
    assert!(!conf.contains("Strict-Transport-Security"));
    assert!(!conf.contains("quic"));
    assert!(!conf.contains("return 308"));
    let plain = render_vhost(&v, Path::new("/tls"), None, &options, false).unwrap();
    assert!(!plain.contains("443"));
    assert_eq!(
        plain
            .matches(r#"disable_symlinks if_not_owner "from=/site";"#)
            .count(),
        1
    );
    // Static-only (no PHP) serves the same docroot.
    let no_php = Vhost {
        domain: "example.com",
        docroot: Path::new("/site/httpdocs"),
        home: Path::new("/site"),
        logs: Path::new("/logs"),
        php_socket: None,
    };
    let static_only =
        render_vhost(&no_php, Path::new("/tls"), Some(&cert), &options, false).unwrap();
    assert_eq!(
        static_only
            .matches(r#"disable_symlinks if_not_owner "from=/site";"#)
            .count(),
        2
    );
    // www served, but the certificate was ordered without it (no DNS record then): plain HTTP
    // answers www (its next order validates there), HTTPS names only what the certificate has.
    options.include_www = true;
    let conf = render_vhost(&v, Path::new("/tls"), Some(&cert), &options, false).unwrap();
    let (http, https) = conf.split_once("listen 443 ssl").unwrap();
    assert!(http.contains("server_name example.com www.example.com;"));
    assert!(https.contains("server_name example.com;"));
    let mut both = cert.clone();
    both.info.domains.push("www.example.com".into());
    let conf = render_vhost(&v, Path::new("/tls"), Some(&both), &options, false).unwrap();
    assert_eq!(
        conf.matches("server_name example.com www.example.com;")
            .count(),
        2
    );
    // A certificate that does not cover the domain itself is refused.
    let mut other = cert.clone();
    other.info.domains = vec!["www.example.com".into()];
    assert!(render_vhost(&v, Path::new("/tls"), Some(&other), &options, false).is_err());
}

/// Run with scripts/test-tls.sh; no database or panel server is needed.
#[tokio::test]
#[ignore = "requires isolated Pebble/nginx Docker environment"]
async fn pebble_nginx_e2e() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::var("TLS_E2E_ROOT").expect("run scripts/test-tls.sh");
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = Path::new(&root).join("tls");
    cfg.acme_directory_url = std::env::var("TLS_E2E_DIRECTORY").unwrap();
    let v = Vhost {
        domain: "tls.test",
        docroot: Path::new("/work/www"),
        home: Path::new("/work"),
        logs: Path::new("/work/logs"),
        php_socket: None,
    };
    let initial = render_vhost(
        &v,
        Path::new("/work/tls"),
        None,
        &TlsOptions {
            include_www: true,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    fs::write(Path::new(&root).join("sites/site.conf"), initial).unwrap();
    for args in [&["-t"][..], &["-s", "reload"][..]] {
        assert!(
            std::process::Command::new("docker")
                .args(["exec", "mt-tls-nginx", "nginx"])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let request = IssueRequest {
        domain: "tls.test".into(),
        include_www: true,
        ca_root: Some(Path::new(&root).join("pebble.minica.pem")),
        wildcard: false,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };
    let cert = issue(&cfg, &request).await.unwrap();
    assert_eq!(
        fs::metadata(&cert.private_key)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let accounts = fs::read_dir(&cfg.tls_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("account-"))
        .collect::<Vec<_>>();
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts[0].metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::read_dir(cfg.tls_dir.join("challenges"))
            .unwrap()
            .count(),
        0
    );
    // A second order restores the existing account and creates a separate generation.
    let second = issue(&cfg, &request).await.unwrap();
    assert_ne!(second.private_key, cert.private_key);
    let mut exposed = cert.clone();
    exposed.private_key = Path::new("/work").join(cert.private_key.strip_prefix(&root).unwrap());
    exposed.fullchain = Path::new("/work").join(cert.fullchain.strip_prefix(&root).unwrap());
    let options = TlsOptions {
        include_www: true,
        force_https: true,
        hsts: true,
        http3: true,
        hosts: Vec::new(),
    };
    let plain_tls = render_vhost(
        &v,
        Path::new("/work/tls"),
        Some(&exposed),
        &TlsOptions {
            include_www: true,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    fs::write(Path::new(&root).join("sites/site.conf"), plain_tls).unwrap();
    assert!(
        std::process::Command::new("docker")
            .args(["exec", "mt-tls-nginx", "nginx", "-t"])
            .status()
            .unwrap()
            .success()
    );
    // Two QUIC vhosts in the same nginx instance verify the listen socket rule.
    let conf = render_vhost(&v, Path::new("/work/tls"), Some(&exposed), &options, false).unwrap();
    fs::write(Path::new(&root).join("sites/site.conf"), conf).unwrap();
    let v2 = Vhost {
        domain: "second.test",
        ..v
    };
    let mut alias = exposed.clone();
    alias.info.domains = vec!["second.test".into()];
    let conf = render_vhost(
        &v2,
        Path::new("/work/tls"),
        Some(&alias),
        &TlsOptions {
            http3: true,
            ..Default::default()
        },
        true,
    )
    .unwrap();
    fs::write(Path::new(&root).join("sites/second.conf"), conf).unwrap();
    for args in [
        &["exec", "mt-tls-nginx", "nginx", "-t"][..],
        &["exec", "mt-tls-nginx", "nginx", "-s", "reload"][..],
    ] {
        assert!(
            std::process::Command::new("docker")
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn ordered_signed_chain_and_storage_guards() {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose};
    use std::os::unix::fs::{PermissionsExt, symlink};
    let mut params = CertificateParams::new(vec!["Test CA".into()]).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca_key = KeyPair::generate().unwrap();
    let ca = params.self_signed(&ca_key).unwrap();
    let issuer = Issuer::from_params(&params, &ca_key);
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["example.com".into()])
        .unwrap()
        .signed_by(&leaf_key, &issuer)
        .unwrap();
    let key = leaf_key.serialize_pem();
    let chain = leaf.pem() + &ca.pem();
    let now = chrono::Utc::now().timestamp();
    let info = validate_pem(&key, &chain, &["example.com".into()], now).unwrap();
    assert!(!info.issuer.is_empty());
    // Out of order, the key twice, the key inside the chain blob: sorted out.
    let names = ["example.com".to_string()];
    assert!(validate_pem(&key, &(ca.pem() + &leaf.pem()), &names, now).is_ok());
    assert!(validate_pem(&(key.clone() + &key), &chain, &names, now).is_ok());
    assert!(validate_pem(&key, &(chain.clone() + &key), &names, now).is_ok());
    let root = std::env::temp_dir().join(format!("mt-tls-store-{}", std::process::id()));
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = root.join("state");
    let stored = upload(&cfg, "example.com", false, &key, &chain, now).unwrap();
    assert_eq!(
        fs::metadata(stored.private_key)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let again = upload(&cfg, "example.com", false, &key, &chain, now).unwrap();
    assert_ne!(stored.fullchain, again.fullchain);
    assert!(upload(&cfg, "../example.com", false, &key, &chain, now).is_err());
    fs::create_dir_all(root.join("outside")).unwrap();
    symlink(root.join("outside"), cfg.tls_dir.join("alias.test")).unwrap();
    let (alias_key, alias_cert) = fixture(&["alias.test"]);
    assert!(upload(&cfg, "alias.test", false, &alias_key, &alias_cert, now).is_err());
    let state = super::store::prepare(&cfg.tls_dir).unwrap();
    let _lock = super::store::lock(&state).unwrap();
    assert!(upload(&cfg, "example.com", false, &key, &chain, now).is_err());
    fs::remove_dir_all(root).unwrap();
}

/// Regression: `flock` stays held by children forked concurrently (until they exec), which
/// made a plain `try_lock` fail spuriously under a busy test suite.
#[test]
fn lock_survives_concurrent_spawns() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (key, chain) = fixture(&["example.com"]);
    let root = std::env::temp_dir().join(format!("mt-tls-spawn-{}", std::process::id()));
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = root.join("state");
    let stop = Arc::new(AtomicBool::new(false));
    let spawners: Vec<_> = (0..4)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = std::process::Command::new("true").status();
                }
            })
        })
        .collect();
    let now = chrono::Utc::now().timestamp();
    let failures = (0..40)
        .filter(|_| upload(&cfg, "example.com", false, &key, &chain, now).is_err())
        .count();
    stop.store(true, Ordering::Relaxed);
    for s in spawners {
        s.join().unwrap();
    }
    let _ = fs::remove_dir_all(root);
    assert_eq!(failures, 0);
}

#[test]
fn wildcard_names_are_validated_and_cover_hosts() {
    let now = chrono::Utc::now().timestamp();
    let (key, chain) = fixture(&["*.example.com", "example.com"]);
    let names = vec!["*.example.com".to_string(), "example.com".to_string()];
    let info = validate_pem(&key, &chain, &names, now).unwrap();
    assert_eq!(info.domains, names);
    assert!(name_covered(&info.domains, "www.example.com"));
    assert!(name_covered(&info.domains, "example.com"));
    assert!(!name_covered(&info.domains, "a.b.example.com"));
    assert!(!name_covered(&info.domains, "example.org"));
    // A wildcard needs a real base name.
    assert!(validate_pem(&key, &chain, &["*.com..x".to_string()], now).is_err());
    let request = IssueRequest {
        domain: "example.com".into(),
        include_www: false,
        ca_root: None,
        wildcard: true,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };
    assert_eq!(request.acme_names().unwrap(), names);
    let plain = IssueRequest {
        wildcard: false,
        include_www: true,
        ..request
    };
    assert_eq!(
        plain.acme_names().unwrap(),
        ["example.com", "www.example.com"]
    );
}

/// Run with scripts/test-wildcard.sh (Pebble + pebble-challtestsrv as `mt-wild-*`
/// containers); no database, nginx or panel server is needed. The fake provider writes the
/// TXT records into challtestsrv, which is also the DNS server Pebble asks.
#[tokio::test]
#[ignore = "requires isolated Pebble/challtestsrv Docker environment"]
async fn pebble_wildcard_dns01_e2e() {
    use crate::hosting::tls::{
        dns01,
        dnsprov::{Challtestsrv, DnsProvider, Fut},
        dnsq,
    };
    let root = std::env::var("TLS_E2E_ROOT").expect("run scripts/test-wildcard.sh");
    let mgmt = std::env::var("TLS_E2E_CHALLTEST").unwrap();
    let dns: std::net::SocketAddr = std::env::var("METRIAL_ACME_DNS_SERVERS")
        .unwrap()
        .parse()
        .unwrap();
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = Path::new(&root).join("tls");
    cfg.acme_directory_url = std::env::var("TLS_E2E_DIRECTORY").unwrap();
    let request = IssueRequest {
        domain: "wild.test".into(),
        include_www: true,
        ca_root: Some(Path::new(&root).join("pebble.minica.pem")),
        wildcard: true,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };

    // Automatic provider: publish, wait for the name server, validate, clean up.
    let provider = Challtestsrv::new(&mgmt);
    let cert = dns01::issue(&cfg, &request, &provider).await.unwrap();
    assert_eq!(cert.info.domains, ["*.wild.test", "wild.test"]);
    assert!(name_covered(&cert.info.domains, "www.wild.test"));
    assert!(
        dnsq::txt(dns, "_acme-challenge.wild.test").await.is_empty(),
        "TXT records must be removed after issuing"
    );

    // A provider that publishes nothing: the wait times out and the error says so.
    struct Silent;
    impl DnsProvider for Silent {
        fn present<'a>(&'a self, _: &'a str, _: &'a str) -> Fut<'a, String> {
            Box::pin(async { Ok(String::new()) })
        }
        fn cleanup<'a>(&'a self, _: &'a str, _: &'a str, _: &'a str) -> Fut<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }
    unsafe { std::env::set_var("METRIAL_ACME_DNS_WAIT", "4") };
    let err = dns01::issue(&cfg, &request, &Silent).await.unwrap_err();
    assert!(err.to_string().contains("not visible"), "{err}");

    // Manual flow: begin returns the records, the user publishes them, complete finishes.
    // A fresh name: the CA may reuse still-valid authorizations of the one above.
    let request = IssueRequest {
        domain: "manual.test".into(),
        ..request
    };
    let pending = dns01::begin(&cfg, &request).await.unwrap();
    assert_eq!(pending.records.len(), 2);
    assert!(
        pending
            .records
            .iter()
            .all(|r| r.name == "_acme-challenge.manual.test")
    );
    for r in &pending.records {
        provider.present(&r.name, &r.value).await.unwrap();
    }
    dns01::wait_visible(&pending.records, std::time::Duration::from_secs(10))
        .await
        .unwrap();
    let cert = dns01::complete(&cfg, &request, &pending.order_url)
        .await
        .unwrap();
    assert!(cert.info.domains.contains(&"*.manual.test".to_string()));
    provider
        .cleanup("_acme-challenge.manual.test", "", "")
        .await
        .unwrap();
}

#[test]
fn not_ready_names_the_failing_name() {
    let m = acme::describe_not_ready(
        &[(
            "www.app.example.com".into(),
            Some("DNS problem: NXDOMAIN looking up A for www.app.example.com".into()),
        )],
        None,
    );
    assert!(m.starts_with(
        "ACME order is not ready; Let's Encrypt could not validate www.app.example.com: DNS problem"
    ));
    assert!(m.contains("--www off"));
    let m = acme::describe_not_ready(&[("a.test".into(), None)], Some("ignored"));
    assert!(m.contains("a.test: validation failed") && !m.contains("--www"));
    assert_eq!(
        acme::describe_not_ready(&[], Some("order expired")),
        "ACME order is not ready: order expired"
    );
}

#[test]
fn extra_hosts_join_the_order_and_the_stored_names() {
    let request = |hosts: &[&str], www: bool| IssueRequest {
        domain: "example.com".into(),
        include_www: www,
        ca_root: None,
        wildcard: false,
        include_webmail: false,
        extra_hosts: hosts.iter().map(|h| h.to_string()).collect(),
    };
    assert_eq!(
        request(&["katalog.example.org", "example.com"], true)
            .domains()
            .unwrap(),
        ["example.com", "www.example.com", "katalog.example.org"]
    );
    assert!(request(&["bad name"], false).domains().is_err());
    // A wildcard order names the wildcard and the domain only.
    let mut wild = request(&["katalog.example.org"], true);
    wild.wildcard = true;
    assert_eq!(wild.acme_names().unwrap(), ["*.example.com", "example.com"]);

    // An upload lists the certificate's own names: the extra ones it covers among them.
    let now = chrono::Utc::now().timestamp();
    let (key, chain) = fixture(&["example.com", "katalog.example.org"]);
    let root = std::env::temp_dir().join(format!("mt-tls-hosts-{}", std::process::id()));
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = root.join("state");
    let stored = upload(&cfg, "example.com", false, &key, &chain, now).unwrap();
    assert_eq!(stored.info.domains, ["example.com", "katalog.example.org"]);
    fs::remove_dir_all(root).unwrap();
}

/// A root, an intermediate and a leaf for `names` signed by the intermediate:
/// `(leaf key PEM, leaf PEM, intermediate PEM, root PEM, CSR PEM)`.
fn issued_chain(names: &[&str]) -> (String, String, String, String, String) {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose};
    let ca_params = |cn: &str| {
        let mut p = CertificateParams::new(Vec::<String>::new()).unwrap();
        p.distinguished_name.push(rcgen::DnType::CommonName, cn);
        p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        p
    };
    let root_key = KeyPair::generate().unwrap();
    let root_params = ca_params("Test Root");
    let root = root_params.self_signed(&root_key).unwrap();
    let root_issuer = Issuer::from_params(&root_params, &root_key);
    let mid_key = KeyPair::generate().unwrap();
    let mid_params = ca_params("Test Intermediate");
    let mid = mid_params.signed_by(&mid_key, &root_issuer).unwrap();
    let mid_issuer = Issuer::from_params(&mid_params, &mid_key);
    let leaf_key = KeyPair::generate().unwrap();
    let leaf_params =
        CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
    let csr = leaf_params
        .serialize_request(&leaf_key)
        .unwrap()
        .pem()
        .unwrap();
    let leaf = leaf_params.signed_by(&leaf_key, &mid_issuer).unwrap();
    (
        leaf_key.serialize_pem(),
        leaf.pem(),
        mid.pem(),
        root.pem(),
        csr,
    )
}

fn ders(pem: &str) -> Vec<Vec<u8>> {
    CertificateDer::pem_slice_iter(pem.as_bytes())
        .map(|c| c.unwrap().as_ref().to_vec())
        .collect()
}

#[test]
fn pem_bundles_are_sorted_out() {
    let now = chrono::Utc::now().timestamp();
    let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let want = names(&["example.com", "www.example.com", "webmail.example.com"]);
    let (key, leaf, mid, root, csr) =
        issued_chain(&["example.com", "www.example.com", "webmail.example.com"]);
    let ordered = format!("{leaf}{mid}");
    let (_, unrelated) = fixture(&["other.test"]);
    let comment = "Plesk certificate\nsubject=CN = example.com\n";
    // Plesk's file: key, certificate, CSR, CA certificate; with text and in other orders.
    for (k, c) in [
        (key.clone(), format!("{csr}{leaf}{mid}")),
        (key.clone(), format!("{leaf}{mid}{csr}")),
        (key.clone(), format!("{mid}{leaf}")),
        (String::new(), format!("{key}{leaf}{csr}{mid}")),
        (
            format!("{key}{leaf}{csr}{mid}"),
            format!("{key}{leaf}{csr}{mid}"),
        ),
        (
            key.clone(),
            format!("{comment}{unrelated}{mid}\n{comment}{leaf}{root}"),
        ),
    ] {
        let n = super::pem::normalize(&k, &c, &names(&["example.com"]), now).unwrap();
        assert_eq!(n.info.domains, want, "{c}");
        assert_eq!(n.key.matches("PRIVATE KEY-----").count(), 2);
        assert!(!n.chain.contains("REQUEST"));
        assert!(!n.chain.contains("PRIVATE"));
        // Leaf first, then its issuer (and the root when it was supplied); nothing unrelated.
        let got = ders(&n.chain);
        assert_eq!(got[0], ders(&leaf)[0]);
        assert_eq!(got[1], ders(&mid)[0]);
        assert!(got.len() <= 3);
        assert!(!got.contains(&ders(&unrelated)[0]));
    }
    // The normalized pair validates again as is.
    let n = super::pem::normalize(&key, &format!("{mid}{csr}{leaf}"), &want, now).unwrap();
    assert!(validate_pem(&n.key, &n.chain, &want, now).is_ok());
    assert_eq!(ders(&n.chain), ders(&ordered));
    // The leaf of a keyless bundle, whatever the order.
    assert_eq!(leaf_info(&format!("{mid}{csr}{leaf}")).unwrap().0, want);

    // Still refused: no key, a key of no certificate, uncovered names, several pairs, expired.
    let one = names(&["example.com"]);
    assert!(validate_pem("", &ordered, &one, now).is_err());
    let (other_key, other_cert) = fixture(&["other.test"]);
    assert!(validate_pem(&other_key, &ordered, &one, now).is_err());
    assert!(validate_pem(&key, &ordered, &names(&["mail.example.com"]), now).is_err());
    let err = validate_pem(
        &format!("{key}{other_key}"),
        &format!("{ordered}{other_cert}"),
        &one,
        now,
    )
    .unwrap_err();
    assert!(err.to_string().contains("several private keys"), "{err}");
    // Two keys, only one with its certificate: that pair.
    assert!(validate_pem(&format!("{other_key}{key}"), &ordered, &one, now).is_ok());
    let expires = validate_pem(&key, &ordered, &one, now).unwrap().expires_at;
    assert!(validate_pem(&key, &ordered, &one, expires).is_err());
}

#[test]
fn wildcard_sans_are_reported() {
    let now = chrono::Utc::now().timestamp();
    let (key, leaf, mid, _, _) = issued_chain(&["*.example.com", "example.com"]);
    let info = validate_pem(&key, &format!("{leaf}{mid}"), &["example.com".into()], now).unwrap();
    assert_eq!(info.domains, ["*.example.com", "example.com"]);
    assert!(name_covered(&info.domains, "webmail.example.com"));
    assert!(!name_covered(&info.domains, "a.webmail.example.com"));
}

#[test]
fn uploads_store_the_normalized_pair() {
    let now = chrono::Utc::now().timestamp();
    let (key, leaf, mid, _, csr) = issued_chain(&["example.com", "webmail.example.com"]);
    let root = std::env::temp_dir().join(format!("mt-tls-norm-{}", std::process::id()));
    let mut cfg = HostingConfig::dev();
    cfg.tls_dir = root.join("state");
    let bundle = format!("{key}{csr}{mid}{leaf}");
    let stored = upload(&cfg, "example.com", false, &bundle, &bundle, now).unwrap();
    assert_eq!(stored.info.domains, ["example.com", "webmail.example.com"]);
    let chain = fs::read_to_string(&stored.fullchain).unwrap();
    let key_file = fs::read_to_string(&stored.private_key).unwrap();
    assert!(!chain.contains("REQUEST") && !chain.contains("PRIVATE"));
    assert!(!key_file.contains("CERTIFICATE"));
    assert_eq!(ders(&chain), ders(&format!("{leaf}{mid}")));
    assert_eq!(leaf_info(&chain).unwrap().0, stored.info.domains);
    fs::remove_dir_all(root).unwrap();
}
