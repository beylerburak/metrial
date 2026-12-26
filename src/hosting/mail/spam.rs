//! Spam filtering with rspamd (installed by `scripts/mail-setup.sh`): the settings the panel renders
//! for it and the read side (status, counters, doctor). See `docs/mail.md#spam-filtering`.
//!
//! rspamd scores every message once. The rule `metrial.lua` (written by `mail-setup.sh`) reads
//! [`policy_json`] and decides per recipient: reject at SMTP only when every recipient rejects,
//! otherwise it adds `X-Spam-Score` and `X-Metrial-Spam-Level` (the score as a non-negative integer)
//! and each mailbox's Sieve script ([`sieve_block`]) compares that level with its own junk
//! threshold, adds `X-Spam: Yes` and files the message into the junk folder (`Junk`, or `INBOX.Spam` in Plesk's layout; created if missing).

use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{DomainState, MailState, validate::sieve_quote};
use crate::hosting::{doctor::Check, valid_domain, validate::invalid};

/// rspamd's controller socket (mail-setup.sh; its folder admits root and vmail only).
pub const CONTROLLER: &str = "/var/spool/rspamd/controller.sock";
/// Counters written by the rule in the scanning process.
pub const STATS_FILE: &str = "/var/lib/rspamd/metrial-stats.json";
/// rspamd's Redis (mail-setup.sh): greylisting, the neural network and rate limits need it.
pub const REDIS_CONF: &str = "/etc/rspamd/local.d/redis.conf";
/// The milter socket Postfix talks to.
pub const MILTER: &str = "/var/spool/postfix/rspamd/milter.sock";
/// Added to `score * 100` so the Sieve comparison (`i;ascii-numeric`, no sign, no decimals) works.
pub const LEVEL_OFFSET: i64 = 100_000;
/// Most entries of one allow or deny list.
pub const MAX_LIST: usize = 200;
/// Thresholds are between these (rspamd scores; GTUBE scores 1000).
pub const MIN_SCORE: f64 = 0.5;
pub const MAX_SCORE: f64 = 999.0;

/// What happens to spam below the reject score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpamAction {
    /// Mark only (`X-Spam: Yes`), keep it in the inbox.
    Header,
    /// Mark and file into the Junk folder.
    #[default]
    Junk,
}

impl SpamAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Junk => "junk",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "header" => Some(Self::Header),
            "junk" => Some(Self::Junk),
            _ => None,
        }
    }
}

/// The server's settings: the defaults every domain and mailbox inherits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpamDefaults {
    /// Filtering on (off: nothing is rejected or filed, scores are still added).
    pub enabled: bool,
    pub action: SpamAction,
    /// At or above: spam (marked, filed into Junk).
    pub junk_score: f64,
    /// Reject at SMTP at or above `reject_score`.
    pub reject: bool,
    pub reject_score: f64,
    /// Greylisting (needs a local Redis).
    pub greylist: bool,
}

impl Default for SpamDefaults {
    fn default() -> Self {
        Self {
            enabled: true,
            action: SpamAction::Junk,
            junk_score: 6.0,
            reject: true,
            reject_score: 15.0,
            greylist: true,
        }
    }
}

/// A domain's or a mailbox's own settings; `None` inherits (mailbox from domain from server).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpamOverride {
    pub enabled: Option<bool>,
    pub action: Option<SpamAction>,
    pub junk_score: Option<f64>,
    pub reject: Option<bool>,
    pub reject_score: Option<f64>,
    /// Senders never treated as spam: `user@domain` or `domain` (and its subdomains).
    pub allow: Vec<String>,
    /// Senders always treated as spam (rejected when the recipient rejects spam, else Junk).
    pub deny: Vec<String>,
}

