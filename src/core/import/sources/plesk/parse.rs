//! Parsers for the output of the Plesk scripts (see `script.rs` for the format). Pure
//! functions, tested against recorded output in `tests/fixtures/plesk/`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::core::import::model::{
    AppConfig, DomainKind, Inventory, SourceAutoReply, SourceCustomer, SourceDatabase,
    SourceDomain, SourceForwarder, SourceMailDomain, SourceMailbox, SourcePhp, SourcePlan,
    SourceSubscription,
};
use crate::core::{CoreError, CoreResult};

/// Sections of a script's output: name -> lines (text sections keep their `|` prefix).
pub fn sections(out: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in out.lines() {
        if let Some(name) = line.strip_prefix("@@") {
            current = Some(name.trim().to_string());
            map.entry(name.trim().to_string()).or_default();
            continue;
        }
        if let Some(c) = &current {
            map.get_mut(c).expect("section").push(line.to_string());
        }
    }
    map
}

/// One `mysql -B` row: tab-separated with `\t`, `\n`, `\\`, `\0` escapes.
pub fn row(line: &str) -> Vec<String> {
    line.split('\t').map(unescape).collect()
}

fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('0') => {}
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn rows<'a>(
    s: &'a HashMap<String, Vec<String>>,
    name: &str,
) -> impl Iterator<Item = Vec<String>> + 'a {
    s.get(name)
        .into_iter()
        .flatten()
        .filter(|l| !l.is_empty())
        .map(|l| row(l))
}

/// The lines of a text section without their `|` prefix.
fn text<'a>(s: &'a HashMap<String, Vec<String>>, name: &str) -> impl Iterator<Item = &'a str> + 'a {
    s.get(name)
        .into_iter()
        .flatten()
        .filter_map(|l| l.strip_prefix('|'))
}

fn field(r: &[String], i: usize) -> &str {
    r.get(i).map(String::as_str).unwrap_or("")
}

fn num(r: &[String], i: usize) -> i64 {
    field(r, i).trim().parse().unwrap_or(0)
}

/// `plesk-php84-fpm` -> `8.4`; vendor PHP and other handlers -> `None`.
pub fn php_version(handler: &str) -> Option<String> {
    let rest = handler.strip_prefix("plesk-php")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 2 {
        return None;
    }
    let (major, minor) = digits.split_at(1);
    Some(format!("{major}.{minor}"))
}

fn opt_name(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && s != "NULL").then(|| s.to_string())
}

pub fn discovery(out: &str) -> CoreResult<Vec<SourceSubscription>> {
    let s = sections(out);
    if !s.contains_key("subscriptions") {
        return Err(CoreError::invalid(
            "unexpected answer from the Plesk server",
        ));
    }
    Ok(rows(&s, "subscriptions")
        .filter(|r| r.len() >= 14)
        .map(|r| {
            let login = field(&r, 3).to_string();
            let name = opt_name(field(&r, 4))
                .or_else(|| opt_name(field(&r, 5)))
                .unwrap_or_else(|| login.clone());
            SourceSubscription {
                key: field(&r, 0).trim().to_lowercase(),
                active: field(&r, 1) == "0",
                hosting: field(&r, 2) == "vrt_hst",
                customer_login: login,
                customer_name: name,
                customer_email: field(&r, 6).trim().to_lowercase(),
                plan: opt_name(field(&r, 7)),
                php_version: (field(&r, 9) == "1")
                    .then(|| php_version(field(&r, 8)))
                    .flatten(),
                databases: num(&r, 10).max(0) as u32,
                mailboxes: num(&r, 11).max(0) as u32,
                domains: num(&r, 12).max(0) as u32,
                size_bytes: num(&r, 13).max(0) as u64,
                admin_owned: field(&r, 14) == "1",
            }
        })
        .collect())
}

/// Plesk limit values: `-1` = unlimited.
fn limit(map: &HashMap<String, i64>, key: &str) -> Option<i64> {
    map.get(key).copied().filter(|v| *v >= 0)
}

fn mb(bytes: Option<i64>) -> Option<i64> {
    bytes.map(|b| (b + (1 << 20) - 1) >> 20)
}

