//! DNS records a mail domain needs (MX, SPF, DKIM, DMARC, the mail host, RFC 6186 client
//! hints) and a live check of what is published.

use std::{io, net::IpAddr};

use futures_util::{StreamExt, stream};
use serde::Serialize;

use super::{
    dns_judge::{self, Lookups, Server, judge},
    get_domain,
    resolver::{self, Answer, Kind},
};
use crate::core::{Core, CoreError, CoreResult, domains::required_records, network};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MailRecord {
    /// Full host name, e.g. `_dmarc.example.com`.
    pub name: String,
    /// `MX`, `TXT`, `A`, `AAAA` or `SRV`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub value: String,
    /// `mx`, `host`, `webmail`, `spf`, `dkim`, `dmarc` or `client`.
    pub purpose: &'static str,
    /// Client hints and the webmail address are optional; mail works without them.
    pub optional: bool,
    /// What the value still needs, e.g. `mail_hostname`: the server has no fully qualified mail
    /// host name yet, so the MX target is unknown (`value` is empty; never `localhost`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<&'static str>,
}

/// Shown instead of a value while the mail host name is not set.
pub const SET_MAIL_HOSTNAME: &str = "set the mail hostname first (Tools & Settings > Mail server)";

#[derive(Debug, Clone, Serialize)]
pub struct MailRecordCheck {
    #[serde(flatten)]
    pub record: MailRecord,
    /// What the name has now (records of the same type; only `v=` records for SPF/DMARC).
    pub found: Vec<String>,
    /// `ok`, `mismatch`, `missing` or `error` (the lookup failed).
    pub status: &'static str,
    /// Why the record is not `ok` (expected vs found, short); for `ok` how it was accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MailDnsCheck {
    pub domain: String,
    /// `ok` when every required record is right, else `partial`, `mismatch` or `missing`.
    pub status: &'static str,
    pub records: Vec<MailRecordCheck>,
}

fn record(name: String, kind: &'static str, value: String, purpose: &'static str) -> MailRecord {
    MailRecord {
        name,
        kind,
        value,
        purpose,
        optional: matches!(purpose, "client" | "webmail"),
        missing: None,
    }
}

