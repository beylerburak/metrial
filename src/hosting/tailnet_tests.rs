use std::{
    fs,
    path::{Path, PathBuf},
};

use super::*;
use crate::hosting::{domains, nginx};

const PUBLIC: &str = "server {\n    listen 80;\n    listen [::]:80;\n    server_name pub.test;\n    return 301 https://$host$request_uri;\n}\n\nserver {\n    listen 443 ssl;\n    listen [::]:443 ssl;\n    listen 443 quic;\n    listen [::]:443 quic;\n    server_name pub.test;\n    add_header Alt-Svc 'h3=\":443\"; ma=86400' always;\n    add_header X-Frame-Options SAMEORIGIN always;\n}\n";

const CATCH_ALL: &str = "server {\n    listen 80 default_server;\n    listen [::]:80 default_server;\n    server_name _;\n}\n\nserver {\n    listen 443 ssl default_server;\n    listen 443 quic reuseport default_server;\n    server_name _;\n    ssl_reject_handshake on;\n}\n";

fn addr() -> Addresses {
    Addresses {
        ipv4: Some("100.64.0.1".parse().unwrap()),
        ipv6: Some("fd7a:115c:a1e0::1".parse().unwrap()),
    }
}

/// `<tmp>/metrial.d` with its `conf.d` beside it, and the addresses remembered in it.
struct Env {
    root: PathBuf,
    sites: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("mt-tailnet-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sites = root.join("metrial.d");
        fs::create_dir_all(&sites).unwrap();
        fs::create_dir_all(root.join("conf.d")).unwrap();
        fs::write(sites.join(STATE_FILE), "100.64.0.1\nfd7a:115c:a1e0::1\n").unwrap();
        Self { root, sites }
    }

