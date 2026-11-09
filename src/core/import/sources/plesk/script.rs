//! The read-only shell scripts the Plesk source runs (fed to `bash -s` on stdin, output on
//! stdout). They only read: `plesk db` SELECTs, `plesk version`, `plesk bin site
//! --show-php-settings`, `crontab -l`, `grep`/`awk` of files, `mail_auth_view`. Nothing is
//! written on the source, not even a temporary file.
//!
//! Output format: a section starts with a line `@@<name>`; table sections hold `plesk db -N -B`
//! rows (tab-separated, MySQL backslash escapes); text sections prefix every line with `|`, so
//! a source file can never start a section of its own.

/// Shared helpers at the top of every script.
const PRELUDE: &str = r#"set -u
export LC_ALL=C
q() { plesk db --default-character-set=utf8mb4 -N -B -e "$1"; }
txt() { sed 's/^/|/'; }
ok_name() { [[ $1 =~ ^[A-Za-z0-9._-]+$ ]]; }
"#;

/// Probe: is this a Plesk server, and which version.
pub const PROBE: &str = r#"export LC_ALL=C
if ! command -v plesk >/dev/null 2>&1; then echo "plesk command not found: not a Plesk server" >&2; exit 3; fi
plesk version 2>/dev/null | sed -n 's/^ *Product version: *//p' | head -n1
"#;

/// Discovery: one row per subscription (a domain that is not inside another webspace).
pub fn discover() -> String {
    format!(
        "{PRELUDE}{}",
        r#"echo "@@subscriptions"
q "SELECT d.name, d.status, d.htype, c.login, c.pname, c.cname, c.email,
  IFNULL((SELECT t.name FROM Subscriptions s JOIN PlansSubscriptions ps ON ps.subscription_id = s.id
          JOIN Templates t ON t.id = ps.plan_id AND t.type = 'domain'
          WHERE s.object_type = 'domain' AND s.object_id = d.id LIMIT 1), ''),
  IFNULL(h.php_handler_id, ''), IF(h.php = 'true', 1, 0),
  (SELECT count(*) FROM data_bases b JOIN domains x ON x.id = b.dom_id WHERE x.id = d.id OR x.webspace_id = d.id),
  (SELECT count(*) FROM mail m JOIN domains x ON x.id = m.dom_id WHERE (x.id = d.id OR x.webspace_id = d.id) AND m.postbox = 'true'),
  (SELECT count(*) FROM domains x WHERE x.webspace_id = d.id)
   + (SELECT count(*) FROM subdomains s2 JOIN domains x ON x.id = s2.dom_id WHERE x.id = d.id OR x.webspace_id = d.id)
   + (SELECT count(*) FROM domain_aliases a JOIN domains x ON x.id = a.dom_id WHERE x.id = d.id OR x.webspace_id = d.id),
  IFNULL((SELECT sum(u.httpdocs + GREATEST(u.mysql_dbases, u.dbases) + u.mailboxes) FROM disk_usage u JOIN domains x ON x.id = u.dom_id
          WHERE x.id = d.id OR x.webspace_id = d.id), d.real_size),
  IF(c.type = 'admin', 1, 0)
FROM domains d JOIN clients c ON c.id = d.cl_id LEFT JOIN hosting h ON h.dom_id = d.id
WHERE d.webspace_id = 0 ORDER BY d.name"
"#
    )
}

/// Inventory of one subscription. `domain` must be a validated domain name (it is quoted, and
/// its charset cannot break the SQL string either). With `secrets`, mailbox passwords and the
/// certificate key are included.
pub fn inventory(domain: &str, secrets: bool) -> String {
    let d = super::super::super::ssh::quote(domain);
    let secret_part = if secrets {
        format!("{MAILPW_AWK}{SECRETS}")
    } else {
        String::new()
    };
    format!(
        "{PRELUDE}D={d}\nSECRETS={}\n{INVENTORY}{secret_part}",
        u8::from(secrets)
    )
}

