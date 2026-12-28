//! Private domains: a domain served only over the server's private network (Tailscale).
//!
//! nginx chooses among the server blocks of the address a connection arrived on. A private
//! domain's blocks listen on the server's Tailscale addresses only, so on every other address
//! nginx does not know the name at all: the request gets what an unknown host gets (the catch-all
//! page, a refused TLS handshake, no certificate), whatever its SNI, Host or forwarded headers
//! say. No condition has to be right for that.
//!
//! An address of its own also means a server list of its own, so while a private domain exists
//! every other server block of metrial gets the same Tailscale `listen` lines beside its own
//! ([`sync`]), tagged so they can be taken out again byte for byte. QUIC is left alone: private
//! domains have no HTTP/3, and UDP keeps one server list for every address.
//!
//! nginx never binds a specific address while the wildcard listens on the same port
//! ([`GUARD_FILE`] makes sure it does), so it starts and reloads whether or not the address
//! exists. What the listen lines cannot decide is who connects to a Tailscale address: code on
//! the server itself, or a neighbour on the local network that routes the address to the server
//! (Linux accepts it on any interface). The private blocks therefore also refuse every peer that
//! is not a Tailscale address other than the server's own.

use std::{
    fs, io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    HostingConfig, exec,
    net::{self, InterfaceAddress, Scope},
};

/// First line of a private domain's vhost file.
pub const PRIVATE_MARK: &str = "# metrial: private (Tailscale only).";
/// Tag of a private block's `listen` lines.
const PRIVATE_TAG: &str = "  # metrial:private";
/// Tag of a `listen` line added to another block so it keeps answering on the Tailscale address.
const MIRROR_TAG: &str = "  # metrial:tailnet";

/// `conf.d` file that exists while a private domain does.
pub const GUARD_FILE: &str = "metrial-tailnet.conf";
/// The last addresses seen, in the site folder: a vhost rendered while Tailscale is down keeps
/// them.
const STATE_FILE: &str = ".metrial-tailnet";

/// What a private block checks before anything else. `$realip_remote_addr` is the TCP peer
/// itself, never an address a header named.
const PEER_CHECK: &str = "    if ($metrial_tailnet_peer = 0) {\n        return 444;\n    }\n    if ($realip_remote_addr = $server_addr) {\n        return 444;\n    }\n";

/// The server's Tailscale addresses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Addresses {
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
}

impl Addresses {
    pub fn is_empty(&self) -> bool {
        self.ipv4.is_none() && self.ipv6.is_none()
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v) => self.ipv4 == Some(v),
            IpAddr::V6(v) => self.ipv6 == Some(v),
        }
    }
}

/// The Tailscale addresses among `interfaces`. The interface name is required: an uplink behind a
/// provider's NAT can carry an address of the same range, and that one faces the internet.
pub fn live(interfaces: &[InterfaceAddress]) -> Addresses {
    let mut out = Addresses::default();
    for a in interfaces
        .iter()
        .filter(|a| a.scope == Scope::Tailscale && a.interface.starts_with("tailscale"))
    {
        match a.address {
            IpAddr::V4(v) => out.ipv4 = out.ipv4.or(Some(v)),
            IpAddr::V6(v) => out.ipv6 = out.ipv6.or(Some(v)),
        }
    }
    out
}

fn stored(sites: &Path) -> Addresses {
    let mut out = Addresses::default();
    for line in fs::read_to_string(sites.join(STATE_FILE))
        .unwrap_or_default()
        .lines()
    {
        match line.trim().parse() {
            Ok(IpAddr::V4(v)) if net::scope(v.into()) == Scope::Tailscale => out.ipv4 = Some(v),
            Ok(IpAddr::V6(v)) if net::scope(v.into()) == Scope::Tailscale => out.ipv6 = Some(v),
            _ => {}
        }
    }
    out
}

/// The addresses to render for: the interfaces' now, else the last ones seen.
pub fn addresses(sites: &Path) -> Addresses {
    let now = live(&net::interface_addresses());
    if now.is_empty() {
        return stored(sites);
    }
    if now != stored(sites) {
        let text: String = now
            .ipv4
            .map(IpAddr::V4)
            .into_iter()
            .chain(now.ipv6.map(IpAddr::V6))
            .map(|a| format!("{a}\n"))
            .collect();
        // Only a fallback: failing to remember it must not fail the caller.
        let _ = fs::create_dir_all(sites).and_then(|_| fs::write(sites.join(STATE_FILE), text));
    }
    now
}

/// Whether `conf` is the vhost of a private domain.
pub fn is_private_conf(conf: &str) -> bool {
    conf.starts_with(PRIVATE_MARK)
}