/// Relative path of `abs` inside `home`, or `None` when outside.
pub fn relative(home: &str, abs: &str) -> Option<String> {
    let home = home.trim_end_matches('/');
    let rest = abs.strip_prefix(home)?.strip_prefix('/')?;
    let rest = rest.trim_end_matches('/');
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Output of [`super::script::inventory`] to an inventory (not yet sanitized) plus the
/// certificate key when the script read secrets.
pub fn inventory(out: &str) -> CoreResult<(Inventory, Option<String>)> {
    let s = sections(out);
    let d = rows(&s, "domain")
        .next()
        .ok_or_else(|| CoreError::invalid("unexpected answer from the Plesk server"))?;
    let key = field(&d, 0).trim().to_lowercase();
    let home = field(&d, 7).to_string();
    let hosting = field(&d, 2) == "vrt_hst";
    let mut inv = Inventory {
        key: key.clone(),
        hosting,
        home: home.clone(),
        docroot: relative(&home, field(&d, 5)).unwrap_or_else(|| field(&d, 5).to_string()),
        ..Default::default()
    };
    if !hosting {
        inv.docroot = "httpdocs".into();
    }
    if field(&d, 1) != "0" {
        inv.unsupported
            .push("the subscription is suspended on Plesk: it is imported as active".into());
    }
    if hosting && field(&d, 4) == "1" {
        if let Some(version) = php_version(field(&d, 3)) {
            inv.php = Some(SourcePhp {
                version,
                settings: php_settings(text(&s, "php")),
            });
        } else {
            inv.unsupported.push(format!(
                "PHP handler `{}` (the panel's PHP-FPM is used)",
                field(&d, 3)
            ));
        }
    }
    if let Some(c) = rows(&s, "client").next() {
        let login = field(&c, 0).to_string();
        let person = opt_name(field(&c, 1));
        let company = opt_name(field(&c, 2));
        inv.customer = SourceCustomer {
            name: person
                .clone()
                .or_else(|| company.clone())
                .unwrap_or_else(|| login.clone()),
            company,
            email: field(&c, 3).trim().to_lowercase(),
            phone: opt_name(field(&c, 4)),
            admin: field(&c, 5).trim() == "admin",
            login,
        };
    }
    let limits: HashMap<String, i64> = rows(&s, "limits")
        .map(|r| (field(&r, 0).to_string(), num(&r, 1)))
        .collect();
    let domains_limit = match (
        limit(&limits, "max_site"),
        limit(&limits, "max_subdom"),
        limit(&limits, "max_dom_aliases"),
    ) {
        (Some(a), Some(b), Some(c)) => Some(a + b + c),
        _ => None,
    };
    inv.plan = SourcePlan {
        name: rows(&s, "plan").next().and_then(|r| opt_name(field(&r, 0))),
        disk_mb: mb(limit(&limits, "disk_space")),
        traffic_mb: mb(limit(&limits, "max_traffic")),
        max_domains: domains_limit,
        max_databases: limit(&limits, "max_db"),
        max_mailboxes: limit(&limits, "max_box"),
        mailbox_quota_mb: mb(limit(&limits, "mbox_quota")),
    };
    inv.expires_at = limit(&limits, "expiration")
        .filter(|t| *t > 0)
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|d| d.date_naive());
    if let Some(u) = rows(&s, "usage").next() {
        inv.files_bytes = num(&u, 0).max(0) as u64;
        inv.databases_bytes = num(&u, 1).max(0) as u64;
    }
    // Other sites of the webspace (additional domains and Plesk 12+ subdomains).
    for r in rows(&s, "sites") {
        let name = field(&r, 0).trim().to_lowercase();
        let kind = if field(&r, 2) == "1" {
            DomainKind::Subdomain
        } else {
            DomainKind::Domain
        };
        if field(&r, 1) != "vrt_hst" {
            inv.unsupported
                .push(format!("{name}: forwarding or no-hosting domain"));
            continue;
        }
        match relative(&home, field(&r, 3)) {
            Some(docroot) => inv.domains.push(SourceDomain {
                name,
                kind,
                docroot: Some(docroot),
            }),
            None => inv.unsupported.push(format!(
                "{name}: document root outside the subscription home"
            )),
        }
    }
    // Legacy subdomains (`sub` of `example.com`, docroot relative to the parent's home).
    for r in rows(&s, "subdomains") {
        let name = format!("{}.{}", field(&r, 0).trim(), field(&r, 1).trim()).to_lowercase();
        let root = field(&r, 2).trim().trim_matches('/').to_string();
        let docroot = if root.is_empty() {
            format!("subdomains/{}", field(&r, 0).trim())
        } else {
            root
        };
        inv.domains.push(SourceDomain {
            name,
            kind: DomainKind::Subdomain,
            docroot: Some(docroot),
        });
    }
    for r in rows(&s, "aliases") {
        let name = field(&r, 0).trim().to_lowercase();
        if field(&r, 2) == "true" {
            inv.domains.push(SourceDomain {
                name: name.clone(),
                kind: DomainKind::Alias,
                docroot: None,
            });
        }
        if field(&r, 3) == "true" {
            inv.unsupported.push(format!(
                "mail for the domain alias {name} (create the addresses on {} instead)",
                field(&r, 1)
            ));
        }
    }
    // Databases and their users.
    let mut users: HashMap<String, Vec<String>> = HashMap::new();
    for r in rows(&s, "dbusers") {
        users
            .entry(field(&r, 1).to_string())
            .or_default()
            .push(field(&r, 0).to_string());
    }
    let shared: Vec<String> = users.remove("0").unwrap_or_default();
    for r in rows(&s, "databases") {
        let host = field(&r, 3);
        if !matches!(host, "" | "localhost" | "127.0.0.1" | "::1") {
            inv.unsupported.push(format!(
                "database {} on the remote server {host}",
                field(&r, 1)
            ));
            continue;
        }
        let mut u = users.remove(field(&r, 0)).unwrap_or_default();
        u.extend(shared.iter().cloned());
        inv.databases.push(SourceDatabase {
            name: field(&r, 1).to_string(),
            engine: field(&r, 2).to_string(),
            users: u,
        });
    }
    inv.mail = mail(&s, &inv.key);
    inv.cron = cron(text(&s, "cron"), &home, &mut inv.unsupported);
    inv.app_configs = wp_configs(text(&s, "wpconfig"));
    let chain: Vec<&str> = text(&s, "certificate").collect();
    if !chain.is_empty() {
        inv.certificate = Some(chain.join("\n") + "\n");
    }
    let key_lines: Vec<&str> = text(&s, "certificate_key").collect();
    let cert_key = (!key_lines.is_empty()).then(|| key_lines.join("\n") + "\n");
    passwords(
        s.contains_key("mailpw").then(|| text(&s, "mailpw")),
        &mut inv.mail,
    );
    Ok((inv, cert_key))
}

