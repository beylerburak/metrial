use super::*;
use crate::core::{Actor, access};
use serde::Serialize;
#[derive(Serialize)]
pub struct Check {
    pub key: &'static str,
    pub passed: bool,
    pub count: i64,
    pub fix: &'static str,
}
#[derive(Serialize)]
pub struct Overview {
    pub score: u32,
    pub checks: Vec<Check>,
}
pub async fn overview(core: &Core, actor: &Actor) -> CoreResult<Overview> {
    access::require_admin(actor)?;
    let admins:i64=sqlx::query_scalar("SELECT count(*) FROM users WHERE role='admin' AND disabled_at IS NULL AND totp_enabled_at IS NULL").fetch_one(&core.db).await?;
    let http:i64=sqlx::query_scalar(concat!("SELECT count(*) FROM domains d LEFT JOIN certificates c ON c.domain_id=d.id WHERE (c.domain_id IS NULL OR c.expires_at<=now() OR NOT d.force_https) AND ", crate::is_public_sql!("d.name"))).fetch_one(&core.db).await?;
    let versions:Vec<(String,bool)>=sqlx::query_as("SELECT COALESCE(sp.version,p.php_version), s.customer_id IS NULL FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id LEFT JOIN subscription_php sp ON sp.subscription_id=s.id WHERE s.php_enabled").fetch_all(&core.db).await?;
    let outdated: Vec<bool> = versions
        .iter()
        .filter(|(v, _)| outdated_php(v))
        .map(|(_, own)| *own)
        .collect();
    let php = outdated.len() as i64;
    let weak:i64=sqlx::query_scalar("SELECT count(*) FROM plans WHERE shell_access='ssh' AND (cpu_percent = 0 OR memory_mb = 0 OR tasks_max = 0)").fetch_one(&core.db).await?;
    let firewall = firewall_show(core, actor).await?;
    let local = crate::bind::from_env().is_ok_and(|a| a.ip().is_loopback());
    let tls = core
        .hosting
        .public_url
        .as_ref()
        .is_some_and(|s| s.starts_with("https://"))
        && crate::auth::client_ip::global().has_proxies();
    let checks = vec![
        Check {
            key: "admin_2fa",
            passed: admins == 0,
            count: admins,
            fix: "/security#admin_2fa",
        },
        Check {
            key: "firewall",
            passed: firewall.active && firewall.pending.is_none(),
            count: i64::from(!firewall.active),
            fix: "/security",
        },
        Check {
            key: "panel_tls",
            passed: local || tls,
            count: i64::from(!(local || tls)),
            fix: "/security#panel_tls",
        },
        Check {
            key: "php",
            passed: php == 0,
            count: php,
            // The list that holds them; customers' subscriptions first.
            fix: if outdated.contains(&false) || outdated.is_empty() {
                "/subscriptions"
            } else {
                "/projects"
            },
        },
        Check {
            key: "https",
            passed: http == 0,
            count: http,
            fix: "/certificates",
        },
        Check {
            key: "ssh",
            passed: weak == 0,
            count: weak,
            fix: "/plans",
        },
    ];
    Ok(Overview {
        score: (checks.iter().filter(|c| c.passed).count() * 100 / checks.len()) as u32,
        checks,
    })
}

// PHP 8.2 remains under security support through December 2026. Review each release.
fn outdated_php(version: &str) -> bool {
    let Some((major, minor)) = version.split_once('.') else {
        return true;
    };
    let (Ok(major), Ok(minor)) = (major.parse::<u16>(), minor.parse::<u16>()) else {
        return true;
    };
    major < 8 || (major == 8 && minor < 2)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn php_support_cutoff() {
        for v in ["5.3", "5.6", "7.4", "8.0", "8.1", "invalid"] {
            assert!(outdated_php(v));
        }
        for v in ["8.2", "8.3", "8.4", "8.5"] {
            assert!(!outdated_php(v));
        }
    }
}
