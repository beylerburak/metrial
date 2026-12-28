//! `metrial doctor`: does every name the server answers on get a certificate that covers it?
//! The served names are each domain, its `www.`, its extra host names, `webmail.<domain>` and
//! `mail.<domain>` (SNI for SMTP/IMAP) of mail domains; the certificates' names are read from the
//! stored chains themselves (through the helper), not from the panel's records.

use std::{collections::HashMap, net::IpAddr, time::Duration};

use sqlx::PgPool;

use crate::core::{
    network::PublicAddresses,
    setup::checks::{DnsState, dns_state},
};
use crate::hosting::{cloudflare::Ranges, doctor::Check, tls::name_covered, webmail_host};
use crate::privsep::Host;

/// What a name has to point at to count as served here.
pub(crate) struct Addresses {
    pub public: PublicAddresses,
    /// The interface addresses.
    pub mine: Vec<IpAddr>,
    pub cloudflare: Ranges,
}

/// Where a name's A/AAAA records lead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// This server (or it cannot be compared: no public address known).
    Here,
    /// Only Cloudflare's proxy addresses.
    Cloudflare,
    /// Other addresses.
    Elsewhere,
    /// No A/AAAA record.
    Missing,
}

pub(crate) fn reach(resolved: &[IpAddr], a: &Addresses) -> Reach {
    match dns_state(resolved, &a.public, &a.mine) {
        DnsState::Missing => Reach::Missing,
        DnsState::PointsHere | DnsState::Unknown => Reach::Here,
        DnsState::Elsewhere if resolved.iter().all(|ip| a.cloudflare.contains(*ip)) => {
            Reach::Cloudflare
        }
        DnsState::Elsewhere => Reach::Elsewhere,
    }
}

/// Whether a name without a covering certificate matters: someone reaches this server through
/// it (directly, or through Cloudflare's proxy for an HTTP name).
pub(crate) fn reaches_us(s: &Served, r: Reach) -> bool {
    match r {
        Reach::Here => true,
        Reach::Cloudflare => s.http,
        Reach::Elsewhere | Reach::Missing => false,
    }
}

/// Splits uncovered names into `(reachable, not pointing here)`.
pub(crate) fn classify(
    served: &[Served],
    uncovered: Vec<String>,
    reached: &HashMap<String, Reach>,
) -> (Vec<String>, Vec<String>) {
    uncovered.into_iter().partition(|n| {
        let r = reached.get(n).copied().unwrap_or(Reach::Here);
        served
            .iter()
            .find(|s| &s.name == n)
            .is_none_or(|s| reaches_us(s, r))
    })
}

async fn lookup(name: String) -> (String, Vec<IpAddr>) {
    let query = tokio::net::lookup_host((name.clone(), 443));
    let ips = match tokio::time::timeout(Duration::from_secs(5), query).await {
        Ok(Ok(addrs)) => addrs.map(|a| a.ip()).collect(),
        _ => Vec::new(),
    };
    (name, ips)
}

/// Resolves `names` concurrently and classifies them.
async fn reach_all(names: &[String], a: &Addresses) -> HashMap<String, Reach> {
    let mut set = tokio::task::JoinSet::new();
    for n in names {
        set.spawn(lookup(n.clone()));
    }
    let mut out = HashMap::new();
    while let Some(Ok((name, ips))) = set.join_next().await {
        out.insert(name, reach(&ips, a));
    }
    out
}

/// One served name and what serves it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Served {
    pub name: String,
    /// The certificate configured for the name must cover it (the domain itself on 443).
    pub required: bool,
    /// Names of the certificates that may serve it (the domain's, webmail's own, any for
    /// `mail.<domain>`).
    pub candidates: Vec<Vec<String>>,
    /// Served over HTTP (works through Cloudflare's proxy); `mail.<domain>` is not.
    pub http: bool,
}

/// `(mismatched, uncovered)`: names whose configured certificate does not cover them (served
/// with a wrong certificate), and names no certificate covers (plain HTTP only, or the server's
/// default certificate for `mail.<domain>`).
pub(crate) fn evaluate(served: &[Served]) -> (Vec<String>, Vec<String>) {
    let (mut wrong, mut uncovered) = (Vec::new(), Vec::new());
    for s in served {
        if s.candidates
            .iter()
            .any(|names| name_covered(names, &s.name))
        {
            continue;
        }
        if s.required {
            wrong.push(s.name.clone());
        } else {
            uncovered.push(s.name.clone());
        }
    }
    (wrong, uncovered)
}

fn shown(names: &[String]) -> String {
    let mut text = names
        .iter()
        .take(10)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > 10 {
        text.push_str(&format!(" (+{} more)", names.len() - 10));
    }
    text
}