/// `listen 80 ...;` or `listen [::]:443 ...;`: the port, the family and the rest of the line.
struct Listen<'a> {
    v6: bool,
    port: u16,
    params: Vec<&'a str>,
}

fn wildcard_listen(line: &str) -> Option<Listen<'_>> {
    let mut words = line
        .trim()
        .strip_prefix("listen ")?
        .split_once(';')?
        .0
        .split_whitespace();
    let first = words.next()?;
    let (v6, port) = match first.strip_prefix("[::]:") {
        Some(port) => (true, port),
        None => (false, first),
    };
    Some(Listen {
        v6,
        port: port.parse().ok().filter(|p| [80, 443].contains(p))?,
        params: words.collect(),
    })
}

/// Parameters that configure the socket itself. On a specific address they would make nginx bind
/// it, and it could then not start while the address is missing.
fn socket_option(p: &str) -> bool {
    ["reuseport", "bind", "deferred"].contains(&p)
        || [
            "backlog=",
            "rcvbuf=",
            "sndbuf=",
            "accept_filter=",
            "ipv6only=",
            "so_keepalive=",
            "setfib=",
            "fastopen=",
        ]
        .iter()
        .any(|o| p.starts_with(o))
}

/// The `listen` line for the Tailscale address of the family, if the server has one.
fn specific(v6: bool, port: u16, params: &[&str], a: Addresses, tag: &str) -> Option<String> {
    let address = if v6 {
        format!("[{}]", a.ipv6?)
    } else {
        a.ipv4?.to_string()
    };
    let params: String = params
        .iter()
        .filter(|p| !socket_option(p))
        .map(|p| format!(" {p}"))
        .collect();
    Some(format!("    listen {address}:{port}{params};{tag}\n"))
}

/// Turns a rendered vhost into a private one: its blocks listen on the Tailscale addresses only,
/// HTTP/3 goes, and each block refuses peers that are not on the tailnet. Without any address
/// nothing is served at all (a block without `listen` would listen on everything).
pub fn privatize(conf: &str, a: Addresses) -> String {
    let mut out = format!("{PRIVATE_MARK} Nothing here listens for the internet.\n");
    if a.is_empty() {
        out.push_str("# This server has had no Tailscale address yet: the site is not served.\n");
        return out;
    }
    for line in conf.split_inclusive('\n') {
        if let Some(l) = wildcard_listen(line) {
            if !l.params.contains(&"quic")
                && let Some(s) = specific(l.v6, l.port, &l.params, a, PRIVATE_TAG)
            {
                out.push_str(&s);
            }
            continue;
        }
        if line.trim_start().starts_with("add_header Alt-Svc ") {
            continue;
        }
        out.push_str(line);
        if line.starts_with("    server_name ") {
            out.push_str(PEER_CHECK);
        }
    }
    out
}

/// A tagged private `listen` line: port and parameters.
fn private_listen(line: &str) -> Option<(u16, Vec<&str>)> {
    let line = line.trim_end().strip_suffix(PRIVATE_TAG)?;
    let mut words = line
        .trim()
        .strip_prefix("listen ")?
        .strip_suffix(';')?
        .split_whitespace();
    let port = words.next()?.rsplit_once(':')?.1.parse().ok()?;
    Some((port, words.collect()))
}

/// The addresses a private vhost listens on.
pub fn listen_addresses(conf: &str) -> Vec<IpAddr> {
    conf.lines()
        .filter(|l| l.ends_with(PRIVATE_TAG))
        .filter_map(|l| l.trim().strip_prefix("listen ")?.split_whitespace().next())
        .filter_map(|w| w.rsplit_once(':'))
        .filter_map(|(a, _)| a.trim_matches(['[', ']']).parse().ok())
        .collect()
}

/// A private vhost moved to other addresses (Tailscale gave the server a new one).
fn readdress(conf: &str, a: Addresses) -> String {
    if a.is_empty() {
        return conf.to_string();
    }
    let mut out = String::with_capacity(conf.len());
    // The specs of the run of listen lines being read.
    let mut run: Vec<(u16, Vec<&str>)> = Vec::new();
    for line in conf.split_inclusive('\n') {
        if let Some(spec) = private_listen(line) {
            if !run.contains(&spec) {
                run.push(spec);
            }
            continue;
        }
        for (port, params) in run.drain(..) {
            for v6 in [false, true] {
                if let Some(s) = specific(v6, port, &params, a, PRIVATE_TAG) {
                    out.push_str(&s);
                }
            }
        }
        out.push_str(line);
    }
    out
}

