//! Plesk (Obsidian 18) as an import source. Reads the `psa` database through `plesk db`, the
//! effective PHP settings through `plesk bin site --show-php-settings`, crontabs with
//! `crontab -l`, mailbox passwords with `mail_auth_view` and streams the home, maildirs and
//! database dumps (`plesk db dump --single-transaction`). Read-only; see `script.rs`.

pub mod parse;
pub mod script;

use super::{Secrets, Source};
use crate::core::import::model::{Inventory, SourceDatabase, SourceSubscription};
use crate::core::import::ssh::{Session, quote};
use crate::core::{CoreError, CoreResult};
use crate::hosting::{mail::validate::valid_local_part, valid_domain};

/// Plesk's mail root (`/var/qmail/mailnames/<domain>/<local>/Maildir`).
pub const MAILNAMES: &str = "/var/qmail/mailnames";

/// Every bulk command runs at the lowest CPU and I/O priority.
const LOW: &str = "nice -n 19 ionice -c3";

pub struct Plesk;

/// The shell runs the stdin script.
const SHELL: &str = "LC_ALL=C nice -n 10 bash -s";

impl Source for Plesk {
    async fn probe(&self, ssh: &Session) -> CoreResult<String> {
        let out = ssh.run(SHELL, script::PROBE).await?;
        let version = out
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect::<String>();
        if version.is_empty() {
            return Err(CoreError::invalid(
                "the server answered, but `plesk version` did not",
            ));
        }
        Ok(if version.starts_with("Plesk") {
            version
        } else {
            format!("Plesk {version}")
        })
    }

    async fn discover(&self, ssh: &Session) -> CoreResult<Vec<SourceSubscription>> {
        let out = ssh.run(SHELL, &script::discover()).await?;
        let mut list = parse::discovery(&out)?;
        list.retain(|s| valid_domain(&s.key));
        Ok(list)
    }

    async fn inventory(
        &self,
        ssh: &Session,
        key: &str,
        secrets: bool,
    ) -> CoreResult<(Inventory, Secrets)> {
        if !valid_domain(key) {
            return Err(CoreError::invalid("invalid domain"));
        }
        let out = ssh.run(SHELL, &script::inventory(key, secrets)).await?;
        let (mut inv, cert_key) = parse::inventory(&out)?;
        if inv.key != key {
            return Err(CoreError::invalid(
                "the Plesk server answered for another domain",
            ));
        }
        inv.sanitize();
        Ok((
            inv,
            Secrets {
                certificate_key: cert_key,
            },
        ))
    }

    fn files_command(&self, inv: &Inventory) -> CoreResult<String> {
        let home = &inv.home;
        let ok = home.starts_with('/')
            && !home.contains("..")
            && home
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b));
        if !ok {
            return Err(CoreError::invalid(
                "the subscription home on Plesk is not a plain path",
            ));
        }
        let excludes: String = script::HOME_EXCLUDES
            .iter()
            .map(|e| format!(" ! -name {}", quote(e)))
            .collect();
        Ok(tar_of(home, &excludes))
    }

    fn maildir_command(&self, domain: &str, local_part: &str) -> CoreResult<String> {
        if !valid_domain(domain) || !valid_local_part(local_part) {
            return Err(CoreError::invalid("invalid mailbox address"));
        }
        let dir = format!("{MAILNAMES}/{domain}/{local_part}/Maildir");
        let excludes =
            " ! -name 'dovecot.index*' ! -name 'dovecot.list.index*' ! -name maildirsize";
        Ok(tar_of(&dir, excludes))
    }

    fn dump_command(&self, db: &SourceDatabase) -> CoreResult<String> {
        let ok = db.engine == "mysql"
            && !db.name.is_empty()
            && db.name.len() <= 64
            && db
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !ok {
            return Err(CoreError::invalid("database name not supported"));
        }
        Ok(format!(
            "set -o pipefail; LC_ALL=C {LOW} plesk db dump --single-transaction --quick --routines \
             --triggers --events --hex-blob --default-character-set=utf8mb4 --skip-comments {}",
            quote(&db.name)
        ))
    }
}