impl SpamOverride {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The settings that apply to a recipient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effective {
    pub enabled: bool,
    pub action: SpamAction,
    pub junk_score: f64,
    /// `None`: never rejected.
    pub reject_score: Option<f64>,
    /// Domain and mailbox lists together.
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

/// Mailbox over domain over server; the allow/deny lists add up.
pub fn effective(
    server: &SpamDefaults,
    domain: Option<&SpamOverride>,
    mailbox: Option<&SpamOverride>,
) -> Effective {
    let layers: Vec<&SpamOverride> = [mailbox, domain].into_iter().flatten().collect();
    let pick = |f: &dyn Fn(&SpamOverride) -> Option<f64>, d: f64| {
        layers.iter().find_map(|o| f(o)).unwrap_or(d)
    };
    let enabled = server.enabled
        && layers
            .iter()
            .find_map(|o| o.enabled)
            .unwrap_or(server.enabled);
    let reject = layers
        .iter()
        .find_map(|o| o.reject)
        .unwrap_or(server.reject);
    let mut allow: Vec<String> = Vec::new();
    let mut deny: Vec<String> = Vec::new();
    for o in [domain, mailbox].into_iter().flatten() {
        for e in &o.allow {
            if !allow.contains(e) {
                allow.push(e.clone());
            }
        }
        for e in &o.deny {
            if !deny.contains(e) {
                deny.push(e.clone());
            }
        }
    }
    Effective {
        enabled,
        action: layers
            .iter()
            .find_map(|o| o.action)
            .unwrap_or(server.action),
        junk_score: pick(&|o| o.junk_score, server.junk_score),
        reject_score: reject.then(|| pick(&|o| o.reject_score, server.reject_score)),
        allow,
        deny,
    }
}

pub fn valid_score(s: f64) -> bool {
    s.is_finite() && (MIN_SCORE..=MAX_SCORE).contains(&s)
}

/// A list entry as stored: `user@domain`, or a domain (`@domain`, `*@domain` and `*.domain` are
/// written as `domain`, which also covers its subdomains). `None` when it is not one.
pub fn normalize_entry(raw: &str) -> Option<String> {
    let e = raw.trim().trim_end_matches('.').to_lowercase();
    let e = e
        .strip_prefix("*@")
        .or_else(|| e.strip_prefix('@'))
        .or_else(|| e.strip_prefix("*."))
        .unwrap_or(&e)
        .to_string();
    valid_entry(&e).then_some(e)
}

/// A stored list entry (as [`normalize_entry`] writes it).
pub fn valid_entry(e: &str) -> bool {
    if e.contains('@') {
        super::validate::valid_target(e)
    } else {
        valid_domain(e)
    }
}

fn check_override(what: &str, o: &SpamOverride) -> io::Result<()> {
    for s in [o.junk_score, o.reject_score].into_iter().flatten() {
        if !valid_score(s) {
            return Err(invalid("spam score of", what));
        }
    }
    if o.allow.len() > MAX_LIST
        || o.deny.len() > MAX_LIST
        || o.allow.iter().chain(&o.deny).any(|e| !valid_entry(e))
    {
        return Err(invalid("spam sender list of", what));
    }
    Ok(())
}

fn check_defaults(s: &SpamDefaults) -> io::Result<()> {
    if !valid_score(s.junk_score) || !valid_score(s.reject_score) {
        return Err(invalid("spam score", "server"));
    }
    Ok(())
}

/// The Sieve level for a score (see [`LEVEL_OFFSET`]).
pub fn level(score: f64) -> i64 {
    ((score * 100.0).round() as i64 + LEVEL_OFFSET).max(0)
}

#[derive(Serialize)]
struct PolicyEntry<'a> {
    enabled: bool,
    junk: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reject: Option<f64>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    allow: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    deny: &'a [String],
}

impl<'a> From<&'a Effective> for PolicyEntry<'a> {
    fn from(e: &'a Effective) -> Self {
        Self {
            enabled: e.enabled,
            junk: e.junk_score,
            reject: e.reject_score,
            allow: &e.allow,
            deny: &e.deny,
        }
    }
}

/// Domains whose settings are rendered: mail on and served here (not remote).
fn local_domains(state: &MailState) -> impl Iterator<Item = &DomainState> {
    let remote = super::remote::remote_names(state);
    state
        .domains
        .iter()
        .filter(move |d| d.enabled && !remote.contains(d.name.as_str()))
}