/// Adds the Tailscale listen lines beside every wildcard TCP one of a public config, or takes
/// them out again (`None`). Taking them out gives the config back byte for byte.
pub fn mirror(conf: &str, a: Option<Addresses>) -> String {
    let mut out = String::with_capacity(conf.len());
    for line in conf.split_inclusive('\n') {
        if line.trim_end().ends_with(MIRROR_TAG) {
            continue;
        }
        out.push_str(line);
        if let Some(a) = a
            && let Some(l) = wildcard_listen(line)
            && !l.params.contains(&"quic")
            && let Some(s) = specific(l.v6, l.port, &l.params, a, MIRROR_TAG)
        {
            out.push_str(&s);
        }
    }
    out
}

/// The `conf.d` file: who counts as a tailnet peer, and a server block that keeps nginx on the
/// wildcard of these ports, so it never binds a Tailscale address itself.
fn guard(a: Addresses) -> String {
    let v6 = |line: &'static str| if a.ipv6.is_some() { line } else { "" };
    format!(
        "# Managed by metrial: private domains (served over Tailscale only). Removed with the last one.\n\
geo $realip_remote_addr $metrial_tailnet_peer {{\n    default 0;\n    100.64.0.0/10 1;\n    fd7a:115c:a1e0::/48 1;\n}}\n\
\n\
# nginx listens on every address for these ports and never binds a Tailscale address itself,\n\
# which it could not do while that address is missing.\n\
server {{\n    listen 80;\n{}    listen 443 ssl;\n{}    server_name metrial-private.invalid;\n    ssl_reject_handshake on;\n    return 444;\n}}\n",
        v6("    listen [::]:80;\n"),
        v6("    listen [::]:443 ssl;\n"),
    )
}

/// `conf.d` next to the site folder (`/etc/nginx/metrial.d` -> `/etc/nginx/conf.d`).
fn conf_d(sites: &Path) -> PathBuf {
    sites.parent().unwrap_or(Path::new(".")).join("conf.d")
}

/// metrial's configs with server blocks outside the site folder: the catch-all and the panel
/// (in development the panel's sits beside the site folder).
fn other_managed(sites: &Path) -> [PathBuf; 3] {
    let conf_d = conf_d(sites);
    [
        conf_d.join("00-metrial-default.conf"),
        conf_d.join("metrial-panel.conf"),
        sites
            .parent()
            .unwrap_or(Path::new("."))
            .join("metrial-panel.conf"),
    ]
}

/// A `*.conf` in the site folder that cannot be read as text: unreadable, a dangling link, not
/// UTF-8. metrial writes none like that, so it is left alone instead of failing every change.
struct Unreadable {
    path: PathBuf,
    /// Whether it starts with [`PRIVATE_MARK`]; `None` when not even its bytes can be read.
    private: Option<bool>,
}

/// The readable vhosts with their text, and the files that are not.
type SiteConfs = (Vec<(PathBuf, String)>, Vec<Unreadable>);

/// The site folder's `*.conf` files.
fn site_confs(sites: &Path) -> io::Result<SiteConfs> {
    let (mut out, mut unreadable) = (Vec::new(), Vec::new());
    let entries = match fs::read_dir(sites) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((out, unreadable)),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|x| x != "conf") {
            continue;
        }
        match fs::read(&path).map(String::from_utf8) {
            Ok(Ok(text)) => out.push((path, text)),
            Ok(Err(e)) => unreadable.push(Unreadable {
                private: Some(e.as_bytes().starts_with(PRIVATE_MARK.as_bytes())),
                path,
            }),
            Err(_) => unreadable.push(Unreadable {
                private: None,
                path,
            }),
        }
    }
    out.sort();
    unreadable.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((out, unreadable))
}

/// The private vhosts of the site folder that can be read.
pub fn private_confs(sites: &Path) -> io::Result<Vec<(PathBuf, String)>> {
    let mut confs = site_confs(sites)?.0;
    confs.retain(|(_, text)| is_private_conf(text));
    Ok(confs)
}

/// The `*.conf` files of the site folder that cannot be read as text.
pub fn unreadable_confs(sites: &Path) -> Vec<PathBuf> {
    site_confs(sites)
        .map(|(_, unreadable)| unreadable.into_iter().map(|u| u.path).collect())
        .unwrap_or_default()
}

/// Whether there is, or may be, a private domain: a private vhost, readable or not, or the guard
/// file beside files nobody can tell about.
pub fn has_private(sites: &Path) -> io::Result<bool> {
    let (confs, unreadable) = site_confs(sites)?;
    Ok(confs.iter().any(|(_, text)| is_private_conf(text))
        || unreadable.iter().any(|u| u.private == Some(true))
        || (!unreadable.is_empty() && conf_d(sites).join(GUARD_FILE).exists()))
}