const INVENTORY: &str = r#"ID=$(q "SELECT id FROM domains WHERE name = '$D' AND webspace_id = 0")
if [ -z "$ID" ]; then echo "no subscription $D on this server" >&2; exit 3; fi
IN="(SELECT x.id FROM domains x WHERE x.id = $ID OR x.webspace_id = $ID)"
echo "@@domain"
q "SELECT d.name, d.status, d.htype, IFNULL(h.php_handler_id, ''), IF(h.php = 'true', 1, 0),
  IFNULL(h.www_root, ''), IFNULL(s.login, ''), IFNULL(s.home, '')
  FROM domains d LEFT JOIN hosting h ON h.dom_id = d.id LEFT JOIN sys_users s ON s.id = h.sys_user_id
  WHERE d.id = $ID"
echo "@@client"
q "SELECT c.login, c.pname, c.cname, c.email, c.phone, c.type FROM clients c JOIN domains d ON d.cl_id = c.id WHERE d.id = $ID"
echo "@@plan"
q "SELECT IFNULL((SELECT t.name FROM Subscriptions s JOIN PlansSubscriptions ps ON ps.subscription_id = s.id
  JOIN Templates t ON t.id = ps.plan_id AND t.type = 'domain' WHERE s.object_type = 'domain' AND s.object_id = $ID LIMIT 1), '')"
echo "@@limits"
q "SELECT l.limit_name, l.value FROM Limits l JOIN SubscriptionProperties p ON p.name = 'limitsId' AND p.value = l.id
  JOIN Subscriptions s ON s.id = p.subscription_id WHERE s.object_type = 'domain' AND s.object_id = $ID"
echo "@@usage"
q "SELECT IFNULL(sum(u.httpdocs), 0), IFNULL(sum(GREATEST(u.mysql_dbases, u.dbases)), 0), IFNULL(sum(u.mailboxes), 0) FROM disk_usage u WHERE u.dom_id IN $IN"
echo "@@sites"
q "SELECT d.name, d.htype, IF(d.parentDomainId <> 0, 1, 0), IFNULL(h.www_root, '') FROM domains d
  LEFT JOIN hosting h ON h.dom_id = d.id WHERE d.webspace_id = $ID ORDER BY d.id"
echo "@@subdomains"
q "SELECT s.name, d.name, IFNULL(s.www_root, '') FROM subdomains s JOIN domains d ON d.id = s.dom_id WHERE d.id IN $IN"
echo "@@aliases"
q "SELECT a.name, d.name, a.web, a.mail FROM domain_aliases a JOIN domains d ON d.id = a.dom_id WHERE d.id IN $IN"
echo "@@databases"
q "SELECT b.id, b.name, b.type, IFNULL(ds.host, '') FROM data_bases b LEFT JOIN DatabaseServers ds ON ds.id = b.db_server_id
  WHERE b.dom_id IN $IN ORDER BY b.id"
echo "@@dbusers"
q "SELECT u.login, u.db_id FROM db_users u WHERE u.dom_id IN $IN"
echo "@@mail"
q "SELECT m.id, d.name, m.mail_name, m.postbox, m.mail_group, m.autoresponder, m.mbox_quota FROM mail m
  JOIN domains d ON d.id = m.dom_id WHERE d.id IN $IN ORDER BY m.id"
echo "@@mailaliases"
q "SELECT a.mn_id, a.alias FROM mail_aliases a JOIN mail m ON m.id = a.mn_id WHERE m.dom_id IN $IN"
echo "@@redirects"
q "SELECT r.mn_id, r.address FROM mail_redir r JOIN mail m ON m.id = r.mn_id WHERE m.dom_id IN $IN"
echo "@@responders"
q "SELECT r.mn_id, r.resp_on, r.subject, r.text, IFNULL(r.endDate, '') FROM mail_resp r JOIN mail m ON m.id = r.mn_id
  WHERE m.dom_id IN $IN"