/// The three rspamd files: the policy the rule reads, the action thresholds and greylisting.
pub fn render(state: &MailState, server: &SpamDefaults) -> io::Result<Vec<(&'static str, String)>> {
    check_defaults(server)?;
    let mut domains: BTreeMap<String, Effective> = BTreeMap::new();
    let mut mailboxes: BTreeMap<String, Effective> = BTreeMap::new();
    for d in local_domains(state) {
        if let Some(o) = &d.spam {
            check_override(&d.name, o)?;
        }
        domains.insert(d.name.clone(), effective(server, d.spam.as_ref(), None));
        for m in &d.mailboxes {
            if let Some(o) = &m.spam {
                check_override(&m.local, o)?;
            }
            mailboxes.insert(
                format!("{}@{}", m.local, d.name),
                effective(server, d.spam.as_ref(), m.spam.as_ref()),
            );
        }
    }
    let srv = effective(server, None, None);
    let mut policy = serde_json::json!({
        "server": PolicyEntry::from(&srv),
        "domains": domains.iter().map(|(k, v)| (k.clone(), PolicyEntry::from(v))).collect::<BTreeMap<_, _>>(),
        "mailboxes": mailboxes.iter().map(|(k, v)| (k.clone(), PolicyEntry::from(v))).collect::<BTreeMap<_, _>>(),
    });
    if let Some(owners) = &state.senders {
        owners.check()?;
        policy["senders"] = serde_json::to_value(owners).map_err(io::Error::other)?;
    }
    let policy = serde_json::to_string_pretty(&policy).map_err(io::Error::other)? + "\n";
    Ok(vec![
        ("spam/policy.json", policy),
        ("spam/actions.conf", actions_conf(server)),
        (
            "spam/greylist.conf",
            format!(
                "# Managed by metrial. Manual changes are overwritten.\nenabled = {};\n",
                server.greylist
            ),
        ),
    ])
}

/// rspamd's own actions. Only `reject` matters at SMTP (the rule overrides it per recipient);
/// marking and filing are per mailbox, so rspamd adds no `X-Spam` header itself.
fn actions_conf(s: &SpamDefaults) -> String {
    let reject = if s.enabled && s.reject {
        format!("{:.2}", s.reject_score)
    } else {
        "null".into()
    };
    let greylist = if s.greylist { "4.0" } else { "null" };
    format!(
        "# Managed by metrial. Manual changes are overwritten.\nreject = {reject};\n\"add header\" = null;\n\"rewrite subject\" = null;\ngreylist = {greylist};\n"
    )
}

/// Sieve tests that match the envelope or header sender against `list`.
fn sender_test(list: &[String]) -> Option<String> {
    let addrs: Vec<String> = list
        .iter()
        .filter(|e| e.contains('@'))
        .map(|e| sieve_quote(e))
        .collect();
    let domains: Vec<String> = list
        .iter()
        .filter(|e| !e.contains('@'))
        .map(|e| sieve_quote(e))
        .collect();
    let subdomains: Vec<String> = list
        .iter()
        .filter(|e| !e.contains('@'))
        .map(|e| sieve_quote(&format!("*.{e}")))
        .collect();
    let mut tests = Vec::new();
    for (part, kind, values) in [
        (":all", ":is", &addrs),
        (":domain", ":is", &domains),
        (":domain", ":matches", &subdomains),
    ] {
        if values.is_empty() {
            continue;
        }
        let v = values.join(", ");
        tests.push(format!("address {part} {kind} \"from\" [{v}]"));
        tests.push(format!("envelope {part} {kind} \"from\" [{v}]"));
    }
    (!tests.is_empty()).then(|| format!("anyof ({})", tests.join(", ")))
}

/// The spam part of a mailbox's before-script and the extensions it needs; `None` when the
/// mailbox does not filter.
/// `junk` is the mailbox's junk folder ([`super::Layout::junk_folder`]); `:create` makes it if
/// the user deleted it, so filing never fails back to the inbox.
pub fn sieve_block(e: &Effective, junk: &str) -> io::Result<Option<(Vec<&'static str>, String)>> {
    if !e.enabled {
        return Ok(None);
    }
    if !valid_score(e.junk_score) || e.allow.iter().chain(&e.deny).any(|x| !valid_entry(x)) {
        return Err(invalid("spam settings", "mailbox"));
    }
    let mut requires = vec![
        "editheader",
        "relational",
        "comparator-i;ascii-numeric",
        "envelope",
    ];
    let score = format!(
        "allof (exists \"X-Metrial-Spam-Level\", header :value \"ge\" :comparator \"i;ascii-numeric\" \"X-Metrial-Spam-Level\" \"{}\")",
        level(e.junk_score)
    );
    let spam = match sender_test(&e.deny) {
        Some(deny) => format!("anyof ({deny}, {score})"),
        None => score,
    };
    let mut action = String::from("  addheader \"X-Spam\" \"Yes\";\n");
    if e.action == SpamAction::Junk {
        if junk.is_empty() || !junk.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
            return Err(invalid("junk folder", junk));
        }
        requires.extend(["fileinto", "mailbox"]);
        action.push_str(&format!("  fileinto :create \"{junk}\";\n  stop;\n"));
    }
    let body = match sender_test(&e.allow) {
        Some(allow) => {
            format!("if {allow} {{\n  # allowed sender\n}} elsif {spam} {{\n{action}}}\n")
        }
        None => format!("if {spam} {{\n{action}}}\n"),
    };
    Ok(Some((requires, body)))
}

