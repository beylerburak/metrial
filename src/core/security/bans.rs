use super::*;
use crate::{
    core::{Actor, access, actions::Entry, blocking},
    hosting::security as host,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BruteForce {
    pub enabled: bool,
    pub threshold: u32,
    pub window_seconds: u32,
    pub ban_seconds: u32,
    pub allowlist: Vec<String>,
}
impl Default for BruteForce {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold: 5,
            window_seconds: 300,
            ban_seconds: 3600,
            allowlist: vec![],
        }
    }
}
impl BruteForce {
    /// Whether a failure from `address` is counted at all. Loopback never is (the firewall accepts
    /// `lo` first; these are the panel's own helpers, e.g. Roundcube logging in to Dovecot on behalf
    /// of a visitor), nor is an allowlisted address (single IPs and CIDRs). An IPv4-mapped IPv6
    /// address (`::ffff:a.b.c.d`) is the IPv4 address it wraps.
    pub fn counts(&self, address: std::net::IpAddr) -> bool {
        let address = address.to_canonical();
        self.enabled
            && !address.is_loopback()
            && !address.is_unspecified()
            && !self.allowlist.iter().any(|n| host::contains(n, address))
    }
    pub fn validate(&self) -> CoreResult<()> {
        if !(2..=1000).contains(&self.threshold)
            || !(10..=86400).contains(&self.window_seconds)
            || !(1..=604800).contains(&self.ban_seconds)
            || self.allowlist.len() > 256
        {
            return Err(CoreError::invalid("invalid brute-force thresholds"));
        }
        for net in &self.allowlist {
            host::cidr(net).map_err(invalid)?;
        }
        Ok(())
    }
}
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Ban {
    pub ip: String,
    pub source: String,
    pub expires_at: DateTime<Utc>,
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BanInput {
    pub ip: String,
    pub seconds: u32,
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unban {
    pub ip: String,
}
#[derive(Serialize)]
pub struct BanView {
    pub settings: BruteForce,
    pub bans: Vec<Ban>,
}
pub async fn ban_list(core: &Core, actor: &Actor) -> CoreResult<BanView> {
    access::require_admin(actor)?;
    Ok(BanView{settings:stored(core,"brute_force").await?,bans:sqlx::query_as("SELECT host(ip) AS ip,source,expires_at FROM security_bans WHERE expires_at>now() ORDER BY expires_at DESC").fetch_all(&core.db).await?})
}
pub async fn ban_configure(core: &Core, actor: &Actor, input: BruteForce) -> CoreResult<BanView> {
    let log = Entry::new("ban.configure");
    let result = async {
        access::require_admin(actor)?;
        input.validate()?;
        let mut tx = core.db.begin().await?;
        sqlx::query("SELECT id FROM security_settings WHERE id FOR UPDATE")
            .execute(&mut *tx)
            .await?;
        // Adding an allowlist must remove any existing matching ban as well.
        let current: Vec<Ban> = sqlx::query_as(
            "SELECT host(ip) AS ip,source,expires_at FROM security_bans WHERE expires_at>now()",
        )
        .fetch_all(&mut *tx)
        .await?;
        for b in current {
            if input
                .allowlist
                .iter()
                .any(|n| host::contains(n, b.ip.parse().expect("database inet")))
            {
                unban_effect(core, &b.ip).await?;
                sqlx::query("DELETE FROM security_bans WHERE ip=$1::inet")
                    .bind(&b.ip)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        sqlx::query("UPDATE security_settings SET brute_force=$1 WHERE id")
            .bind(serde_json::to_value(input).map_err(|e| CoreError::Internal(e.to_string()))?)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        ban_list(core, actor).await
    }
    .await;
    log.finish(core, actor, result).await
}
pub async fn ban_add(core: &Core, actor: &Actor, input: BanInput) -> CoreResult<BanView> {
    let log = Entry::new("ban.add");
    let result = async {
        access::require_admin(actor)?;
        add(core, input, "manual").await?;
        ban_list(core, actor).await
    }
    .await;
    log.finish(core, actor, result).await
}
async fn add(core: &Core, input: BanInput, source: &str) -> CoreResult<()> {
    host::check_ban(&input.ip, input.seconds).map_err(invalid)?;
    let address: std::net::IpAddr = input
        .ip
        .parse()
        .map_err(|_| CoreError::invalid("invalid IP"))?;
    if address.to_canonical().is_loopback() {
        return Err(CoreError::invalid("loopback is never banned"));
    }
    let mut tx = core.db.begin().await?;
    let config: serde_json::Value =
        sqlx::query_scalar("SELECT brute_force FROM security_settings WHERE id FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
    let config: BruteForce =
        serde_json::from_value(config).map_err(|e| CoreError::Internal(e.to_string()))?;
    if config
        .allowlist
        .iter()
        .any(|n| host::contains(n, address.to_canonical()))
    {
        return Err(CoreError::invalid("IP is allowlisted"));
    }
    let host = core.host();
    let (ip, seconds) = (input.ip.clone(), input.seconds);
    // Table must be explicitly initialized by firewall apply; never replace live policy here.
    blocking("ban IP", move || Ok(host.firewall_ban(&ip, seconds)?)).await?;
    sqlx::query("INSERT INTO security_bans (ip,source,expires_at) VALUES ($1::inet,$2,now()+$3*interval '1 second') ON CONFLICT(ip) DO UPDATE SET source=EXCLUDED.source,expires_at=EXCLUDED.expires_at").bind(input.ip).bind(source).bind(i64::from(input.seconds)).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
/// Puts the bans that are still running back into the kernel set. The set is empty after a
/// reboot (`metrial-firewall.service` only restores the table); the database has the list.
/// Idempotent, so it simply runs on every panel start.
pub async fn restore_bans(core: &Core) {
    if !core.hosting.system {
        return;
    }
    let rows: Result<Vec<(String, i64)>, _> = sqlx::query_as(
        "SELECT host(ip), GREATEST(1, EXTRACT(EPOCH FROM expires_at - now())::bigint)
         FROM security_bans WHERE expires_at > now()",
    )
    .fetch_all(&core.db)
    .await;
    let rows = match rows {
        Ok(r) if !r.is_empty() => r,
        Ok(_) => return,
        Err(e) => return eprintln!("restore bans: {e}"),
    };
    let host = core.host();
    let result = blocking("restore bans", move || {
        let bans: Vec<(String, u32)> = rows
            .into_iter()
            .map(|(ip, seconds)| (ip, u32::try_from(seconds.min(604_800)).unwrap_or(1)))
            .collect();
        Ok(host.firewall_restore_bans(&bans)?)
    })
    .await;
    if let Err(e) = result {
        eprintln!("restore bans: {e}");
    }
}
async fn unban_effect(core: &Core, ip: &str) -> CoreResult<()> {
    host::check_ban(ip, 1).map_err(invalid)?;
    let host = core.host();
    let ip = ip.to_string();
    blocking("unban IP", move || Ok(host.firewall_unban(&ip)?)).await
}
pub async fn ban_remove(core: &Core, actor: &Actor, input: Unban) -> CoreResult<BanView> {
    let log = Entry::new("ban.remove");
    let result = async {
        access::require_admin(actor)?;
        host::check_ban(&input.ip, 1).map_err(invalid)?;
        // Expired kernel elements need no deletion; active ones must report errors.
        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM security_bans WHERE ip=$1::inet AND expires_at>now())",
        )
        .bind(&input.ip)
        .fetch_one(&core.db)
        .await?;
        if active {
            unban_effect(core, &input.ip).await?;
        }
        sqlx::query("DELETE FROM security_bans WHERE ip=$1::inet")
            .bind(input.ip)
            .execute(&core.db)
            .await?;
        ban_list(core, actor).await
    }
    .await;
    log.finish(core, actor, result).await
}
/// Called only by controlled authentication sources, never exposed as a user API.
pub async fn failure(core: &Core, ip: &str, source: &str) -> CoreResult<()> {
    let address: std::net::IpAddr = ip
        .parse()
        .map_err(|_| CoreError::invalid("invalid source IP"))?;
    let config: BruteForce = stored(core, "brute_force").await?;
    if !config.counts(address) {
        return Ok(());
    }
    let mut tx = core.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(ip)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM security_failures WHERE created_at<now()-interval '1 day'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO security_failures (ip,source) VALUES ($1::inet,$2)")
        .bind(ip)
        .bind(source)
        .execute(&mut *tx)
        .await?;
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM security_failures WHERE ip=$1::inet AND source=$2 AND created_at>now()-$3*interval '1 second'").bind(ip).bind(source).bind(i64::from(config.window_seconds)).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    if count >= i64::from(config.threshold) {
        let mut log = Entry::new("ban.automatic");
        log.detail("source", source);
        log.detail("ip", ip);
        let result = add(
            core,
            BanInput {
                ip: ip.into(),
                seconds: config.ban_seconds,
            },
            source,
        )
        .await;
        log.finish(core, &Actor::System, result).await?;
        sqlx::query("DELETE FROM security_failures WHERE ip=$1::inet AND source=$2")
            .bind(ip)
            .bind(source)
            .execute(&core.db)
            .await?;
    }
    Ok(())
}
/// Strict source-aware parsing: only trusted journald unit records reach this function.
pub fn auth_failure(unit: &str, message: &str) -> Option<String> {
    let candidate = match unit {
        "sshd.service" | "ssh.service"
            if message.starts_with("Failed password for ")
                || message.starts_with("Failed publickey for ") =>
        {
            message
                .rsplit_once(" from ")?
                .1
                .split_ascii_whitespace()
                .next()?
        }
        "dovecot.service"
            if message.contains("auth failed") || message.contains("Authentication failure") =>
        {
            message
                .rsplit_once("rip=")?
                .1
                .split([',', ' ', ')'])
                .next()?
        }
        "postfix.service" | "postfix@-.service"
            if message.contains("SASL") && message.contains("authentication failed") =>
        {
            message
                .split_once(": SASL")?
                .0
                .rsplit_once('[')?
                .1
                .split(']')
                .next()?
        }
        _ => return None,
    };
    candidate
        .parse::<std::net::IpAddr>()
        .ok()
        .map(|v| v.to_string())
}
/// Roundcube's own record of a failed webmail login (`log_logins`, syslog identifier `roundcube`):
/// `Failed login for <user> from <ip> in session <id> (error: <n>)`. Parsed from the end, so a
/// username that imitates the pattern cannot choose the IP; the IP is the client's, as Roundcube
/// (behind nginx, no trusted proxies) saw it. Dovecot only ever sees 127.0.0.1 for these logins.
pub fn roundcube_failure(message: &str) -> Option<String> {
    let (head, tail) = message.rsplit_once(" in session ")?;
    let (session, error) = tail.strip_suffix(')')?.split_once(" (error: ")?;
    if session.is_empty()
        || !session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-,".contains(&b))
        || error.is_empty()
        || !error.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let (who, ip) = head.rsplit_once(" from ")?;
    if !who.contains("Failed login for ") {
        return None;
    }
    ip.parse::<std::net::IpAddr>().ok().map(|v| v.to_string())
}

/// Follows the journal `source` (`auth` or `roundcube`) through the helper and feeds every record
/// `parse` recognizes into [`failure`]. The helper starts `journalctl` with fixed arguments and
/// hands over the read end of its output; restarts the follower when it ends.
fn follow(
    core: &Core,
    source: &'static str,
    parse: fn(&serde_json::Value) -> Option<(String, String)>,
) {
    let core = core.clone();
    tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, BufReader};
        loop {
            // An error: nothing to follow (yet), e.g. webmail is not installed.
            let host = core.host();
            let follower = tokio::task::spawn_blocking(move || host.firewall_follow(source))
                .await
                .ok()
                .and_then(Result::ok);
            if let Some(follower) = follower {
                let output = std::fs::File::from(follower.output);
                if let Ok(pipe) = tokio::net::unix::pipe::Receiver::from_file(output) {
                    let mut lines = BufReader::new(pipe).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line)
                            && let Some((ip, source)) = parse(&v)
                            && let Err(e) = failure(&core, &ip, &source).await
                        {
                            eprintln!("auth ban: {e}");
                        }
                    }
                }
                // The follower (and its session) drops here: the helper stops journalctl.
            }
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    });
}