/// The records for `domain` served by mail host `host` (`None`: not known yet: the MX record
/// says so and the client hints are left out), DKIM key `dkim` (selector, public).
fn build(
    domain: &str,
    host: Option<&str>,
    dkim: Option<(&str, &str)>,
    addresses: &[(&'static str, String)],
    webmail: bool,
) -> Vec<MailRecord> {
    let mut out = vec![match host {
        Some(host) => record(domain.into(), "MX", format!("10 {host}"), "mx"),
        None => MailRecord {
            missing: Some("mail_hostname"),
            ..record(domain.into(), "MX", String::new(), "mx")
        },
    }];
    if let Some(host) = host.filter(|h| *h == format!("mail.{domain}")) {
        for (kind, ip) in addresses {
            out.push(record(host.into(), kind, ip.clone(), "host"));
        }
    }
    if webmail {
        for (kind, ip) in addresses {
            out.push(record(
                crate::hosting::webmail_host(domain),
                kind,
                ip.clone(),
                "webmail",
            ));
        }
    }
    let mut spf = String::from("v=spf1 mx");
    for (kind, ip) in addresses {
        spf.push_str(&format!(
            " {}:{ip}",
            if *kind == "A" { "ip4" } else { "ip6" }
        ));
    }
    spf.push_str(" ~all");
    out.push(record(domain.into(), "TXT", spf, "spf"));
    if let Some((selector, public)) = dkim {
        out.push(record(
            format!("{selector}._domainkey.{domain}"),
            "TXT",
            format!("v=DKIM1; k=rsa; p={public}"),
            "dkim",
        ));
    }
    out.push(record(
        format!("_dmarc.{domain}"),
        "TXT",
        "v=DMARC1; p=quarantine; adkim=r; aspf=r".into(),
        "dmarc",
    ));
    let services: &[(&str, u16)] = if host.is_some() {
        &[
            ("imaps", 993),
            ("submissions", 465),
            ("submission", 587),
            ("pop3s", 995),
        ]
    } else {
        &[]
    };
    for (service, port) in services {
        let host = host.unwrap_or_default();
        out.push(record(
            format!("_{service}._tcp.{domain}"),
            "SRV",
            format!("0 1 {port} {host}"),
            "client",
        ));
    }
    out
}

/// The records the customer must publish for the domain's mail.
pub async fn records(core: &Core, domain_id: i64) -> CoreResult<Vec<MailRecord>> {
    let d = get_domain(core, domain_id).await?;
    let mail = d
        .mail
        .ok_or_else(|| CoreError::conflict("mail is not enabled for this domain"))?;
    let public: Option<String> =
        sqlx::query_scalar("SELECT dkim_public FROM mail_domains WHERE domain_id = $1")
            .bind(domain_id)
            .fetch_one(&core.db)
            .await?;
    let public_addrs = network::public_addresses(core).await;
    let addresses: Vec<(&'static str, String)> = required_records(&d.name, false, &public_addrs)
        .into_iter()
        .map(|r| (r.kind, r.value))
        .collect();
    let dkim = mail.dkim_selector.as_deref().zip(public.as_deref());
    Ok(build(
        &d.name,
        mail.client.host.as_deref(),
        dkim,
        &addresses,
        mail.webmail.is_some(),
    ))
}

fn kind_of(r: &MailRecord) -> Kind {
    match r.kind {
        "MX" => Kind::Mx,
        "A" => Kind::A,
        "AAAA" => Kind::Aaaa,
        "SRV" => Kind::Srv,
        _ => Kind::Txt,
    }
}

fn overall(checks: &[MailRecordCheck]) -> &'static str {
    let required: Vec<&MailRecordCheck> = checks.iter().filter(|c| !c.record.optional).collect();
    let count = |s: &str| required.iter().filter(|c| c.status == s).count();
    match (count("ok"), count("mismatch"), required.len()) {
        (ok, _, n) if ok == n => "ok",
        (_, m, _) if m > 0 => "mismatch",
        (0, _, _) => "missing",
        _ => "partial",
    }
}

/// Resolves `name` (A and AAAA) into addresses; a failed lookup counts as none.
async fn addresses_of(name: String) -> (String, Vec<IpAddr>) {
    let ips = resolver::addresses(name.clone()).await;
    (name, ips)
}

/// What identifies this server: mail host name, `mail-host` aliases, public addresses.
async fn server_identity(core: &Core) -> Server {
    let (ips, host, aliases) = tokio::join!(
        network::ownership_addresses(core),
        network::mail_hostname(core),
        super::migration::list_hosts(core),
    );
    let aliases = aliases
        .unwrap_or_default()
        .into_iter()
        .map(|h| dns_judge::norm(&h.name))
        .collect();
    Server { aliases, host, ips }
}

/// Customer mail can go live only after public DNS connects the domain to this server.
pub(super) async fn require_mail_dns(core: &Core, domain: &str) -> CoreResult<()> {
    let server = server_identity(core).await;
    let look_up_mx =
        |name: String| async move { resolver::query(&name, Kind::Mx).await.unwrap_or_default() };
    if mail_dns_matches(domain, &server, resolver::addresses, look_up_mx).await {
        return Ok(());
    }
    Err(CoreError::invalid(format!(
        "To enable mail for {domain}, point its MX record to a mail host on this server, or point its A/AAAA record to this server's public IP."
    )))
}

async fn mail_dns_matches<Addresses, Mx>(
    domain: &str,
    server: &Server,
    addresses: impl Fn(String) -> Addresses,
    mx: impl FnOnce(String) -> Mx,
) -> bool
where
    Addresses: Future<Output = Vec<IpAddr>>,
    Mx: Future<Output = Vec<Answer>>,
{
    let (direct, mx) = tokio::join!(addresses(domain.into()), mx(domain.into()));
    let points_here = |addrs: Vec<IpAddr>| addrs.iter().any(|ip| server.ips.contains(ip));
    if points_here(direct) {
        return true;
    }
    let targets: Vec<_> = dns_judge::mx_targets(&mx)
        .filter(|h| crate::hosting::valid_domain(h))
        .collect();
    if targets
        .iter()
        .any(|h| server.host.as_ref() == Some(h) || server.aliases.contains(h))
    {
        return true;
    }
    stream::iter(targets)
        .map(addresses)
        .buffer_unordered(dns_judge::MAX_MX_TARGETS)
        .any(|addrs| std::future::ready(points_here(addrs)))
        .await
}

/// Runs the futures at once as tasks; results in order (a panicked task is dropped).
async fn join_all<F, T>(it: impl Iterator<Item = F>) -> Vec<T>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let tasks: Vec<_> = it.map(tokio::spawn).collect();
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        if let Ok(v) = t.await {
            out.push(v);
        }
    }
    out
}

