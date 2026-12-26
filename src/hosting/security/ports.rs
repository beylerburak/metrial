//! Customers' code must not stand in for the server's own services. The panel, the database UI
//! and the database servers listen on unprivileged loopback ports; while one of them restarts,
//! its port is free and any local process could bind it and receive what nginx, the panel or
//! other customers send there (passwords included). Linux has no owner for a port, so this module
//! judges the answer: the nft table `inet metrial_ports` drops every TCP packet that leaves one
//! of these ports from a socket opened by a customer's user (or one of the subordinate uids of
//! their containers). A connection to an impostor is never established.
//!
//! The same user list guards the app ports ([`super::loopback`]). The table is rendered and
//! loaded by the root helper when it starts, before the panel does, and with every loopback
//! sync; its last script is saved and loaded at boot before any customer's app runs.
//!
//! A port held by an impostor would still keep the panel from starting: [`evict`] ends every
//! process of the customer holding it.

use super::{atomic, invalid, lock, nft};
use crate::privsep::account::customer_name;
use std::{collections::BTreeSet, fs, io, net::IpAddr, path::Path, process::Command};

/// The nft table this module owns (family `inet`).
pub const TABLE: &str = "metrial_ports";
/// The last loaded script, for the next boot (in the firewall's root-only state folder).
const SAVED: &str = "ports.nft";
/// pgweb's socket and its on-demand backend (`scripts/pgweb-setup.sh`).
const PGWEB: [u16; 2] = [8097, 8098];
const CHUNK: usize = 256;

/// Uids that belong to customers, as inclusive ranges.
pub type Customers = BTreeSet<(u32, u32)>;

/// The customers in `passwd` and the subordinate uids `subuid` gives them. A process in a user
/// namespace opens its sockets as one of those.
pub fn customers_in(passwd: &str, subuid: &str) -> Customers {
    let mut names = BTreeSet::new();
    let mut out = Customers::new();
    for l in passwd.lines() {
        let mut f = l.split(':');
        let (Some(name), Some(uid)) = (f.next(), f.nth(1).and_then(|u| u.parse::<u32>().ok()))
        else {
            continue;
        };
        if customer_name(name) && uid >= 1000 {
            names.insert(name.to_string());
            names.insert(uid.to_string());
            out.insert((uid, uid));
        }
    }
    for l in subuid.lines() {
        let f: Vec<&str> = l.trim().split(':').collect();
        let [who, start, count] = f[..] else { continue };
        let (Ok(start), Ok(count)) = (start.parse::<u32>(), count.parse::<u32>()) else {
            continue;
        };
        if names.contains(who) && start >= 1000 && count > 0 {
            out.insert((start, start.saturating_add(count - 1)));
        }
    }
    out
}

/// This server's customers.
pub fn customers() -> io::Result<Customers> {
    let passwd = fs::read_to_string("/etc/passwd")?;
    let subuid = match fs::read_to_string("/etc/subuid") {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    Ok(customers_in(&passwd, &subuid))
}

/// The set of customer uids as nft commands for `table`.
pub(super) fn customer_set(table: &str, customers: &Customers) -> String {
    let mut out =
        format!("add set inet {table} customers {{ type uid; flags interval; auto-merge; }}\n");
    let ranges: Vec<String> = customers
        .iter()
        .map(|(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            }
        })
        .collect();
    for chunk in ranges.chunks(CHUNK) {
        out.push_str(&format!(
            "add element inet {table} customers {{ {} }}\n",
            chunk.join(", ")
        ));
    }
    out
}

/// The local port of a database URL; `None` when it is unset or on another machine (a customer
/// may then run their own server on the default port).
fn local_port(url: Option<&str>, default: u16) -> Option<u16> {
    let url = reqwest::Url::parse(url?.trim()).ok()?;
    let local = match url.host_str() {
        None | Some("" | "localhost") => true,
        Some(h) if h.starts_with("%2F") || h.starts_with("%2f") => true,
        Some(h) => h
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
    };
    local.then(|| url.port().unwrap_or(default))
}

