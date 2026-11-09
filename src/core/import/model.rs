//! The source-neutral description of what a hosting panel holds for one subscription.
//!
//! A [`super::sources::Source`] (Plesk now, cPanel later) reads its server and fills these
//! types; the planner and the runner only ever see them. Every value comes from the source
//! server and is **untrusted** until [`Inventory::sanitize`] has checked it with the panel's own
//! validators: whatever does not pass is dropped from the inventory and listed in
//! `unsupported`, so later steps never see it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hosting::{
    domains::valid_docroot,
    mail::validate::{valid_local_part, valid_target},
    valid_domain, valid_php_version,
};

/// One line of a source's subscription list (discovery). No secrets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSubscription {
    /// The subscription's main domain: the key for plan and run.
    pub key: String,
    pub customer_login: String,
    pub customer_name: String,
    pub customer_email: String,
    /// Service plan on the source, if any.
    pub plan: Option<String>,
    /// Disk use in bytes as the source reports it (web, mail and databases).
    pub size_bytes: u64,
    pub databases: u32,
    pub mailboxes: u32,
    /// Additional domains, subdomains and aliases.
    pub domains: u32,
    /// `8.4`; `None` without PHP.
    pub php_version: Option<String>,
    /// `false` when the source has it suspended or disabled.
    pub active: bool,
    /// Web hosting (`false` for mail-only or forwarding domains).
    pub hosting: bool,
    /// Owned by the source panel's administrator, not a customer: it becomes the platform
    /// owner's own subscription here (no customer).
    #[serde(default)]
    pub admin_owned: bool,
}

/// Everything one source subscription holds, as the source describes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub key: String,
    pub customer: SourceCustomer,
    pub plan: SourcePlan,
    /// Last day of the subscription on the source (`None` = no end).
    pub expires_at: Option<chrono::NaiveDate>,
    /// Web hosting on the main domain (`false`: mail-only, the site is not copied).
    pub hosting: bool,
    /// The subscription's home on the source (`/var/www/vhosts/<domain>`).
    pub home: String,
    /// Document root of the main domain, relative to the home (`httpdocs`).
    pub docroot: String,
    pub php: Option<SourcePhp>,
    /// Additional domains, subdomains and aliases (not the main domain).
    pub domains: Vec<SourceDomain>,
    pub databases: Vec<SourceDatabase>,
    /// Domains (the main one included) that have mail.
    pub mail: Vec<SourceMailDomain>,
    pub cron: Vec<SourceCron>,
    /// Database settings found in known application config files (WordPress), keyed by the
    /// file path relative to the home.
    pub app_configs: Vec<AppConfig>,
    /// PEM chain (leaf first) of the certificate the main domain serves; the key is a secret
    /// and travels separately.
    pub certificate: Option<String>,
    /// Bytes of the home (web files), as far as the source knows.
    pub files_bytes: u64,
    /// Bytes of all databases, as far as the source knows.
    pub databases_bytes: u64,
    /// Things the source has that the panel cannot take over, in plain words.
    pub unsupported: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceCustomer {
    pub login: String,
    pub name: String,
    pub company: Option<String>,
    pub email: String,
    pub phone: Option<String>,
    /// The source panel's administrator (Plesk's `admin` client), not a customer.
    #[serde(default)]
    pub admin: bool,
}

