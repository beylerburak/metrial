//! Integration test with real php-fpm 8.2 and 8.3 containers. Runs only when
//! `METRIAL_TEST_PHP_IMAGE=mt-dbphp-php` is set (images `<name>:8.2` and `<name>:8.3`, built
//! from `tests/docker/php/Dockerfile`). Containers are named `mt-dbphp-fpm<version>`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use super::*;

const DOMAIN: &str = "t.test";

fn docker(args: &[&str]) -> std::process::Output {
    Command::new("docker").args(args).output().unwrap()
}

struct Containers(Vec<String>);

impl Drop for Containers {
    fn drop(&mut self) {
        for name in &self.0 {
            docker(&["rm", "-f", name]);
        }
    }
}

const INFO_PHP: &str = r#"<?php
echo json_encode([
  'version' => PHP_VERSION,
  'memory_limit' => ini_get('memory_limit'),
  'upload_max_filesize' => ini_get('upload_max_filesize'),
  'post_max_size' => ini_get('post_max_size'),
  'max_execution_time' => ini_get('max_execution_time'),
  'max_input_vars' => ini_get('max_input_vars'),
  'display_errors' => ini_get('display_errors'),
  'opcache_enable' => ini_get('opcache.enable'),
  'timezone' => ini_get('date.timezone'),
  'max_input_time' => ini_get('max_input_time'),
  'open_basedir' => ini_get('open_basedir'),
  'override_memory_limit' => @ini_set('memory_limit', '1G'),
  'override_basedir' => @ini_set('open_basedir', '/'),
]);
"#;

/// Requests info.php through the pool socket; `None` when the socket does not answer.
fn request(version: &str, socket: &str) -> Option<serde_json::Value> {
    let out = docker(&[
        "exec",
        "-e",
        "SCRIPT_FILENAME=/srv/site/httpdocs/info.php",
        "-e",
        "REQUEST_METHOD=GET",
        &format!("mt-dbphp-fpm{version}"),
        "cgi-fcgi",
        "-bind",
        "-connect",
        socket,
    ]);
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let body = text.split_once("\r\n\r\n")?.1;
    serde_json::from_str(body).ok()
}

