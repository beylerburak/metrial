//! `metrial doctor`: certificates nothing renews (uploaded or imported ones, e.g. a Let's Encrypt
//! certificate brought over from Plesk as `custom`, and mail host aliases with an uploaded or
//! imported certificate) are reported 30 days before they expire, so they never lapse silently.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::hosting::doctor::Check;

/// Days before expiry from which a manual certificate is reported.
pub const WARN_DAYS: i64 = 30;

/// One certificate without automatic renewal.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Manual {
    pub name: String,
    pub expires_at: DateTime<Utc>,
    /// A mail host alias (`metrial mail-host ...`), else a domain (`metrial ssl ...`).
    pub mail_host: bool,
}

/// `(expired, expiring within WARN_DAYS)` as `name (date)` texts, soonest first.
pub(crate) fn evaluate(now: DateTime<Utc>, certs: &[Manual]) -> (Vec<String>, Vec<String>) {
    let mut sorted: Vec<&Manual> = certs.iter().collect();
    sorted.sort_by_key(|c| c.expires_at);
    let (mut expired, mut soon) = (Vec::new(), Vec::new());
    for c in sorted {
        let kind = if c.mail_host { "mail host " } else { "" };
        let text = format!("{kind}{} ({})", c.name, c.expires_at.format("%Y-%m-%d"));
        if c.expires_at <= now {
            expired.push(text);
        } else if c.expires_at - now <= chrono::Duration::days(WARN_DAYS) {
            soon.push(text);
        }
    }
    (expired, soon)
}

const HINT: &str = "metrial ssl issue <domain> replaces it with Let's Encrypt and renews it automatically from then on (or upload a new one: metrial ssl upload); mail host aliases: metrial mail-host issue <name> --provider <id>";

async fn manual(db: &PgPool) -> Result<Vec<Manual>, sqlx::Error> {
    let rows: Vec<(String, DateTime<Utc>, bool)> = sqlx::query_as(
        "SELECT d.name, c.expires_at, false FROM certificates c JOIN domains d ON d.id = c.domain_id
         WHERE NOT (c.source = 'letsencrypt' AND c.auto_renew)
         UNION ALL
         SELECT name, expires_at, true FROM mail_host_aliases
         WHERE cert_source IN ('upload', 'import') AND expires_at IS NOT NULL",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name, expires_at, mail_host)| Manual {
            name,
            expires_at,
            mail_host,
        })
        .collect())
}

/// The `tls.expiry` check.
pub async fn doctor_check(db: &PgPool) -> Check {
    let certs = match manual(db).await {
        Ok(c) => c,
        Err(e) => {
            return Check::warn(
                "tls.expiry",
                format!("cannot check certificate expiry: {e}"),
                "start the panel once to migrate the database",
            )
            .key("tls.expiry.unknown")
            .param("error", e);
        }
    };
    let (expired, soon) = evaluate(Utc::now(), &certs);
    if !expired.is_empty() {
        Check::fail(
            "tls.expiry",
            format!(
                "certificate(s) without automatic renewal have expired: {}",
                expired.join(", ")
            ),
            HINT,
        )
        .key("tls.expiry.expired")
        .param("names", expired.join(", "))
    } else if !soon.is_empty() {
        Check::warn(
            "tls.expiry",
            format!(
                "certificate(s) without automatic renewal expire within {WARN_DAYS} days: {}",
                soon.join(", ")
            ),
            HINT,
        )
        .key("tls.expiry.soon")
        .param("days", WARN_DAYS)
        .param("names", soon.join(", "))
    } else {
        Check::pass(
            "tls.expiry",
            format!(
                "{} certificate(s) without automatic renewal, none expiring within {WARN_DAYS} days",
                certs.len()
            ),
        )
        .key("tls.expiry.ok")
        .param("count", certs.len())
        .param("days", WARN_DAYS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_certificates_are_reported_before_they_expire() {
        let now = DateTime::parse_from_rfc3339("2026-11-08T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let cert = |name: &str, days: i64| Manual {
            name: name.into(),
            expires_at: now + chrono::Duration::days(days),
            mail_host: false,
        };
        let certs = vec![
            cert("far.test", 63),
            cert("soon.test", 29),
            cert("edge.test", 30),
            cert("gone.test", -1),
            cert("sooner.test", 2),
            Manual {
                mail_host: true,
                ..cert("mail.old.test", 400)
            },
        ];
        let (expired, soon) = evaluate(now, &certs);
        assert_eq!(expired, ["gone.test (2026-11-07)"]);
        assert_eq!(
            soon,
            [
                "sooner.test (2026-11-10)",
                "soon.test (2026-12-07)",
                "edge.test (2026-12-08)"
            ]
        );
        assert_eq!(evaluate(now, &certs[..1]), (Vec::new(), Vec::new()));
    }
}
