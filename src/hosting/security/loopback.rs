//! Loopback isolation: a tenant's code must not reach another tenant's app ports on
//! `127.0.0.1`/`::1`. The panel hands out every app, process and stack route port from its pool
//! (`hosting::runtime::port`); this renders the nft table `inet metrial_loopback` that lets a new
//! TCP connection to such a port through the loopback interface only when the connecting socket
//! belongs to the port's subscription user, root, nginx's worker user or the panel's user, and
//! answers every other one with a TCP reset. Nothing else on loopback is touched: ports the panel
//! did not assign (databases, Redis, Dovecot, ...) are not in the table.
//!
//! The other direction is judged as well: an app port is free while its app restarts, and another
//! customer's process could bind it and receive that site's visitors. Packets that leave an
//! assigned port from a customer's socket pass only when the customer owns the port.
//!
//! Locally generated packets traverse the `output` hook, so the match is on the sender's socket
//! (`meta skuid`). Containers need no extra entry: rootless Podman's port forwarder and its
//! outbound network helper (pasta, slirp4netns) run as the subscription user in the host's
//! network namespace, and processes inside a container live in their own namespace, which this
//! table does not see.
//!
//! The app ports of private domains (docs/private-domains.md) are also closed to every
//! interface but loopback: an app may listen on all addresses whatever `HOST` says, and would
//! then be reachable past nginx. This part stays when the isolation is switched off.
//!
//! Only this table is ever replaced (`add table` + `delete table` + the new table in one `nft -f`
//! transaction, atomic); the firewall's `inet metrial` and every other table stay as they are.
//! Only the root helper loads it; development renders and loads nothing.

use super::{atomic, invalid, lock, nft};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    ops::RangeInclusive,
    path::Path,
    process::Command,
};

/// The nft table this module owns (family `inet`).
pub const TABLE: &str = "metrial_loopback";

/// Most ports one request may list (the default pool has 10 000).
pub const MAX_PORTS: usize = 65_536;

/// Elements per `add element` line, so a large pool does not become one huge line.
const CHUNK: usize = 256;

/// The status file the helper writes after every attempt (in the firewall's state folder).
const STATUS_FILE: &str = "loopback.json";
/// The last loaded script, for the next boot ([`super::ports::restore`]).
pub(super) const SAVED: &str = "loopback.nft";

/// Drops the table (and only it): `add` first, so `delete` never fails on a missing table.
pub const REMOVE: &str = "add table inet metrial_loopback\ndelete table inet metrial_loopback\n";

/// One assigned port and the subscription user that owns it, as the panel sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortOwner {
    pub port: u16,
    /// The subscription's Linux user (`m<id>`); the helper resolves the uid itself.
    pub user: String,
    /// The port serves a private domain: nothing but loopback may reach it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

/// The outcome of the last attempt, kept for `doctor`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// `false`: switched off with the setting `loopback_isolation`.
    pub enabled: bool,
    /// Guarded ports.
    pub ports: usize,
    /// Guarded ports whose owner account no longer exists (only the shared users get through).
    pub unowned: usize,
    /// Why the table could not be loaded; the previous table (if any) stays in force.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Boundary checks of a request: bounded, every port in the app pool (`range`), every user a