fn request_retry(version: &str, socket: &str) -> Option<serde_json::Value> {
    for _ in 0..30 {
        if let Some(v) = request(version, socket) {
            return Some(v);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    None
}

fn setup(root: &Path, image: &str) -> (HostingConfig, Containers) {
    let site = root.join("site");
    fs::create_dir_all(site.join("httpdocs")).unwrap();
    fs::create_dir_all(site.join("logs")).unwrap();
    fs::write(site.join("httpdocs/info.php"), INFO_PHP).unwrap();
    for dir in [&site, &site.join("httpdocs"), &site.join("logs")] {
        Command::new("chmod").arg("777").arg(dir).status().unwrap();
    }
    let mut names = Containers(Vec::new());
    for v in ["8.2", "8.3"] {
        let pools = root.join("pools").join(v);
        fs::create_dir_all(&pools).unwrap();
        let name = format!("mt-dbphp-fpm{v}");
        docker(&["rm", "-f", &name]);
        let out = docker(&[
            "run",
            "-d",
            "--name",
            &name,
            "-v",
            &format!("{}:/srv/site", site.display()),
            "-v",
            &format!("{}:/etc/metrial-pools", pools.display()),
            &format!("{image}:{v}"),
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        names.0.push(name);
    }
    let cfg = HostingConfig {
        php_pool_dir: format!("{}/pools/{{version}}", root.display()),
        php_reload: "docker kill -s USR2 mt-dbphp-fpm{version}".into(),
        system: true,
        ..HostingConfig::dev()
    };
    (cfg, names)
}

fn pool() -> Pool<'static> {
    Pool {
        domain: DOMAIN,
        user: "www-data",
        base: Path::new("/srv/site"),
        slowlog: Path::new("/srv/slow.log"),
    }
}

#[test]
fn settings_take_effect_and_versions_switch() {
    let Ok(image) = std::env::var("METRIAL_TEST_PHP_IMAGE") else {
        eprintln!("skipped: METRIAL_TEST_PHP_IMAGE not set");
        return;
    };
    let root = PathBuf::from(format!("/tmp/mt-dbphp-php-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (cfg, _containers) = setup(&root, &image);

    // PHP on, 8.2, custom settings (incl. additional directives).
    let mut s82 = PhpSettings {
        memory_limit: "192M".into(),
        upload_max_filesize: "20M".into(),
        post_max_size: "24M".into(),
        max_execution_time: 45,
        max_input_vars: 2500,
        display_errors: true,
        timezone: "Europe/Istanbul".into(),
        ..Default::default()
    };
    s82.additional.insert("max_input_time".into(), "77".into());
    let mut socket = None;
    switch_version(&cfg, &pool(), &s82, None, Some("8.2"), |s| {
        socket = s.map(String::from);
        Ok(())
    })
    .unwrap();
    let socket82 = socket.unwrap();
    let info = request_retry("8.2", &socket82).expect("8.2 pool answers");
    assert!(info["version"].as_str().unwrap().starts_with("8.2"));
    assert_eq!(info["memory_limit"], "192M");
    assert_eq!(info["upload_max_filesize"], "20M");
    assert_eq!(info["post_max_size"], "24M");
    assert_eq!(info["max_execution_time"], "45");
    assert_eq!(info["max_input_vars"], "2500");
    assert_eq!(info["display_errors"], "1");
    assert_eq!(info["opcache_enable"], "1");
    assert_eq!(info["timezone"], "Europe/Istanbul");
    assert_eq!(info["max_input_time"], "77");
    assert_eq!(info["open_basedir"], "/srv/site/:/tmp/");
    // php_admin_* cannot be overridden by the customer's code.
    assert_eq!(info["override_memory_limit"], false);
    assert_eq!(info["override_basedir"], false);

    // Forbidden directive is rejected and nothing changes.
    let mut evil = s82.clone();
    evil.additional.insert("open_basedir".into(), "/".into());
    assert!(matches!(
        switch_version(&cfg, &pool(), &evil, Some("8.2"), Some("8.2"), |_| Ok(())),
        Err(PhpError::ForbiddenDirective(_))
    ));
    assert_eq!(
        request("8.2", &socket82).unwrap()["open_basedir"],
        "/srv/site/:/tmp/"
    );

    // Switch to 8.3 with new settings, opcache off.
    let s83 = PhpSettings {
        memory_limit: "128M".into(),
        opcache: false,
        timezone: "UTC".into(),
        ..Default::default()
    };
    let mut socket = None;
    switch_version(&cfg, &pool(), &s83, Some("8.2"), Some("8.3"), |s| {
        socket = s.map(String::from);
        // Both versions answer while nginx would be repointed: no gap.
        assert!(request("8.2", &socket82).is_some());
        Ok(())
    })
    .unwrap();
    let socket83 = socket.unwrap();
    assert_ne!(socket82, socket83);
    let info = request_retry("8.3", &socket83).expect("8.3 pool answers");
    assert!(info["version"].as_str().unwrap().starts_with("8.3"));
    assert_eq!(info["memory_limit"], "128M");
    assert_ne!(info["opcache_enable"], "1");
    assert_eq!(info["timezone"], "UTC");
    // Old pool is gone after the reload.
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(request("8.2", &socket82).is_none());
    assert!(!pool_path(&cfg, "8.2", DOMAIN).exists());

    // PHP off: pool removed, no socket.
    switch_version(&cfg, &pool(), &s83, Some("8.3"), None, |s| {
        assert!(s.is_none());
        Ok(())
    })
    .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(request("8.3", &socket83).is_none());
    assert!(existing_pools(&cfg, DOMAIN).is_empty());

    let _ = fs::remove_dir_all(&root);
}