/// The `tls.coverage` check. Uncovered names that do not point here (no A/AAAA, another
/// server, Cloudflare for a mail name) are only listed: nobody reaches the server through them.
pub async fn doctor_check(db: &PgPool, webmail: bool, host: &Host, addrs: &Addresses) -> Check {
    match served(db, webmail, host).await {
        Ok(served) => {
            let (wrong, uncovered) = evaluate(&served);
            let reached = reach_all(&uncovered, addrs).await;
            let (uncovered, ignored) = classify(&served, uncovered, &reached);
            let note = if ignored.is_empty() {
                String::new()
            } else {
                format!(
                    "; {} name(s) not pointing here (ignored): {}",
                    ignored.len(),
                    shown(&ignored)
                )
            };
            if !wrong.is_empty() {
                Check::fail(
                    "tls.coverage",
                    format!("certificates do not cover: {}", shown(&wrong)),
                    "upload or issue a certificate that names them (metrial ssl issue|upload <domain>)",
                )
                .key("tls.coverage.mismatch")
                .param("names", shown(&wrong))
            } else if !uncovered.is_empty() {
                Check::warn(
                    "tls.coverage",
                    format!(
                        "{} served name(s) without a covering certificate (plain HTTP, or the server's default certificate for mail.<domain>): {}{note}",
                        uncovered.len(),
                        shown(&uncovered)
                    ),
                    "metrial ssl issue <domain> once the names point here; webmail.<domain>: metrial mail webmail-cert <domain> --issue",
                )
                .key("tls.coverage.uncovered")
                .param("count", uncovered.len())
                .param("names", shown(&uncovered))
                .param("ignored_count", ignored.len())
                .param("ignored", shown(&ignored))
            } else {
                let count = served.len() - ignored.len();
                Check::pass(
                    "tls.coverage",
                    format!("{count} served name(s) covered by their certificates{note}"),
                )
                .key("tls.coverage.ok")
                .param("count", count)
                .param("ignored_count", ignored.len())
                .param("ignored", shown(&ignored))
            }
        }
        Err(e) => Check::warn(
            "tls.coverage",
            format!("cannot check certificate coverage: {e}"),
            "start the panel once to migrate the database",
        )
        .key("tls.coverage.unknown")
        .param("error", e),
    }
}

type CertRow = (i64, String, bool, Vec<String>, Vec<String>, Option<String>);