fn mail(s: &HashMap<String, Vec<String>>, main: &str) -> Vec<SourceMailDomain> {
    struct Row {
        domain: String,
        local: String,
        postbox: bool,
        quota: i64,
    }
    let mut by_id: BTreeMap<i64, Row> = BTreeMap::new();
    for r in rows(s, "mail") {
        by_id.insert(
            num(&r, 0),
            Row {
                domain: field(&r, 1).trim().to_lowercase(),
                local: field(&r, 2).trim().to_lowercase(),
                postbox: field(&r, 3) == "true",
                quota: num(&r, 6),
            },
        );
    }
    let mut aliases: HashMap<i64, Vec<String>> = HashMap::new();
    for r in rows(s, "mailaliases") {
        aliases
            .entry(num(&r, 0))
            .or_default()
            .push(field(&r, 1).trim().to_lowercase());
    }
    let mut redirects: HashMap<i64, Vec<String>> = HashMap::new();
    for r in rows(s, "redirects") {
        redirects
            .entry(num(&r, 0))
            .or_default()
            .push(field(&r, 1).trim().to_lowercase());
    }
    let mut replies: HashMap<i64, SourceAutoReply> = HashMap::new();
    for r in rows(s, "responders") {
        replies.insert(
            num(&r, 0),
            SourceAutoReply {
                enabled: field(&r, 1) == "true",
                subject: field(&r, 2).to_string(),
                body: field(&r, 3).replace("\r\n", "\n"),
                until: chrono::NaiveDate::parse_from_str(field(&r, 4), "%Y-%m-%d").ok(),
            },
        );
    }
    let mut sizes: HashMap<(String, String), u64> = HashMap::new();
    for r in rows(s, "maildu") {
        sizes.insert(
            (field(&r, 0).to_lowercase(), field(&r, 1).to_lowercase()),
            num(&r, 2).max(0) as u64,
        );
    }
    let mut params: HashMap<(String, String), String> = HashMap::new();
    for r in rows(s, "domparams") {
        params.insert(
            (field(&r, 0).to_lowercase(), field(&r, 1).to_string()),
            field(&r, 2).to_string(),
        );
    }
    let mut domains: BTreeMap<String, SourceMailDomain> = BTreeMap::new();
    for (id, r) in by_id {
        let d = domains
            .entry(r.domain.clone())
            .or_insert_with(|| SourceMailDomain {
                domain: r.domain.clone(),
                ..Default::default()
            });
        let forwards = redirects.remove(&id).unwrap_or_default();
        if r.postbox {
            d.mailboxes.push(SourceMailbox {
                quota_mb: (r.quota > 0).then(|| mb(Some(r.quota)).unwrap_or(0)),
                size_bytes: sizes.get(&(r.domain.clone(), r.local.clone())).copied(),
                aliases: aliases.remove(&id).unwrap_or_default(),
                forwards,
                autoreply: replies.remove(&id),
                local_part: r.local,
                password: None,
                password_problem: None,
            });
        } else if !forwards.is_empty() {
            d.forwarders.push(SourceForwarder {
                local_part: r.local.clone(),
                targets: forwards,
            });
            for a in aliases.remove(&id).unwrap_or_default() {
                let targets = d
                    .forwarders
                    .last()
                    .map(|f| f.targets.clone())
                    .unwrap_or_default();
                d.forwarders.push(SourceForwarder {
                    local_part: a,
                    targets,
                });
            }
        }
    }
    for d in domains.values_mut() {
        let mode = params
            .get(&(d.domain.clone(), "nonexist_mail".into()))
            .map(String::as_str);
        if mode == Some("catch")
            && let Some(addr) = params.get(&(d.domain.clone(), "catch_addr".into()))
        {
            d.catch_all = addr
                .split([',', ' '])
                .filter(|a| !a.is_empty())
                .map(|a| a.to_lowercase())
                .collect();
        }
    }
    let mut out: Vec<SourceMailDomain> = domains
        .into_values()
        .filter(|d| !d.mailboxes.is_empty() || !d.forwarders.is_empty() || !d.catch_all.is_empty())
        .collect();
    // Main domain first.
    out.sort_by_key(|d| (d.domain != main, d.domain.clone()));
    out
}