/// Whether a private domain is being served. A file that cannot be read fails safe: one that
/// is private counts, and one that may be keeps what is there (the guard file).
fn serving(sites: &Path, confs: &[(PathBuf, String)], unreadable: &[Unreadable]) -> bool {
    confs
        .iter()
        .any(|(_, text)| is_private_conf(text) && !listen_addresses(text).is_empty())
        || unreadable.iter().any(|u| match u.private {
            Some(private) => private,
            None => conf_d(sites).join(GUARD_FILE).exists(),
        })
}

/// The addresses public configs listen on besides their own: `Some` while a private domain is
/// being served.
pub fn mirroring(sites: &Path) -> io::Result<Option<Addresses>> {
    let (confs, unreadable) = site_confs(sites)?;
    Ok(serving(sites, &confs, &unreadable).then(|| addresses(sites)))
}

/// What [`sync`] replaced, to put back when nginx refuses the result.
#[derive(Debug, Default)]
pub struct Undo(Vec<(PathBuf, Option<String>)>);

impl Undo {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn restore(self) {
        for (path, old) in self.0.into_iter().rev() {
            let _ = match old {
                Some(old) => write(&path, &old),
                None => fs::remove_file(&path),
            };
        }
    }

    fn put(&mut self, path: &Path, old: Option<String>, new: Option<&str>) -> io::Result<()> {
        if old.as_deref() == new {
            return Ok(());
        }
        match new {
            Some(new) => write(path, new)?,
            None => fs::remove_file(path)?,
        }
        self.0.push((path.to_path_buf(), old));
        Ok(())
    }
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)
}

/// Brings every metrial config in line with the private domains there are: the Tailscale listen
/// lines of the other server blocks, the addresses of the private ones, the guard file. Without
/// a private domain nothing carries any of it. Writes only what differs; no nginx test or reload.
pub fn sync(sites: &Path) -> io::Result<Undo> {
    let mut undo = Undo::default();
    let result = (|| {
        let (confs, unreadable) = site_confs(sites)?;
        let a = serving(sites, &confs, &unreadable).then(|| addresses(sites));
        for (path, text) in confs {
            let new = match a {
                Some(a) if is_private_conf(&text) => readdress(&text, a),
                _ if is_private_conf(&text) => text.clone(),
                a => mirror(&text, a),
            };
            undo.put(&path, Some(text), Some(&new))?;
        }
        for path in other_managed(sites) {
            if let Ok(text) = fs::read_to_string(&path) {
                let new = mirror(&text, a);
                undo.put(&path, Some(text), Some(&new))?;
            }
        }
        let path = conf_d(sites).join(GUARD_FILE);
        let old = fs::read_to_string(&path).ok();
        let new = a.map(guard);
        undo.put(&path, old, new.as_deref())
    })();
    match result {
        Ok(()) => Ok(undo),
        Err(e) => {
            undo.restore();
            Err(e)
        }
    }
}

/// [`sync`], then `nginx -t` and a reload when anything changed (a new Tailscale address, a
/// catch-all an installer run rewrote). Returns whether it did.
pub fn refresh(cfg: &HostingConfig) -> io::Result<bool> {
    let changed = sync(&cfg.nginx_sites)?;
    if changed.is_empty() {
        return Ok(false);
    }
    if cfg.reload_nginx {
        let applied =
            exec::run("nginx", &["-t"]).and_then(|()| exec::run("nginx", &["-s", "reload"]));
        if let Err(e) = applied {
            changed.restore();
            return Err(e);
        }
    }
    Ok(true)
}

/// Files in nginx's `conf.d` and `sites-enabled` that are not metrial's and listen on port 80 or
/// 443: while a private domain exists, their server blocks do not answer on the Tailscale
/// address.
pub fn foreign_listeners(sites: &Path) -> Vec<PathBuf> {
    let root = sites.parent().unwrap_or(Path::new("."));
    let managed = other_managed(sites);
    let guard = conf_d(sites).join(GUARD_FILE);
    let mut out = Vec::new();
    for dir in [conf_d(sites), root.join("sites-enabled")] {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.filter_map(|e| e.ok()).map(|e| e.path()) {
            if path == guard || managed.contains(&path) {
                continue;
            }
            // nginx.conf includes `conf.d/*.conf` but everything in `sites-enabled`.
            if dir.ends_with("conf.d") && path.extension().is_none_or(|x| x != "conf") {
                continue;
            }
            if fs::read_to_string(&path)
                .is_ok_and(|t| t.lines().any(|l| wildcard_listen(l).is_some()))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
#[path = "tailnet_tests.rs"]
mod tests;