echo "@@domparams"
q "SELECT d.name, p.param, p.val FROM dom_param p JOIN domains d ON d.id = p.dom_id
  WHERE d.id IN $IN AND p.param IN ('nonexist_mail', 'catch_addr')"
echo "@@maildu"
for N in $(q "SELECT DISTINCT d.name FROM mail m JOIN domains d ON d.id = m.dom_id WHERE d.id IN $IN AND m.postbox = 'true'"); do
  ok_name "$N" || continue
  for B in /var/qmail/mailnames/"$N"/*/Maildir; do
    [ -d "$B" ] || continue
    L=${B%/Maildir}; L=${L##*/}
    printf '%s\t%s\t%s\n' "$N" "$L" "$(nice -n 19 du -sb -- "$B" 2>/dev/null | cut -f1)"
  done
done
U=$(q "SELECT IFNULL(s.login, '') FROM hosting h JOIN sys_users s ON s.id = h.sys_user_id WHERE h.dom_id = $ID")
echo "@@cron"
if [ -n "$U" ] && ok_name "$U"; then crontab -l -u "$U" 2>/dev/null | txt; fi
echo "@@php"
PHP=$(q "SELECT IF(php = 'true', 1, 0) FROM hosting WHERE dom_id = $ID")
if [ "$PHP" = 1 ]; then plesk bin site --show-php-settings "$D" 2>/dev/null | txt; fi
echo "@@wpconfig"
HOME_DIR=$(q "SELECT IFNULL(s.home, '') FROM hosting h JOIN sys_users s ON s.id = h.sys_user_id WHERE h.dom_id = $ID")
if [ -n "$HOME_DIR" ] && [[ $HOME_DIR =~ ^/[A-Za-z0-9._/-]+$ ]] && [[ $HOME_DIR != *..* ]]; then
  for R in $(q "SELECT IFNULL(h.www_root, '') FROM hosting h WHERE h.dom_id IN $IN"); do
    [[ $R == "$HOME_DIR"/* ]] || continue
    [[ $R =~ ^/[A-Za-z0-9._/-]+$ ]] && [[ $R != *..* ]] || continue
    F="$R/wp-config.php"
    [ -f "$F" ] && [ ! -L "$F" ] || continue
    echo "|#file ${F#"$HOME_DIR"/}"
    grep -E "^[[:space:]]*define[[:space:]]*\([[:space:]]*['\"]DB_(NAME|USER|HOST)['\"]" -- "$F" 2>/dev/null | head -n 10 | txt
  done
fi
echo "@@certificate"
CONF=/etc/nginx/plesk.conf.d/vhosts/$D.conf
CERT=""
if [ -f "$CONF" ]; then
  CERT=$(sed -n 's/^[[:space:]]*ssl_certificate[[:space:]]\+"\{0,1\}\([^";]*\)"\{0,1\};.*/\1/p' "$CONF" | head -n1)
fi
case "$CERT" in
  /usr/local/psa/var/certificates/*)
    if [[ $CERT =~ ^/usr/local/psa/var/certificates/[A-Za-z0-9._-]+$ ]] && [ -f "$CERT" ]; then
      awk '/-----BEGIN CERTIFICATE-----/,/-----END CERTIFICATE-----/' "$CERT" | txt
    fi ;;
esac
"#;

const SECRETS: &str = r#"echo "@@certificate_key"
case "$CERT" in
  /usr/local/psa/var/certificates/*)
    if [[ $CERT =~ ^/usr/local/psa/var/certificates/[A-Za-z0-9._-]+$ ]] && [ -f "$CERT" ]; then
      awk '/-----BEGIN [A-Z ]*PRIVATE KEY-----/,/-----END [A-Z ]*PRIVATE KEY-----/' "$CERT" | txt
    fi ;;
esac
echo "@@mailpw"
{
  echo "== ours =="
  q "SELECT lower(concat(m.mail_name, '@', d.name)) FROM mail m JOIN domains d ON d.id = m.dom_id
    WHERE d.id IN $IN AND m.postbox = 'true'"
  echo "== all =="
  q "SELECT lower(concat(m.mail_name, '@', d.name)) FROM mail m JOIN domains d ON d.id = m.dom_id WHERE m.postbox = 'true'"
  echo "== rows =="
  /usr/local/psa/admin/bin/mail_auth_view 2>/dev/null
} | awk -F'|' "$MAILPW_AWK"
"#;

/// Filters `mail_auth_view` (which cuts long addresses to its column width, so it can't be
/// grepped for `@domain`) down to what the parser needs to match rows to mailboxes safely: the
/// rows whose address is the start of (or equal to) one of this subscription's addresses, the
/// uncut rows of other mailboxes that also start that way, and those mailboxes' full addresses
/// (`#name` lines). Input: `== ours ==`, `== all ==` (full addresses from the `psa` DB) and
/// `== rows ==` sections. Uses only POSIX awk (gawk on RHEL, mawk on Debian).
const MAILPW_AWK: &str = r##"MAILPW_AWK='
$0 == "== ours ==" { s = 1; next }
$0 == "== all ==" { s = 2; next }
$0 == "== rows ==" { s = 3; next }
s == 1 { ours[++no] = $0; next }
s == 2 { all[++na] = $0; isall[$0] = 1; next }
s == 3 && NF >= 4 && $1 == "" {
  t = tolower($2); gsub(/^[ \t]+|[ \t]+$/, "", t); sub(/[.][.][.]$/, "", t)
  if (t != "") { row[++nr] = $0; txt[nr] = t }
}
END {
  for (r = 1; r <= nr; r++) for (i = 1; i <= no; i++) if (index(ours[i], txt[r]) == 1) { first[r] = 1; pre[txt[r]] = 1; break }
  for (r = 1; r <= nr; r++) {
    keep = (r in first)
    if (!keep && (txt[r] in isall)) for (p in pre) if (index(txt[r], p) == 1) { keep = 1; break }
    if (keep) print "|" row[r]
  }
  for (j = 1; j <= na; j++) for (p in pre) if (index(all[j], p) == 1) { print "|#name " all[j]; break }
}'
"##;

/// Fixed excludes of the home tar: Plesk's own folders and things that must not move
/// (logs, statistics, SSH keys, scanner markers).
pub const HOME_EXCLUDES: &[&str] = &[
    "logs",
    "conf",
    "statistics",
    "error_docs",
    "tmp",
    ".ssh",
    ".imunify_patch_id",
    ".myimunify_id",
    "anon_ftp",
    "pd",
    "private_tmp",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_quotes_the_domain_and_reads_secrets_only_when_asked() {
        let s = inventory("example.com", false);
        assert!(s.contains("D='example.com'"));
        assert!(!s.contains("mail_auth_view"));
        assert!(!s.contains("PRIVATE KEY"));
        let s = inventory("example.com", true);
        assert!(s.contains("mail_auth_view"));
    }

    #[test]
    fn scripts_only_read() {
        // A cheap tripwire: none of the scripts may contain a writing SQL verb or a redirect
        // into a file.
        for s in [
            discover(),
            inventory("example.com", true),
            PROBE.to_string(),
        ] {
            let upper = s.to_uppercase();
            for verb in [
                "INSERT ",
                "UPDATE ",
                "DELETE ",
                "DROP ",
                "ALTER ",
                "CREATE ",
                "REPLACE ",
                "TRUNCATE ",
            ] {
                assert!(!upper.contains(verb), "{verb} in script");
            }
            for line in s.lines() {
                let l = line
                    .trim()
                    .replace("2>/dev/null", "")
                    .replace(">/dev/null", "");
                let l = l.as_str();
                assert!(
                    !l.contains("> /") && !l.contains(">/") && !l.contains(">>"),
                    "write in: {l}"
                );
            }
            for cmd in [
                " rm ", "mv ", "cp ", "tee ", "--update", "--create", "--remove",
            ] {
                assert!(!s.contains(cmd), "{cmd} in script");
            }
        }
    }
}
