//! Connecting Google Drive: authorization code + PKCE with the install's own OAuth client.
//!
//! The session cookie is `SameSite=Strict`, so Google's redirect back arrives without it. The
//! public callback therefore only parks the code on the (single-use, 10 minute) state and sends
//! the browser to the panel page that started it; that page (same-site, with the session) calls
//! [`complete`], which checks that the same actor started the flow before the code is exchanged.
//! Flows an admin starts from the shell or MCP have no browser session and complete in the callback.
//!
//! The consent must come from the browser that started the flow: otherwise a customer could send
//! the consent link to someone else and end up with access to that person's Drive. Browser flows
//! carry a nonce in a cookie (`SameSite=Lax`, so it survives Google's redirect) that the callback
//! compares; customer API tokens, which have no browser, cannot start one.
use super::destinations::{self, Destination};
use super::*;
use crate::core::crypto;
use crate::hosting::backup::gdrive;
use sha2::{Digest, Sha256};

const STATE_MINUTES: i64 = 10;
pub const CALLBACK_PATH: &str = "/api/backup-destinations/oauth/callback";

#[derive(Debug, Serialize)]
pub struct GoogleStatus {
    /// Client ID and secret are saved in Settings.
    pub configured: bool,
    /// The redirect URI to register with Google (`None` until the panel's public URL is set).
    pub redirect_uri: Option<String>,
    /// The Google Picker's browser API key and app ID are saved: folders can be chosen.
    pub picker: bool,
}

pub async fn redirect_uri(core: &Core) -> Option<String> {
    crate::core::settings::public_url(core)
        .await
        .map(|u| format!("{}{CALLBACK_PATH}", u.trim_end_matches('/')))
}