/// The extra lookups the verdicts need: addresses of the MX targets and of the domain, the
/// SPF records of at most [`dns_judge::MAX_INCLUDES`] includes. All at once, each bounded by
/// the resolver's own timeout.
async fn extra_lookups(
    domain: &str,
    wanted: &[MailRecord],
    answers: &[io::Result<Vec<Answer>>],
) -> Lookups {
    let of = |purpose: &str| {
        wanted
            .iter()
            .zip(answers)
            .filter(|(r, _)| r.purpose == purpose)
            .filter_map(|(_, a)| a.as_ref().ok())
            .flatten()
            .cloned()
            .collect::<Vec<Answer>>()
    };
    let mx_targets: Vec<_> = dns_judge::mx_targets(&of("mx"))
        .take(dns_judge::MAX_MX_TARGETS)
        .collect();
    let mut names = vec![dns_judge::norm(domain)];
    names.extend(mx_targets.iter().cloned());
    let spf_names: Vec<String> = of("spf")
        .iter()
        .filter_map(|a| match a {
            Answer::Txt(t) if t.to_lowercase().starts_with("v=spf1") => Some(t.clone()),
            _ => None,
        })
        .take(1)
        .flat_map(|t| dns_judge::spf_includes(&t))
        .collect();
    let addrs = join_all(names.into_iter().map(addresses_of));
    let spfs = join_all(spf_names.into_iter().map(|n| async move {
        let txt = resolver::query(&n, Kind::Txt).await.unwrap_or_default();
        let records = txt
            .into_iter()
            .filter_map(|a| match a {
                Answer::Txt(t) if t.to_lowercase().starts_with("v=spf1") => Some(t),
                _ => None,
            })
            .collect::<Vec<_>>();
        (n, records)
    }));
    let (addrs, spfs) = tokio::join!(addrs, spfs);
    Lookups {
        addrs: addrs.into_iter().collect(),
        mx_targets,
        spf: spfs.into_iter().collect(),
    }
}

/// Looks the records up now and compares them with what the domain needs.
pub async fn check_dns(core: &Core, domain_id: i64) -> CoreResult<MailDnsCheck> {
    let domain = get_domain(core, domain_id).await?.name;
    let wanted = records(core, domain_id).await?;
    let records = check_records(core, &domain, wanted).await?;
    Ok(MailDnsCheck {
        domain,
        status: overall(&records),
        records,
    })
}

