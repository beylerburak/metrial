//! The plan of one import: what will be created, matched and copied, what conflicts and what
//! cannot be taken over. [`build`] is pure (inventory + a snapshot of the panel), so every rule
//! is unit tested; [`snapshot`] reads the panel state it needs.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::model::{DomainKind, Inventory};
use super::quota::{self, QuotaSource};
use crate::core::{Core, CoreResult, plans::covers};

/// Choices for a run; everything defaults to "take over all of it".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportOptions {
    /// Use this customer instead of matching or creating one.
    #[serde(default)]
    pub customer_id: Option<i64>,
    /// Use this plan instead of matching or creating one.
    #[serde(default)]
    pub plan_id: Option<i64>,
    /// Copy the web files (default on).
    #[serde(default = "yes")]
    pub files: bool,
    /// Copy database contents (default on; the databases are created either way).
    #[serde(default = "yes")]
    pub databases: bool,
    /// Copy stored mail (default on; mailboxes are created either way).
    #[serde(default = "yes")]
    pub mail: bool,
}

fn yes() -> bool {
    true
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            customer_id: None,
            plan_id: None,
            files: true,
            databases: true,
            mail: true,
        }
    }
}

/// What the panel looks like, as far as a plan needs to know.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub customers: Vec<CustomerRef>,
    pub plans: Vec<PlanRef>,
    /// Every domain name the panel serves.
    pub domains: BTreeSet<String>,
    /// A customer an earlier import created or used for the same source login.
    pub imported_customer: Option<i64>,
    /// The subscription an earlier, unfinished run of this key created (resume).
    pub resumable_subscription: Option<i64>,
    /// A finished run of this key whose subscription still exists: `(run id, subscription id)`.
    /// Importing it again is refused (it would overwrite changes made here since).
    pub imported: Option<(i64, i64)>,
    /// PHP versions installed (empty = unknown, development).
    pub php_versions: Vec<String>,
    pub mail_enabled: bool,
    pub mysql_enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomerRef {
    pub id: i64,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanRef {
    pub id: i64,
    pub name: String,
    pub disk_mb: i32,
    pub max_domains: i32,
    pub max_databases: i32,
    pub max_mailboxes: i32,
    pub php_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mapping {
    /// An existing record is used.
    Use,
    /// A new record is created.
    Create,
    /// No customer: the subscription is the platform owner's own (admin-owned on the source).
    Platform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomerPlan {
    pub action: Mapping,
    pub id: Option<i64>,
    pub name: String,
    pub email: String,
    pub company: Option<String>,
    pub phone: Option<String>,
    /// The customer's login on the source (how later imports find the same customer).
    pub source_login: String,
    /// Why this customer was chosen.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanChoice {
    pub action: Mapping,
    pub id: Option<i64>,
    pub name: String,
    pub disk_mb: i32,
    pub traffic_mb: i32,
    pub max_domains: i32,
    pub max_databases: i32,
    pub max_mailboxes: i32,
    pub php_version: String,
}

/// One line of the plan: a step and what it does to one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanItem {
    /// The run step it belongs to (`domains`, `databases`, `mail`, ...).
    pub step: String,
    /// `create`, `copy`, `set`, `rewrite` or `skip`.
    pub action: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Mailbox items: the quota it gets (MB, `0` = unlimited) and where that came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_mb: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_source: Option<QuotaSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub domains: usize,
    pub files_bytes: u64,
    pub databases: usize,
    pub databases_bytes: u64,
    pub mailboxes: usize,
    pub mail_bytes: u64,
    pub cron_jobs: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportPlan {
    pub source_id: i64,
    pub key: String,
    pub options: ImportOptions,
    pub customer: CustomerPlan,
    pub plan: PlanChoice,
    /// PHP version of the new subscription (`null` = PHP off).
    pub php_version: Option<String>,
    /// Subscription end date taken over from the source.
    pub ends_at: Option<chrono::NaiveDate>,
    pub items: Vec<PlanItem>,
    /// Blocking problems: the run cannot start while there is one.
    pub conflicts: Vec<String>,
    /// Things that will be adjusted on the way.
    pub warnings: Vec<String>,
    /// What stays behind on the source.
    pub unsupported: Vec<String>,
    pub totals: Totals,
    /// An earlier run left a subscription behind: the run continues it.
    pub resume_subscription: Option<i64>,
    pub ready: bool,
    /// [`source_digest`] of the inventory this plan was made from.
    #[serde(default)]
    pub source_digest: String,
    /// [`ImportPlan::approval_digest`]: send it back when starting to bind the run to this
    /// preview.
    #[serde(default)]
    pub digest: String,
}

impl ImportPlan {
    /// Identifies what an admin approves in a preview: who and what would be created, and the
    /// source it is made from ([`source_digest`]). Sizes, explanations and the order of lines
    /// are left out, so mail arriving meanwhile changes nothing.
    pub fn approval_digest(&self) -> String {
        use sha2::Digest;
        let c = &self.customer;
        let mut items: Vec<_> = self
            .items
            .iter()
            .map(|i| (&i.step, &i.action, &i.label, i.quota_mb))
            .collect();
        items.sort();
        let mut conflicts = self.conflicts.clone();
        conflicts.sort();
        let value = serde_json::json!({
            "source_id": self.source_id,
            "key": self.key,
            "source": self.source_digest,
            "options": self.options,
            "customer": [&c.action, &c.id, &c.name, &c.email, &c.company, &c.phone, &c.source_login],
            "plan": self.plan,
            "php_version": self.php_version,
            "ends_at": self.ends_at,
            "resume_subscription": self.resume_subscription,
            "items": items,
            "conflicts": conflicts,
        });
        sha2::Sha256::digest(value.to_string().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

/// Identifies what a run would create from `inv`. Sizes, secrets, the certificate's text and
/// the notes are left out: they change, or are only read by a run, without changing that. So is
/// the order of lists, which the source does not promise.
pub fn source_digest(inv: &Inventory) -> String {
    use sha2::Digest;
    let mut inv = inv.clone();
    inv.files_bytes = 0;
    inv.databases_bytes = 0;
    inv.unsupported.clear();
    inv.certificate = inv.certificate.map(|_| String::new());
    // Passwords are not serialized at all.
    for mailbox in inv.mail.iter_mut().flat_map(|m| &mut m.mailboxes) {
        mailbox.size_bytes = None;
    }
    let mut value = serde_json::to_value(&inv).expect("an inventory is plain data");
    sort_lists(&mut value);
    sha2::Sha256::digest(value.to_string().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sort_lists(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Array(items) => {
            items.iter_mut().for_each(sort_lists);
            items.sort_by_cached_key(ToString::to_string);
        }
        serde_json::Value::Object(map) => map.values_mut().for_each(sort_lists),
        _ => {}
    }
}

fn item(step: &str, action: &str, label: impl Into<String>, detail: Option<String>) -> PlanItem {
    PlanItem {
        step: step.into(),
        action: action.into(),
        label: label.into(),
        detail,
        quota_mb: None,
        quota_source: None,
    }
}

/// MB as text (`1.2 GB`).
pub fn human(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

/// A plan count limit from the source's: unlimited (`None`) stays unlimited (`0`); a limit is
/// raised to what the subscription needs. A source's "none allowed" (`0`) becomes 1, as 0 means
/// unlimited here.
fn count_limit(source: Option<i64>, needed: usize) -> i32 {
    let n = needed.min(i32::MAX as usize) as i32;
    match source {
        Some(v) => (v.clamp(1, i64::from(i32::MAX)) as i32).max(n),
        None => 0,
    }
}

/// The PHP version to use: the source's if installed, else the closest installed one.
pub fn pick_php(source: &str, installed: &[String]) -> (String, Option<String>) {
    if installed.is_empty() || installed.iter().any(|v| v == source) {
        return (source.to_string(), None);
    }
    let key = |v: &str| -> (u32, u32) {
        let mut p = v.split('.').map(|x| x.parse().unwrap_or(0));
        (p.next().unwrap_or(0), p.next().unwrap_or(0))
    };
    let want = key(source);
    // The lowest installed version that is not older, else the newest one.
    let mut sorted: Vec<&String> = installed.iter().collect();
    sorted.sort_by_key(|v| key(v));
    let chosen = sorted
        .iter()
        .find(|v| key(v) >= want)
        .or(sorted.last())
        .map(|v| v.to_string())
        .unwrap_or_default();
    let note = format!("PHP {source} is not installed here: the site runs on PHP {chosen}");
    (chosen, Some(note))
}

/// Builds the plan. Pure: everything it needs is in the arguments.
pub fn build(
    source_id: i64,
    inv: &Inventory,
    snap: &Snapshot,
    options: ImportOptions,
) -> ImportPlan {
    let mut conflicts = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported = inv.unsupported.clone();
    let mut items = Vec::new();

    // Customer: explicit choice > the source admin's own subscription (no customer) > earlier
    // import of the same login > same name and email > a new one.
    let src = &inv.customer;
    let email = if src.email.contains('@') || (src.admin && options.customer_id.is_none()) {
        src.email.clone()
    } else {
        warnings.push(format!(
            "the customer has no email on the source: {} is used",
            placeholder_email(inv)
        ));
        placeholder_email(inv)
    };
    let found = |id: i64| snap.customers.iter().find(|c| c.id == id);
    let customer = if let Some(c) = options.customer_id.and_then(found) {
        cust(Mapping::Use, Some(c), src, &email, "chosen for this import")
    } else if options.customer_id.is_none() && src.admin {
        cust(
            Mapping::Platform,
            None,
            src,
            &email,
            "owned by the Plesk administrator: it becomes the platform owner's own subscription",
        )
    } else if let Some(c) = snap.imported_customer.and_then(found) {
        cust(
            Mapping::Use,
            Some(c),
            src,
            &email,
            "an earlier import used this customer for the same Plesk customer",
        )
    } else if let Some(c) = snap.customers.iter().find(|c| {
        c.email.eq_ignore_ascii_case(&email)
            && crate::core::fold::fold(&c.name) == crate::core::fold::fold(&src.name)
    }) {
        cust(Mapping::Use, Some(c), src, &email, "same name and email")
    } else {
        cust(
            Mapping::Create,
            None,
            src,
            &email,
            "no customer with this name and email",
        )
    };
    if options.customer_id.is_some() && customer.id != options.customer_id {
        conflicts.push("the chosen customer does not exist".into());
    }
    // Emails are unique here; Plesk lets customers share one (often a placeholder address).
    let mut customer = customer;
    if customer.action == Mapping::Create
        && snap
            .customers
            .iter()
            .any(|c| c.email.eq_ignore_ascii_case(&customer.email))
    {
        let unique = plus_address(&customer.email, &src.login, &inv.key);
        warnings.push(format!(
            "{} belongs to another customer here: the new customer gets {unique}",
            customer.email
        ));
        customer.email = unique;
    }

    // What the subscription needs at least.
    let web_domains = inv.domains.len() + 1;
    let needed_mailboxes = inv.mailbox_count();
    let needed_dbs = inv.databases.len();

    // PHP.
    let php = inv
        .php
        .as_ref()
        .map(|p| pick_php(&p.version, &snap.php_versions));
    if let Some((_, Some(note))) = &php {
        warnings.push(note.clone());
    }
    let php_version = php.as_ref().map(|(v, _)| v.clone());
    let plan_php = php_version
        .clone()
        .or_else(|| snap.php_versions.last().cloned())
        .unwrap_or_else(|| "8.3".into());

    // Plan: explicit > same name with enough room > a new one from the source's limits.
    let fits = |p: &PlanRef| {
        covers(p.max_domains, web_domains)
            && covers(p.max_databases, needed_dbs)
            && covers(p.max_mailboxes, needed_mailboxes)
    };
    let source_name = inv
        .plan
        .name
        .clone()
        .unwrap_or_else(|| format!("Imported {}", inv.key));
    let plan = if let Some(p) = options
        .plan_id
        .and_then(|id| snap.plans.iter().find(|p| p.id == id))
    {
        if !fits(p) {
            conflicts.push(format!(
                "plan {} allows {} domain(s), {} database(s) and {} mailbox(es); the subscription needs {web_domains}, {needed_dbs} and {needed_mailboxes}",
                p.name, p.max_domains, p.max_databases, p.max_mailboxes
            ));
        }
        plan_ref(Mapping::Use, p)
    } else if let Some(p) = snap
        .plans
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(&source_name) && fits(p))
    {
        plan_ref(Mapping::Use, p)
    } else {
        let taken = snap
            .plans
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&source_name));
        let name = if taken {
            format!("{source_name} ({})", inv.key)
        } else {
            source_name.clone()
        };
        let disk_mb = inv
            .plan
            .disk_mb
            .map_or(0, |v| v.clamp(1, i32::MAX as i64) as i32);
        PlanChoice {
            action: Mapping::Create,
            id: None,
            name,
            disk_mb,
            traffic_mb: inv
                .plan
                .traffic_mb
                .map_or(0, |v| v.clamp(1, i32::MAX as i64) as i32),
            max_domains: count_limit(inv.plan.max_domains.map(|v| v + 1), web_domains),
            max_databases: count_limit(inv.plan.max_databases, needed_dbs),
            max_mailboxes: count_limit(inv.plan.max_mailboxes, needed_mailboxes),
            php_version: plan_php,
        }
    };
    if options.plan_id.is_some() && plan.id != options.plan_id {
        conflicts.push("the chosen plan does not exist".into());
    }

    // Subscription and domains.
    let resume = snap
        .resumable_subscription
        .filter(|_| snap.imported.is_none());
    if let Some((run, sub)) = snap.imported {
        conflicts.push(format!(
            "{} was imported already (run #{run}, subscription #{sub}): a finished import is not run again; delete that subscription first to import it anew",
            inv.key
        ));
    } else if resume.is_none() && snap.domains.contains(&inv.key) {
        conflicts.push(format!("{} already exists on this panel", inv.key));
    }
    items.push(item(
        "subscription",
        if resume.is_some() { "skip" } else { "create" },
        &inv.key,
        Some(match (&php_version, inv.hosting) {
            (_, false) => "mail only on the source: an empty site is created".into(),
            (Some(v), true) => format!("PHP {v}"),
            (None, true) => "PHP off".into(),
        }),
    ));
    for d in &inv.domains {
        if resume.is_none() && snap.imported.is_none() && snap.domains.contains(&d.name) {
            conflicts.push(format!("{} already exists on this panel", d.name));
        }
        let kind = match d.kind {
            DomainKind::Domain => "domain",
            DomainKind::Subdomain => "subdomain",
            DomainKind::Alias => "alias",
        };
        items.push(item(
            "domains",
            "create",
            &d.name,
            Some(match &d.docroot {
                Some(r) => format!("{kind}, document root {r}"),
                None => kind.to_string(),
            }),
        ));
    }
    if let Some(p) = &inv.php
        && !p.settings.is_empty()
    {
        let shown: Vec<String> = super::php::mapped_keys(&p.settings);
        items.push(item("php", "set", "PHP settings", Some(shown.join(", "))));
    }

    // Files.
    if inv.hosting {
        if options.files {
            items.push(item(
                "files",
                "copy",
                "web files",
                Some(format!("{} from {}", human(inv.files_bytes), inv.home)),
            ));
        } else {
            items.push(item(
                "files",
                "skip",
                "web files",
                Some("left out by choice".into()),
            ));
        }
    }

    // Databases.
    if !inv.databases.is_empty() && !snap.mysql_enabled {
        conflicts.push(
            "the source has MySQL databases, but this panel has no MariaDB/MySQL server configured"
                .into(),
        );
    }
    for db in &inv.databases {
        items.push(item(
            "databases",
            if options.databases { "copy" } else { "create" },
            &db.name,
            Some(format!(
                "new name {}_{}; new user and password",
                "m<id>",
                db.name.to_lowercase()
            )),
        ));
    }
    for a in &inv.app_configs {
        items.push(item(
            "rewrite",
            "rewrite",
            &a.path,
            Some("DB_NAME, DB_USER, DB_PASSWORD and DB_HOST set to the new database".into()),
        ));
    }

    // Mail.
    let mail_bytes: u64 = inv
        .mail
        .iter()
        .flat_map(|m| &m.mailboxes)
        .filter_map(|b| b.size_bytes)
        .sum();
    if !inv.mail.is_empty() && !snap.mail_enabled {
        unsupported.push("mail: this server does not run the mail stack (install with --mail), mail is not imported".into());
    }
    if snap.mail_enabled {
        for m in &inv.mail {
            items.push(item(
                "mail",
                "create",
                format!("mail for {}", m.domain),
                None,
            ));
            for b in &m.mailboxes {
                let mut parts = vec![if options.mail {
                    format!("{} of mail", human(b.size_bytes.unwrap_or(0)))
                } else {
                    "mail not copied".into()
                }];
                if !b.aliases.is_empty() {
                    parts.push(format!("aliases {}", b.aliases.join(", ")));
                }
                if b.autoreply.is_some() {
                    parts.push("auto-reply".into());
                }
                if !b.forwards.is_empty() {
                    parts.push(format!("forwards a copy to {}", b.forwards.join(", ")));
                }
                parts.push("password kept".into());
                let q = quota::resolve(b.quota_mb, inv.plan.mailbox_quota_mb, plan.disk_mb);
                let mut it = item(
                    "mail",
                    "create",
                    format!("{}@{}", b.local_part, m.domain),
                    Some(parts.join("; ")),
                );
                it.quota_mb = Some(q.quota_mb);
                it.quota_source = Some(q.source);
                items.push(it);
            }
            for f in &m.forwarders {
                items.push(item(
                    "mail",
                    "create",
                    format!("{}@{}", f.local_part, m.domain),
                    Some(format!("forwards to {}", f.targets.join(", "))),
                ));
            }
            if !m.catch_all.is_empty() {
                items.push(item(
                    "mail",
                    "set",
                    format!("catch-all of {}", m.domain),
                    Some(m.catch_all.join(", ")),
                ));
            }
        }
    }

    // Cron.
    for c in &inv.cron {
        items.push(item(
            "cron",
            "create",
            format!("{} {}", c.schedule, c.command),
            Some("runs as the new subscription user; paths rewritten".into()),
        ));
    }

    // Certificate.
    match &inv.certificate {
        Some(pem) => match super::cert::usable_for_site(pem, &inv.key) {
            Ok(info) => items.push(item(
                "ssl",
                "copy",
                format!("certificate for {}", inv.key),
                Some(info),
            )),
            Err(why) => {
                items.push(item(
                    "ssl",
                    "create",
                    format!("temporary self-signed certificate for {}", inv.key),
                    Some(format!("{why} on the source: HTTPS for testing; Let's Encrypt replaces it once the DNS points here")),
                ));
            }
        },
        None => items.push(item(
            "ssl",
            "create",
            format!("temporary self-signed certificate for {}", inv.key),
            Some("none on the source: HTTPS for testing; Let's Encrypt replaces it once the DNS points here".into()),
        )),
    }

    unsupported.push(
        "DNS zone: the DNS stays where it is; change the records after testing (see the checklist)"
            .into(),
    );
    unsupported.push("FTP accounts, protected folders, web statistics, backups and Plesk extensions (WordPress Toolkit, Imunify)".into());
    if !inv.customer.login.is_empty() && !inv.customer.admin {
        unsupported
            .push("the customer's Plesk login: invite the customer to this panel instead".into());
    }
    unsupported.dedup();

    let totals = Totals {
        domains: web_domains,
        files_bytes: if inv.hosting { inv.files_bytes } else { 0 },
        databases: inv.databases.len(),
        databases_bytes: inv.databases_bytes,
        mailboxes: needed_mailboxes,
        mail_bytes,
        cron_jobs: inv.cron.len(),
    };
    let mut plan = ImportPlan {
        digest: String::new(),
        source_digest: source_digest(inv),
        source_id,
        key: inv.key.clone(),
        ready: conflicts.is_empty(),
        options,
        customer,
        plan,
        php_version: if inv.hosting { php_version } else { None },
        ends_at: inv.expires_at.filter(|d| *d >= crate::core::today()),
        items,
        conflicts,
        warnings,
        unsupported,
        totals,
        resume_subscription: resume,
    };
    plan.digest = plan.approval_digest();
    plan
}

/// `user@example.com` + login `shop` -> `user+shop@example.com` (still delivered to the same
/// mailbox by most providers, unique here).
fn plus_address(email: &str, login: &str, key: &str) -> String {
    let tag: String = if login.is_empty() { key } else { login }
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    match email.split_once('@') {
        Some((local, domain)) => format!("{local}+{tag}@{domain}"),
        None => format!("{tag}@{key}"),
    }
}

/// What the customer step does when the plan says "create": the plan was made before the run
/// (a batch plans every subscription first), so an earlier run of the same batch may have
/// created this customer by now.
#[derive(Debug, PartialEq)]
pub enum CustomerAtRun {
    /// Use this customer (and why).
    Reuse(i64, &'static str),
    /// Create one with this email.
    Create(String),
}

/// Decides [`CustomerAtRun`]. `by_login`: the customer another run of this source made or used
/// for the same source login. `by_email`: the customer that holds `email` here, with the source
/// login it was imported for (from this source), if any.
pub fn customer_at_run(
    login: &str,
    key: &str,
    email: &str,
    by_login: Option<i64>,
    by_email: Option<(i64, Option<String>)>,
) -> CustomerAtRun {
    if let (Some(id), false) = (by_login, login.is_empty()) {
        return CustomerAtRun::Reuse(id, "an earlier import used it for the same Plesk customer");
    }
    match by_email {
        None => CustomerAtRun::Create(email.to_string()),
        // Plesk lets customers share an email: one imported for another login is not this one.
        Some((_, Some(other))) if !other.is_empty() && other != login => {
            CustomerAtRun::Create(plus_address(email, login, key))
        }
        Some((id, _)) => CustomerAtRun::Reuse(id, "same email"),
    }
}

fn placeholder_email(inv: &Inventory) -> String {
    format!("postmaster@{}", inv.key)
}

fn cust(
    action: Mapping,
    c: Option<&CustomerRef>,
    src: &super::model::SourceCustomer,
    email: &str,
    reason: &str,
) -> CustomerPlan {
    CustomerPlan {
        action,
        id: c.map(|c| c.id),
        name: c.map_or_else(|| src.name.clone(), |c| c.name.clone()),
        email: c.map_or_else(|| email.to_string(), |c| c.email.clone()),
        company: src.company.clone(),
        phone: src.phone.clone(),
        source_login: src.login.clone(),
        reason: reason.into(),
    }
}

fn plan_ref(action: Mapping, p: &PlanRef) -> PlanChoice {
    PlanChoice {
        action,
        id: Some(p.id),
        name: p.name.clone(),
        disk_mb: p.disk_mb,
        traffic_mb: 0,
        max_domains: p.max_domains,
        max_databases: p.max_databases,
        max_mailboxes: p.max_mailboxes,
        php_version: p.php_version.clone(),
    }
}

/// Reads what [`build`] needs from the panel.
pub async fn snapshot(core: &Core, source_id: i64, inv: &Inventory) -> CoreResult<Snapshot> {
    let customers =
        sqlx::query_as::<_, (i64, String, String)>("SELECT id, name, email FROM customers")
            .fetch_all(&core.db)
            .await?
            .into_iter()
            .map(|(id, name, email)| CustomerRef { id, name, email })
            .collect();
    let plans = sqlx::query_as::<_, (i64, String, i32, i32, i32, i32, String)>(
        "SELECT id, name, disk_mb, max_domains, max_databases, max_mailboxes, php_version FROM plans ORDER BY id",
    )
    .fetch_all(&core.db)
    .await?
    .into_iter()
    .map(|(id, name, disk_mb, max_domains, max_databases, max_mailboxes, php_version)| PlanRef {
        id,
        name,
        disk_mb,
        max_domains,
        max_databases,
        max_mailboxes,
        php_version,
    })
    .collect();
    let domains = sqlx::query_scalar::<_, String>("SELECT name FROM domains")
        .fetch_all(&core.db)
        .await?
        .into_iter()
        .collect();
    let imported_customer = sqlx::query_scalar::<_, i64>(
        "SELECT r.customer_id FROM import_runs r JOIN customers c ON c.id = r.customer_id
         WHERE r.source_id = $1 AND r.plan->'customer'->>'source_login' = $2
         ORDER BY r.id DESC LIMIT 1",
    )
    .bind(source_id)
    .bind(&inv.customer.login)
    .fetch_optional(&core.db)
    .await?;
    // A failed or cancelled run of the same key that already created the subscription.
    let resumable_subscription = sqlx::query_scalar::<_, i64>(
        "SELECT r.subscription_id FROM import_runs r JOIN subscriptions s ON s.id = r.subscription_id
         WHERE r.source_id = $1 AND r.source_key = $2 AND r.status IN ('failed', 'cancelled')
           AND s.domain = $2
           AND NOT EXISTS (SELECT 1 FROM import_runs d WHERE d.source_id = r.source_id
                           AND d.source_key = r.source_key AND d.status = 'done' AND d.id > r.id)
         ORDER BY r.id DESC LIMIT 1",
    )
    .bind(source_id)
    .bind(&inv.key)
    .fetch_optional(&core.db)
    .await?;
    let imported = sqlx::query_as::<_, (i64, i64)>(
        "SELECT r.id, r.subscription_id FROM import_runs r JOIN subscriptions s ON s.id = r.subscription_id
         WHERE r.source_id = $1 AND r.source_key = $2 AND r.status = 'done'
         ORDER BY r.id DESC LIMIT 1",
    )
    .bind(source_id)
    .bind(&inv.key)
    .fetch_optional(&core.db)
    .await?;
    let engines = crate::core::databases::engines(core)
        .await
        .unwrap_or_default();
    Ok(Snapshot {
        customers,
        plans,
        domains,
        imported_customer,
        resumable_subscription,
        imported,
        php_versions: crate::hosting::php::installed_versions(&core.hosting),
        mail_enabled: core.mail.enabled,
        mysql_enabled: engines
            .iter()
            .any(|e| e.engine == crate::hosting::database::Engine::Mysql && e.enabled),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::import::model::{
        SourceCustomer, SourceDatabase, SourceDomain, SourceMailDomain, SourceMailbox, SourcePlan,
    };

    fn inv() -> Inventory {
        Inventory {
            key: "shop.example".into(),
            hosting: true,
            home: "/var/www/vhosts/shop.example".into(),
            docroot: "httpdocs".into(),
            customer: SourceCustomer {
                login: "shop".into(),
                name: "Ayşe Yılmaz".into(),
                email: "ayse@example.net".into(),
                ..Default::default()
            },
            plan: SourcePlan {
                name: Some("Web S".into()),
                disk_mb: Some(2048),
                max_domains: Some(1),
                max_databases: Some(1),
                max_mailboxes: Some(5),
                ..Default::default()
            },
            php: Some(crate::core::import::model::SourcePhp {
                version: "8.4".into(),
                settings: Default::default(),
            }),
            databases: vec![SourceDatabase {
                name: "wp".into(),
                engine: "mysql".into(),
                users: vec![],
            }],
            mail: vec![SourceMailDomain {
                domain: "shop.example".into(),
                mailboxes: vec![SourceMailbox {
                    local_part: "info".into(),
                    forwards: vec!["x@y.test".into()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            domains: vec![SourceDomain {
                name: "shop2.example".into(),
                kind: DomainKind::Alias,
                docroot: None,
            }],
            files_bytes: 10 << 20,
            ..Default::default()
        }
    }

    fn snap() -> Snapshot {
        Snapshot {
            php_versions: vec!["8.2".into(), "8.4".into()],
            mail_enabled: true,
            mysql_enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_start_is_held_to_the_approved_preview() {
        use crate::core::{Actor, import::approval};
        let actor = Actor::Staff {
            id: 7,
            email: "a@panel.test".into(),
        };
        let shown = build(1, &inv(), &snap(), ImportOptions::default());
        assert_eq!(shown.digest, shown.approval_digest());
        // More mail and bigger files meanwhile: the same import.
        let mut grown = inv();
        grown.files_bytes += 1 << 30;
        grown.mail[0].mailboxes[0].size_bytes = Some(1 << 30);
        let grown = build(1, &grown, &snap(), ImportOptions::default());
        assert_eq!(grown.digest, shown.digest);
        // Another database on the source, or another customer chosen here, is not.
        let mut more = inv();
        more.databases.push(more.databases[0].clone());
        let more = build(1, &more, &snap(), ImportOptions::default());
        let mut moved = shown.clone();
        moved.customer.id = Some(99);
        moved.digest = moved.approval_digest();
        for other in [&more, &moved] {
            assert_ne!(other.digest, shown.digest);
            // Named by the caller.
            let e = approval::check(&actor, other, Some(&shown.digest)).unwrap_err();
            assert!(e.to_string().contains("differs from the one"), "{e}");
        }
        approval::check(&actor, &grown, Some(&shown.digest)).unwrap();
        // Not named: nothing to hold it to until a preview was shown, then that one.
        approval::check(&actor, &more, None).unwrap();
        approval::preview(&actor, &shown);
        approval::check(&actor, &grown, None).unwrap();
        assert!(approval::check(&actor, &more, None).is_err());
        approval::check(&Actor::Cli, &more, None).unwrap();
    }

    #[test]
    fn the_digest_follows_what_would_be_created() {
        let base = inv();
        let digest = source_digest(&base);
        // What a run reads differently, or what only changes size, is the same import.
        let mut same = base.clone();
        same.files_bytes += 1;
        same.databases_bytes += 1;
        same.unsupported.push("a note".into());
        same.mail[0].mailboxes[0].size_bytes = Some(9);
        same.mail[0].mailboxes[0].password = Some("secret".into());
        same.mail[0].mailboxes[0].password_problem = Some("none".into());
        assert_eq!(source_digest(&same), digest);
        let changes: [fn(&mut Inventory); 4] = [
            |i| i.databases.push(i.databases[0].clone()),
            |i| i.mail[0].mailboxes[0].forwards[0] = "other@y.test".into(),
            |i| i.domains[0].name = "panel.example".into(),
            |i| {
                i.cron.push(crate::core::import::model::SourceCron {
                    schedule: "* * * * *".into(),
                    command: "true".into(),
                })
            },
        ];
        for change in changes {
            let mut other = base.clone();
            change(&mut other);
            assert_ne!(source_digest(&other), digest);
        }
        let mut two = base.clone();
        two.domains.push(SourceDomain {
            name: "a.example".into(),
            kind: DomainKind::Alias,
            docroot: None,
        });
        let mut reordered = two.clone();
        reordered.domains.reverse();
        assert_eq!(source_digest(&two), source_digest(&reordered));
    }

    #[test]
    fn mailbox_items_carry_their_quota_and_where_it_came_from() {
        let mut i = inv();
        i.plan.mailbox_quota_mb = Some(1000);
        i.plan.disk_mb = None;
        i.mail[0].mailboxes.push(SourceMailbox {
            local_part: "own".into(),
            quota_mb: Some(50),
            ..Default::default()
        });
        let q = |p: &ImportPlan, l: &str| {
            let it = p.items.iter().find(|i| i.label == l).unwrap();
            (it.quota_mb, it.quota_source)
        };
        let p = build(1, &i, &snap(), ImportOptions::default());
        assert_eq!(
            q(&p, "info@shop.example"),
            (Some(0), Some(QuotaSource::Unlimited))
        );
        assert_eq!(
            q(&p, "own@shop.example"),
            (Some(50), Some(QuotaSource::Source))
        );
        // A Plesk subscription limit does not matter for a `-1` mailbox, nor its absence.
        i.plan.mailbox_quota_mb = None;
        let p = build(1, &i, &snap(), ImportOptions::default());
        assert_eq!(
            q(&p, "info@shop.example"),
            (Some(0), Some(QuotaSource::Unlimited))
        );
        // A plan with a disk limit: unlimited stays unlimited (inside the subscription's disk).
        i.plan.disk_mb = Some(1000);
        let p = build(1, &i, &snap(), ImportOptions::default());
        assert_eq!(
            q(&p, "info@shop.example"),
            (Some(0), Some(QuotaSource::Unlimited))
        );
        // An own quota above the plan's disk becomes unlimited (the whole disk), never a share.
        assert_eq!(
            q(&p, "own@shop.example"),
            (Some(50), Some(QuotaSource::Source))
        );
        i.mail[0].mailboxes.last_mut().unwrap().quota_mb = Some(5000);
        let p = build(1, &i, &snap(), ImportOptions::default());
        assert_eq!(
            q(&p, "own@shop.example"),
            (Some(0), Some(QuotaSource::PlanDisk))
        );
    }

    #[test]
    fn a_batch_reuses_the_customer_an_earlier_run_created() {
        use CustomerAtRun::{Create, Reuse};
        let at = |by_login, by_email| {
            customer_at_run("cust1", "b.example", "c@x.test", by_login, by_email)
        };
        // First subscription of the customer: nothing there yet.
        assert_eq!(at(None, None), Create("c@x.test".into()));
        // Second one in the same batch: the first run created it (found by login and email).
        assert!(matches!(
            at(Some(7), Some((7, Some("cust1".into())))),
            Reuse(7, _)
        ));
        // Found by email only (made by hand, or the login is unknown): reused.
        assert!(matches!(at(None, Some((8, None))), Reuse(8, "same email")));
        // The email belongs to a customer imported for another Plesk login: a new one with a
        // unique address instead of a clash.
        assert_eq!(
            at(None, Some((9, Some("cust2".into())))),
            Create("c+cust1@x.test".into())
        );
        // An empty login never matches other runs by login.
        assert_eq!(
            customer_at_run("", "b.example", "c@x.test", Some(7), None),
            Create("c@x.test".into())
        );
    }

    #[test]
    fn admin_owned_subscription_gets_no_customer() {
        let mut i = inv();
        i.customer.admin = true;
        i.customer.email = String::new();
        let p = build(1, &i, &snap(), ImportOptions::default());
        assert!(p.ready, "{:?}", p.conflicts);
        assert_eq!(p.customer.action, Mapping::Platform);
        assert_eq!(p.customer.id, None);
        assert!(
            !p.warnings.iter().any(|w| w.contains("no email")),
            "no placeholder email for the admin: {:?}",
            p.warnings
        );
        assert!(
            !p.unsupported
                .iter()
                .any(|u| u.contains("invite the customer"))
        );
        // An explicit customer still wins.
        let mut s = snap();
        s.customers = vec![CustomerRef {
            id: 4,
            name: "Someone".into(),
            email: "someone@x.test".into(),
        }];
        let o = ImportOptions {
            customer_id: Some(4),
            ..ImportOptions::default()
        };
        let p = build(1, &i, &s, o);
        assert_eq!((p.customer.action, p.customer.id), (Mapping::Use, Some(4)));
    }

    #[test]
    fn fresh_import_creates_customer_and_plan() {
        let p = build(1, &inv(), &snap(), ImportOptions::default());
        assert!(p.ready, "{:?}", p.conflicts);
        assert_eq!(p.customer.action, Mapping::Create);
        assert_eq!(p.plan.action, Mapping::Create);
        assert_eq!(p.plan.name, "Web S");
        assert_eq!(
            p.plan.max_domains, 2,
            "main + alias, the source allowed 1 site"
        );
        assert_eq!(p.plan.disk_mb, 2048);
        assert_eq!(p.php_version.as_deref(), Some("8.4"));
        assert!(
            p.unsupported
                .iter()
                .all(|u| !u.contains("forwarding copies")),
            "a mailbox's forwards are imported now: {:?}",
            p.unsupported
        );
        let info = p
            .items
            .iter()
            .find(|i| i.step == "mail" && i.label == "info@shop.example")
            .expect("the mailbox is in the plan");
        assert!(
            info.detail
                .as_deref()
                .is_some_and(|d| d.contains("forwards a copy to x@y.test")),
            "{:?}",
            info.detail
        );
        assert!(
            p.items
                .iter()
                .any(|i| i.step == "databases" && i.label == "wp")
        );
    }

    #[test]
    fn matches_customer_by_name_and_email_and_respects_earlier_imports() {
        let mut s = snap();
        s.customers = vec![
            CustomerRef {
                id: 7,
                name: "Other".into(),
                email: "ayse@example.net".into(),
            },
            CustomerRef {
                id: 8,
                name: "Ayse Yilmaz".into(),
                email: "AYSE@example.net".into(),
            },
        ];
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.customer.id, Some(8));
        s.imported_customer = Some(7);
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.customer.id, Some(7));
        let p = build(
            1,
            &inv(),
            &s,
            ImportOptions {
                customer_id: Some(99),
                ..Default::default()
            },
        );
        assert!(!p.ready);
    }

    #[test]
    fn shared_email_gets_a_plus_address() {
        let mut s = snap();
        s.customers = vec![CustomerRef {
            id: 7,
            name: "Other".into(),
            email: "ayse@example.net".into(),
        }];
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.customer.action, Mapping::Create);
        assert_eq!(p.customer.email, "ayse+shop@example.net");
        assert!(p.warnings[0].contains("belongs to another customer"));
    }

    #[test]
    fn existing_domain_is_a_conflict_unless_resuming() {
        let mut s = snap();
        s.domains.insert("shop2.example".into());
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert!(!p.ready);
        assert!(p.conflicts[0].contains("shop2.example"));
        s.resumable_subscription = Some(3);
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert!(p.ready);
        assert_eq!(p.resume_subscription, Some(3));
    }

    #[test]
    fn a_finished_import_is_refused_even_when_resumable_or_the_domain_is_gone() {
        let mut s = snap();
        s.imported = Some((4, 9));
        s.resumable_subscription = Some(9);
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert!(!p.ready);
        assert_eq!(p.resume_subscription, None);
        assert!(
            p.conflicts[0].contains("imported already (run #4, subscription #9)"),
            "{:?}",
            p.conflicts
        );
        s.domains.insert("shop.example".into());
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(
            p.conflicts.len(),
            1,
            "one clear reason, not one per domain: {:?}",
            p.conflicts
        );
    }

    #[test]
    fn too_small_plan_is_a_conflict_and_same_name_too_small_gets_a_new_plan() {
        let mut s = snap();
        s.plans = vec![PlanRef {
            id: 4,
            name: "Web S".into(),
            disk_mb: 0,
            max_domains: 1,
            max_databases: 0,
            max_mailboxes: 0,
            php_version: "8.4".into(),
        }];
        let p = build(
            1,
            &inv(),
            &s,
            ImportOptions {
                plan_id: Some(4),
                ..Default::default()
            },
        );
        assert!(!p.ready);
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.plan.action, Mapping::Create);
        assert_eq!(p.plan.name, "Web S (shop.example)");
        s.plans[0].max_domains = 5;
        s.plans[0].max_databases = 5;
        s.plans[0].max_mailboxes = 5;
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.plan.id, Some(4));
        // 0 = unlimited: a plan without count limits fits any subscription.
        s.plans[0].max_domains = 0;
        s.plans[0].max_databases = 0;
        s.plans[0].max_mailboxes = 0;
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert_eq!(p.plan.id, Some(4));
    }

    #[test]
    fn missing_services() {
        let mut s = snap();
        s.mail_enabled = false;
        s.mysql_enabled = false;
        let p = build(1, &inv(), &s, ImportOptions::default());
        assert!(p.conflicts.iter().any(|c| c.contains("MariaDB")));
        assert!(p.unsupported.iter().any(|u| u.contains("mail stack")));
    }

    #[test]
    fn php_fallback() {
        let installed = vec!["8.2".to_string(), "8.3".to_string()];
        assert_eq!(pick_php("8.3", &installed).0, "8.3");
        assert_eq!(pick_php("8.1", &installed).0, "8.2");
        assert_eq!(pick_php("8.4", &installed).0, "8.3");
        assert!(pick_php("8.4", &installed).1.is_some());
        assert_eq!(pick_php("8.4", &[]).0, "8.4");
    }

    #[test]
    fn unlimited_counts() {
        assert_eq!(count_limit(None, 3), 0, "unlimited stays unlimited");
        assert_eq!(count_limit(Some(1), 3), 3);
        assert_eq!(count_limit(Some(10), 3), 10);
        assert_eq!(count_limit(Some(0), 0), 1, "none allowed is not unlimited");
    }
}