/// The ports of the server's own services, from the panel's settings.
pub fn from_env() -> BTreeSet<u16> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let mut ports = BTreeSet::from(PGWEB);
    ports.insert(crate::hosting::panel::bind_port());
    ports.extend(local_port(var("METRIAL_MYSQL_ADMIN_URL").as_deref(), 3306));
    ports.extend(local_port(var("METRIAL_PG_ADMIN_URL").as_deref(), 5432));
    ports.extend(local_port(var("DATABASE_URL").as_deref(), 5432));
    // An app port has an owner already; the loopback table judges it.
    let pool = crate::hosting::runtime::range_from_env();
    ports.retain(|p| !pool.contains(p));
    ports
}

/// The complete script. Pure.
pub fn render(ports: &BTreeSet<u16>, customers: &Customers) -> io::Result<String> {
    if ports.is_empty() || ports.contains(&0) {
        return Err(invalid("no service ports to guard"));
    }
    let list = ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        "add table inet {TABLE}
delete table inet {TABLE}
add table inet {TABLE}
add set inet {TABLE} ports {{ type inet_service; }}
add element inet {TABLE} ports {{ {list} }}
{}add chain inet {TABLE} output {{ type filter hook output priority 0; policy accept; }}
add rule inet {TABLE} output tcp sport @ports meta skuid @customers counter drop
",
        customer_set(TABLE, customers)
    ))
}

/// Renders the table for this server, loads it and saves it for the next boot (system mode only).
pub fn load(dir: &Path) -> io::Result<()> {
    let script = render(&from_env(), &customers()?)?;
    let _guard = lock(dir)?;
    nft(&script)?;
    atomic(dir, SAVED, &script)
}

/// Loads the scripts saved before the reboot: this table and the app ports' one.
pub fn restore(dir: &Path) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let _guard = lock(dir)?;
    let mut result = Ok(());
    for name in [SAVED, super::loopback::SAVED] {
        let loaded = match fs::read_to_string(dir.join(name)) {
            Ok(script) => nft(&script),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        result = result.and(loaded);
    }
    result
}

/// The table is in the kernel.
pub fn loaded() -> bool {
    Command::new("nft")
        .args(["list", "chain", "inet", TABLE, "output"])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The uids of the sockets listening on `port` in a `/proc/net/tcp` or `tcp6` table.
fn listeners(table: &str, port: u16) -> BTreeSet<u32> {
    const LISTEN: &str = "0A";
    table
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (_, local) = f.get(1)?.rsplit_once(':')?;
            (u16::from_str_radix(local, 16).ok()? == port && *f.get(3)? == LISTEN)
                .then(|| f.get(7)?.parse().ok())?
        })
        .collect()
}

/// The customer accounts that hold `port`, from the socket tables.
fn holders(passwd: &str, subuid: &str, tables: &[String], port: u16) -> BTreeSet<String> {
    let uids: BTreeSet<u32> = tables.iter().flat_map(|t| listeners(t, port)).collect();
    passwd
        .lines()
        .filter(|l| {
            let own = customers_in(l, subuid);
            uids.iter()
                .any(|u| own.iter().any(|(a, b)| (a..=b).contains(&u)))
        })
        .filter_map(|l| l.split(':').next().map(str::to_string))
        .collect()
}