/// Why a mailbox got no password from `mail_auth_view` (see [`passwords`]).
const PW_MISSING: &str = "Plesk's mail_auth_view lists no password for it";
const PW_AMBIGUOUS: &str = "Plesk's mail_auth_view shortens long addresses and this one's row \
     cannot be told apart from another mailbox's";
const PW_EMPTY: &str = "Plesk's mail_auth_view shows an empty password for it";

/// The `@@mailpw` section: `mail_auth_view` rows `| address | flags | password |` (the
/// password padded to the column width) and `#name <address>` lines, the server's full mailbox
/// addresses that start with one of the row addresses (see `script.rs`).
///
/// `mail_auth_view` cuts long addresses to its column width, so a row is matched to a mailbox
/// by its full address, or else by a shortened address that is the start of exactly this one
/// mailbox's address on the whole server. Every mailbox that gets no password this way gets
/// `password_problem` instead: it is then left out, never given a made-up password. `None` (no
/// section: a plan inventory, secrets not read) leaves the mailboxes as they are.
fn passwords<'a>(section: Option<impl Iterator<Item = &'a str>>, mail: &mut [SourceMailDomain]) {
    let Some(lines) = section else { return };
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for line in lines {
        if let Some(n) = line.strip_prefix("#name ") {
            names.insert(n.trim().to_lowercase());
            continue;
        }
        if let Some(r) = auth_row(line) {
            rows.push(r);
        }
    }
    for d in mail.iter() {
        for b in &d.mailboxes {
            names.insert(format!("{}@{}", b.local_part, d.domain).to_lowercase());
        }
    }
    for d in mail.iter_mut() {
        for b in &mut d.mailboxes {
            let address = format!("{}@{}", b.local_part, d.domain).to_lowercase();
            match match_password(&address, &rows, &names) {
                Ok(pw) => {
                    b.password = Some(pw.to_string());
                    b.password_problem = None;
                }
                Err(why) => {
                    b.password = None;
                    b.password_problem = Some(why.to_string());
                }
            }
        }
    }
}