/// One window of the counters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub scanned: u64,
    pub junk: u64,
    pub reject: u64,
}

impl Counts {
    fn add(&mut self, v: &serde_json::Value) {
        let n = |k: &str| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0);
        self.scanned += n("scanned");
        self.junk += n("junk");
        self.reject += n("reject");
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Messages from outside (port 25).
    pub inbound: Counts,
    /// Messages of logged-in users (submission).
    pub outbound: Counts,
    /// Per recipient domain (inbound; a message to two domains counts for both).
    pub domains: BTreeMap<String, Counts>,
}

/// Counters of the last 24 hours and 7 days, for the domains asked about (all when empty).
pub fn windows(text: &str, now_hour: i64, domains: &[String]) -> (Window, Window) {
    let mut day = Window::default();
    let mut week = Window::default();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return (day, week);
    };
    let Some(hours) = v.get("hours").and_then(|h| h.as_object()) else {
        return (day, week);
    };
    for (hour, h) in hours {
        let Ok(hour) = hour.parse::<i64>() else {
            continue;
        };
        let age = now_hour - hour;
        if !(0..168).contains(&age) {
            continue;
        }
        for w in [Some(&mut week), (age < 24).then_some(&mut day)]
            .into_iter()
            .flatten()
        {
            if let Some(all) = h.get("inbound").and_then(|x| x.get("all")) {
                w.inbound.add(all);
            }
            if let Some(all) = h.get("outbound").and_then(|x| x.get("all")) {
                w.outbound.add(all);
            }
            if let Some(ds) = h.get("domains").and_then(|x| x.as_object()) {
                for (name, c) in ds {
                    if domains.is_empty() || domains.contains(name) {
                        w.domains.entry(name.clone()).or_default().add(c);
                    }
                }
            }
        }
    }
    (day, week)
}

/// rspamd as the helper sees it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpamStatus {
    /// `mail-setup.sh` installed rspamd (`METRIAL_SPAM=1`).
    pub installed: bool,
    /// The controller answered.
    pub running: bool,
    pub version: Option<String>,
    /// Messages scanned since rspamd started.
    pub scanned: Option<u64>,
    /// Messages learned as spam / ham (Bayes, all time).
    pub learned_spam: Option<u64>,
    pub learned_ham: Option<u64>,
    /// Greylisting can be switched on (a local Redis is configured).
    pub redis: bool,
    pub day: Window,
    pub week: Window,
    pub error: Option<String>,
}

/// One HTTP GET on the controller socket; the body.
pub fn controller_get(socket: &Path, path: &str) -> io::Result<String> {
    let mut s = UnixStream::connect(socket)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
    let mut raw = Vec::new();
    s.take(4 << 20).read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::other("no HTTP answer"))?;
    if !head.starts_with("HTTP/1.") || !head.split_whitespace().nth(1).is_some_and(|c| c == "200") {
        return Err(io::Error::other(format!(
            "controller answered {}",
            head.lines().next().unwrap_or("")
        )));
    }
    Ok(body.to_string())
}

/// Status, Bayes counts and the counters (for `domains`, all when empty).
pub fn status(installed: bool, domains: &[String]) -> SpamStatus {
    let mut out = SpamStatus {
        installed,
        redis: Path::new(REDIS_CONF).exists(),
        ..Default::default()
    };
    if !installed {
        return out;
    }
    match controller_get(Path::new(CONTROLLER), "/stat")
        .and_then(|b| serde_json::from_str::<serde_json::Value>(&b).map_err(io::Error::other))
    {
        Ok(v) => {
            out.running = true;
            out.version = v.get("version").and_then(|x| x.as_str()).map(String::from);
            out.scanned = v.get("scanned").and_then(|x| x.as_u64());
            if let Some(files) = v.get("statfiles").and_then(|x| x.as_array()) {
                for f in files {
                    let n = f.get("revision").and_then(|x| x.as_u64());
                    match f.get("symbol").and_then(|x| x.as_str()) {
                        Some("BAYES_SPAM") => out.learned_spam = n,
                        Some("BAYES_HAM") => out.learned_ham = n,
                        _ => {}
                    }
                }
            }
        }
        Err(e) => out.error = Some(format!("rspamd controller: {e}")),
    }
    let now_hour = chrono::Utc::now().timestamp() / 3600;
    let text = std::fs::read_to_string(STATS_FILE).unwrap_or_default();
    (out.day, out.week) = windows(&text, now_hour, domains);
    out
}