    fn snapshot(&self) -> Vec<(PathBuf, String)> {
        let mut out = Vec::new();
        for dir in [&self.sites, &self.root.join("conf.d")] {
            for e in fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                out.push((path.clone(), fs::read_to_string(path).unwrap()));
            }
        }
        out.sort();
        out
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn only_a_tailscale_interface_counts() {
    let at = |interface: &str, address: &str| {
        let address: IpAddr = address.parse().unwrap();
        InterfaceAddress {
            interface: interface.into(),
            address,
            scope: net::scope(address),
        }
    };
    // A provider's NAT uses the same range on the uplink: never that one.
    let found = live(&[
        at("eth0", "100.64.7.7"),
        at("eth0", "10.0.0.2"),
        at("tailscale0", "fe80::1"),
        at("tailscale0", "100.101.102.103"),
        at("tailscale0", "fd7a:115c:a1e0::9"),
    ]);
    assert_eq!(found.ipv4, Some("100.101.102.103".parse().unwrap()));
    assert_eq!(found.ipv6, Some("fd7a:115c:a1e0::9".parse().unwrap()));
    assert!(live(&[at("eth0", "100.64.7.7")]).is_empty());
}

#[test]
fn a_private_vhost_listens_on_tailscale_only() {
    let out = privatize(PUBLIC, addr());
    assert!(is_private_conf(&out));
    let listens: Vec<&str> = out
        .lines()
        .filter(|l| l.trim_start().starts_with("listen "))
        .collect();
    assert_eq!(
        listens,
        [
            "    listen 100.64.0.1:80;  # metrial:private",
            "    listen [fd7a:115c:a1e0::1]:80;  # metrial:private",
            "    listen 100.64.0.1:443 ssl;  # metrial:private",
            "    listen [fd7a:115c:a1e0::1]:443 ssl;  # metrial:private",
        ]
    );
    assert!(!out.contains("quic") && !out.contains("Alt-Svc"));
    assert!(out.contains("X-Frame-Options"));
    // Every block refuses outsiders before anything else it says.
    assert_eq!(
        out.matches("    server_name pub.test;\n    if ($metrial_tailnet_peer = 0) {")
            .count(),
        2
    );
    assert_eq!(out.matches("$realip_remote_addr = $server_addr").count(), 2);
    assert_eq!(listen_addresses(&out).len(), 4);
}

#[test]
fn without_an_address_a_private_vhost_serves_nothing() {
    let out = privatize(PUBLIC, Addresses::default());
    assert!(is_private_conf(&out));
    assert!(!out.contains("server {") && !out.contains("listen "));
    // Only one family: nothing for the other (never a wildcard instead).
    let v4 = Addresses {
        ipv6: None,
        ..addr()
    };
    let out = privatize(PUBLIC, v4);
    assert_eq!(listen_addresses(&out).len(), 2);
    assert!(!out.contains("[::]"));
}

#[test]
fn mirrored_lines_come_out_again_byte_for_byte() {
    for conf in [PUBLIC, CATCH_ALL] {
        let with = mirror(conf, Some(addr()));
        assert_ne!(with, conf);
        assert_eq!(mirror(&with, Some(addr())), with, "idempotent");
        assert_eq!(mirror(&with, None), conf);
        assert_eq!(mirror(conf, None), conf);
    }
    let with = mirror(CATCH_ALL, Some(addr()));
    assert!(with.contains("    listen 100.64.0.1:443 ssl default_server;  # metrial:tailnet\n"));
    // QUIC and socket options stay on the wildcard: nginx must never bind the address itself.
    assert!(
        !with
            .lines()
            .any(|l| l.ends_with(MIRROR_TAG) && l.contains("quic"))
    );
    let with = mirror("    listen 443 ssl reuseport backlog=4096;\n", Some(addr()));
    assert!(with.contains("    listen 100.64.0.1:443 ssl;  # metrial:tailnet\n"));
}

#[test]
fn sync_touches_configs_only_while_a_private_domain_exists() {
    let env = Env::new("sync");
    let public = env.sites.join("pub.test.conf");
    let catch_all = env.root.join("conf.d/00-metrial-default.conf");
    let private = env.sites.join("priv.test.conf");
    fs::write(&public, PUBLIC).unwrap();
    fs::write(&catch_all, CATCH_ALL).unwrap();
    let before = env.snapshot();

    // Nothing private: nothing changes, not one byte, and no guard file.
    assert!(sync(&env.sites).unwrap().is_empty());
    assert_eq!(env.snapshot(), before);

    fs::write(&private, privatize(PUBLIC, addr())).unwrap();
    let undo = sync(&env.sites).unwrap();
    assert!(!undo.is_empty());
    assert_eq!(
        fs::read_to_string(&public).unwrap(),
        mirror(PUBLIC, Some(addr()))
    );
    assert_eq!(
        fs::read_to_string(&catch_all).unwrap(),
        mirror(CATCH_ALL, Some(addr()))
    );
    let guard = fs::read_to_string(env.root.join("conf.d").join(GUARD_FILE)).unwrap();
    assert!(guard.contains("    listen 80;\n    listen [::]:80;\n"));
    assert!(guard.contains("ssl_reject_handshake on;"));
    assert!(
        sync(&env.sites).unwrap().is_empty(),
        "a second run changes nothing"
    );

    // A refused result goes back as it was.
    fs::remove_file(env.root.join("conf.d").join(GUARD_FILE)).unwrap();
    fs::write(&public, PUBLIC).unwrap();
    let edited = env.snapshot();
    sync(&env.sites).unwrap().restore();
    assert_eq!(env.snapshot(), edited);
    sync(&env.sites).unwrap();

    fs::remove_file(&private).unwrap();
    sync(&env.sites).unwrap();
    assert_eq!(env.snapshot(), before);
}

#[test]
fn a_new_address_moves_the_private_listen_lines() {
    let env = Env::new("moved");
    let private = env.sites.join("priv.test.conf");
    fs::write(&private, privatize(PUBLIC, addr())).unwrap();
    fs::write(env.sites.join(STATE_FILE), "100.64.0.9\n").unwrap();
    sync(&env.sites).unwrap();
    let moved = fs::read_to_string(&private).unwrap();
    let new = Addresses {
        ipv4: Some("100.64.0.9".parse().unwrap()),
        ipv6: None,
    };
    assert_eq!(moved, privatize(PUBLIC, new));
}

#[test]
fn other_listeners_on_the_web_ports_are_named() {
    let env = Env::new("foreign");
    let own = env.root.join("conf.d/00-metrial-default.conf");
    fs::write(&own, CATCH_ALL).unwrap();
    fs::write(
        env.root.join("conf.d/admin.conf"),
        "server {\n    listen 80;\n}\n",
    )
    .unwrap();
    fs::write(
        env.root.join("conf.d/other.conf"),
        "server {\n    listen 8081;\n}\n",
    )
    .unwrap();
    assert_eq!(
        foreign_listeners(&env.sites),
        [env.root.join("conf.d/admin.conf")]
    );
}

/// Files nobody can read as text: not UTF-8, a link to nothing, a directory.
fn unreadable_files(sites: &Path) -> [PathBuf; 3] {
    let files = ["latin1.test.conf", "dangling.test.conf", "dir.test.conf"].map(|n| sites.join(n));
    fs::write(&files[0], b"# caf\xe9\nserver {\n    listen 80;\n}\n").unwrap();
    std::os::unix::fs::symlink(sites.join("nowhere"), &files[1]).unwrap();
    fs::create_dir(&files[2]).unwrap();
    files
}

#[test]
fn a_file_that_cannot_be_read_breaks_nothing() {
    let env = Env::new("unreadable");
    let public = env.sites.join("pub.test.conf");
    fs::write(&public, PUBLIC).unwrap();
    let files = unreadable_files(&env.sites);

    // No private domain: nothing to do, and nothing to report.
    assert!(sync(&env.sites).unwrap().is_empty());
    assert!(!has_private(&env.sites).unwrap());
    assert!(mirroring(&env.sites).unwrap().is_none());

    // With one, the others are handled and these are left alone, and named.
    fs::write(env.sites.join("priv.test.conf"), privatize(PUBLIC, addr())).unwrap();
    sync(&env.sites).unwrap();
    assert_eq!(
        fs::read_to_string(&public).unwrap(),
        mirror(PUBLIC, Some(addr()))
    );
    assert!(has_private(&env.sites).unwrap());
    let mut named = files.to_vec();
    named.sort();
    assert_eq!(unreadable_confs(&env.sites), named);
    assert_eq!(
        fs::read(&files[0]).unwrap(),
        b"# caf\xe9\nserver {\n    listen 80;\n}\n"
    );
}

#[test]
fn a_private_file_that_cannot_be_read_keeps_the_private_state() {
    let env = Env::new("unreadable-private");
    let public = env.sites.join("pub.test.conf");
    let private = env.sites.join("priv.test.conf");
    let guard_file = env.root.join("conf.d").join(GUARD_FILE);
    fs::write(&public, PUBLIC).unwrap();
    fs::write(&private, privatize(PUBLIC, addr())).unwrap();
    sync(&env.sites).unwrap();

    // Not even its bytes can be read: it may be private, so what is there stays.
    fs::remove_file(&private).unwrap();
    std::os::unix::fs::symlink(env.sites.join("nowhere"), &private).unwrap();
    assert!(sync(&env.sites).unwrap().is_empty());
    assert!(guard_file.exists() && has_private(&env.sites).unwrap());
    assert_eq!(
        fs::read_to_string(&public).unwrap(),
        mirror(PUBLIC, Some(addr()))
    );

    // Its bytes say it is private: it counts, guard file or not.
    fs::remove_file(&private).unwrap();
    let mut bytes = privatize(PUBLIC, addr()).into_bytes();
    bytes.extend(b"# caf\xe9\n");
    fs::write(&private, bytes).unwrap();
    fs::remove_file(&guard_file).unwrap();
    sync(&env.sites).unwrap();
    assert!(guard_file.exists());

    // And a render over it stays private.
    nginx::apply(&env.sites, "priv.test", PUBLIC, false).unwrap();
    assert!(is_private_conf(&fs::read_to_string(&private).unwrap()));
}

/// The guard file cannot be written: its temporary name is taken by a directory.
fn break_sync(env: &Env) {
    fs::create_dir(env.root.join("conf.d/metrial-tailnet.conf.tmp")).unwrap();
}

#[test]
fn a_failed_sync_leaves_the_vhost_as_it_was() {
    let env = Env::new("sync-fails");
    fs::write(env.sites.join("priv.test.conf"), privatize(PUBLIC, addr())).unwrap();
    fs::write(env.sites.join("pub.test.conf"), PUBLIC).unwrap();
    fs::write(env.root.join("conf.d/00-metrial-default.conf"), CATCH_ALL).unwrap();
    break_sync(&env);
    let files = || {
        let mut names: Vec<(PathBuf, String)> = [env.sites.clone(), env.root.join("conf.d")]
            .iter()
            .flat_map(|d| fs::read_dir(d).unwrap().map(|e| e.unwrap().path()))
            .filter(|p| p.is_file())
            .map(|p| (p.clone(), fs::read_to_string(p).unwrap()))
            .collect();
        names.sort();
        names
    };
    let before = files();
    let cfg = HostingConfig {
        nginx_sites: env.sites.clone(),
        reload_nginx: false,
        ..HostingConfig::dev()
    };

    assert!(nginx::apply(&env.sites, "new.test", PUBLIC, false).is_err());
    assert_eq!(files(), before, "a new vhost is taken away again");
    assert!(nginx::apply(&env.sites, "pub.test", CATCH_ALL, false).is_err());
    assert_eq!(files(), before, "an old vhost comes back");
    assert!(nginx::remove(&env.sites, "pub.test", false).is_err());
    assert_eq!(files(), before);
    assert!(domains::remove(&cfg, &["pub.test".into(), "priv.test".into()]).is_ok());
    // The private one gone, there is no guard file to write and the removal goes through.
    assert!(!env.sites.join("priv.test.conf").exists());
    fs::write(env.sites.join("priv.test.conf"), privatize(PUBLIC, addr())).unwrap();
    fs::write(env.sites.join("pub.test.conf"), PUBLIC).unwrap();
    assert!(domains::remove(&cfg, &["pub.test".into()]).is_err());
    assert_eq!(files(), before);
}