/// A tar of the entries directly inside `dir` (minus `excludes`), written to stdout. Files that
/// change or vanish while being read (a live site) are warnings, not failures (tar exit 1).
fn tar_of(dir: &str, excludes: &str) -> String {
    format!(
        "set -o pipefail; cd -- {} && find . -mindepth 1 -maxdepth 1{excludes} -printf '%P\\0' \
         | LC_ALL=C {LOW} tar --null -T - --numeric-owner --ignore-failed-read \
         --warning=no-file-changed --warning=no-file-removed -cf -; rc=$?; \
         if [ $rc -eq 1 ]; then exit 0; fi; exit $rc",
        quote(dir)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::import::model::{DomainKind, SourceMailDomain};

    const DISCOVERY: &str = include_str!("../../../../../tests/fixtures/plesk/discovery.txt");
    const KAYNAROGLU: &str =
        include_str!("../../../../../tests/fixtures/plesk/inventory-wordpress.txt");
    const AYBERK: &str = include_str!("../../../../../tests/fixtures/plesk/inventory-small.txt");
    const MAIL_ONLY: &str =
        include_str!("../../../../../tests/fixtures/plesk/inventory-mail-only.txt");
    const RICH: &str = include_str!("../../../../../tests/fixtures/plesk/inventory-rich.txt");

    fn inv(out: &str) -> Inventory {
        let (mut i, _) = parse::inventory(out).unwrap();
        i.sanitize();
        i
    }

    #[test]
    fn discovery_lists_every_subscription() {
        let list = parse::discovery(DISCOVERY).unwrap();
        assert!(list.len() >= 3, "{list:?}");
        let w = list.iter().find(|s| s.key == "wordpress.example").unwrap();
        assert_eq!(w.databases, 1);
        assert_eq!(w.mailboxes, 5);
        assert_eq!(w.php_version.as_deref(), Some("8.4"));
        assert_eq!(w.plan.as_deref(), Some("Web+Posta S"));
        assert!(w.active && w.hosting);
        assert!(w.size_bytes > 0);
        assert!(list.iter().any(|s| !s.hosting));
        let admin = list.iter().find(|s| s.key == "admin.example").unwrap();
        assert!(admin.admin_owned, "Plesk's admin owns it");
        assert!(!w.admin_owned);
    }

    #[test]
    fn admin_client_is_marked() {
        let admin = AYBERK.replacen(
            "customer4\tCustomer 4\tCompany 4\tcustomer4@example.net\t",
            "admin\tAdministrator\t\tadmin@example.net\t\tadmin",
            1,
        );
        assert_ne!(admin, AYBERK);
        assert!(inv(&admin).customer.admin);
        assert!(!inv(AYBERK).customer.admin);
    }

    #[test]
    fn wordpress_subscription() {
        let i = inv(KAYNAROGLU);
        assert_eq!(i.key, "wordpress.example");
        assert!(i.hosting);
        assert_eq!(i.docroot, "httpdocs");
        assert_eq!(i.home, "/var/www/vhosts/wordpress.example");
        assert_eq!(i.php.as_ref().unwrap().version, "8.4");
        assert_eq!(
            i.php
                .as_ref()
                .unwrap()
                .settings
                .get("memory_limit")
                .map(String::as_str),
            Some("128M")
        );
        assert_eq!(i.databases.len(), 1);
        assert_eq!(i.databases[0].engine, "mysql");
        assert_eq!(i.mail.len(), 1);
        assert_eq!(i.mail[0].mailboxes.len(), 5);
        assert!(
            i.mail[0].mailboxes.iter().all(|b| b.password.is_none()),
            "no secrets in a plan inventory"
        );
        assert_eq!(i.app_configs.len(), 1);
        assert_eq!(i.app_configs[0].path, "httpdocs/wp-config.php");
        assert_eq!(i.app_configs[0].db_name, i.databases[0].name);
        assert_eq!(i.plan.name.as_deref(), Some("Web+Posta S"));
        // The subscription has its own limits (Plesk "custom" subscription), not the plan's.
        assert_eq!(i.plan.max_mailboxes, Some(100));
        assert_eq!(i.plan.max_databases, Some(10));
        assert_eq!(i.plan.disk_mb, None);
        assert_eq!(i.plan.mailbox_quota_mb, Some(20480));
        assert!(i.expires_at.is_some());
        assert!(i.customer.email.ends_with("@example.net"));
        assert!(i.certificate.is_some());
    }

    #[test]
    fn small_site_without_db_or_mail() {
        let i = inv(AYBERK);
        assert!(i.hosting);
        assert!(i.databases.is_empty());
        assert_eq!(i.mailbox_count(), 0);
        assert!(i.cron.is_empty());
    }

    #[test]
    fn plesk_default_mailbox_quota_is_unlimited() {
        use crate::core::import::quota::{QuotaSource, resolve};
        // Real shape: every mailbox -1 (default), subscription mbox_quota 10 GB, disk 50 GB.
        let i = inv(MAIL_ONLY);
        assert_eq!(i.plan.mailbox_quota_mb, Some(10240));
        assert!(i.mail[0].mailboxes.iter().all(|b| b.quota_mb.is_none()));
        let r = resolve(None, i.plan.mailbox_quota_mb, 51200);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
        // The subscription limit -1 (unlimited): unlimited, also next to a disk limit here.
        let unlimited = MAIL_ONLY.replace("mbox_quota\t10737418240", "mbox_quota\t-1");
        let i = inv(&unlimited);
        assert_eq!(i.plan.mailbox_quota_mb, None);
        let r = resolve(None, None, 0);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
        let r = resolve(None, None, 51200);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
        // An own quota (rich fixture: info 1 GB) is kept.
        let (r, _) = parse::inventory(RICH).unwrap();
        let own = r.mail[0]
            .mailboxes
            .iter()
            .find(|b| b.local_part == "info")
            .unwrap();
        assert_eq!(own.quota_mb, Some(1024));
    }

    #[test]
    fn mail_only_domain() {
        let i = inv(MAIL_ONLY);
        assert_eq!(i.mailbox_count(), 4);
    }

    #[test]
    fn rich_inventory_maps_everything() {
        let (mut i, key) = parse::inventory(RICH).unwrap();
        i.sanitize();
        assert!(key.unwrap().contains("PRIVATE KEY"));
        let kinds: Vec<(String, DomainKind)> =
            i.domains.iter().map(|d| (d.name.clone(), d.kind)).collect();
        assert!(kinds.contains(&("blog.rich.example".into(), DomainKind::Subdomain)));
        assert!(kinds.contains(&("other.example".into(), DomainKind::Domain)));
        assert!(kinds.contains(&("rich-alias.example".into(), DomainKind::Alias)));
        let m: &SourceMailDomain = &i.mail[0];
        assert_eq!(m.domain, "rich.example");
        assert_eq!(m.catch_all, vec!["info@rich.example".to_string()]);
        let info = m.mailboxes.iter().find(|b| b.local_part == "info").unwrap();
        assert_eq!(info.password.as_deref(), Some("Fixture-Pass-1"));
        assert_eq!(info.aliases, vec!["sales".to_string()]);
        assert_eq!(info.quota_mb, Some(1024));
        let reply = info.autoreply.as_ref().unwrap();
        assert!(reply.enabled);
        assert_eq!(reply.body, "Out of office.\nBack Monday.");
        assert_eq!(m.forwarders[0].local_part, "team");
        assert_eq!(m.forwarders[0].targets.len(), 2);
        assert_eq!(i.cron.len(), 2);
        // The evil entries in the fixture are dropped and listed.
        let u = i.unsupported.join("\n");
        assert!(u.contains("@reboot"), "{u}");
        assert!(i.domains.iter().all(|d| !d.name.contains("evil")));
        assert!(!u.is_empty());
    }

    #[test]
    fn commands_quote_and_refuse_bad_names() {
        let p = Plesk;
        let mut i = Inventory {
            home: "/var/www/vhosts/a.com".into(),
            ..Default::default()
        };
        let c = p.files_command(&i).unwrap();
        assert!(c.contains("cd -- '/var/www/vhosts/a.com'"));
        assert!(c.contains("! -name '.ssh'"));
        i.home = "/var/www/vhosts/a.com; rm -rf /".into();
        assert!(p.files_command(&i).is_err());
        assert!(
            p.maildir_command("a.com", "info")
                .unwrap()
                .contains("'/var/qmail/mailnames/a.com/info/Maildir'")
        );
        assert!(p.maildir_command("a.com", "../x").is_err());
        let db = |n: &str| SourceDatabase {
            name: n.into(),
            engine: "mysql".into(),
            users: vec![],
        };
        assert!(p.dump_command(&db("wp_1")).unwrap().ends_with("'wp_1'"));
        assert!(p.dump_command(&db("x;y")).is_err());
    }
}