/// The settings as rendered: greylisting stays off on a server without rspamd's Redis.
pub fn usable(server: &SpamDefaults, enabled: bool) -> SpamDefaults {
    let mut s = server.clone();
    if s.greylist && enabled && !Path::new(REDIS_CONF).exists() {
        s.greylist = false;
    }
    s
}

/// `metrial doctor`: rspamd, its controller, Postfix's milter and the resolver for blocklists.
pub fn doctor(mail: bool, installed: bool) -> Vec<Check> {
    if !mail {
        return Vec::new();
    }
    if !installed {
        return vec![Check::warn(
            "mail.spam",
            "no spam filtering: incoming mail is not scanned",
            "run the installer again with --mail (without --no-spam)",
        )];
    }
    let mut out = Vec::new();
    out.push(match controller_get(Path::new(CONTROLLER), "/ping") {
        Ok(b) if b.trim() == "pong" => Check::pass(
            "mail.spam.rspamd",
            "rspamd answers on its controller socket",
        ),
        Ok(b) => Check::fail(
            "mail.spam.rspamd",
            format!("unexpected answer: {}", b.trim()),
            "systemctl status rspamd",
        ),
        Err(e) => Check::fail(
            "mail.spam.rspamd",
            format!("rspamd does not answer ({e}): incoming mail is not filtered"),
            "systemctl restart rspamd; journalctl -u rspamd",
        ),
    });
    let milters = std::process::Command::new("postconf")
        .args(["-h", "smtpd_milters"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    out.push(if milters.contains(MILTER) {
        Check::pass("mail.spam.milter", "Postfix scans through rspamd")
    } else {
        Check::fail(
            "mail.spam.milter",
            "Postfix does not use rspamd's milter",
            "run the installer again with --mail",
        )
    });
    let active = |unit: &str| {
        std::process::Command::new("systemctl")
            .args(["is-active", "--quiet", unit])
            .status()
            .is_ok_and(|s| s.success())
    };
    out.push(if !Path::new(REDIS_CONF).exists() {
        Check::warn(
            "mail.spam.redis",
            "rspamd has no Redis: no neural network, rate limits or greylisting",
            "run the installer again with --mail",
        )
    } else if active("redis-server@rspamd") {
        Check::pass("mail.spam.redis", "rspamd's Redis runs (socket only)")
    } else {
        Check::fail(
            "mail.spam.redis",
            "rspamd's Redis is not running: rate limits, greylisting and the neural network are off",
            "systemctl restart redis-server@rspamd",
        )
    });
    out.push(
        if !Path::new("/etc/rspamd/local.d/antivirus.conf").exists() {
            Check::warn(
                "mail.spam.antivirus",
                "no antivirus (ClamAV needs about 1.3 GB of memory)",
                "run the installer again with --mail (adds ClamAV when 4 GB of memory is available)",
            )
        } else if active("clamav-daemon") {
            Check::pass("mail.spam.antivirus", "ClamAV scans attachments")
        } else {
            Check::fail(
                "mail.spam.antivirus",
                "ClamAV is not running: attachments are not scanned for viruses",
                "systemctl restart clamav-daemon; journalctl -u clamav-freshclam",
            )
        },
    );
    let options = std::fs::read_to_string("/etc/rspamd/local.d/options.inc").unwrap_or_default();
    out.push(if options.contains("nameserver") {
        if active("unbound") {
            Check::pass(
                "mail.spam.resolver",
                "DNS blocklists are asked through the local unbound",
            )
        } else {
            Check::fail(
                "mail.spam.resolver",
                "unbound (the resolver for DNS blocklists) is not running",
                "systemctl restart unbound",
            )
        }
    } else {
        Check::warn(
            "mail.spam.resolver",
            "rspamd uses the system resolver: blocklists like Spamhaus refuse public resolvers",
            "run the installer again with --mail",
        )
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_normalised() {
        assert_eq!(
            normalize_entry("Bob@Example.com"),
            Some("bob@example.com".into())
        );
        assert_eq!(normalize_entry("*@example.com"), Some("example.com".into()));
        assert_eq!(normalize_entry("@example.com"), Some("example.com".into()));
        assert_eq!(normalize_entry("*.example.com"), Some("example.com".into()));
        assert_eq!(normalize_entry("example.com."), Some("example.com".into()));
        for bad in [
            "",
            "*",
            "a\"b@x.com",
            "x y.com",
            "a@b@c.com",
            "*bob@x.com",
            "localhost",
        ] {
            assert_eq!(normalize_entry(bad), None, "{bad}");
        }
    }

    #[test]
    fn mailbox_over_domain_over_server() {
        let server = SpamDefaults::default();
        let dom = SpamOverride {
            junk_score: Some(8.0),
            reject: Some(false),
            allow: vec!["a.test".into()],
            ..Default::default()
        };
        let mb = SpamOverride {
            junk_score: Some(4.0),
            action: Some(SpamAction::Header),
            allow: vec!["a.test".into(), "x@b.test".into()],
            ..Default::default()
        };
        let e = effective(&server, Some(&dom), Some(&mb));
        assert_eq!(e.junk_score, 4.0);
        assert_eq!(e.action, SpamAction::Header);
        assert_eq!(e.reject_score, None);
        assert_eq!(e.allow, vec!["a.test".to_string(), "x@b.test".to_string()]);
        let e = effective(&server, Some(&dom), None);
        assert_eq!(e.junk_score, 8.0);
        let e = effective(&server, None, None);
        assert_eq!(e.reject_score, Some(15.0));
        // The server switch wins over a domain that turns filtering on.
        let off = SpamDefaults {
            enabled: false,
            ..server
        };
        let on = SpamOverride {
            enabled: Some(true),
            ..Default::default()
        };
        assert!(!effective(&off, Some(&on), None).enabled);
    }

    #[test]
    fn levels_compare_without_sign_or_decimals() {
        assert_eq!(level(6.0), 100_600);
        assert_eq!(level(-3.25), 99_675);
        assert_eq!(level(1000.0), 200_000);
        assert_eq!(level(-5000.0), 0);
    }

    #[test]
    fn sieve_files_into_junk_unless_allowed() {
        let e = Effective {
            enabled: true,
            action: SpamAction::Junk,
            junk_score: 6.5,
            reject_score: Some(15.0),
            allow: vec!["friend@good.test".into(), "good.test".into()],
            deny: vec!["bad.test".into()],
        };
        let (req, body) = sieve_block(&e, "Junk").unwrap().unwrap();
        assert!(req.contains(&"fileinto") && req.contains(&"editheader"));
        assert!(body.contains("\"100650\""), "{body}");
        assert!(body.contains("address :all :is \"from\" [\"friend@good.test\"]"));
        assert!(body.contains("envelope :domain :matches \"from\" [\"*.good.test\"]"));
        assert!(body.contains("anyof (anyof (address :domain :is \"from\" [\"bad.test\"]"));
        assert!(body.contains("fileinto :create \"Junk\";\n  stop;"));
        assert!(req.contains(&"mailbox"));
        // Plesk's layout files into INBOX.Spam; a folder name that could break the script is refused.
        let (_, plesk) = sieve_block(&e, "INBOX.Spam").unwrap().unwrap();
        assert!(plesk.contains("fileinto :create \"INBOX.Spam\";\n  stop;"));
        assert!(sieve_block(&e, "Junk\"; discard").is_err());
        let header = Effective {
            action: SpamAction::Header,
            allow: vec![],
            deny: vec![],
            ..e.clone()
        };
        let (req, body) = sieve_block(&header, "Junk").unwrap().unwrap();
        assert!(!req.contains(&"fileinto") && !body.contains("fileinto"));
        assert!(body.starts_with("if allof (exists"));
        assert!(
            sieve_block(
                &Effective {
                    enabled: false,
                    ..e.clone()
                },
                "Junk"
            )
            .unwrap()
            .is_none()
        );
        let bad = Effective {
            allow: vec!["a\"b".into()],
            ..e
        };
        assert!(sieve_block(&bad, "Junk").is_err());
    }

    #[test]
    fn renders_policy_and_actions() {
        let mut d = DomainState {
            name: "a.test".into(),
            enabled: true,
            active: true,
            catch_all: vec![],
            dkim: None,
            mailboxes: vec![super::super::MailboxState {
                local: "info".into(),
                password_hash: "{ARGON2ID}$argon2id$v=19$x".into(),
                quota_mb: 0,
                autoreply: None,
                forward_to: vec![],
                forward_keep_copy: true,
                layout: Default::default(),
                legacy_hashes: None,
                spam: Some(SpamOverride {
                    reject: Some(false),
                    deny: vec!["spam@x.test".into()],
                    ..Default::default()
                }),
            }],
            aliases: vec![],
            spam: Some(SpamOverride {
                junk_score: Some(7.0),
                ..Default::default()
            }),
        };
        let state = MailState {
            domains: vec![d.clone()],
            ..Default::default()
        };
        let files = render(&state, &SpamDefaults::default()).unwrap();
        let policy: serde_json::Value = serde_json::from_str(&files[0].1).unwrap();
        assert_eq!(policy["server"]["reject"], 15.0);
        assert!(policy.get("senders").is_none());
        let owned = MailState {
            senders: Some(super::super::sender::SenderOwners {
                host: "mail.example.com".into(),
                domains: BTreeMap::from([("a.test".into(), 4)]),
                users: BTreeMap::from([("m2".into(), 4)]),
            }),
            ..state.clone()
        };
        let with: serde_json::Value =
            serde_json::from_str(&render(&owned, &SpamDefaults::default()).unwrap()[0].1).unwrap();
        assert_eq!(with["senders"]["domains"]["a.test"], 4);
        assert_eq!(with["senders"]["users"]["m2"], 4);
        assert_eq!(policy["domains"]["a.test"]["junk"], 7.0);
        assert!(policy["mailboxes"]["info@a.test"].get("reject").is_none());
        assert_eq!(policy["mailboxes"]["info@a.test"]["deny"][0], "spam@x.test");
        assert!(files[1].1.contains("reject = 15.00;") && files[1].1.contains("greylist = 4.0;"));
        assert!(files[2].1.contains("enabled = true;"));
        let off = SpamDefaults {
            reject: false,
            greylist: true,
            ..Default::default()
        };
        let files = render(&state, &off).unwrap();
        assert!(files[1].1.contains("reject = null;") && files[1].1.contains("greylist = 4.0;"));
        // Values are checked again here.
        d.spam = Some(SpamOverride {
            junk_score: Some(f64::NAN),
            ..Default::default()
        });
        let state = MailState {
            domains: vec![d.clone()],
            ..Default::default()
        };
        assert!(render(&state, &SpamDefaults::default()).is_err());
        d.spam = Some(SpamOverride {
            deny: vec!["x\ny.test".into()],
            ..Default::default()
        });
        let state = MailState {
            domains: vec![d],
            ..Default::default()
        };
        assert!(render(&state, &SpamDefaults::default()).is_err());
    }

    #[test]
    fn counter_windows() {
        let now = 500_000;
        let text = format!(
            r#"{{"hours":{{"{}":{{"inbound":{{"all":{{"scanned":3,"junk":1,"reject":1}}}},"outbound":[],"domains":{{"a.test":{{"scanned":2,"junk":1}},"b.test":{{"scanned":1}}}}}},"{}":{{"inbound":{{"all":{{"scanned":5}}}},"domains":{{"a.test":{{"scanned":5,"reject":2}}}}}},"{}":{{"inbound":{{"all":{{"scanned":100}}}}}}}}}}"#,
            now - 1,
            now - 30,
            now - 200
        );
        let (day, week) = windows(&text, now, &["a.test".into()]);
        assert_eq!(
            day.inbound,
            Counts {
                scanned: 3,
                junk: 1,
                reject: 1
            }
        );
        assert_eq!(week.inbound.scanned, 8);
        assert_eq!(
            day.domains["a.test"],
            Counts {
                scanned: 2,
                junk: 1,
                reject: 0
            }
        );
        assert_eq!(
            week.domains["a.test"],
            Counts {
                scanned: 7,
                junk: 1,
                reject: 2
            }
        );
        assert!(!day.domains.contains_key("b.test"));
        assert_eq!(
            windows("garbage", now, &[]),
            (Window::default(), Window::default())
        );
    }
}
