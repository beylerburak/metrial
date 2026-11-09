//! Rewrites of copied configuration: cron commands (paths and PHP binaries of the source) and
//! application database settings (`wp-config.php`). Pure functions; the runner logs every
//! change they report.

/// What a rewrite changed, for the run log.
pub type Changes = Vec<String>;

/// Rewrites a cron command from the source's layout to this panel's: the source home becomes
/// the new home, Plesk's PHP binaries become the distribution's (`/usr/bin/php8.4`).
pub fn cron_command(command: &str, source_home: &str, new_home: &str) -> (String, Changes) {
    let mut out = command.to_string();
    let mut changes = Vec::new();
    let source_home = source_home.trim_end_matches('/');
    let new_home = new_home.trim_end_matches('/');
    if !source_home.is_empty() && source_home != new_home && out.contains(source_home) {
        out = out.replace(source_home, new_home);
        changes.push(format!("{source_home} -> {new_home}"));
    }
    // /opt/plesk/php/8.4/bin/php -> /usr/bin/php8.4
    let marker = "/opt/plesk/php/";
    let mut rest = out.as_str();
    let mut rebuilt = String::new();
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let version: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let tail = &after[version.len()..];
        if crate::hosting::valid_php_version(&version) && tail.starts_with("/bin/php") {
            let bin_end = "/bin/php".len();
            rebuilt.push_str(&rest[..i]);
            rebuilt.push_str(&format!("/usr/bin/php{version}"));
            changes.push(format!(
                "{marker}{version}/bin/php -> /usr/bin/php{version}"
            ));
            rest = &tail[bin_end..];
        } else {
            rebuilt.push_str(&rest[..i + marker.len()]);
            rest = after;
        }
    }
    rebuilt.push_str(rest);
    if out.contains("/var/www/vhosts/") && !new_home.starts_with("/var/www/vhosts/") {
        changes.push("still refers to /var/www/vhosts: check the command".into());
    }
    (rebuilt, changes)
}

/// New database settings of an application.
#[derive(Debug, Clone)]
pub struct DbSettings {
    pub name: String,
    pub user: String,
    pub password: String,
    pub host: String,
}

fn php_single_quoted(v: &str) -> String {
    format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Sets `DB_NAME`, `DB_USER`, `DB_PASSWORD` and `DB_HOST` in a `wp-config.php`. Only plain
/// `define('DB_X', '...')` lines are touched; the rest of the file stays byte for byte. Returns
/// `None` when the file has none of them.
pub fn wp_config(text: &str, db: &DbSettings) -> Option<(String, Changes)> {
    let mut changes = Vec::new();
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let Some((key, _)) = super::sources::plesk::parse::define(line) else {
            out.push_str(line);
            continue;
        };
        let value = match key.as_str() {
            "DB_NAME" => &db.name,
            "DB_USER" => &db.user,
            "DB_PASSWORD" => &db.password,
            "DB_HOST" => &db.host,
            _ => {
                out.push_str(line);
                continue;
            }
        };
        let indent: String = line
            .chars()
            .take_while(|c| c.is_whitespace() && *c != '\n')
            .collect();
        let ending = if line.ends_with("\r\n") {
            "\r\n"
        } else if line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let trailing = line
            .trim_end()
            .rsplit_once(')')
            .map(|(_, t)| t)
            .unwrap_or(";");
        out.push_str(&format!(
            "{indent}define( '{key}', {} ){trailing}{ending}",
            php_single_quoted(value)
        ));
        changes.push(if key == "DB_PASSWORD" {
            "DB_PASSWORD set".to_string()
        } else {
            format!("{key} = {value}")
        });
    }
    (!changes.is_empty()).then_some((out, changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_paths_and_php() {
        let (c, ch) = cron_command(
            "cd /var/www/vhosts/a.com/httpdocs && /opt/plesk/php/8.4/bin/php -q wp-cron.php >/dev/null 2>&1",
            "/var/www/vhosts/a.com",
            "/srv/vhosts/a.com",
        );
        assert_eq!(
            c,
            "cd /srv/vhosts/a.com/httpdocs && /usr/bin/php8.4 -q wp-cron.php >/dev/null 2>&1"
        );
        assert_eq!(ch.len(), 2);
        let (c, ch) = cron_command(
            "php /var/www/vhosts/a.com/x.php",
            "/var/www/vhosts/a.com",
            "/var/www/vhosts/a.com",
        );
        assert_eq!(c, "php /var/www/vhosts/a.com/x.php");
        assert!(ch.is_empty());
        let (c, _) = cron_command("/opt/plesk/php/8.4/lib/x /opt/plesk/php/x", "/h", "/h");
        assert_eq!(c, "/opt/plesk/php/8.4/lib/x /opt/plesk/php/x");
    }

    #[test]
    fn wp_config_rewrite_keeps_the_rest() {
        let text = "<?php\n/** comment */\ndefine( 'DB_NAME', 'bi_xu7se' );\r\ndefine('DB_USER','bi_vlizq');\n  define( 'DB_PASSWORD', 'o\\'ld' );\ndefine( 'DB_HOST', 'localhost:3306' );\ndefine( 'AUTH_KEY', 'k' );\n$table_prefix = 'x_';\n";
        let db = DbSettings {
            name: "m12_bi_xu7se".into(),
            user: "m12_bi_xu7se".into(),
            password: "p'w\\d".into(),
            host: "localhost".into(),
        };
        let (out, ch) = wp_config(text, &db).unwrap();
        assert!(out.contains("define( 'DB_NAME', 'm12_bi_xu7se' );\r\n"));
        assert!(out.contains("define( 'DB_USER', 'm12_bi_xu7se' );\n"));
        assert!(out.contains("  define( 'DB_PASSWORD', 'p\\'w\\\\d' );\n"));
        assert!(out.contains("define( 'DB_HOST', 'localhost' );"));
        assert!(out.contains("define( 'AUTH_KEY', 'k' );"));
        assert!(out.contains("$table_prefix = 'x_';"));
        assert!(out.starts_with("<?php\n/** comment */\n"));
        assert_eq!(ch.len(), 4);
        assert!(
            !ch.join(" ").contains("p'w"),
            "the password is never logged"
        );
        assert!(wp_config("<?php echo 1;", &db).is_none());
    }
}
