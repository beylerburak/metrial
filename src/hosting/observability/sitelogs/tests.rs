use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

fn cfg(root: &Path) -> HostingConfig {
    HostingConfig {
        vhosts_root: root.join("vhosts"),
        nginx_sites: root.join("nginx/sites"),
        ..HostingConfig::dev()
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

#[test]
fn the_tree_is_a_sibling_of_the_nginx_sites_in_development_and_fixed_on_a_server() {
    let tmp = tempfile::tempdir().unwrap();
    let dev = cfg(tmp.path());
    assert_eq!(root(&dev), tmp.path().join("nginx/sitelogs"));
    let server = HostingConfig {
        system: true,
        ..cfg(tmp.path())
    };
    assert_eq!(root(&server), Path::new("/var/log/metrial/sites"));
    assert_eq!(
        domain_dir(&server, "a.test", "a.test").unwrap(),
        Path::new("/var/log/metrial/sites/a.test")
    );
    assert_eq!(
        domain_dir(&server, "a.test", "b.test").unwrap(),
        Path::new("/var/log/metrial/sites/a.test/b.test")
    );
    assert_eq!(
        php_slowlog(&server, "a.test").unwrap(),
        Path::new("/var/log/metrial/sites/a.test/php-slow.log")
    );
}

/// Whatever the inputs, a path in the tree is the root plus the validated names and a fixed
/// file name: no home, no symlink-able customer component, nothing from a request.
#[test]
fn paths_have_no_customer_controlled_component() {
    let tmp = tempfile::tempdir().unwrap();
    for system in [true, false] {
        let cfg = HostingConfig {
            system,
            ..cfg(tmp.path())
        };
        let root = root(&cfg);
        let homes = cfg.vhosts_root.clone();
        assert!(!root.starts_with(&homes) && !homes.starts_with(&root));
        for (main, domain) in [
            ("a.test", "a.test"),
            ("a.test", "shop.a.test"),
            ("x-1.example.co.uk", "y.example.org"),
        ] {
            for kind in ["access", "error", "php-slow"] {
                let parts = components(main, domain, kind).unwrap().unwrap();
                let rel: PathBuf = parts.iter().collect();
                let path = root.join(&rel);
                // Every component is a validated name or one of the fixed file names.
                for (i, part) in parts.iter().enumerate() {
                    let last = i + 1 == parts.len();
                    assert!(
                        if last {
                            RESERVED.contains(&part.as_str())
                        } else {
                            valid_domain(part)
                        },
                        "{part}"
                    );
                }
                assert!(
                    path.components()
                        .skip(root.components().count())
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                );
                assert!(path.starts_with(site_dir(&cfg, main).unwrap()));
            }
            assert!(components(main, domain, "php-error").unwrap().is_none());
        }
    }
}

#[test]
fn hostile_names_never_reach_a_path() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = cfg(tmp.path());
    for bad in [
        "",
        ".",
        "..",
        "../x",
        "a.test/../../etc",
        "a/b.test",
        "a.test\n",
        "A.TEST",
        "a..test",
        "-a.test",
        "a.test-",
        "nodot",
        "a b.test",
        "a.test\0",
        "/etc/cron.d/x.test",
    ] {
        assert!(site_dir(&cfg, bad).is_err(), "{bad:?}");
        assert!(domain_dir(&cfg, "a.test", bad).is_err(), "{bad:?}");
        assert!(domain_dir(&cfg, bad, "a.test").is_err(), "{bad:?}");
        assert!(components("a.test", bad, "access").is_err(), "{bad:?}");
        assert!(php_slowlog(&cfg, bad).is_err(), "{bad:?}");
    }
    // An additional domain named like one of the files would collide with it: refused.
    for name in RESERVED {
        assert!(domain_dir(&cfg, "a.test", name).is_err(), "{name}");
        assert!(prepare_logs(&cfg, "a.test", name, "m1").is_err(), "{name}");
    }
    assert!(components("a.test", "a.test", "../../etc/shadow").is_err());
    assert!(components("a.test", "a.test", "node").is_err());
}

#[test]
fn prepare_creates_the_tree_with_closed_modes_and_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = cfg(tmp.path());
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap());
    assert!(prepare_logs(&cfg, "a.test", "shop.a.test", "m1").unwrap());
    let root = root(&cfg);
    assert_eq!(mode(&root), 0o755);
    let site = root.join("a.test");
    assert_eq!(mode(&site), 0o750);
    assert_eq!(mode(&site.join("shop.a.test")), 0o750);
    for file in [
        site.join("access.log"),
        site.join("error.log"),
        site.join("php-slow.log"),
        site.join("shop.a.test/access.log"),
        site.join("shop.a.test/error.log"),
    ] {
        assert!(fs::metadata(&file).unwrap().is_file(), "{file:?}");
        assert_eq!(mode(&file), 0o640, "{file:?}");
    }
    // Only the main domain has the pool's slow log.
    assert!(!site.join("shop.a.test/php-slow.log").exists());
    // Nothing is created in a home.
    assert!(!cfg.vhosts_root.exists());
    assert!(!prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap());
    assert!(!prepare_logs(&cfg, "a.test", "shop.a.test", "m1").unwrap());
    // A repaired mode counts as a change; content is never touched.
    fs::write(site.join("access.log"), "keep\n").unwrap();
    fs::set_permissions(site.join("access.log"), fs::Permissions::from_mode(0o666)).unwrap();
    fs::set_permissions(&site, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap());
    assert_eq!(mode(&site), 0o750);
    assert_eq!(mode(&site.join("access.log")), 0o640);
    assert_eq!(
        fs::read_to_string(site.join("access.log")).unwrap(),
        "keep\n"
    );
}

