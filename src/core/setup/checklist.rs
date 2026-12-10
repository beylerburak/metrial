//! "Finish setting up": the safety basics of a running server, read from stored state only
//! (the database, the settings and the panel vhost state; no DNS lookups, no outbound calls).
//! The step derivation is pure ([`derive`]) so it is tested on its own.

use serde::Serialize;

use crate::core::{Actor, Core, CoreResult, access, security, settings};

/// A security score at or above this counts as good (the Security page's green band).
pub const GOOD_SCORE: u32 = 80;

/// The steps in display order (what the tests expect).
#[cfg(test)]
pub const STEP_IDS: &[&str] = &[
    "offsite_backup",
    "backup_plan",
    "notification_channel",
    "admin_2fa",
    "panel_https",
    "mail_dns",
    "security_check",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChecklistStep {
    pub id: &'static str,
    /// `None` = unknown (nothing stored to tell).
    pub done: Option<bool>,
    pub detail: String,
    /// The web route that fixes it.
    pub fix: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checklist {
    pub steps: Vec<ChecklistStep>,
}

/// Everything the derivation needs, already read.
#[derive(Debug, Default)]
pub struct Inputs {
    /// Admin backup destinations that are not the local disk.
    pub offsite_destinations: i64,
    pub enabled_backup_plans: i64,
    pub enabled_channels: i64,
    /// The requesting admin has TOTP on; `None` when the actor is not a panel login.
    pub admin_totp: Option<bool>,
    pub public_url: Option<String>,
    /// Expiry (unix seconds) of the panel's certificate when the panel manages one.
    pub panel_cert_expires: Option<i64>,
    pub now: i64,
    pub security_score: Option<u32>,
}

fn step(
    id: &'static str,
    done: Option<bool>,
    detail: impl Into<String>,
    fix: &'static str,
) -> ChecklistStep {
    ChecklistStep {
        id,
        done,
        detail: detail.into(),
        fix,
    }
}

pub fn derive(i: &Inputs) -> Checklist {
    let offsite = i.offsite_destinations > 0;
    let plan = i.enabled_backup_plans > 0;
    let channel = i.enabled_channels > 0;
    let https = i
        .public_url
        .as_deref()
        .is_some_and(|u| u.starts_with("https://"));
    let panel = match (&i.public_url, https, i.panel_cert_expires) {
        (None, _, _) => (
            false,
            "The panel has no public URL; serve it on a host name with a certificate.",
        ),
        (_, false, _) => (
            false,
            "The panel is served over plain http; get a certificate for it.",
        ),
        (_, true, Some(exp)) if exp <= i.now => {
            (false, "The panel's certificate has expired; renew it.")
        }
        (_, true, Some(_)) => (
            true,
            "The panel is served over https with a valid certificate.",
        ),
        // https without a certificate of its own: a proxy in front terminates TLS.
        (_, true, None) => (true, "The panel's public URL is https."),
    };
    let steps = vec![
        step(
            "offsite_backup",
            Some(offsite),
            if offsite {
                "A backup destination off this server exists."
            } else {
                "Backups only live on this server's disk; add an S3 or Google Drive destination."
            },
            "/settings/backups",
        ),
        step(
            "backup_plan",
            Some(plan),
            if plan {
                "A backup plan runs on a schedule."
            } else {
                "No scheduled backups; create a backup plan."
            },
            "/settings/backups",
        ),
        step(
            "notification_channel",
            Some(channel),
            if channel {
                "An alert channel is enabled."
            } else {
                "Nobody is told when something fails; add an email, webhook or Telegram channel."
            },
            "/settings/notifications",
        ),
        step(
            "admin_2fa",
            i.admin_totp,
            match i.admin_totp {
                Some(true) => "Two-factor sign-in is on for your account.",
                Some(false) => "Turn on two-factor sign-in for your account.",
                None => "Not a panel login: check this in the web UI.",
            },
            "/settings/security",
        ),
        step("panel_https", Some(panel.0), panel.1, "/settings/setup"),
        step(
            "mail_dns",
            None,
            "Checked live in Server setup (needs DNS lookups).",
            "/settings/setup",
        ),
        step(
            "security_check",
            i.security_score.map(|s| s >= GOOD_SCORE),
            match i.security_score {
                Some(s) if s >= GOOD_SCORE => format!("Security score {s}/100."),
                Some(s) => format!("Security score {s}/100; work through the open items."),
                None => "The security score is not available.".into(),
            },
            "/settings/security",
        ),
    ];
    Checklist { steps }
}

async fn count(core: &Core, sql: &'static str) -> CoreResult<i64> {
    Ok(sqlx::query_scalar(sql).fetch_one(&core.db).await?)
}

/// The checklist for the requesting admin.
pub async fn checklist(core: &Core, actor: &Actor) -> CoreResult<Checklist> {
    access::require_admin(actor)?;
    let offsite_destinations = count(
        core,
        "SELECT count(*) FROM backup_destinations WHERE customer_id IS NULL AND kind <> 'local' AND status = 'ok'",
    )
    .await?;
    let enabled_backup_plans =
        count(core, "SELECT count(*) FROM backup_plans WHERE enabled").await?;
    let enabled_channels = count(
        core,
        "SELECT count(*) FROM notification_channels WHERE enabled",
    )
    .await?;
    let admin_totp = match actor {
        Actor::User { id, .. } => Some(
            sqlx::query_scalar::<_, bool>(
                "SELECT totp_enabled_at IS NOT NULL FROM users WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(&core.db)
            .await?
            .unwrap_or(false),
        ),
        _ => None,
    };
    let panel_cert_expires = super::panel_state(core)
        .await
        .ok()
        .and_then(|p| p.certificate.map(|c| c.expires_at));
    let security_score = security::overview(core, actor).await.ok().map(|o| o.score);
    Ok(derive(&Inputs {
        offsite_destinations,
        enabled_backup_plans,
        enabled_channels,
        admin_totp,
        public_url: settings::public_url(core).await,
        panel_cert_expires,
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64),
        security_score,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(c: &Checklist, id: &str) -> Option<bool> {
        c.steps.iter().find(|s| s.id == id).unwrap().done
    }

    #[test]
    fn a_bare_server_has_everything_to_do() {
        let c = derive(&Inputs::default());
        assert_eq!(c.steps.len(), STEP_IDS.len());
        for id in [
            "offsite_backup",
            "backup_plan",
            "notification_channel",
            "panel_https",
        ] {
            assert_eq!(done(&c, id), Some(false), "{id}");
        }
        assert_eq!(done(&c, "admin_2fa"), None);
        assert_eq!(done(&c, "mail_dns"), None);
        assert_eq!(done(&c, "security_check"), None);
    }

    #[test]
    fn stored_state_marks_steps_done() {
        let c = derive(&Inputs {
            offsite_destinations: 1,
            enabled_backup_plans: 2,
            enabled_channels: 1,
            admin_totp: Some(true),
            public_url: Some("https://panel.example.com".into()),
            panel_cert_expires: Some(2_000),
            now: 1_000,
            security_score: Some(80),
        });
        for id in STEP_IDS.iter().filter(|id| **id != "mail_dns") {
            assert_eq!(done(&c, id), Some(true), "{id}");
        }
    }

    #[test]
    fn https_needs_a_valid_certificate() {
        let mut i = Inputs {
            public_url: Some("https://panel.example.com".into()),
            panel_cert_expires: Some(500),
            now: 1_000,
            ..Inputs::default()
        };
        assert_eq!(done(&derive(&i), "panel_https"), Some(false));
        i.panel_cert_expires = None; // TLS ends at a proxy
        assert_eq!(done(&derive(&i), "panel_https"), Some(true));
        i.public_url = Some("http://1.2.3.4:8080".into());
        assert_eq!(done(&derive(&i), "panel_https"), Some(false));
    }

    #[test]
    fn a_low_security_score_is_not_done() {
        let i = Inputs {
            security_score: Some(66),
            ..Inputs::default()
        };
        assert_eq!(done(&derive(&i), "security_check"), Some(false));
    }

    #[test]
    fn two_factor_off_is_not_done() {
        let i = Inputs {
            admin_totp: Some(false),
            ..Inputs::default()
        };
        assert_eq!(done(&derive(&i), "admin_2fa"), Some(false));
    }
}
