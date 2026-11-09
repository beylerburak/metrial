use std::path::PathBuf;

/// Where sites and web server config live. Dev defaults stay inside the repo (`var/`);
/// a server sets the env vars to the real system paths.
#[derive(Clone, Debug)]
pub struct HostingConfig {
    /// Panel-owned TLS state and HTTP-01 challenges.
    pub tls_dir: PathBuf,
    /// ACME directory: Let's Encrypt production in system mode, staging otherwise (dev).
    pub acme_directory_url: String,
    /// Contact email registered with the ACME account (`METRIAL_ACME_EMAIL`).
    pub acme_contact: Option<String>,
    /// Extra PEM trust anchor for a private ACME server such as Pebble (`METRIAL_ACME_CA_ROOT`).
    pub acme_ca_root: Option<PathBuf>,
    /// `<vhosts_root>/<domain>/{httpdocs,logs}`
    pub vhosts_root: PathBuf,
    /// One `<domain>.conf` per site, included by nginx.
    pub nginx_sites: PathBuf,
    /// Run `nginx -t` and `nginx -s reload` after writing config.
    pub reload_nginx: bool,
    /// Root-only actions: create system users, chown/chmod, reload PHP-FPM.
    pub system: bool,
    /// PHP-FPM pool directory; `{version}` is replaced by the PHP version.
    pub php_pool_dir: String,
    /// Command (split on whitespace, no shell) that reloads PHP-FPM; `{version}` is replaced.
    pub php_reload: String,
    /// Allow `file://` repository URLs: always in dev mode, on a server only with
    /// `METRIAL_GIT_ALLOW_FILE=1` (tests). Never enable it where users can add repositories.
    pub git_allow_file: bool,
    /// Public base URL of the panel (`METRIAL_PUBLIC_URL`), used to build webhook URLs.
    pub public_url: Option<String>,
    /// Roundcube is installed (`METRIAL_WEBMAIL=1`, `scripts/install.sh --mail`): every mail-enabled
    /// domain gets a `webmail.<domain>` server block. See `docs/mail.md`.
    pub webmail: bool,
    /// Document root of Roundcube (`METRIAL_WEBMAIL_ROOT`; the package's `public_html`).
    pub webmail_root: PathBuf,
    /// PHP-FPM socket of Roundcube's own pool (`METRIAL_WEBMAIL_SOCKET`).
    pub webmail_socket: String,
}

impl HostingConfig {
    pub fn from_env() -> Self {
        let var = |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
        let flag = |key: &str| std::env::var(key).is_ok_and(|v| v == "1");
        Self {
            tls_dir: PathBuf::from(var("METRIAL_TLS_DIR", "var/tls")),
            acme_directory_url: var(
                "METRIAL_ACME_DIRECTORY_URL",
                if flag("METRIAL_SYSTEM") {
                    super::tls::LE_PRODUCTION
                } else {
                    super::tls::LE_STAGING
                },
            ),
            acme_contact: std::env::var("METRIAL_ACME_EMAIL")
                .ok()
                .map(|e| e.trim().to_string())
                .filter(|e| super::tls::valid_contact(e)),
            acme_ca_root: std::env::var("METRIAL_ACME_CA_ROOT")
                .ok()
                .filter(|p| !p.trim().is_empty())
                .map(PathBuf::from),
            vhosts_root: PathBuf::from(var("METRIAL_VHOSTS_ROOT", "var/vhosts")),
            nginx_sites: PathBuf::from(var("METRIAL_NGINX_SITES", "var/nginx/sites")),
            reload_nginx: flag("METRIAL_NGINX_RELOAD"),
            system: flag("METRIAL_SYSTEM"),
            php_pool_dir: var("METRIAL_PHP_POOL_DIR", "var/php/pool.d"),
            php_reload: var("METRIAL_PHP_RELOAD", "systemctl reload php{version}-fpm"),
            git_allow_file: !flag("METRIAL_SYSTEM") || flag("METRIAL_GIT_ALLOW_FILE"),
            public_url: std::env::var("METRIAL_PUBLIC_URL")
                .ok()
                .map(|u| u.trim().trim_end_matches('/').to_string())
                .filter(|u| !u.is_empty()),
            webmail: flag("METRIAL_WEBMAIL"),
            webmail_root: PathBuf::from(var(
                "METRIAL_WEBMAIL_ROOT",
                "/var/lib/roundcube/public_html",
            )),
            webmail_socket: var("METRIAL_WEBMAIL_SOCKET", "/run/php/metrial-webmail.sock"),
        }
    }

    #[cfg(test)]
    pub fn dev() -> Self {
        Self {
            tls_dir: "var/tls".into(),
            acme_directory_url: super::tls::LE_STAGING.into(),
            acme_contact: None,
            acme_ca_root: None,
            vhosts_root: "var/vhosts".into(),
            nginx_sites: "var/nginx/sites".into(),
            reload_nginx: false,
            system: false,
            php_pool_dir: "var/php/pool.d".into(),
            php_reload: "systemctl reload php{version}-fpm".into(),
            git_allow_file: true,
            public_url: None,
            webmail: false,
            webmail_root: "/var/lib/roundcube/public_html".into(),
            webmail_socket: "/run/php/metrial-webmail.sock".into(),
        }
    }
}