/// One `mail_auth_view` row: (address as shown, lowercase; password).
fn auth_row(line: &str) -> Option<(String, String)> {
    let mut parts = line.splitn(4, '|');
    let (Some(""), Some(addr), Some(_flags), Some(rest)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let addr = addr.trim().to_lowercase();
    // A shortened cell may end in an ellipsis; an address never does.
    let addr = addr
        .strip_suffix("...")
        .or_else(|| addr.strip_suffix('\u{2026}'))
        .unwrap_or(&addr)
        .to_string();
    if addr.is_empty() || addr == "address" {
        return None;
    }
    // Plesk pads the password column on the left (right-aligned, measured on Plesk 18.0.79),
    // so spaces at either end are padding; a password that really starts or ends with a space
    // can't be told apart and loses it (the mailbox then needs a reset).
    let pw = rest.strip_suffix('|').unwrap_or(rest).trim();
    Some((addr, pw.to_string()))
}

/// The password of `address` among `rows`; `names` holds every full mailbox address on the
/// server a row could stand for (this subscription's and the `#name` ones).
fn match_password<'a>(
    address: &str,
    rows: &'a [(String, String)],
    names: &BTreeSet<String>,
) -> Result<&'a str, &'static str> {
    // How many rows show exactly `a` (1 = `a` has its own, uncut row).
    let shown = |a: &str| rows.iter().filter(|(t, _)| t == a).count();
    let exact: Vec<&(String, String)> = rows.iter().filter(|(t, _)| t == address).collect();
    let row = match exact.as_slice() {
        [row] => {
            // The row could also be the cut row of a longer address without an uncut row.
            let longer = names
                .iter()
                .any(|n| n != address && n.starts_with(address) && shown(n) != 1);
            if longer {
                return Err(PW_AMBIGUOUS);
            }
            *row
        }
        [] => {
            // A cut row: shorter than the address, its start, and not itself an address here.
            let cut: Vec<&(String, String)> = rows
                .iter()
                .filter(|(t, _)| {
                    t.len() < address.len() && address.starts_with(t.as_str()) && !names.contains(t)
                })
                .collect();
            let row = match cut.as_slice() {
                [] => return Err(PW_MISSING),
                [row] => *row,
                _ => return Err(PW_AMBIGUOUS),
            };
            // Exactly this mailbox may start with it (others with an uncut row of their own
            // are accounted for).
            let mut owners = names
                .iter()
                .filter(|n| n.starts_with(row.0.as_str()) && shown(n) != 1);
            if owners.next().map(String::as_str) != Some(address) || owners.next().is_some() {
                return Err(PW_AMBIGUOUS);
            }
            row
        }
        _ => return Err(PW_AMBIGUOUS),
    };
    if row.1.is_empty() {
        return Err(PW_EMPTY);
    }
    Ok(&row.1)
}

/// `plesk bin site --show-php-settings` lines (`key = value`), sections ignored.
fn php_settings<'a>(lines: impl Iterator<Item = &'a str>) -> BTreeMap<String, String> {
    lines
        .filter_map(|l| {
            l.split_once(" = ")
                .or_else(|| l.strip_suffix(" =").map(|k| (k, "")))
        })
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty() && !k.contains(' '))
        .collect()
}

