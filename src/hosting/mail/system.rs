//! The server's own mail: mail for the server's host name is delivered here (system aliases to
//! the panel admin), locally submitted mail (PHP `mail()`, cron) may only use the sending user's
//! own domains as envelope sender, and mail without a domain key of its own is DKIM-signed with
//! the host name's key. See docs/mail.md › Server mail.

use std::{collections::BTreeSet, io};

use serde::{Deserialize, Serialize};

use super::{
    Dkim, MailState,
    render::key_file,
    validate::{valid_selector, valid_target},
};
use crate::hosting::{valid_domain, validate::invalid};

const HEADER: &str = "# Managed by metrial. Manual changes are overwritten.\n";

/// Names that always reach the admin: RFC 2142 role addresses and the ones system programs
/// (cron, unattended-upgrades, logcheck, ...) write to.
pub const SYSTEM_ALIASES: [&str; 7] = [
    "postmaster",
    "root",
    "abuse",
    "hostmaster",
    "webmaster",
    "mailer-daemon",
    "security",
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemMail {
    /// The server's mail host name (`mail_hostname`): delivered here, not relayed.
    pub hostname: String,
    /// Where root, postmaster, abuse, ... go (`mail_admin_email`, default the first admin).
    pub admin_email: Option<String>,
    /// The host name's DKIM key: signs mail whose From domain has no key of its own.
    pub dkim: Option<Dkim>,
    /// Envelope senders a customer's Linux user may use with `sendmail -f`.
    pub local_senders: Vec<LocalSender>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalSender {
    /// The subscription's Linux user (`m<id>`).
    pub user: String,
    /// The subscription's domains: any address there.
    pub domains: Vec<String>,
}

/// A subscription's Linux user (never one of the mail system's own users, which keep any
/// sender: Dovecot's Sieve redirects keep the original sender).
pub fn valid_user(u: &str) -> bool {
    const MAIL_USERS: [&str; 6] = [
        "vmail", "postfix", "opendkim", "_rspamd", "dovecot", "metrial",
    ];
    crate::hosting::validate::valid_sys_user(u) && !MAIL_USERS.contains(&u)
}

/// Lines of the server mail files:
/// - `local_domains` (`mydestination`): the host name and `localhost`, unless the host name is
///   also a hosted mail domain (it is virtual then, never both);
/// - `system-aliases` (`alias_maps`, aliases(5) syntax): the role names to the admin;
/// - `local_senders` (`local_login_sender_maps`): `m<id>` may send as itself, `m<id>@<host>`
///   and any address of its own domains; users not listed keep any sender (`static:*` after it).
pub fn render(
    state: &MailState,
    hosted: &BTreeSet<&str>,
) -> io::Result<Vec<(&'static str, String)>> {
    let mut domains = String::from(HEADER);
    let mut aliases = String::from(HEADER);
    let mut senders = String::from(HEADER);
    domains.push_str("localhost OK\n");
    if let Some(sys) = &state.system {
        if !valid_domain(&sys.hostname) {
            return Err(invalid("mail host name", &sys.hostname));
        }
        let host = sys.hostname.as_str();
        if !hosted.contains(host) {
            domains.push_str(&format!("{host} OK\n"));
        }
        if let Some(admin) = &sys.admin_email {
            if !valid_target(admin) || admin.ends_with(&format!("@{host}")) {
                return Err(invalid("admin email for system mail", admin));
            }
            for name in SYSTEM_ALIASES {
                aliases.push_str(&format!("{name}: {admin}\n"));
            }
        }
        if let Some(d) = &sys.dkim
            && !valid_selector(&d.selector)
        {
            return Err(invalid("DKIM selector", &d.selector));
        }
        let mut seen = BTreeSet::new();
        for s in &sys.local_senders {
            if !valid_user(&s.user) {
                return Err(invalid("Linux user", &s.user));
            }
            if !seen.insert(s.user.as_str()) {
                continue;
            }
            let mut patterns = vec![s.user.clone(), format!("{}@{host}", s.user)];
            for d in &s.domains {
                if !valid_domain(d) {
                    return Err(invalid("domain", d));
                }
                patterns.push(format!("@{d}"));
            }
            senders.push_str(&format!("{} {}\n", s.user, patterns.join(",")));
        }
    }
    Ok(vec![
        ("local_domains", domains),
        ("system-aliases", aliases),
        ("local_senders", senders),
    ])
}

/// The host name's KeyTable line and the SigningTable catch-all (`*`, after every domain line:
/// OpenDKIM takes the first match). A host name that is a hosted domain with its own key
/// signs with that key.
pub fn dkim_lines(
    state: &MailState,
    key_dir: &std::path::Path,
    local: &BTreeSet<&str>,
) -> Option<(Option<String>, String)> {
    let sys = state.system.as_ref()?;
    let host = sys.hostname.as_str();
    if !valid_domain(host) {
        return None;
    }
    if let Some(own) = state
        .domains
        .iter()
        .find(|d| d.name == host && local.contains(d.name.as_str()))
        .and_then(|d| d.dkim.as_ref())
    {
        return Some((None, format!("* {}._domainkey.{host}", own.selector)));
    }
    let d = sys.dkim.as_ref().filter(|d| valid_selector(&d.selector))?;
    let s = &d.selector;
    let key = key_dir.join(key_file(host, s));
    Some((
        Some(format!(
            "{s}._domainkey.{host} {host}:{s}:{}",
            key.display()
        )),
        format!("* {s}._domainkey.{host}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::mail::DomainState;

    fn state() -> MailState {
        MailState {
            system: Some(SystemMail {
                hostname: "panel.example.com".into(),
                admin_email: Some("ops@gmail.com".into()),
                dkim: Some(Dkim {
                    selector: "h202611".into(),
                }),
                local_senders: vec![LocalSender {
                    user: "m9".into(),
                    domains: vec!["a.test".into(), "www.a.test".into()],
                }],
            }),
            ..Default::default()
        }
    }

    fn file<'a>(files: &'a [(&str, String)], name: &str) -> &'a str {
        &files.iter().find(|(n, _)| *n == name).unwrap().1
    }

    #[test]
    fn host_is_local_and_role_names_reach_the_admin() {
        let f = render(&state(), &BTreeSet::new()).unwrap();
        assert!(file(&f, "local_domains").contains("\nlocalhost OK\npanel.example.com OK\n"));
        let a = file(&f, "system-aliases");
        for n in [
            "root: ops@gmail.com\n",
            "postmaster: ops@gmail.com\n",
            "abuse: ops@gmail.com\n",
        ] {
            assert!(a.contains(n), "{a}");
        }
        assert_eq!(
            file(&f, "local_senders").lines().last(),
            Some("m9 m9,m9@panel.example.com,@a.test,@www.a.test")
        );
    }

    #[test]
    fn hosted_host_name_stays_virtual() {
        let hosted = BTreeSet::from(["panel.example.com"]);
        let f = render(&state(), &hosted).unwrap();
        assert!(!file(&f, "local_domains").contains("panel.example.com"));
    }

    #[test]
    fn no_system_state_keeps_only_localhost() {
        let f = render(&MailState::default(), &BTreeSet::new()).unwrap();
        assert!(file(&f, "local_domains").ends_with("localhost OK\n"));
        assert_eq!(file(&f, "system-aliases"), HEADER);
        assert_eq!(file(&f, "local_senders"), HEADER);
    }

    #[test]
    fn refuses_values_that_could_inject_lines() {
        for bad in [
            |s: &mut SystemMail| s.admin_email = Some("a@b.test\nroot: |/bin/sh".into()),
            |s: &mut SystemMail| s.admin_email = Some("root@panel.example.com".into()),
            |s: &mut SystemMail| s.local_senders[0].user = "root".into(),
            |s: &mut SystemMail| s.local_senders[0].domains[0] = "a.test,*".into(),
            |s: &mut SystemMail| s.hostname = "bad host".into(),
            |s: &mut SystemMail| {
                s.dkim = Some(Dkim {
                    selector: "a b".into(),
                })
            },
        ] {
            let mut st = state();
            bad(st.system.as_mut().unwrap());
            assert!(render(&st, &BTreeSet::new()).is_err());
        }
    }

    #[test]
    fn dkim_catch_all_uses_the_host_key_or_the_hosted_domains_own() {
        let dir = std::path::Path::new("/etc/metrial/mail/dkim");
        let (key, sign) = dkim_lines(&state(), dir, &BTreeSet::new()).unwrap();
        assert_eq!(
            key.unwrap(),
            "h202611._domainkey.panel.example.com panel.example.com:h202611:/etc/metrial/mail/dkim/panel.example.com.h202611.private"
        );
        assert_eq!(sign, "* h202611._domainkey.panel.example.com");
        let mut st = state();
        st.domains.push(DomainState {
            name: "panel.example.com".into(),
            enabled: true,
            active: true,
            catch_all: vec![],
            dkim: Some(Dkim {
                selector: "m1".into(),
            }),
            mailboxes: vec![],
            aliases: vec![],
            spam: None,
        });
        let local = BTreeSet::from(["panel.example.com"]);
        assert_eq!(
            dkim_lines(&st, dir, &local).unwrap(),
            (None, "* m1._domainkey.panel.example.com".into())
        );
        st.system.as_mut().unwrap().dkim = None;
        st.domains.clear();
        assert!(dkim_lines(&st, dir, &BTreeSet::new()).is_none());
    }

    #[test]
    fn user_names() {
        assert!(valid_user("m9") && valid_user("m12345"));
        assert!(
            !valid_user("root") && !valid_user("vmail") && !valid_user("m 1") && !valid_user("m,1")
        );
    }
}