/// The records of the server's own mail name: SPF (`a` plus the public addresses, the name
/// usually has no MX) and its DKIM key.
pub(crate) fn host_records(
    host: &str,
    dkim: Option<(&str, &str)>,
    addresses: &[(&'static str, String)],
) -> Vec<MailRecord> {
    let mut spf = String::from("v=spf1 a");
    for (kind, ip) in addresses {
        spf.push_str(&format!(
            " {}:{ip}",
            if *kind == "A" { "ip4" } else { "ip6" }
        ));
    }
    spf.push_str(" ~all");
    let mut out = vec![record(host.into(), "TXT", spf, "spf")];
    if let Some((selector, public)) = dkim {
        out.push(record(
            format!("{selector}._domainkey.{host}"),
            "TXT",
            format!("v=DKIM1; k=rsa; p={public}"),
            "dkim",
        ));
    }
    out
}

/// Looks `wanted` (records of `domain`) up now and judges each one.
pub(crate) async fn check_records(
    core: &Core,
    domain: &str,
    wanted: Vec<MailRecord>,
) -> CoreResult<Vec<MailRecordCheck>> {
    // All lookups at once; each has its own timeout.
    let answers = join_all(wanted.iter().map(|r| {
        let (name, kind) = (r.name.clone(), kind_of(r));
        async move { resolver::query(&name, kind).await }
    }))
    .await;
    if answers.len() != wanted.len() {
        return Err(CoreError::Internal("dns lookup task failed".into()));
    }
    let server = server_identity(core).await;
    let lookups = extra_lookups(domain, &wanted, &answers).await;
    let records: Vec<MailRecordCheck> = wanted
        .into_iter()
        .zip(answers)
        .map(|(record, answers)| match answers {
            _ if record.missing.is_some() => MailRecordCheck {
                record,
                found: Vec::new(),
                status: "pending",
                detail: None,
            },
            Ok(a) => {
                let v = judge(&record, &a, &server, &lookups);
                MailRecordCheck {
                    record,
                    found: v.found,
                    status: v.status,
                    detail: v.detail,
                }
            }
            Err(e) => MailRecordCheck {
                record,
                found: vec![e.to_string()],
                status: "error",
                detail: Some(format!("The DNS lookup failed: {e}")),
            },
        })
        .collect();
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mail_enable_needs_a_local_address_or_local_mx() {
        let local = "2001:db8::7".parse::<IpAddr>().unwrap();
        let remote = "192.0.2.7".parse::<IpAddr>().unwrap();
        let cf = "104.21.5.6".parse::<IpAddr>().unwrap();
        let server = Server {
            ips: vec![local],
            host: Some("mail.server.test".into()),
            aliases: vec!["mail.alias.test".into()],
        };
        for (apex, mx_target, allowed) in [
            (vec![local], None, true),
            (vec![remote], Some("resolved.server.test"), true),
            (vec![], Some("MAIL.SERVER.TEST."), true),
            (vec![], Some("mail.alias.test"), true),
            (vec![remote], Some("remote.server.test"), false),
            (vec![cf], None, false),
            (vec![], Some(""), false),
            (vec![], None, false),
        ] {
            let addresses = |name: String| {
                std::future::ready(match name.as_str() {
                    "customer.test" => apex.clone(),
                    "resolved.server.test" => vec![local],
                    "remote.server.test" => vec![remote],
                    _ => Vec::new(),
                })
            };
            let mx = |name| async move {
                assert_eq!(name, "customer.test");
                mx_target
                    .map(|h| Answer::Mx(10, h.into()))
                    .into_iter()
                    .collect()
            };
            assert_eq!(
                mail_dns_matches("customer.test", &server, addresses, mx).await,
                allowed,
                "{apex:?} {mx_target:?}"
            );
        }
    }

    fn ips() -> Vec<(&'static str, String)> {
        vec![("A", "203.0.113.7".into()), ("AAAA", "2001:db8::7".into())]
    }

    #[test]
    fn host_name_records() {
        let r = host_records("panel.example.com", Some(("h1", "KEY")), &ips());
        assert_eq!(r[0].name, "panel.example.com");
        assert_eq!(r[0].value, "v=spf1 a ip4:203.0.113.7 ip6:2001:db8::7 ~all");
        assert_eq!(r[1].name, "h1._domainkey.panel.example.com");
        assert_eq!(r[1].value, "v=DKIM1; k=rsa; p=KEY");
        assert!(r.iter().all(|x| !x.optional));
        assert_eq!(host_records("panel.example.com", None, &[]).len(), 1);
    }

    #[test]
    fn builds_records() {
        let r = build(
            "a.test",
            Some("mail.a.test"),
            Some(("m1", "KEY")),
            &ips(),
            true,
        );
        let find = |p: &str| r.iter().filter(|x| x.purpose == p).collect::<Vec<_>>();
        assert_eq!(find("mx")[0].value, "10 mail.a.test");
        assert_eq!(find("host").len(), 2);
        let webmail = find("webmail");
        assert_eq!(webmail.len(), 2);
        assert_eq!(webmail[0].name, "webmail.a.test");
        assert!(webmail.iter().all(|w| w.optional));
        assert_eq!(
            find("spf")[0].value,
            "v=spf1 mx ip4:203.0.113.7 ip6:2001:db8::7 ~all"
        );
        assert_eq!(find("dkim")[0].name, "m1._domainkey.a.test");
        assert_eq!(find("dkim")[0].value, "v=DKIM1; k=rsa; p=KEY");
        assert_eq!(find("dmarc")[0].name, "_dmarc.a.test");
        assert_eq!(find("client").len(), 4);
        assert!(find("client").iter().all(|c| c.optional));
        // Server host name: no host records for mail.<domain>.
        let r = build("a.test", Some("srv.host.test"), None, &[], false);
        assert!(r.iter().all(|x| x.purpose != "host" && x.purpose != "dkim"));
        assert_eq!(r[1].value, "v=spf1 mx ~all");
    }

    #[test]
    fn judges_answers() {
        let r = build(
            "a.test",
            Some("mail.a.test"),
            Some(("m1", "KEY")),
            &ips(),
            false,
        );
        let by = |p: &str| r.iter().find(|x| x.purpose == p).unwrap().clone();
        let txt = |s: &str| Answer::Txt(s.into());
        let server = Server {
            aliases: vec![],
            host: Some("mail.a.test".into()),
            ips: vec!["203.0.113.7".parse().unwrap()],
        };
        let lookups = Lookups {
            mx_targets: vec!["mail.a.test".into()],
            ..Lookups::default()
        };
        let jd = |r: &MailRecord, a: &[Answer]| {
            let v = judge(r, a, &server, &lookups);
            (v.found, v.status)
        };
        assert_eq!(jd(&by("mx"), &[]).1, "missing");
        assert_eq!(
            jd(&by("mx"), &[Answer::Mx(5, "Mail.A.test.".into())]).1,
            "ok"
        );
        assert_eq!(
            jd(&by("mx"), &[Answer::Mx(5, "mx.other.test".into())]).1,
            "mismatch"
        );
        assert_eq!(
            jd(&by("spf"), &[txt("v=spf1 mx -all"), txt("google-site")]).1,
            "ok"
        );
        assert_eq!(
            jd(&by("spf"), &[txt("v=spf1 include:x.test ~all")]).1,
            "mismatch"
        );
        assert_eq!(
            jd(&by("spf"), &[txt("v=spf1 mx ~all"), txt("v=spf1 a ~all")]).1,
            "mismatch"
        );
        assert_eq!(jd(&by("spf"), &[txt("unrelated")]).1, "missing");
        assert_eq!(jd(&by("dkim"), &[txt("v=DKIM1; k=rsa; p=KEY")]).1, "ok");
        assert_eq!(jd(&by("dkim"), &[txt("v=DKIM1; p=OTHER")]).1, "mismatch");
        assert_eq!(jd(&by("dmarc"), &[txt("v=DMARC1; p=none")]).1, "ok");
        let srv = r.iter().find(|x| x.name.starts_with("_imaps")).unwrap();
        let ok = Answer::Srv {
            port: 993,
            target: "mail.a.test.".into(),
        };
        assert_eq!(jd(srv, &[ok]).1, "ok");
        let host = by("host");
        assert_eq!(
            jd(&host, &[Answer::Ip("203.0.113.7".parse().unwrap())]).1,
            "ok"
        );
    }

    #[test]
    fn unknown_mail_host_never_prints_localhost() {
        let r = build("a.test", None, None, &ips(), false);
        let mx = r.iter().find(|x| x.purpose == "mx").unwrap();
        assert_eq!(mx.value, "");
        assert_eq!(mx.missing, Some("mail_hostname"));
        assert!(
            r.iter()
                .all(|x| x.purpose != "client" && x.purpose != "host")
        );
        assert!(r.iter().all(|x| !x.value.contains("localhost")));
    }

    #[test]
    fn optional_records_do_not_count() {
        let r = build("a.test", Some("srv.test"), None, &[], false);
        let checks: Vec<MailRecordCheck> = r
            .into_iter()
            .map(|record| MailRecordCheck {
                status: if record.optional { "missing" } else { "ok" },
                found: vec![],
                detail: None,
                record,
            })
            .collect();
        assert_eq!(overall(&checks), "ok");
    }
}