/// Crontab lines to jobs. Environment lines and `@reboot` are reported, not imported.
fn cron<'a>(
    lines: impl Iterator<Item = &'a str>,
    home: &str,
    unsupported: &mut Vec<String>,
) -> Vec<crate::core::import::model::SourceCron> {
    use crate::core::import::model::SourceCron;
    let mut jobs = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('@') {
            let (sched, cmd) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if sched == "@reboot" {
                unsupported.push(format!("cron job `{line}` (@reboot)"));
            } else {
                jobs.push(SourceCron {
                    schedule: sched.to_string(),
                    command: cmd.trim().to_string(),
                });
            }
            continue;
        }
        let fields: Vec<&str> = line.splitn(6, char::is_whitespace).collect();
        let first = fields[0];
        if first.contains('=') && !first.starts_with(|c: char| c.is_ascii_digit() || c == '*') {
            unsupported.push(format!("crontab setting `{line}`"));
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 6 {
            unsupported.push(format!("cron line `{line}`"));
            continue;
        }
        let schedule = parts[..5].join(" ");
        // The command keeps its own spacing: everything after the fifth field.
        let mut rest = line;
        for _ in 0..5 {
            rest = rest.trim_start();
            rest = &rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..];
        }
        let _ = home;
        jobs.push(SourceCron {
            schedule,
            command: rest.trim().to_string(),
        });
    }
    jobs
}

/// `#file <path>` followed by the `define('DB_...')` lines of that file.
fn wp_configs<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<AppConfig> {
    let mut out: Vec<AppConfig> = Vec::new();
    for l in lines {
        if let Some(path) = l.strip_prefix("#file ") {
            out.push(AppConfig {
                app: "wordpress".into(),
                path: path.trim().to_string(),
                db_name: String::new(),
                db_user: String::new(),
                db_host: String::new(),
            });
            continue;
        }
        let Some(cfg) = out.last_mut() else { continue };
        if let Some((k, v)) = define(l) {
            match k.as_str() {
                "DB_NAME" => cfg.db_name = v,
                "DB_USER" => cfg.db_user = v,
                "DB_HOST" => cfg.db_host = v,
                _ => {}
            }
        }
    }
    out.retain(|c| !c.db_name.is_empty());
    out
}

/// `define( 'DB_NAME', 'value' );` -> (`DB_NAME`, `value`). Only plain quoted literals.
pub fn define(line: &str) -> Option<(String, String)> {
    let rest = line
        .trim()
        .strip_prefix("define")?
        .trim_start()
        .strip_prefix('(')?;
    let (key, rest) = quoted(rest.trim_start())?;
    let rest = rest.trim_start().strip_prefix(',')?.trim_start();
    let (value, rest) = quoted(rest)?;
    rest.trim_start().starts_with(')').then_some((key, value))
}

