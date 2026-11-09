//! The cutover checklist at the end of a run: how to test before the DNS moves, which records
//! to change later, mail client settings, and everything that was not taken over. No secrets.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::model::Inventory;
use super::plan::ImportPlan;
use super::rewrite::DbSettings;
use crate::core::{
    Core, CoreResult, domains, mail,
    network::{self, ReachableAddress},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsChange {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    /// `web`, or the mail purpose (`mx`, `spf`, `dkim`, ...).
    pub purpose: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailClient {
    pub domain: String,
    /// Empty while the server has no fully qualified mail host name.
    pub host: String,
    pub imap_port: u16,
    pub pop3_port: u16,
    pub smtps_port: u16,
    pub submission_port: u16,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewDatabase {
    pub source: String,
    pub name: String,
    pub user: String,
    pub host: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub subscription_id: i64,
    /// Put this in `/etc/hosts` to test the site here before the DNS moves (with the first
    /// address of `hosts_addresses`).
    pub hosts_line: String,
    /// The names for the hosts line, and the addresses the admin can reach this server on:
    /// the public address when known, else the Tailscale and private ones (pick the one your
    /// machine reaches).
    #[serde(default)]
    pub hosts_names: Vec<String>,
    #[serde(default)]
    pub hosts_addresses: Vec<ReachableAddress>,
    /// The panel knows no public address: the DNS list has no A/AAAA records (set it in Tools
    /// & Settings > General).
    #[serde(default)]
    pub public_ip_missing: bool,
    /// The server has no fully qualified mail host name: MX and client settings are unknown
    /// (Tools & Settings > Mail server).
    #[serde(default)]
    pub mail_hostname_missing: bool,
    pub dns: Vec<DnsChange>,
    pub mail_clients: Vec<MailClient>,
    pub databases: Vec<NewDatabase>,
    /// Every change made to copied files and commands.
    pub rewrites: Vec<String>,
    /// Problems on the way (items that were not created or copied).
    pub problems: Vec<String>,
    /// Mailboxes not created because their password could not be read from the source
    /// (`address: why`); an import never makes a password up. Also in `problems`.
    #[serde(default)]
    pub mailboxes_not_created: Vec<String>,
    /// What stays on the source.
    pub not_migrated: Vec<String>,
    pub next_steps: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
pub async fn build(
    core: &Core,
    sub: i64,
    plan: &ImportPlan,
    inv: &Inventory,
    dbs: &HashMap<String, DbSettings>,
    problems: &[String],
    mailboxes_not_created: &[String],
    rewrites: &[String],
) -> CoreResult<Report> {
    let rows: Vec<(i64, String, String, bool)> = sqlx::query_as(
        "SELECT id, name, kind, www FROM domains WHERE subscription_id = $1 ORDER BY id",
    )
    .bind(sub)
    .fetch_all(&core.db)
    .await?;
    let ifaces = network::interfaces(core).await;
    let public = network::public_addresses(core).await;
    let mut dns = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (_, name, kind, www) in &rows {
        if kind == "redirect" {
            continue;
        }
        for r in domains::required_records(name, *www, &public) {
            dns.push(DnsChange {
                name: r.name,
                kind: r.kind.into(),
                value: r.value,
                purpose: "web".into(),
                optional: false,
            });
        }
        for n in std::iter::once(name.clone()).chain(www.then(|| format!("www.{name}"))) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    let mut mail_clients = Vec::new();
    let mut mail_hostname_missing = false;
    for (id, name, _, _) in &rows {
        if !inv.mail.iter().any(|m| &m.domain == name) {
            continue;
        }
        if let Ok(records) = mail::records(core, *id).await {
            for r in records {
                mail_hostname_missing |= r.missing.is_some();
                dns.push(DnsChange {
                    value: if r.missing.is_some() {
                        mail::SET_MAIL_HOSTNAME.into()
                    } else {
                        r.value
                    },
                    name: r.name,
                    kind: r.kind.into(),
                    purpose: r.purpose.into(),
                    optional: r.optional,
                });
            }
        }
        if let Ok(d) = mail::get_domain(core, *id).await
            && let Some(m) = d.mail
        {
            mail_hostname_missing |= m.client.host.is_none();
            mail_clients.push(MailClient {
                domain: name.clone(),
                host: m.client.host.unwrap_or_default(),
                imap_port: m.client.imap_port,
                pop3_port: m.client.pop3_port,
                smtps_port: m.client.smtps_port,
                submission_port: m.client.submission_port,
                username: format!("the full address (user@{name}); the password is unchanged"),
            });
        }
    }
    let hosts_addresses = network::reachable(&public, &ifaces);
    let hosts_line = hosts_line(&hosts_addresses, &names);
    let mut databases: Vec<NewDatabase> = dbs
        .iter()
        .map(|(src, d)| NewDatabase {
            source: src.clone(),
            name: d.name.clone(),
            user: d.user.clone(),
            host: d.host.clone(),
        })
        .collect();
    databases.sort_by(|a, b| a.source.cmp(&b.source));
    let mut next_steps = vec![format!(
        "Test: add `{hosts_line}` to your hosts file and open the site{}.",
        match hosts_addresses.first() {
            Some(a) if a.scope != "public" => format!(
                " ({} is this server's {} address; use another one from the list if your machine does not reach it)",
                a.address, a.scope
            ),
            _ => String::new(),
        }
    )];
    if !public.known() {
        next_steps.push("Set this server's public IP address (Tools & Settings > General): the A/AAAA records and the SPF record need it.".into());
    }
    if mail_hostname_missing {
        next_steps.push(format!(
            "Mail: {} so the MX record and the mail client settings can be given.",
            mail::SET_MAIL_HOSTNAME
        ));
    }
    next_steps.push(
        "Change the DNS records listed here at the DNS provider (lower the TTL a day before)."
            .into(),
    );
    if !inv.mail.is_empty() {
        next_steps.push("Mail that reaches the source after this copy stays there: change the MX records soon after testing; anything that still arrived on the source can be moved with an IMAP client (both servers keep the same passwords).".into());
    }
    let sources: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT c.source FROM certificates c JOIN domains d ON d.id = c.domain_id
         WHERE d.subscription_id = $1",
    )
    .bind(sub)
    .fetch_all(&core.db)
    .await?;
    if sources.iter().any(|s| s == "selfsigned") {
        next_steps.push("Certificates: a temporary self-signed certificate serves HTTPS for testing (accept the browser warning once); Let's Encrypt replaces it automatically within an hour of the DNS pointing here (or issue it in Domains > SSL).".into());
    }
    if sources.iter().any(|s| s == "custom") {
        next_steps.push(format!(
            "The certificate copied for {} is not renewed here: once the DNS points here, issue Let's Encrypt (Domains > SSL) before it expires.",
            plan.key
        ));
    }
    if !mailboxes_not_created.is_empty() {
        next_steps.push(not_created_step(mailboxes_not_created));
    }
    if !databases.is_empty() && rewrites.is_empty() {
        next_steps.push("Point the application at the new database names and users (see Databases); set a password with metrial database password.".into());
    }
    next_steps.push(
        "Invite the customer to this panel (Customers > Invite) if they used the Plesk panel."
            .into(),
    );
    next_steps.push("When everything works here, stop the subscription on the source.".into());
    Ok(Report {
        subscription_id: sub,
        hosts_line,
        hosts_names: names,
        hosts_addresses,
        public_ip_missing: !public.known(),
        mail_hostname_missing,
        dns,
        mail_clients,
        databases,
        rewrites: rewrites.to_vec(),
        problems: problems.to_vec(),
        mailboxes_not_created: mailboxes_not_created.to_vec(),
        not_migrated: plan.unsupported.clone(),
        next_steps,
    })
}

/// The next step for mailboxes left out for want of their source password.
fn not_created_step(list: &[String]) -> String {
    let addresses: Vec<&str> = list
        .iter()
        .map(|m| m.split_once(": ").map_or(m.as_str(), |(a, _)| a))
        .collect();
    format!(
        "Mailboxes not created (their password could not be read from the source): {}. Create each with the password it has on the source (metrial mail mailbox create <address> --password-stdin --layout plesk), then copy their mail from the source with an IMAP client (a finished import is not run again).",
        addresses.join(", ")
    )
}

/// `<address> <names>`, with a placeholder when the server's addresses are unknown.
fn hosts_line(addresses: &[ReachableAddress], names: &[String]) -> String {
    let ip = addresses
        .first()
        .map_or("<this server's IP>", |a| a.address.as_str());
    format!("{ip} {}", names.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailboxes_without_password_are_listed_as_a_next_step() {
        let s = not_created_step(&[
            "a@x.example: no row".into(),
            "b@x.example: ambiguous".into(),
        ]);
        assert!(s.contains("a@x.example, b@x.example."), "{s}");
        assert!(!s.contains("no row"));
    }

    #[test]
    fn hosts_line_uses_the_first_reachable_address() {
        let names = vec!["a.example".to_string(), "www.a.example".to_string()];
        assert_eq!(
            hosts_line(&[], &names),
            "<this server's IP> a.example www.a.example"
        );
        let addrs = vec![ReachableAddress {
            address: "100.64.0.10".into(),
            scope: "tailscale".into(),
            interface: Some("tailscale0".into()),
        }];
        assert_eq!(
            hosts_line(&addrs, &names),
            "100.64.0.10 a.example www.a.example"
        );
    }
}