async fn served(db: &PgPool, webmail: bool, host: &Host) -> Result<Vec<Served>, String> {
    let err = |e: sqlx::Error| e.to_string();
    // Every served domain with its certificate's recorded names and chain.
    let rows: Vec<CertRow> = sqlx::query_as(concat!(
        "SELECT d.id, d.name, d.www AND d.redirect_url IS NULL, d.hosts, COALESCE(c.names, '{}'),
                    c.fullchain_path
             FROM domains d LEFT JOIN certificates c ON c.domain_id = d.id WHERE ",
        crate::is_public_sql!("d.name"),
        " ORDER BY d.name"
    ))
    .fetch_all(db)
    .await
    .map_err(err)?;
    let own: Vec<(i64, Vec<String>, String)> = sqlx::query_as(
        "SELECT domain_id, names, fullchain_path FROM webmail_certificates
         WHERE fullchain_path IS NOT NULL",
    )
    .fetch_all(db)
    .await
    .map_err(err)?;
    let mail: Vec<(i64, bool)> = sqlx::query_as(
        "SELECT d.id, NOT EXISTS (SELECT 1 FROM domains t WHERE t.name = 'webmail.' || d.name)
                AND d.redirect_url IS NULL
         FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE md.enabled AND d.kind = ANY($1)",
    )
    .bind(crate::core::mail::MAIL_KINDS.map(String::from).to_vec())
    .fetch_all(db)
    .await
    .map_err(err)?;
    // The certificates' real names, from the stored chains (the record's when unreadable).
    let paths: Vec<std::path::PathBuf> = rows
        .iter()
        .filter_map(|r| r.5.clone())
        .chain(own.iter().map(|o| o.2.clone()))
        .map(Into::into)
        .collect();
    let h = host.clone();
    let real = tokio::task::spawn_blocking(move || h.tls_names(&paths))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mut real = real.into_iter();
    let mut certs: Vec<(i64, Vec<String>)> = Vec::new();
    for r in rows.iter().filter(|r| r.5.is_some()) {
        let names = real.next().flatten().unwrap_or_else(|| r.4.clone());
        certs.push((r.0, names));
    }
    let mut own_certs: Vec<(i64, Vec<String>)> = Vec::new();
    for o in &own {
        own_certs.push((o.0, real.next().flatten().unwrap_or_else(|| o.1.clone())));
    }
    let cert_of = |id: i64| certs.iter().find(|c| c.0 == id).map(|c| c.1.clone());
    let mut out = Vec::new();
    for (id, name, www, hosts, _, _) in &rows {
        let Some(names) = cert_of(*id) else {
            continue;
        };
        out.push(Served {
            name: name.clone(),
            required: true,
            candidates: vec![names.clone()],
            http: true,
        });
        let mut extra: Vec<String> = hosts.clone();
        if *www {
            extra.insert(0, format!("www.{name}"));
        }
        for n in extra {
            out.push(Served {
                name: n,
                required: false,
                candidates: vec![names.clone()],
                http: true,
            });
        }
    }
    let all: Vec<Vec<String>> = certs
        .iter()
        .chain(own_certs.iter())
        .map(|c| c.1.clone())
        .collect();
    for (id, webmail_served) in mail {
        let Some((_, name, ..)) = rows.iter().find(|r| r.0 == id) else {
            continue;
        };
        if webmail && webmail_served {
            let mut candidates: Vec<Vec<String>> = cert_of(id).into_iter().collect();
            candidates.extend(own_certs.iter().filter(|c| c.0 == id).map(|c| c.1.clone()));
            out.push(Served {
                name: webmail_host(name),
                required: false,
                candidates,
                http: true,
            });
        }
        out.push(Served {
            name: format!("mail.{name}"),
            required: false,
            candidates: all.clone(),
            http: false,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn uncovered_and_mismatched_names_are_found() {
        let custom = names(&["a.test", "www.a.test"]);
        let served = vec![
            Served {
                name: "a.test".into(),
                required: true,
                candidates: vec![custom.clone()],
                http: true,
            },
            Served {
                name: "www.a.test".into(),
                required: false,
                candidates: vec![custom.clone()],
                http: true,
            },
            Served {
                name: "webmail.a.test".into(),
                required: false,
                candidates: vec![custom.clone()],
                http: true,
            },
            Served {
                name: "webmail.b.test".into(),
                required: false,
                candidates: vec![names(&["*.b.test", "b.test"])],
                http: true,
            },
            Served {
                name: "c.test".into(),
                required: true,
                candidates: vec![names(&["d.test"])],
                http: true,
            },
        ];
        let (wrong, uncovered) = evaluate(&served);
        assert_eq!(wrong, ["c.test"]);
        assert_eq!(uncovered, ["webmail.a.test"]);
    }

    #[test]
    fn names_that_do_not_point_here_are_only_listed() {
        use crate::core::network::Source;
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let a = Addresses {
            public: PublicAddresses {
                ipv4: Some("5.6.7.8".parse().unwrap()),
                ipv6: None,
                ipv4_source: Source::Setting,
                ipv6_source: Source::Unset,
            },
            mine: vec![ip("10.0.0.2")],
            cloudflare: Ranges {
                v4: vec!["104.16.0.0/13".into()],
                v6: Vec::new(),
            },
        };
        assert_eq!(reach(&[], &a), Reach::Missing);
        assert_eq!(reach(&[ip("5.6.7.8")], &a), Reach::Here);
        assert_eq!(reach(&[ip("10.0.0.2")], &a), Reach::Here);
        assert_eq!(reach(&[ip("104.16.1.1")], &a), Reach::Cloudflare);
        assert_eq!(reach(&[ip("1.2.3.4")], &a), Reach::Elsewhere);
        let served = |name: &str, http: bool| Served {
            name: name.into(),
            required: false,
            candidates: Vec::new(),
            http,
        };
        let all = vec![
            served("webmail.a.test", true),
            served("webmail.b.test", true),
            served("mail.a.test", false),
            served("mail.b.test", false),
            served("mail.c.test", false),
            served("www.d.test", true),
        ];
        let reached: HashMap<String, Reach> = [
            ("webmail.a.test", Reach::Cloudflare),
            ("webmail.b.test", Reach::Missing),
            ("mail.a.test", Reach::Cloudflare),
            ("mail.b.test", Reach::Here),
            ("mail.c.test", Reach::Missing),
            ("www.d.test", Reach::Elsewhere),
        ]
        .into_iter()
        .map(|(n, r)| (n.to_string(), r))
        .collect();
        let names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        let (shown, ignored) = classify(&all, names, &reached);
        assert_eq!(shown, ["webmail.a.test", "mail.b.test"]);
        assert_eq!(
            ignored,
            ["webmail.b.test", "mail.a.test", "mail.c.test", "www.d.test"]
        );
    }
}