fn quoted(s: &str) -> Option<(String, &str)> {
    let q = s.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let mut out = String::new();
    let mut chars = s[1..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                if let Some((_, n)) = chars.next() {
                    out.push(n);
                }
            }
            c if c == q => return Some((out, &s[1 + i + 1..])),
            '$' if q == '"' => return None,
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_bytes_round_up_to_whole_megabytes() {
        assert_eq!(mb(Some(1)), Some(1));
        assert_eq!(mb(Some(1 << 20)), Some(1));
        assert_eq!(mb(Some((1 << 20) + 1)), Some(2));
        assert_eq!(mb(Some(682 * (1 << 20))), Some(682));
        assert_eq!(mb(None), None);
    }

    #[test]
    fn mysql_escapes() {
        assert_eq!(row("a\\tb\tc\\\\d\te\\nf"), vec!["a\tb", "c\\d", "e\nf"]);
    }

    #[test]
    fn php_handler_versions() {
        assert_eq!(php_version("plesk-php84-fpm").as_deref(), Some("8.4"));
        assert_eq!(php_version("plesk-php74-fastcgi").as_deref(), Some("7.4"));
        assert_eq!(php_version("fpm"), None);
    }

    #[test]
    fn relative_paths_stay_inside_home() {
        assert_eq!(
            relative("/var/www/vhosts/a.com", "/var/www/vhosts/a.com/httpdocs").as_deref(),
            Some("httpdocs")
        );
        assert_eq!(
            relative("/var/www/vhosts/a.com", "/var/www/vhosts/a.com.evil/x"),
            None
        );
        assert_eq!(
            relative("/var/www/vhosts/a.com", "/var/www/vhosts/a.com"),
            None
        );
    }

    #[test]
    fn defines() {
        assert_eq!(
            define("define( 'DB_NAME', 'wp_1' );"),
            Some(("DB_NAME".into(), "wp_1".into()))
        );
        assert_eq!(
            define("define(\"DB_HOST\",\"localhost:3306\");"),
            Some(("DB_HOST".into(), "localhost:3306".into()))
        );
        assert_eq!(define("define('DB_NAME', getenv('X'));"), None);
        assert_eq!(define("define(\"DB_NAME\", \"$x\");"), None);
    }

    #[test]
    fn cron_lines() {
        let mut u = Vec::new();
        let jobs = cron(
            ["MAILTO=\"\"", "# comment", "*/5 * * * *   /opt/plesk/php/8.4/bin/php -q /var/www/vhosts/a.com/httpdocs/cron.php", "@reboot x", "@daily  echo hi", "bad"].into_iter(),
            "/var/www/vhosts/a.com",
            &mut u,
        );
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].schedule, "*/5 * * * *");
        assert_eq!(
            jobs[0].command,
            "/opt/plesk/php/8.4/bin/php -q /var/www/vhosts/a.com/httpdocs/cron.php"
        );
        assert_eq!(jobs[1].schedule, "@daily");
        assert_eq!(u.len(), 3);
    }

    #[test]
    fn mail_auth_rows() {
        let mut mail = vec![SourceMailDomain {
            domain: "a.com".into(),
            mailboxes: vec![SourceMailbox {
                local_part: "info".into(),
                ..Default::default()
            }],
            ..Default::default()
        }];
        passwords(
            Some(
                [
                    "|            info@a.com |     |                          p|a ss w0rd |",
                    "| x@b.com | | other |",
                ]
                .into_iter(),
            ),
            &mut mail,
        );
        assert_eq!(
            mail[0].mailboxes[0].password.as_deref(),
            Some("p|a ss w0rd")
        );
        // Left-aligned output (older Plesk) gives the same password.
        passwords(
            Some(
                ["|            info@a.com |     | p|a ss w0rd                          |"]
                    .into_iter(),
            ),
            &mut mail,
        );
        assert_eq!(
            mail[0].mailboxes[0].password.as_deref(),
            Some("p|a ss w0rd")
        );
        assert_eq!(mail[0].mailboxes[0].password_problem, None);
    }

    fn boxes(domain: &str, locals: &[&str]) -> SourceMailDomain {
        SourceMailDomain {
            domain: domain.into(),
            mailboxes: locals
                .iter()
                .map(|l| SourceMailbox {
                    local_part: (*l).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn pw<'a>(mail: &'a [SourceMailDomain], local: &str) -> (Option<&'a str>, Option<&'a str>) {
        let b = mail
            .iter()
            .flat_map(|d| d.mailboxes.iter())
            .find(|b| b.local_part == local)
            .unwrap();
        (b.password.as_deref(), b.password_problem.as_deref())
    }

    /// Synthetic `mail_auth_view` output in which a long address is cut to the column width
    /// (the parser assumes no particular width).
    const TRUNCATED: &str =
        include_str!("../../../../../tests/fixtures/plesk/mailpw-truncated.txt");

    #[test]
    fn truncated_addresses_are_matched_by_their_unique_start() {
        let mut mail = vec![boxes(
            "uzun-alan-adi.example",
            &["info", "muhasebe.departmani", "kisa"],
        )];
        passwords(
            Some(TRUNCATED.lines().filter_map(|l| l.strip_prefix('|'))),
            &mut mail,
        );
        assert_eq!(pw(&mail, "info"), (Some("Info-Pass-1"), None));
        assert_eq!(
            pw(&mail, "muhasebe.departmani"),
            (Some("Long-Pass-2"), None)
        );
        // No row at all: no password, and the reason.
        let (p, why) = pw(&mail, "kisa");
        assert_eq!(p, None);
        assert_eq!(why, Some(PW_MISSING));
    }

    #[test]
    fn truncated_rows_that_fit_two_mailboxes_give_no_password() {
        // Both addresses share the first 32 characters: the cut rows are identical.
        let rows = [
            "| muhasebe.departmani@uzun-alan-a |     | First-Pass |",
            "| muhasebe.departmani@uzun-alan-a |     | Other-Pass |",
            "| info@uzun-alan-adi.example |     | Info-Pass |",
        ];
        let mut mail = vec![
            boxes("uzun-alan-adi.example", &["muhasebe.departmani", "info"]),
            boxes("uzun-alan-adi2.example", &["muhasebe.departmani"]),
        ];
        passwords(Some(rows.into_iter()), &mut mail);
        assert_eq!(pw(&mail, "info"), (Some("Info-Pass"), None));
        for d in &mail {
            let b = d
                .mailboxes
                .iter()
                .find(|b| b.local_part == "muhasebe.departmani")
                .unwrap();
            assert_eq!(
                (b.password.as_deref(), b.password_problem.as_deref()),
                (None, Some(PW_AMBIGUOUS))
            );
        }
        // Only one row, but a mailbox of another subscription (a `#name` line) starts the
        // same way: still not ours to take.
        let rows = [
            "| muhasebe.departmani@uzun-alan-a |     | First-Pass |",
            "#name muhasebe.departmani@uzun-alan-adi2.example",
        ];
        let mut mail = vec![boxes("uzun-alan-adi.example", &["muhasebe.departmani"])];
        passwords(Some(rows.into_iter()), &mut mail);
        assert_eq!(pw(&mail, "muhasebe.departmani"), (None, Some(PW_AMBIGUOUS)));
        // The other one has its own uncut row: the cut one is ours.
        let rows = [
            "| muhasebe.departmani@uzun-alan-a |     | First-Pass |",
            "| muhasebe@uzun-alan-adi.example |     | Short-Pass |",
            "#name muhasebe@uzun-alan-adi.example",
        ];
        let mut mail = vec![boxes("uzun-alan-adi.example", &["muhasebe.departmani"])];
        passwords(Some(rows.into_iter()), &mut mail);
        assert_eq!(pw(&mail, "muhasebe.departmani"), (Some("First-Pass"), None));
    }

    #[test]
    fn a_full_row_that_may_be_a_cut_one_is_not_trusted() {
        // `info@a.co` has a row, but so could the cut row of `info@a.com` (which has none).
        let rows = ["| info@a.co | | Pass-A |", "#name info@a.com"];
        let mut mail = vec![boxes("a.co", &["info"])];
        passwords(Some(rows.into_iter()), &mut mail);
        assert_eq!(pw(&mail, "info"), (None, Some(PW_AMBIGUOUS)));
        // With its own row, `info@a.com` explains itself.
        let rows = [
            "| info@a.co | | Pass-A |",
            "| info@a.com | | Pass-B |",
            "#name info@a.com",
        ];
        let mut mail = vec![boxes("a.co", &["info"])];
        passwords(Some(rows.into_iter()), &mut mail);
        assert_eq!(pw(&mail, "info"), (Some("Pass-A"), None));
    }

    #[test]
    fn no_section_leaves_mailboxes_alone_and_empty_passwords_are_reported() {
        let mut mail = vec![boxes("a.com", &["info"])];
        passwords(None::<std::iter::Empty<&str>>, &mut mail);
        assert_eq!(pw(&mail, "info"), (None, None));
        passwords(Some(["| info@a.com | |   |"].into_iter()), &mut mail);
        assert_eq!(pw(&mail, "info"), (None, Some(PW_EMPTY)));
    }
}