/// Journal followers. JSON unit metadata prevents user-controlled log prefixes being treated as
/// authentication failures; `--lines=0` (in the helper) avoids replay on restart.
pub fn start_sources(core: &Core) {
    if !core.hosting.system {
        return;
    }
    follow(core, "auth", |v| {
        let unit = v["_SYSTEMD_UNIT"].as_str().unwrap_or("");
        let ip = auth_failure(unit, v["MESSAGE"].as_str().unwrap_or(""))?;
        Some((ip, unit.to_string()))
    });
    // Roundcube logs through syslog; the helper selects the webmail pool's own user (`_UID`), as
    // any local process, a customer's PHP included, can write a `roundcube` identifier.
    if core.hosting.webmail {
        follow(core, "roundcube", |v| {
            let ip = roundcube_failure(v["MESSAGE"].as_str().unwrap_or(""))?;
            Some((ip, "roundcube".to_string()))
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds() {
        let mut c = BruteForce::default();
        assert!(c.validate().is_ok());
        c.threshold = 1;
        assert!(c.validate().is_err());
        c.threshold = 5;
        c.window_seconds = 0;
        assert!(c.validate().is_err());
        c.window_seconds = 300;
        c.ban_seconds = 604801;
        assert!(c.validate().is_err());
        c.ban_seconds = 60;
        c.allowlist = vec!["all".into()];
        assert!(c.validate().is_err());
    }
    #[test]
    fn on_by_default_and_never_counts_loopback_or_the_allowlist() {
        let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        let mut c = BruteForce::default();
        assert!(c.enabled, "brute-force protection is on out of the box");
        assert!(c.counts(ip("192.0.2.1")) && c.counts(ip("2001:db8::1")));
        for lo in [
            "127.0.0.1",
            "127.8.9.10",
            "::1",
            "::ffff:127.0.0.1",
            "0.0.0.0",
        ] {
            assert!(!c.counts(ip(lo)), "{lo}");
        }
        c.allowlist = vec![
            "192.0.2.7".into(),
            "198.51.100.0/24".into(),
            "2001:db8::/32".into(),
        ];
        for a in [
            "192.0.2.7",
            "198.51.100.200",
            "2001:db8:1::5",
            "::ffff:192.0.2.7",
            "::ffff:198.51.100.9",
        ] {
            assert!(!c.counts(ip(a)), "{a}");
        }
        for a in ["192.0.2.8", "198.51.101.1", "2001:db9::1"] {
            assert!(c.counts(ip(a)), "{a}");
        }
        c.enabled = false;
        assert!(!c.counts(ip("192.0.2.8")));
    }
    #[test]
    fn attacker_usernames_cannot_select_the_banned_ip() {
        assert_eq!(
            auth_failure(
                "ssh.service",
                "Failed password for invalid user a from 198.51.100.1 from 192.0.2.1 port 22 ssh2"
            ),
            Some("192.0.2.1".into())
        );
        assert_eq!(
            auth_failure(
                "dovecot.service",
                "imap-login: Disconnected (auth failed): user=<rip=198.51.100.1,>, rip=192.0.2.1, lip=::1"
            ),
            Some("192.0.2.1".into())
        );
        assert_eq!(
            auth_failure(
                "postfix.service",
                "postfix/smtpd[123]: warning: unknown[192.0.2.1]: SASL LOGIN authentication failed: user[198.51.100.1]"
            ),
            Some("192.0.2.1".into())
        );
    }
    #[test]
    fn roundcube_failures_name_the_client_not_the_username() {
        assert_eq!(
            roundcube_failure(
                "<a1b2c3d4> Failed login for info@a.test from 192.0.2.7 in session 0123456789abcdef (error: 0)"
            ),
            Some("192.0.2.7".into())
        );
        assert_eq!(
            roundcube_failure(
                "Failed login for x from 2001:db8::7 in session no-session (error: 0)"
            ),
            Some("2001:db8::7".into())
        );
        // The username imitates the whole pattern: the real suffix still wins.
        assert_eq!(
            roundcube_failure(
                "Failed login for a from 198.51.100.1 in session abc (error: 0) from 192.0.2.7 in session 0123 (error: 0)"
            ),
            Some("192.0.2.7".into())
        );
        for m in [
            "Successful login for info@a.test (ID: 1) from 192.0.2.7 in session abc",
            "Failed login for a from 192.0.2.7 in session abc (error: 0) trailing",
            "Failed login for a from not-an-ip in session abc (error: 0)",
            "Failed login for a from 192.0.2.7 in session ab;c (error: 0)",
            "from 192.0.2.7 in session abc (error: 0)",
            "SMTP Error: something from 192.0.2.7",
        ] {
            assert_eq!(roundcube_failure(m), None, "{m}");
        }
    }

    #[test]
    fn parses_only_auth_failures() {
        assert_eq!(
            auth_failure(
                "ssh.service",
                "Failed password for invalid user a from 192.0.2.1 port 22 ssh2"
            ),
            Some("192.0.2.1".into())
        );
        assert_eq!(
            auth_failure(
                "dovecot.service",
                "imap-login: Disconnected (auth failed, 1 attempts): user=<a>, rip=2001:db8::1, lip=::1"
            ),
            Some("2001:db8::1".into())
        );
        assert_eq!(
            auth_failure(
                "postfix.service",
                "warning: unknown[192.0.2.2]: SASL LOGIN authentication failed: bad"
            ),
            Some("192.0.2.2".into())
        );
        for (u, m) in [
            ("other.service", "Failed password for a from 1.2.3.4"),
            ("ssh.service", "Accepted password for a from 1.2.3.4"),
            ("ssh.service", "Failed password for a from garbage"),
        ] {
            assert_eq!(auth_failure(u, m), None);
        }
    }
}
