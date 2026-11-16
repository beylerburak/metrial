//! Pool rendering with per-subscription settings.

use std::fmt::Write;

use super::{PhpError, PhpSettings, Pool, render_base};

/// Socket for a pool of a given PHP version. Version-specific, so the old and new pool can
/// coexist while a version switch is in flight and nginx is repointed in between.
pub fn versioned_socket_path(version: &str, domain: &str) -> String {
    format!("/run/php/metrial-{domain}-{version}.sock")
}

/// Full pool file: isolation + settings. Panel-controlled values use `php_admin_*` (customer
/// code cannot override them with `ini_set`); additional directives use `php_value`/`php_flag`.
/// Fails before producing anything when the settings do not validate.
pub fn render_pool_with(
    p: &Pool,
    version: &str,
    settings: &PhpSettings,
) -> Result<String, PhpError> {
    let s = settings.validate()?;
    let mut out = render_base(p, &versioned_socket_path(version, p.domain));
    let flag = |b: bool| if b { "on" } else { "off" };
    let _ = write!(
        out,
        "php_admin_value[memory_limit] = {}\n\
         php_admin_value[upload_max_filesize] = {}\n\
         php_admin_value[post_max_size] = {}\n\
         php_admin_value[max_execution_time] = {}\n\
         php_admin_value[max_input_vars] = {}\n\
         php_admin_value[date.timezone] = {}\n\
         php_admin_flag[display_errors] = {}\n\
         php_admin_flag[opcache.enable] = {}\n",
        s.memory_limit,
        s.upload_max_filesize,
        s.post_max_size,
        s.max_execution_time,
        s.max_input_vars,
        s.timezone,
        flag(s.display_errors),
        flag(s.opcache),
    );
    if let Some(from) = &s.mail_from {
        // PHP mail() leaves with the site's own domain as envelope sender (SPF, DKIM, bounces).
        let _ = writeln!(
            out,
            "php_admin_value[sendmail_path] = /usr/sbin/sendmail -t -i -f {from}"
        );
    }
    for (key, (value, is_flag)) in &s.additional {
        let kind = if *is_flag { "php_flag" } else { "php_value" };
        let _ = writeln!(out, "{kind}[{key}] = {value}");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, path::Path};

    use super::*;

    fn pool() -> Pool<'static> {
        Pool {
            domain: "a.test",
            user: "m1",
            base: Path::new("/var/www/vhosts/a.test"),
            slowlog: Path::new("/var/log/metrial/sites/a.test/php-slow.log"),
        }
    }

    #[test]
    fn renders_settings_and_keeps_isolation() {
        let mut additional = BTreeMap::new();
        additional.insert("max_input_time".to_string(), "90".to_string());
        additional.insert("pcre.jit".to_string(), "off".to_string());
        let conf = render_pool_with(
            &pool(),
            "8.3",
            &PhpSettings {
                memory_limit: "512m".into(),
                display_errors: true,
                timezone: "Europe/Istanbul".into(),
                additional,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(conf.contains("listen = /run/php/metrial-a.test-8.3.sock"));
        assert!(conf.contains("open_basedir] = /var/www/vhosts/a.test/:/tmp/"));
        assert!(conf.contains("php_admin_value[memory_limit] = 512M\n"));
        assert!(conf.contains("php_admin_value[date.timezone] = Europe/Istanbul\n"));
        assert!(conf.contains("php_admin_flag[display_errors] = on\n"));
        assert!(conf.contains("php_admin_flag[opcache.enable] = on\n"));
        assert!(conf.contains("php_value[max_input_time] = 90\n"));
        assert!(conf.contains("php_flag[pcre.jit] = off\n"));
        // open_basedir appears exactly once: the panel's own line.
        assert_eq!(conf.matches("open_basedir").count(), 1);
        assert!(
            !conf.contains("sendmail_path"),
            "server default without a sender"
        );
    }

    #[test]
    fn renders_the_envelope_sender() {
        let s = PhpSettings {
            mail_from: Some("noreply@a.test".into()),
            ..Default::default()
        };
        let conf = render_pool_with(&pool(), "8.3", &s).unwrap();
        assert!(conf.contains(
            "php_admin_value[sendmail_path] = /usr/sbin/sendmail -t -i -f noreply@a.test\n"
        ));
    }

    #[test]
    fn refuses_forbidden_directive() {
        let mut s = PhpSettings::default();
        s.additional.insert("disable_functions".into(), "".into());
        assert!(matches!(
            render_pool_with(&pool(), "8.3", &s),
            Err(PhpError::ForbiddenDirective(_))
        ));
    }
}