/// subscription user name, and one owner per port.
pub fn check(owners: &[PortOwner], range: &RangeInclusive<u16>) -> io::Result<()> {
    if owners.len() > MAX_PORTS {
        return Err(invalid("too many loopback ports"));
    }
    let mut seen: BTreeMap<u16, &str> = BTreeMap::new();
    for o in owners {
        if o.port == 0 || !range.contains(&o.port) {
            return Err(invalid(&format!(
                "port {} is not in the app port range",
                o.port
            )));
        }
        if !crate::privsep::account::customer_name(&o.user) {
            return Err(invalid(&format!("{:?} is not a project user", o.user)));
        }
        match seen.insert(o.port, &o.user) {
            Some(prev) if prev != o.user => {
                return Err(invalid(&format!(
                    "port {} has two owners ({prev}, {})",
                    o.port, o.user
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The users every guarded port lets through besides its owner. Root (uid 0) is always added
/// by [`render`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared {
    /// nginx's worker user(s): nginx proxies every request to the apps. Must never be missing,
    /// or sites stop answering.
    pub web: Vec<u32>,
    /// The panel's own user (`metrial`): health and uptime checks.
    pub panel: u32,
}

/// The complete script for `guards` (port -> owner uid; `None` when the owner's account is
/// gone). Pure: the same input always gives the same text.
pub fn render(
    guards: &BTreeMap<u16, Option<u32>>,
    shared: &Shared,
    customers: &super::ports::Customers,
) -> io::Result<String> {
    if shared.web.is_empty() {
        return Err(invalid("nginx's worker user is unknown"));
    }
    let mut always = vec![0, shared.panel];
    always.extend(&shared.web);
    always.sort_unstable();
    always.dedup();
    let always = always
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = String::from(REMOVE);
    out.push_str(&format!(
        "add table inet {TABLE}
add set inet {TABLE} ports {{ type inet_service; }}
add set inet {TABLE} owners {{ type uid . inet_service; }}
add chain inet {TABLE} output {{ type filter hook output priority 0; policy accept; }}
add chain inet {TABLE} guard
add rule inet {TABLE} output oifname \"lo\" tcp flags & (syn | ack) == syn tcp dport @ports jump guard
add rule inet {TABLE} guard meta skuid {{ {always} }} accept
add rule inet {TABLE} guard meta skuid . tcp dport @owners accept
add rule inet {TABLE} guard reject with tcp reset
{}add rule inet {TABLE} output tcp sport @ports meta skuid . tcp sport @owners accept
add rule inet {TABLE} output tcp sport @ports meta skuid @customers counter drop
",
        super::ports::customer_set(TABLE, customers)
    ));
    let ports: Vec<String> = guards.keys().map(u16::to_string).collect();
    for chunk in ports.chunks(CHUNK) {
        out.push_str(&format!(
            "add element inet {TABLE} ports {{ {} }}\n",
            chunk.join(", ")
        ));
    }
    let owners: Vec<String> = guards
        .iter()
        .filter_map(|(port, uid)| uid.map(|uid| format!("{uid} . {port}")))
        .collect();
    for chunk in owners.chunks(CHUNK) {
        out.push_str(&format!(
            "add element inet {TABLE} owners {{ {} }}\n",
            chunk.join(", ")
        ));
    }
    Ok(out)
}

/// What reaches the server from the network and must not: new connections to `ports` (the app
/// ports of private domains) from anywhere but loopback, and, with `tailnet` (a private domain
/// exists), web connections to a Tailscale address that did not arrive on the interface holding
/// it. Linux accepts an address on any interface, so a neighbour on the local network that routes
/// it to the server would otherwise be shown a private site's certificate before nginx refuses the
/// request. Both answer like a closed port. Empty without either, so a server without private
/// domains loads what it always did. Local connections to the server's own addresses pass through
/// loopback and are judged above.
pub fn closed_to_network(ports: &BTreeSet<u16>, tailnet: bool) -> String {
    if ports.is_empty() && !tailnet {
        return String::new();
    }
    let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
    let mut out = format!(
        "add table inet {TABLE}
add chain inet {TABLE} outside {{ type filter hook input priority 0; policy accept; }}
"
    );
    for chunk in ports.chunks(CHUNK) {
        out.push_str(&format!(
            "add rule inet {TABLE} outside iifname != \"lo\" tcp flags & (syn | ack) == syn tcp dport {{ {} }} reject with tcp reset
",
            chunk.join(", ")
        ));
    }
    if tailnet {
        // `fib daddr . iif type local`: the address is one of the arriving interface's own.
        for range in ["ip daddr 100.64.0.0/10", "ip6 daddr fd7a:115c:a1e0::/48"] {
            out.push_str(&format!(
                "add rule inet {TABLE} outside iifname != \"lo\" {range} tcp dport {{ 80, 443 }} fib daddr . iif type != local reject with tcp reset
"
            ));
        }
    }
    out
}

/// The `user` of `/etc/nginx/nginx.conf` (its first top-level `user` directive), when it names
/// a plain account. `scripts/install.sh` sets `www-data`; a host that kept `nginx` still works.
pub fn nginx_conf_user(conf: &str) -> Option<String> {
    conf.lines()
        .map(|l| l.split('#').next().unwrap_or_default().trim())
        .find_map(|l| {
            let rest = l.strip_prefix("user")?;
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let name = rest
                .trim()
                .trim_end_matches(';')
                .split_whitespace()
                .next()?;
            (!name.is_empty()
                && name.len() <= 32
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
            .then(|| name.to_string())
        })
}

/// nginx's worker uids on this host: `www-data` and the user `nginx.conf` names (root never).
pub fn web_uids() -> Vec<u32> {
    let mut names = vec![crate::hosting::system::WEB_GROUP.to_string()];
    if let Some(user) = fs::read_to_string("/etc/nginx/nginx.conf")
        .ok()
        .as_deref()
        .and_then(nginx_conf_user)
    {
        names.push(user);
    }
    let mut uids: Vec<u32> = names
        .iter()
        .filter_map(|n| super::system_uid(n))
        .filter(|uid| *uid != 0)
        .collect();
    uids.sort_unstable();
    uids.dedup();
    uids
}

/// Loads `script` (system mode) and records `status` (with the error, if loading failed).
/// Under the firewall's state lock, like every other change of nft by the helper.
pub fn load(
    dir: &Path,
    system: bool,
    script: io::Result<String>,
    mut status: Status,
) -> io::Result<()> {
    let _guard = lock(dir)?;
    let result = script.and_then(|s| {
        if system {
            nft(&s)?;
        }
        atomic(dir, SAVED, &s)
    });
    if let Err(e) = &result {
        status.error = Some(e.to_string().trim().to_string());
    }
    atomic(
        dir,
        STATUS_FILE,
        &serde_json::to_string(&status).map_err(io::Error::other)?,
    )?;
    result
}

/// The last recorded attempt, if any.
pub fn status(dir: &Path) -> Option<Status> {
    serde_json::from_slice(&fs::read(dir.join(STATUS_FILE)).ok()?).ok()
}

/// The table is in the kernel.
pub fn loaded() -> bool {
    Command::new("nft")
        .args(["list", "chain", "inet", TABLE, "guard"])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(port: u16, user: &str) -> PortOwner {
        PortOwner {
            port,
            user: user.into(),
            private: false,
        }
    }

    fn shared() -> Shared {
        Shared {
            web: vec![33],
            panel: 998,
        }
    }

    fn customers() -> crate::hosting::security::ports::Customers {
        [(1001, 1002)].into()
    }

    const RANGE: RangeInclusive<u16> = 20000..=29999;

    #[test]
    fn renders_the_exact_ruleset() {
        let guards = BTreeMap::from([(20001, Some(1001)), (20002, Some(1002)), (20003, None)]);
        assert_eq!(
            render(&guards, &shared(), &customers()).unwrap(),
            "add table inet metrial_loopback
delete table inet metrial_loopback
add table inet metrial_loopback
add set inet metrial_loopback ports { type inet_service; }
add set inet metrial_loopback owners { type uid . inet_service; }
add chain inet metrial_loopback output { type filter hook output priority 0; policy accept; }
add chain inet metrial_loopback guard
add rule inet metrial_loopback output oifname \"lo\" tcp flags & (syn | ack) == syn tcp dport @ports jump guard
add rule inet metrial_loopback guard meta skuid { 0, 33, 998 } accept
add rule inet metrial_loopback guard meta skuid . tcp dport @owners accept
add rule inet metrial_loopback guard reject with tcp reset
add set inet metrial_loopback customers { type uid; flags interval; auto-merge; }
add element inet metrial_loopback customers { 1001-1002 }
add rule inet metrial_loopback output tcp sport @ports meta skuid . tcp sport @owners accept
add rule inet metrial_loopback output tcp sport @ports meta skuid @customers counter drop
add element inet metrial_loopback ports { 20001, 20002, 20003 }
add element inet metrial_loopback owners { 1001 . 20001, 1002 . 20002 }
"
        );
    }

    #[test]
    fn nginx_root_and_the_panel_always_pass_before_the_reset() {
        let s = render(
            &BTreeMap::from([(20001, Some(1001))]),
            &shared(),
            &customers(),
        )
        .unwrap();
        let allow = s.find("meta skuid { 0, 33, 998 } accept").unwrap();
        let owners = s.find("@owners accept").unwrap();
        let reset = s.find("reject with tcp reset").unwrap();
        assert!(allow < reset && owners < reset);
        // nginx's uid is mandatory: without it every proxied request would be reset.
        let none = Shared {
            web: vec![],
            panel: 998,
        };
        assert!(render(&BTreeMap::new(), &none, &customers()).is_err());
        // Two web users (www-data and nginx.conf's user), deduplicated with root and the panel.
        let two = Shared {
            web: vec![101, 33, 0],
            panel: 33,
        };
        assert!(
            render(&BTreeMap::new(), &two, &customers())
                .unwrap()
                .contains("meta skuid { 0, 33, 101 } accept")
        );
    }

    #[test]
    fn only_new_tcp_connections_through_loopback_to_listed_ports_are_judged() {
        let s = render(
            &BTreeMap::from([(20001, Some(1001))]),
            &shared(),
            &customers(),
        )
        .unwrap();
        let jump: Vec<&str> = s.lines().filter(|l| l.contains("jump guard")).collect();
        assert_eq!(jump.len(), 1);
        for part in [
            "oifname \"lo\"",
            "tcp flags & (syn | ack) == syn",
            "tcp dport @ports",
        ] {
            assert!(jump[0].contains(part), "{part}");
        }
        // The base chain accepts by default: anything not jumped to the guard passes.
        assert!(s.contains("hook output priority 0; policy accept;"));
        // The only drop: answers from an assigned port by a customer who does not own it.
        let drops: Vec<&str> = s.lines().filter(|l| l.contains("drop")).collect();
        assert_eq!(drops.len(), 1);
        assert!(drops[0].contains("tcp sport @ports meta skuid @customers"));
        assert!(s.find("tcp sport @owners accept").unwrap() < s.find("counter drop").unwrap());
    }

    #[test]
    fn only_our_table_is_replaced() {
        let s = render(
            &BTreeMap::from([(20001, Some(1001))]),
            &shared(),
            &customers(),
        )
        .unwrap();
        assert!(!s.contains("flush ruleset"));
        assert!(s.starts_with(REMOVE));
        // Every command names our table: `<verb> <object> inet metrial_loopback ...`.
        for line in s.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(words[2..4], ["inet", "metrial_loopback"], "{line}");
        }
        assert_eq!(s.matches("delete").count(), 1);
        assert_eq!(s.matches("flush").count(), 0);
    }

    #[test]
    fn private_ports_are_closed_to_the_network() {
        assert_eq!(closed_to_network(&BTreeSet::new(), false), "");
        // A private static site has no port, and its address is guarded all the same.
        assert_eq!(
            closed_to_network(&BTreeSet::new(), true),
            "add table inet metrial_loopback
add chain inet metrial_loopback outside { type filter hook input priority 0; policy accept; }
add rule inet metrial_loopback outside iifname != \"lo\" ip daddr 100.64.0.0/10 tcp dport { 80, 443 } fib daddr . iif type != local reject with tcp reset
add rule inet metrial_loopback outside iifname != \"lo\" ip6 daddr fd7a:115c:a1e0::/48 tcp dport { 80, 443 } fib daddr . iif type != local reject with tcp reset
"
        );
        assert_eq!(
            closed_to_network(&BTreeSet::from([20001, 20002]), false),
            "add table inet metrial_loopback
add chain inet metrial_loopback outside { type filter hook input priority 0; policy accept; }
add rule inet metrial_loopback outside iifname != \"lo\" tcp flags & (syn | ack) == syn tcp dport { 20001, 20002 } reject with tcp reset
"
        );
        // An ordinary request carries no new field.
        assert_eq!(
            serde_json::to_string(&owner(20001, "m1")).unwrap(),
            r#"{"port":20001,"user":"m1"}"#
        );
    }

    #[test]
    fn empty_and_large_lists() {
        let s = render(&BTreeMap::new(), &shared(), &customers()).unwrap();
        assert!(!s.contains("add element inet metrial_loopback ports"));
        assert!(!s.contains("add element inet metrial_loopback owners"));
        let guards: BTreeMap<u16, Option<u32>> = (20000..20600)
            .map(|p| (p, Some(1000 + u32::from(p) % 7)))
            .collect();
        let s = render(&guards, &shared(), &customers()).unwrap();
        assert_eq!(
            s.matches("add element inet metrial_loopback ports").count(),
            3
        );
        assert_eq!(
            s.matches("add element inet metrial_loopback owners")
                .count(),
            3
        );
        let pairs: usize = s
            .lines()
            .filter(|l| l.starts_with("add element inet metrial_loopback owners"))
            .map(|l| l.matches(" . ").count())
            .sum();
        assert_eq!(pairs, 600);
    }

    #[test]
    fn requests_are_checked() {
        assert!(check(&[], &RANGE).is_ok());
        assert!(
            check(
                &[owner(20001, "m1"), owner(20002, "m1"), owner(20001, "m1")],
                &RANGE
            )
            .is_ok()
        );
        for bad in [
            vec![owner(0, "m1")],
            vec![owner(80, "m1")],
            vec![owner(5432, "m1")],
            vec![owner(30000, "m1")],
            vec![owner(20001, "root")],
            vec![owner(20001, "www-data")],
            vec![owner(20001, "m0")],
            vec![owner(20001, "m1 . 20002")],
            vec![owner(20001, "m1; flush ruleset")],
            vec![owner(20001, "")],
            vec![owner(20001, "m1"), owner(20001, "m2")],
        ] {
            assert!(check(&bad, &RANGE).is_err(), "{bad:?}");
        }
        let many: Vec<PortOwner> = (0..=MAX_PORTS).map(|_| owner(20001, "m1")).collect();
        assert!(check(&many, &RANGE).is_err());
    }

    #[test]
    fn nginx_user_from_its_config() {
        assert_eq!(
            nginx_conf_user("user www-data;\nworker_processes auto;\n").as_deref(),
            Some("www-data")
        );
        assert_eq!(
            nginx_conf_user("# user root;\n  user  nginx nginx;\n").as_deref(),
            Some("nginx")
        );
        assert_eq!(nginx_conf_user("worker_processes auto;\n"), None);
        assert_eq!(nginx_conf_user("user_agent x;\n"), None);
        assert_eq!(nginx_conf_user("user $(id);\n"), None);
    }

    #[test]
    fn load_records_the_outcome() {
        let tmp = tempfile::tempdir().unwrap();
        let ok = Status {
            enabled: true,
            ports: 2,
            unowned: 0,
            error: None,
        };
        load(tmp.path(), false, Ok("x".into()), ok.clone()).unwrap();
        assert_eq!(status(tmp.path()), Some(ok.clone()));
        assert!(
            load(
                tmp.path(),
                false,
                Err(io::Error::other("no www-data\n")),
                ok
            )
            .is_err()
        );
        let failed = status(tmp.path()).unwrap();
        assert_eq!(failed.error.as_deref(), Some("no www-data"));
    }
}