/// Limits of the source subscription; `None` = unlimited.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourcePlan {
    pub name: Option<String>,
    pub disk_mb: Option<i64>,
    pub traffic_mb: Option<i64>,
    pub max_domains: Option<i64>,
    pub max_databases: Option<i64>,
    pub max_mailboxes: Option<i64>,
    /// Default mailbox quota.
    pub mailbox_quota_mb: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourcePhp {
    /// `8.4`
    pub version: String,
    /// Effective `php.ini` values (`memory_limit` -> `128M`).
    pub settings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainKind {
    /// Another site in the same subscription (own document root).
    Domain,
    Subdomain,
    /// Same site under another name.
    Alias,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceDomain {
    pub name: String,
    pub kind: DomainKind,
    /// Relative to the home; `None` for aliases.
    pub docroot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceDatabase {
    pub name: String,
    /// `mysql` (MariaDB/MySQL) or `postgresql`.
    pub engine: String,
    pub users: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceMailDomain {
    pub domain: String,
    /// Catch-all target addresses (empty = unknown addresses are rejected).
    pub catch_all: Vec<String>,
    pub mailboxes: Vec<SourceMailbox>,
    /// Addresses without a mailbox that forward (forwarders, mail groups).
    pub forwarders: Vec<SourceForwarder>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceMailbox {
    pub local_part: String,
    /// `None` = unlimited.
    pub quota_mb: Option<i64>,
    /// Bytes stored on the source, if known.
    pub size_bytes: Option<u64>,
    /// Clear-text password when the source can tell it (only filled when a run reads secrets;
    /// never serialized into plans or logs).
    #[serde(skip)]
    pub password: Option<String>,
    /// Why `password` is empty although the source's passwords were read (a run): the mailbox
    /// is then not created (an import never makes a password up) and the reason is reported.
    #[serde(skip)]
    pub password_problem: Option<String>,
    /// Other local parts that deliver into this mailbox.
    pub aliases: Vec<String>,
    /// Addresses a copy of every message goes to.
    pub forwards: Vec<String>,
    pub autoreply: Option<SourceAutoReply>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceForwarder {
    pub local_part: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceAutoReply {
    pub enabled: bool,
    pub subject: String,
    pub body: String,
    pub until: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceCron {
    /// Five cron fields or `@daily` etc.
    pub schedule: String,
    pub command: String,
}

/// Database settings of an application found in the copied files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    /// `wordpress`
    pub app: String,
    /// Relative to the home (`httpdocs/wp-config.php`).
    pub path: String,
    pub db_name: String,
    pub db_user: String,
    pub db_host: String,
}

/// The longest value taken from a source for names and paths.
const MAX_FIELD: usize = 255;

fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_FIELD)
        .collect()
}

/// `httpdocs`, `site/public`: relative, no `..`, panel docroot charset.
pub fn valid_relative_dir(p: &str) -> bool {
    !p.is_empty() && valid_docroot(p)
}

impl Inventory {
    /// Drops every value that does not pass the panel's validators and lists it in
    /// `unsupported`. Called by the source right after parsing, so nothing unchecked leaves it.
    pub fn sanitize(&mut self) {
        let mut dropped = Vec::new();
        self.key = self.key.trim().trim_end_matches('.').to_lowercase();
        self.customer.login = clean(&self.customer.login);
        self.customer.name = clean(&self.customer.name);
        self.customer.email = clean(&self.customer.email).to_lowercase();
        self.customer.company = self
            .customer
            .company
            .as_deref()
            .map(clean)
            .filter(|s| !s.is_empty());
        self.customer.phone = self
            .customer
            .phone
            .as_deref()
            .map(clean)
            .filter(|s| !s.is_empty());
        self.plan.name = self
            .plan
            .name
            .as_deref()
            .map(clean)
            .filter(|s| !s.is_empty());
        self.docroot = self.docroot.trim().trim_matches('/').to_string();
        if self.hosting && !valid_relative_dir(&self.docroot) {
            dropped.push(format!(
                "document root `{}` is outside the subscription home: the site files are not copied",
                clean(&self.docroot)
            ));
            self.hosting = false;
        }
        if let Some(php) = &mut self.php
            && !valid_php_version(&php.version)
        {
            dropped.push(format!("PHP version `{}`", clean(&php.version)));
            self.php = None;
        }
        self.domains.retain_mut(|d| {
            d.name = d.name.trim().trim_end_matches('.').to_lowercase();
            if !valid_domain(&d.name) || d.name == self.key {
                dropped.push(format!("domain `{}` (invalid name)", clean(&d.name)));
                return false;
            }
            if let Some(root) = &mut d.docroot {
                *root = root.trim().trim_matches('/').to_string();
                if !valid_relative_dir(root) {
                    dropped.push(format!(
                        "domain {}: document root `{}` outside the home",
                        d.name,
                        clean(root)
                    ));
                    return false;
                }
            }
            true
        });
        self.databases.retain(|db| {
            let ok = db.engine == "mysql"
                && !db.name.is_empty()
                && db.name.len() <= 64
                && db
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if !ok {
                dropped.push(if db.engine == "mysql" {
                    format!("database `{}` (name not supported)", clean(&db.name))
                } else {
                    format!("{} database `{}`", clean(&db.engine), clean(&db.name))
                });
            }
            ok
        });
        for db in &mut self.databases {
            db.users
                .retain(|u| !u.is_empty() && u.len() <= 128 && !u.chars().any(char::is_control));
        }
        let key = self.key.clone();
        self.mail.retain_mut(|m| {
            m.domain = m.domain.trim().trim_end_matches('.').to_lowercase();
            if !valid_domain(&m.domain) {
                dropped.push(format!("mail domain `{}` (invalid name)", clean(&m.domain)));
                return false;
            }
            sanitize_mail(m, &mut dropped);
            true
        });
        // Mail of a domain that is not part of this subscription is not ours to import.
        let names: Vec<String> = std::iter::once(key)
            .chain(
                self.domains
                    .iter()
                    .filter(|d| d.kind != DomainKind::Alias)
                    .map(|d| d.name.clone()),
            )
            .collect();
        self.mail.retain(|m| {
            let ok = names.contains(&m.domain);
            if !ok {
                dropped.push(format!(
                    "mail of {} (not a domain of this subscription)",
                    m.domain
                ));
            }
            ok
        });
        self.cron.retain_mut(|c| {
            c.schedule = c.schedule.split_whitespace().collect::<Vec<_>>().join(" ");
            c.command = c.command.trim().to_string();
            let ok = !c.command.is_empty()
                && c.command.len() <= 4096
                && !c.command.contains(['\n', '\r', '\0'])
                && crate::core::cron::preview(&c.schedule).is_ok();
            if !ok {
                dropped.push(format!(
                    "cron job `{} {}` (schedule or command not supported)",
                    clean(&c.schedule),
                    clean(&c.command)
                ));
            }
            ok
        });
        self.app_configs.retain(|a| {
            valid_relative_dir(a.path.rsplit_once('/').map_or("", |(dir, _)| dir))
                && a.path.ends_with("/wp-config.php")
        });
        self.unsupported.iter_mut().for_each(|u| *u = clean(u));
        self.unsupported.extend(dropped);
        self.unsupported.dedup();
    }

    /// Mailboxes over all mail domains.
    pub fn mailbox_count(&self) -> usize {
        self.mail.iter().map(|m| m.mailboxes.len()).sum()
    }
}

fn sanitize_mail(m: &mut SourceMailDomain, dropped: &mut Vec<String>) {
    let domain = m.domain.clone();
    let addr_ok = |a: &String| valid_target(a);
    let lower = |v: &mut Vec<String>| v.iter_mut().for_each(|a| *a = a.trim().to_lowercase());
    lower(&mut m.catch_all);
    m.catch_all.retain(|a| {
        let ok = addr_ok(a);
        if !ok {
            dropped.push(format!("catch-all target `{}` of {domain}", clean(a)));
        }
        ok
    });
    m.mailboxes.retain_mut(|b| {
        b.local_part = b.local_part.trim().to_lowercase();
        if !valid_local_part(&b.local_part) {
            dropped.push(format!(
                "mailbox `{}@{domain}` (address not supported)",
                clean(&b.local_part)
            ));
            return false;
        }
        b.aliases.retain(|a| {
            let ok = valid_local_part(a);
            if !ok {
                dropped.push(format!("alias `{}@{domain}`", clean(a)));
            }
            ok
        });
        lower(&mut b.forwards);
        b.aliases
            .iter_mut()
            .for_each(|a| *a = a.trim().to_lowercase());
        b.forwards.retain(|a| {
            let ok = addr_ok(a);
            if !ok {
                dropped.push(format!(
                    "forward of {}@{domain} to `{}`",
                    b.local_part,
                    clean(a)
                ));
            }
            ok
        });
        if let Some(r) = &b.autoreply
            && (!crate::hosting::mail::validate::valid_subject(&r.subject)
                || !crate::hosting::mail::validate::valid_body(&r.body))
        {
            dropped.push(format!(
                "auto-reply of {}@{domain} (text not supported)",
                b.local_part
            ));
            b.autoreply = None;
        }
        if b.password
            .as_deref()
            .is_some_and(|p| p.is_empty() || p.len() > 1024 || p.contains(['\0', '\n', '\r']))
        {
            b.password = None;
            b.password_problem = Some(
                "the source password is empty, longer than 1024 characters or has a line break"
                    .into(),
            );
        }
        true
    });
    m.forwarders.retain_mut(|f| {
        f.local_part = f.local_part.trim().to_lowercase();
        lower(&mut f.targets);
        f.targets.retain(|a| addr_ok(a));
        let ok = valid_local_part(&f.local_part) && !f.targets.is_empty();
        if !ok {
            dropped.push(format!("forwarder `{}@{domain}`", clean(&f.local_part)));
        }
        ok
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv() -> Inventory {
        Inventory {
            key: "Example.com.".into(),
            hosting: true,
            docroot: "/httpdocs/".into(),
            home: "/var/www/vhosts/example.com".into(),
            ..Default::default()
        }
    }

    #[test]
    fn sanitize_normalizes_and_drops_bad_values() {
        let mut i = inv();
        i.domains = vec![
            SourceDomain {
                name: "Shop.Example.com".into(),
                kind: DomainKind::Subdomain,
                docroot: Some("shop".into()),
            },
            SourceDomain {
                name: "bad domain".into(),
                kind: DomainKind::Domain,
                docroot: Some("x".into()),
            },
            SourceDomain {
                name: "evil.test".into(),
                kind: DomainKind::Domain,
                docroot: Some("../../etc".into()),
            },
        ];
        i.databases = vec![
            SourceDatabase {
                name: "wp_1".into(),
                engine: "mysql".into(),
                users: vec!["u".into()],
            },
            SourceDatabase {
                name: "x`; drop".into(),
                engine: "mysql".into(),
                users: vec![],
            },
            SourceDatabase {
                name: "pg".into(),
                engine: "postgresql".into(),
                users: vec![],
            },
        ];
        i.mail = vec![
            SourceMailDomain {
                domain: "example.com".into(),
                catch_all: vec!["a@b.test".into(), "not an address".into()],
                mailboxes: vec![
                    SourceMailbox {
                        local_part: "Info".into(),
                        aliases: vec!["sales".into(), "bad alias".into()],
                        ..Default::default()
                    },
                    SourceMailbox {
                        local_part: "a b".into(),
                        ..Default::default()
                    },
                ],
                forwarders: vec![SourceForwarder {
                    local_part: "team".into(),
                    targets: vec!["x@y.test".into()],
                }],
            },
            SourceMailDomain {
                domain: "other.test".into(),
                ..Default::default()
            },
        ];
        i.cron = vec![
            SourceCron {
                schedule: "*/5  * * * *".into(),
                command: "php httpdocs/cron.php".into(),
            },
            SourceCron {
                schedule: "61 * * * *".into(),
                command: "x".into(),
            },
        ];
        i.sanitize();
        assert_eq!(i.key, "example.com");
        assert_eq!(i.docroot, "httpdocs");
        assert_eq!(i.domains.len(), 1);
        assert_eq!(i.domains[0].name, "shop.example.com");
        assert_eq!(i.databases.len(), 1);
        assert_eq!(i.mail.len(), 1);
        assert_eq!(i.mail[0].catch_all, vec!["a@b.test".to_string()]);
        assert_eq!(i.mail[0].mailboxes.len(), 1);
        assert_eq!(i.mail[0].mailboxes[0].local_part, "info");
        assert_eq!(i.mail[0].mailboxes[0].aliases, vec!["sales".to_string()]);
        assert_eq!(i.cron.len(), 1);
        assert_eq!(i.cron[0].schedule, "*/5 * * * *");
        let u = i.unsupported.join("\n");
        for needle in [
            "bad domain",
            "../../etc",
            "postgresql database `pg`",
            "other.test",
            "61 * * * *",
            "a b@example.com",
        ] {
            assert!(u.contains(needle), "{needle} missing in {u}");
        }
    }

    #[test]
    fn docroot_outside_home_turns_hosting_off() {
        let mut i = inv();
        i.docroot = "../other".into();
        i.sanitize();
        assert!(!i.hosting);
        assert!(i.unsupported[0].contains("outside the subscription home"));
    }

    #[test]
    fn passwords_are_never_serialized() {
        let b = SourceMailbox {
            local_part: "x".into(),
            password: Some("secret".into()),
            ..Default::default()
        };
        assert!(!serde_json::to_string(&b).unwrap().contains("secret"));
    }
}
