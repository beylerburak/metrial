//! Who may send as a domain: the panel renders which customer owns every hosted domain and
//! subscription user into rspamd's `policy.json`, plus the rule `sender.lua` that refuses locally
//! submitted mail using another customer's domain. The panel writes the rule itself, so it follows
//! the binary (no installer run). See docs/mail.md#who-may-send-as-a-domain.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

use serde::{Deserialize, Serialize};

use super::{MailConfig, spam, system::valid_user};
use crate::hosting::{doctor::Check, valid_domain, validate::invalid};

/// The rule, relative to the mail directory.
pub const RULE: &str = "spam/sender.lua";
/// rspamd's local Lua file, which loads the rule.
const RSPAMD_LOCAL: &str = "/etc/rspamd/rspamd.local.lua";
/// The symbol the rule registers.
const SYMBOL: &str = "METRIAL_SENDER";

/// The owner (customer id, 0 = the platform) of everything that can submit or name mail here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SenderOwners {
    /// The server's mail host name: nobody's domain. Empty when the server has none.
    pub host: String,
    /// Every domain whose mail or site is hosted here.
    pub domains: BTreeMap<String, i64>,
    /// Every subscription's Linux user (`m<id>`).
    pub users: BTreeMap<String, i64>,
}

impl SenderOwners {
    pub fn check(&self) -> io::Result<()> {
        if !self.host.is_empty() && !valid_domain(&self.host) {
            return Err(invalid("mail host name", &self.host));
        }
        if let Some(d) = self.domains.keys().find(|d| !valid_domain(d)) {
            return Err(invalid("domain", d));
        }
        if let Some(u) = self.users.keys().find(|u| !valid_user(u)) {
            return Err(invalid("Linux user", u));
        }
        Ok(())
    }
}

/// The rule's text for a server whose mail files are in `dir`.
pub fn rule(dir: &Path) -> io::Result<String> {
    let policy = lua_path(&dir.join("spam/policy.json"))?;
    Ok(include_str!("sender.lua").replace("@POLICY@", &policy))
}

/// A path as the inside of a Lua string.
fn lua_path(path: &Path) -> io::Result<String> {
    path.to_str()
        .filter(|p| !p.contains(['"', '\\']) && !p.chars().any(char::is_control))
        .map(String::from)
        .ok_or_else(|| invalid("mail directory", &path.display().to_string()))
}

/// Adds the line that loads the rule to rspamd's local Lua file (the rest of the file stays).
/// `pcall`: a rule that cannot be loaded must never stop rspamd. `true` when the line was added.
fn add_loader(local: &Path, rule: &Path) -> io::Result<bool> {
    let quoted = format!("\"{}\"", lua_path(rule)?);
    let current = match fs::read_to_string(local) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if current.contains(&quoted) {
        return Ok(false);
    }
    let newline = if current.is_empty() || current.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let line = format!(
        "{newline}do local ok, err = pcall(dofile, {quoted}); if not ok then \
         require(\"rspamd_logger\").errx(rspamd_config, \"metrial sender rule: %s\", err) end end \
         -- metrial (panel)\n"
    );
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(local)?
        .write_all(line.as_bytes())?;
    Ok(true)
}

/// Makes rspamd load the rule on a server; `true` when rspamd has to reload for it.
pub fn install(cfg: &MailConfig) -> io::Result<bool> {
    let local = Path::new(RSPAMD_LOCAL);
    if !cfg.enabled || !local.parent().is_some_and(Path::is_dir) {
        return Ok(false);
    }
    add_loader(local, &cfg.dir.join(RULE))
}

/// `metrial doctor`: the rule is loaded, and `sendmail` cannot use foreign envelope senders.
pub fn doctor(mail: bool, spam: bool) -> Vec<Check> {
    if !mail {
        return Vec::new();
    }
    if !spam {
        return vec![Check::warn(
            "mail.sender_guard",
            "without rspamd a mailbox or a site can put another customer's domain in From",
            "run the installer again with --mail (without --no-spam)",
        )];
    }
    let loaded = spam::controller_get(Path::new(spam::CONTROLLER), "/symbols")
        .is_ok_and(|b| b.contains(SYMBOL));
    let mut out = vec![if loaded {
        Check::pass(
            "mail.sender_guard",
            "mail using another customer's domain is refused",
        )
    } else {
        Check::fail(
            "mail.sender_guard",
            "rspamd has not loaded the sender rule: customers can send as each other's domains",
            "systemctl restart metrial rspamd; see /var/log/rspamd/rspamd.log",
        )
    }];
    let restricted = Command::new("postconf")
        .args(["-h", "local_login_sender_maps"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("local_senders"));
    if !restricted {
        out.push(Check::fail(
            "mail.sender_guard.sendmail",
            "sendmail accepts any envelope sender from a site's Linux user",
            "run the installer again with --mail",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owners() -> SenderOwners {
        SenderOwners {
            host: "panel.example.com".into(),
            domains: BTreeMap::from([("a.test".into(), 1), ("b.test".into(), 0)]),
            users: BTreeMap::from([("m9".into(), 1)]),
        }
    }

    #[test]
    fn owners_are_checked() {
        assert!(owners().check().is_ok());
        let mut o = owners();
        o.host = String::new();
        assert!(o.check().is_ok(), "a server without a mail host name");
        for bad in [
            |o: &mut SenderOwners| {
                o.domains.insert("a.test\nx".into(), 1);
            },
            |o: &mut SenderOwners| {
                o.users.insert("root".into(), 1);
            },
            |o: &mut SenderOwners| o.host = "bad host".into(),
        ] {
            let mut o = owners();
            bad(&mut o);
            assert!(o.check().is_err());
        }
    }

    #[test]
    fn rule_reads_the_policy_of_the_mail_dir() {
        let text = rule(Path::new("/etc/metrial/mail")).unwrap();
        assert!(text.contains("local POLICY = \"/etc/metrial/mail/spam/policy.json\""));
        assert!(!text.contains("@POLICY@"));
        assert!(text.contains(SYMBOL));
        // Postfix's Received header is not visible to milters: identity never comes from one.
        assert!(!text.contains("\"Received\""));
        assert!(rule(Path::new("/tmp/a\"b")).is_err());
    }

    #[test]
    fn loader_is_added_once_and_keeps_the_admins_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let local = tmp.path().join("rspamd.local.lua");
        let rule = Path::new("/etc/metrial/mail/spam/sender.lua");
        assert!(add_loader(&local, rule).unwrap());
        assert!(!add_loader(&local, rule).unwrap());
        fs::write(&local, "-- mine\ndofile(\"/x/metrial.lua\")").unwrap();
        assert!(add_loader(&local, rule).unwrap());
        assert!(!add_loader(&local, rule).unwrap());
        let text = fs::read_to_string(&local).unwrap();
        assert!(text.starts_with("-- mine\ndofile(\"/x/metrial.lua\")\ndo local ok"));
        assert!(text.contains("pcall(dofile, \"/etc/metrial/mail/spam/sender.lua\")"));
        assert_eq!(text.lines().count(), 3, "{text}");
    }
}
