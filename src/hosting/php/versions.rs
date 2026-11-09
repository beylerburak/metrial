//! Which PHP versions are installed. On a server: `/etc/php/<version>/fpm` directories
//! (Debian/Ubuntu packages). In dev or for custom layouts: `METRIAL_PHP_VERSIONS=8.2,8.3`.

use std::{fs, path::Path};

use super::HostingConfig;
use crate::hosting::validate::valid_php_version;

const SERVER_ROOT: &str = "/etc/php";

fn version_key(v: &str) -> (u32, u32) {
    let mut p = v.split('.').map(|n| n.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// Versions with an `fpm` directory under `root`, oldest first.
pub fn scan(root: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|v| valid_php_version(v) && root.join(v).join("fpm").is_dir())
        .collect();
    found.sort_by_key(|v| version_key(v));
    found
}

fn parse_list(list: &str) -> Vec<String> {
    let mut v: Vec<String> = list
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| valid_php_version(s))
        .collect();
    v.sort_by_key(|s| version_key(s));
    v.dedup();
    v
}

/// Installed PHP-FPM versions, oldest first. The env list wins; otherwise scan `/etc/php` on a
/// server (`cfg.system`); in dev without a list there are none.
pub fn installed_versions(cfg: &HostingConfig) -> Vec<String> {
    match std::env::var("METRIAL_PHP_VERSIONS") {
        Ok(list) if !list.trim().is_empty() => parse_list(&list),
        _ if cfg.system => scan(Path::new(SERVER_ROOT)),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_fpm_dirs_in_version_order() {
        let root = std::env::temp_dir().join(format!("metrial-phpv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for v in ["8.3", "7.4", "8.10", "8.2"] {
            fs::create_dir_all(root.join(v).join("fpm")).unwrap();
        }
        fs::create_dir_all(root.join("8.1").join("cli")).unwrap(); // CLI only: not usable
        fs::create_dir_all(root.join("mods-available").join("fpm")).unwrap();
        assert_eq!(scan(&root), ["7.4", "8.2", "8.3", "8.10"]);
        let _ = fs::remove_dir_all(&root);
        assert!(scan(&root).is_empty());
    }

    #[test]
    fn parses_env_list() {
        assert_eq!(parse_list("8.3, 8.2,bad,8.3,../x"), ["8.2", "8.3"]);
    }
}