#[test]
fn prepare_never_follows_a_symlink_or_adopts_a_hardlink() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = cfg(tmp.path());
    let victim = tmp.path().join("victim");
    fs::create_dir(&victim).unwrap();
    fs::write(victim.join("target"), "secret\n").unwrap();
    fs::set_permissions(victim.join("target"), fs::Permissions::from_mode(0o600)).unwrap();
    let root = root(&cfg);

    // The site folder replaced by a symlink: refused, the target is untouched.
    fs::create_dir_all(&root).unwrap();
    symlink(&victim, root.join("a.test")).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").is_err());
    assert!(!victim.join("access.log").exists());
    fs::remove_file(root.join("a.test")).unwrap();

    // A log file replaced by a symlink: refused, no write, no chmod through it.
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap());
    let log = root.join("a.test/access.log");
    fs::remove_file(&log).unwrap();
    symlink(victim.join("target"), &log).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").is_err());
    assert_eq!(
        fs::read_to_string(victim.join("target")).unwrap(),
        "secret\n"
    );
    assert_eq!(mode(&victim.join("target")), 0o600);
    fs::remove_file(&log).unwrap();

    // A dangling symlink would be created through by a plain O_CREAT open: refused.
    symlink(victim.join("new-file"), &log).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").is_err());
    assert!(!victim.join("new-file").exists());
    fs::remove_file(&log).unwrap();

    // A second link to someone else's file is not adopted.
    fs::hard_link(victim.join("target"), &log).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "a.test", "m1").is_err());
    assert_eq!(mode(&victim.join("target")), 0o600);
    fs::remove_file(&log).unwrap();

    // The folder of an additional domain replaced by a symlink: refused.
    assert!(prepare_logs(&cfg, "a.test", "b.test", "m1").unwrap());
    fs::remove_dir_all(root.join("a.test/b.test")).unwrap();
    symlink(&victim, root.join("a.test/b.test")).unwrap();
    assert!(prepare_logs(&cfg, "a.test", "b.test", "m1").is_err());
    assert!(!victim.join("access.log").exists());
}

#[test]
fn a_stale_vhost_is_one_that_names_other_log_files() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = cfg(tmp.path());
    let conf = tmp.path().join("nginx/sites/a.test.conf");
    // No vhost yet: nothing to render again.
    assert!(!vhost_stale(&cfg, "a.test", "a.test").unwrap());
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(
        &conf,
        "server {\n    access_log /var/www/vhosts/a.test/logs/access.log;\n}\n",
    )
    .unwrap();
    assert!(vhost_stale(&cfg, "a.test", "a.test").unwrap());
    let new = domain_dir(&cfg, "a.test", "a.test")
        .unwrap()
        .join("access.log");
    fs::write(
        &conf,
        format!("server {{\n    access_log \"{}\";\n}}\n", new.display()),
    )
    .unwrap();
    assert!(!vhost_stale(&cfg, "a.test", "a.test").unwrap());
    // Another domain's folder is not this domain's.
    assert!(vhost_stale(&cfg, "other.test", "a.test").unwrap());
    // A docroot served without the symlink protection (an older template) is rendered again;
    // a vhost without a docroot, or with the setting, is not.
    let logs = format!("    access_log \"{}\";\n", new.display());
    fs::write(&conf, format!("server {{\n    root \"/d\";\n{logs}}}\n")).unwrap();
    assert!(vhost_stale(&cfg, "a.test", "a.test").unwrap());
    fs::write(
        &conf,
        format!("server {{\n    root \"/d\";\n    disable_symlinks if_not_owner from=$document_root;\n{logs}}}\n"),
    )
    .unwrap();
    // The former form did not check the docroot itself.
    assert!(vhost_stale(&cfg, "a.test", "a.test").unwrap());
    let guard = crate::hosting::nginx::disable_symlinks(std::path::Path::new("/h"));
    fs::write(
        &conf,
        format!("server {{\n    root \"/d\";\n    {guard}\n{logs}}}\n"),
    )
    .unwrap();
    assert!(!vhost_stale(&cfg, "a.test", "a.test").unwrap());
    // `access_log_query off` names no log file on purpose.
    fs::write(
        &conf,
        format!(
            "server {{\n    root \"/d\";\n    {guard}\n    {}\n}}\n",
            crate::hosting::nginx::ACCESS_LOG_OFF
        ),
    )
    .unwrap();
    assert!(!vhost_stale(&cfg, "a.test", "a.test").unwrap());
}

#[test]
fn removing_a_site_removes_its_tree_only() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = cfg(tmp.path());
    prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap();
    prepare_logs(&cfg, "a.test", "b.test", "m1").unwrap();
    prepare_logs(&cfg, "c.test", "c.test", "m2").unwrap();
    remove_site_logs(&cfg, "a.test").unwrap();
    assert!(!root(&cfg).join("a.test").exists());
    assert!(root(&cfg).join("c.test/access.log").exists());
    remove_site_logs(&cfg, "a.test").unwrap();
    assert!(remove_site_logs(&cfg, "../c.test").is_err());
    assert!(remove_site_logs(&cfg, "").is_err());
}