pub async fn google_status(core: &Core) -> GoogleStatus {
    GoogleStatus {
        configured: destinations::google_client(core).await.is_some(),
        redirect_uri: redirect_uri(core).await,
        picker: destinations::picker_settings(core).await.is_some(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connect {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub customer_access: Option<bool>,
    /// Reconnect this destination instead of creating one.
    #[serde(default)]
    pub destination_id: Option<i64>,
    /// The panel page to come back to (a path), or none for the shell.
    #[serde(default)]
    pub return_to: Option<String>,
    /// The nonce in the starting browser's cookie; set by the HTTP layer, never by the client.
    #[serde(skip)]
    pub browser: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Started {
    /// Open this in a browser.
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

/// Who started a flow; the same actor must complete it.
fn actor_key(actor: &Actor) -> String {
    match actor {
        Actor::User { id, .. } | Actor::Staff { id, .. } => format!("user:{id}"),
        Actor::Customer {
            id, customer_id, ..
        } => format!("customer:{id}:{customer_id}"),
        Actor::Cli => "cli".into(),
        Actor::Mcp { token } => format!("mcp:{token}"),
        Actor::CustomerToken { token, customer_id } => format!("token:{token}:{customer_id}"),
        Actor::StaffToken { token, user_id } => format!("token:{token}:u{user_id}"),
        Actor::System | Actor::Webhook => "none".into(),
    }
}

/// Session actors complete in the browser; shell and MCP actors in the callback.
fn has_browser_session(key: &str) -> bool {
    key.starts_with("user:") || key.starts_with("customer:")
}

/// A same-site path to return to: `/...`, plain characters, no scheme or `//`.
pub fn valid_return_to(p: &str) -> bool {
    p.starts_with('/')
        && !p.starts_with("//")
        && p.len() <= 200
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
}

fn hash(state: &str) -> String {
    Sha256::digest(state.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub async fn connect(core: &Core, actor: &Actor, input: Connect) -> CoreResult<Started> {
    let mut log = Entry::new("backup_destination.connect");
    if let Some(id) = input.destination_id {
        log.set_target("backup_destination", id);
    }
    let result = async {
        access::deny_staff(actor)?;
        if matches!(actor, Actor::CustomerToken { .. }) {
            return Err(CoreError::invalid(
                "connect Google Drive in the panel: Google's consent has to come from the browser you are signed in with",
            ));
        }
        let client = destinations::google_client(core).await.ok_or_else(|| {
            CoreError::invalid("Google Drive is not configured: an admin sets the Google OAuth client in Settings")
        })?;
        let redirect = redirect_uri(core).await.ok_or_else(|| {
            CoreError::invalid("set the panel's public URL first (Settings): Google redirects there")
        })?;
        if let Some(id) = input.destination_id {
            let r = destinations::check_drive_target(core, actor, id).await?;
            log.label(&r.name);
        } else {
            log.label(input.name.as_deref().unwrap_or("Google Drive"));
        }
        let name = destinations::checked_name(input.name.as_deref().unwrap_or("Google Drive"))?;
        let folder = destinations::valid_folder(input.folder.as_deref().unwrap_or(""))?;
        if input.customer_access.is_some() {
            access::require_admin(actor)?;
        }
        if let Some(p) = &input.return_to
            && !valid_return_to(p)
        {
            return Err(CoreError::invalid("return_to must be a panel path"));
        }
        let state = crate::core::secret::random_hex(32)?;
        let verifier = crate::core::secret::random_hex(48)?;
        let expires_at = Utc::now() + chrono::Duration::minutes(STATE_MINUTES);
        let request = json!({
            "name": name,
            "folder": folder,
            "customer_access": input.customer_access.unwrap_or(false),
            "destination_id": input.destination_id,
            "return_to": input.return_to,
            "redirect_uri": redirect,
            "browser": input.browser.as_deref().map(hash),
        });
        sqlx::query("DELETE FROM backup_oauth_states WHERE expires_at < now()")
            .execute(&core.db)
            .await?;
        sqlx::query("INSERT INTO backup_oauth_states(state_hash,actor,customer_id,verifier,request,expires_at) VALUES($1,$2,$3,$4,$5,$6)")
            .bind(hash(&state)).bind(actor_key(actor)).bind(actor.customer_scope())
            .bind(crypto::encrypt(&verifier)?).bind(&request).bind(expires_at)
            .execute(&core.db).await?;
        let url = gdrive::auth_url(&gdrive::Endpoints::from_env(), &client.id, &redirect, &state, &verifier)
            .map_err(internal)?;
        Ok(Started { url, expires_at })
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(sqlx::FromRow)]
struct StateRow {
    actor: String,
    customer_id: Option<i64>,
    verifier: String,
    request: Value,
    code: Option<String>,
    expires_at: DateTime<Utc>,
}

async fn load(core: &Core, state: &str) -> CoreResult<StateRow> {
    if state.len() != 64 || !state.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::invalid("invalid or expired Google connection"));
    }
    let row: Option<StateRow> = sqlx::query_as(
        "SELECT actor,customer_id,verifier,request,code,expires_at FROM backup_oauth_states WHERE state_hash=$1",
    )
    .bind(hash(state))
    .fetch_optional(&core.db)
    .await?;
    match row {
        Some(r) if r.expires_at > Utc::now() => Ok(r),
        _ => Err(CoreError::invalid(
            "invalid or expired Google connection; start again",
        )),
    }
}

/// A fresh value for the starting browser's cookie ([`Connect::browser`]).
pub fn browser_nonce() -> CoreResult<String> {
    crate::core::secret::random_hex(32)
}

/// The browser at the callback is the one that started the flow.
fn same_browser(request: &Value, browser: Option<&str>) -> bool {
    match (request["browser"].as_str(), browser) {
        (Some(expected), Some(nonce)) => expected == hash(nonce),
        _ => false,
    }
}

/// What the public callback answers.
pub enum Callback {
    /// Back to the panel page that started the flow.
    Redirect(String),
    /// A plain page (shell/MCP flows, errors without a page to return to).
    Page { ok: bool, message: String },
}

/// Google's redirect: parks the code (browser flows) or completes (shell/MCP flows).
pub async fn callback(
    core: &Core,
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
    browser: Option<String>,
) -> Callback {
    let Some(state) = state else {
        return Callback::Page {
            ok: false,
            message: "Missing state.".into(),
        };
    };
    let row = match load(core, &state).await {
        Ok(r) => r,
        Err(e) => {
            return Callback::Page {
                ok: false,
                message: e.to_string(),
            };
        }
    };
    if has_browser_session(&row.actor) && !same_browser(&row.request, browser.as_deref()) {
        return Callback::Page {
            ok: false,
            message: "This connection was started in another browser. Nothing was connected. To connect your own Google Drive, start from your panel.".into(),
        };
    }
    let return_to = row.request["return_to"].as_str().map(str::to_string);
    let fail = |message: String| match &return_to {
        Some(p) if has_browser_session(&row.actor) => {
            Callback::Redirect(format!("{p}?oauth_error={}", url_word(&message)))
        }
        _ => Callback::Page { ok: false, message },
    };
    if let Some(e) = error {
        let _ = sqlx::query("DELETE FROM backup_oauth_states WHERE state_hash=$1")
            .bind(hash(&state))
            .execute(&core.db)
            .await;
        return fail(if e == "access_denied" {
            "access_denied".into()
        } else {
            "google_error".into()
        });
    }
    let Some(code) = code.filter(|c| !c.is_empty() && c.len() <= 1024) else {
        return fail("missing_code".into());
    };
    if has_browser_session(&row.actor) {
        let saved = match crypto::encrypt(&code) {
            Ok(c) => sqlx::query(
                "UPDATE backup_oauth_states SET code=$2 WHERE state_hash=$1 AND code IS NULL",
            )
            .bind(hash(&state))
            .bind(c)
            .execute(&core.db)
            .await
            .map(|r| r.rows_affected()),
            Err(_) => Ok(0),
        };
        return match saved {
            Ok(1) => Callback::Redirect(format!(
                "{}?oauth={state}",
                return_to.unwrap_or_else(|| "/backups".into())
            )),
            _ => fail("invalid_state".into()),
        };
    }
    match finish(core, &state, row, code).await {
        Ok(d) => Callback::Page {
            ok: true,
            message: format!(
                "Google Drive is connected as backup destination \"{}\" (id {}). You can close this window.",
                d.name, d.id
            ),
        },
        Err(e) => Callback::Page {
            ok: false,
            message: e.to_string(),
        },
    }
}

fn url_word(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b == b'_' {
                b as char
            } else {
                '_'
            }
        })
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Complete {
    pub state: String,
}

/// The browser half: the actor that started the flow exchanges the parked code.
pub async fn complete(core: &Core, actor: &Actor, input: Complete) -> CoreResult<Destination> {
    let mut log = Entry::new("backup_destination.connect");
    let result = async {
        access::deny_staff(actor)?;
        let row = load(core, &input.state).await?;
        if row.actor != actor_key(actor) {
            return Err(CoreError::invalid(
                "invalid or expired Google connection; start again",
            ));
        }
        let code = crypto::decrypt(
            row.code
                .as_deref()
                .ok_or_else(|| CoreError::invalid("Google has not answered yet"))?,
        )?;
        let d = finish(core, &input.state, row, code).await?;
        log.set_target("backup_destination", d.id);
        log.label(&d.name);
        destinations::show(core, actor, d.id).await
    }
    .await;
    log.finish(core, actor, result).await
}

async fn finish(
    core: &Core,
    state: &str,
    row: StateRow,
    code: String,
) -> CoreResult<destinations::Row> {
    // Single use: whoever deletes the row owns the exchange.
    let deleted = sqlx::query("DELETE FROM backup_oauth_states WHERE state_hash=$1")
        .bind(hash(state))
        .execute(&core.db)
        .await?
        .rows_affected();
    if deleted != 1 {
        return Err(CoreError::invalid(
            "invalid or expired Google connection; start again",
        ));
    }
    let client = destinations::google_client(core)
        .await
        .ok_or_else(|| CoreError::invalid("Google Drive is not configured"))?;
    let verifier = crypto::decrypt(&row.verifier)?;
    let req = &row.request;
    let redirect = req["redirect_uri"].as_str().unwrap_or_default();
    let ep = gdrive::Endpoints::from_env();
    let refresh = gdrive::exchange_code(&ep, &client, &code, &verifier, redirect)
        .await
        .map_err(|e| CoreError::invalid(format!("Google Drive connection failed: {e}")))?;
    let folder = req["folder"]
        .as_str()
        .unwrap_or("metrial-backups")
        .to_string();
    let drive = gdrive::Drive::new(ep, client, refresh.clone(), &folder)
        .map_err(|e| CoreError::invalid(e.to_string()))?;
    let account = drive
        .about()
        .await
        .ok()
        .map(|(email, _)| email)
        .filter(|e| !e.is_empty());
    let id = destinations::save_drive(
        core,
        destinations::DriveConnection {
            existing: req["destination_id"].as_i64(),
            name: req["name"].as_str().unwrap_or("Google Drive"),
            folder: &folder,
            customer_id: row.customer_id,
            customer_access: req["customer_access"].as_bool().unwrap_or(false),
            refresh_token: refresh,
            account,
        },
    )
    .await?;
    destinations::row(core, id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn return_paths() {
        assert!(valid_return_to("/backups"));
        assert!(valid_return_to("/tr/subscriptions/4/backups"));
        assert!(!valid_return_to("//evil.example/x"));
        assert!(!valid_return_to("https://evil.example"));
        assert!(!valid_return_to("/a?x=1"));
        assert!(!valid_return_to("backups"));
    }
    #[test]
    fn only_the_starting_browser_may_consent() {
        let request = json!({"browser": hash("nonce")});
        assert!(same_browser(&request, Some("nonce")));
        assert!(!same_browser(&request, Some("other")));
        assert!(!same_browser(&request, None));
        // No nonce stored: never a match, whatever the browser sends.
        assert!(!same_browser(&json!({"browser": null}), Some("nonce")));
        assert!(!same_browser(&json!({}), None));
        // The client cannot choose it.
        assert!(serde_json::from_value::<Connect>(json!({"browser": "x"})).is_err());
    }
    #[test]
    fn actors_are_bound() {
        let a = Actor::User {
            id: 1,
            email: "a@x".into(),
        };
        let b = Actor::User {
            id: 2,
            email: "b@x".into(),
        };
        assert_ne!(actor_key(&a), actor_key(&b));
        assert!(has_browser_session(&actor_key(&a)));
        assert!(!has_browser_session(&actor_key(&Actor::Cli)));
        let c = Actor::Customer {
            id: 7,
            email: "c@x".into(),
            customer_id: 3,
            impersonator: None,
        };
        assert_eq!(actor_key(&c), "customer:7:3");
        assert!(has_browser_session(&actor_key(&c)));
        assert_eq!(hash("x").len(), 64);
    }
}