/// Ends every process of customers listening on the panel's own port, so that the panel can
/// start. Returns the accounts.
pub fn evict() -> io::Result<Vec<String>> {
    let tables: Vec<String> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .collect();
    let found = holders(
        &fs::read_to_string("/etc/passwd")?,
        &fs::read_to_string("/etc/subuid").unwrap_or_default(),
        &tables,
        crate::hosting::panel::bind_port(),
    );
    for user in &found {
        eprintln!("{user} held the panel's port: ending its processes");
        // The socket's process may run as a subordinate uid (a container): end those as well.
        let own = customers_in(
            &format!("{user}:x:{}:", super::system_uid(user).unwrap_or(0)),
            &fs::read_to_string("/etc/subuid").unwrap_or_default(),
        );
        for pid in fs::read_dir("/proc")?
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
        {
            use std::os::unix::fs::MetadataExt;
            let uid = fs::metadata(format!("/proc/{pid}")).map(|m| m.uid());
            if uid.is_ok_and(|u| own.iter().any(|(a, b)| (*a..=*b).contains(&u))) {
                // SAFETY: kill only takes numbers; the pid was just seen with a customer's uid.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash
www-data:x:33:33::/var/www:/usr/sbin/nologin
metrial:x:998:998::/var/lib/metrial:/usr/sbin/nologin
burak:x:1000:1000::/home/burak:/bin/bash
m1:x:1001:1001::/srv/a:/bin/bash
m27:x:1002:1002::/srv/b:/usr/sbin/nologin
m3:x:7:7::/x:/bin/false
mail1:x:1005:1005::/x:/bin/false
";
    const SUBUID: &str = "burak:100000:65536\nm1:165536:65536\n1002:231072:10\nm1:0:5\nbroken\n";

    #[test]
    fn customers_and_their_subordinate_uids_only() {
        assert_eq!(
            customers_in(PASSWD, SUBUID),
            Customers::from([
                (1001, 1001),
                (1002, 1002),
                (165_536, 231_071),
                (231_072, 231_081)
            ])
        );
    }

    #[test]
    fn renders_the_exact_ruleset() {
        assert_eq!(
            render(
                &BTreeSet::from([8080, 5432]),
                &Customers::from([(1001, 1001), (165_536, 231_071)])
            )
            .unwrap(),
            "add table inet metrial_ports
delete table inet metrial_ports
add table inet metrial_ports
add set inet metrial_ports ports { type inet_service; }
add element inet metrial_ports ports { 5432, 8080 }
add set inet metrial_ports customers { type uid; flags interval; auto-merge; }
add element inet metrial_ports customers { 1001, 165536-231071 }
add chain inet metrial_ports output { type filter hook output priority 0; policy accept; }
add rule inet metrial_ports output tcp sport @ports meta skuid @customers counter drop
"
        );
        // A server without customers yet: an empty set, never a rule for everyone.
        let none = render(&BTreeSet::from([8080]), &Customers::new()).unwrap();
        assert!(!none.contains("add element inet metrial_ports customers"));
        assert!(render(&BTreeSet::new(), &Customers::new()).is_err());
    }

    #[test]
    fn database_ports_only_when_the_server_is_local() {
        let p = |u: &str| local_port(Some(u), 3306);
        assert_eq!(p("mysql://root:p%40x@127.0.0.1:3307/mysql"), Some(3307));
        assert_eq!(p("mysql://root@localhost/mysql"), Some(3306));
        assert_eq!(p("mysql://root@[::1]/mysql"), Some(3306));
        assert_eq!(p("postgres://%2Fvar%2Frun%2Fpostgresql/x"), Some(3306));
        assert_eq!(p("mysql://root@10.0.0.5/mysql"), None);
        assert_eq!(p("mysql://root@db.example.com/mysql"), None);
        assert_eq!(p("nonsense"), None);
        assert_eq!(local_port(None, 3306), None);
    }

    #[test]
    fn finds_the_customer_holding_a_port() {
        let head = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
        let row = |port: u16, st: &str, uid: u32| {
            format!(
                "   0: 0100007F:{port:04X} 00000000:0000 {st} 00000000:00000000 00:00000000 00000000  {uid}        0 1 1\n"
            )
        };
        let held = |rows: String| holders(PASSWD, SUBUID, &[format!("{head}{rows}")], 8080);
        assert_eq!(held(row(8080, "0A", 1001)), BTreeSet::from(["m1".into()]));
        assert_eq!(held(row(8080, "0A", 1002)), BTreeSet::from(["m27".into()]));
        assert_eq!(
            held(row(8080, "0A", 170_000)),
            BTreeSet::from(["m1".into()])
        );
        // The panel, root, an administrator, another port, a mere connection.
        for rows in [
            row(8080, "0A", 998),
            row(8080, "0A", 0),
            row(8080, "0A", 1000),
            row(8081, "0A", 1001),
            row(8080, "01", 1001),
        ] {
            assert!(held(rows).is_empty());
        }
    }
}
