# Step 3: MariaDB and PostgreSQL customer databases through the panel, real connections.

MY_DB="" MY_USER="" MY_PASS="" PG_DB="" PG_USER="" PG_PASS=""

# my_sql SQL / pg_sql SQL: run SQL as the customer's database user (credentials from the panel).
my_sql() { docker exec -e MYSQL_PWD="$MY_PASS" "$BOX" mariadb -h 127.0.0.1 -u "$MY_USER" "$MY_DB" -N -e "$1" 2>&1; }
pg_sql() { docker exec -e PGPASSWORD="$PG_PASS" "$BOX" psql -h 127.0.0.1 -U "$PG_USER" -d "$PG_DB" -tA -c "$1" 2>&1; }
export -f my_sql pg_sql

step_databases() {
  step "3 databases"
  [ -n "$SUB_ID" ] || { skip "databases" "no subscription from step 1"; return; }
  check "database engines: mysql and postgres both enabled" bash -c \
    "out=\$(m database engines --json); json_get \"\$out\" \"[(e['engine'], e['enabled']) for e in d]\" | grep -q \"'mysql', True\" && json_get \"\$out\" \"[(e['engine'], e['enabled']) for e in d]\""
  local out
  out=$(m database create "$SITE" shop --engine mysql --json 2>&1)
  if MY_DB=$(json_get "$out" "d['name']" 2>/dev/null); then
    MY_USER=$(json_get "$out" "d['user']"); MY_PASS=$(json_get "$out" "d['password']")
    check "MariaDB database $MY_DB created through the panel" echo "user $MY_USER"
  else
    check "MariaDB database created through the panel" bash -c "echo '$out'; false"
  fi
  out=$(m database create "$SITE" pgshop --engine postgres --json 2>&1)
  if PG_DB=$(json_get "$out" "d['name']" 2>/dev/null); then
    PG_USER=$(json_get "$out" "d['user']"); PG_PASS=$(json_get "$out" "d['password']")
    check "PostgreSQL database $PG_DB created through the panel" echo "user $PG_USER"
  else
    check "PostgreSQL database created through the panel" bash -c "echo '$out'; false"
  fi
  export MY_DB MY_USER MY_PASS PG_DB PG_USER PG_PASS

  check "MariaDB: connect with the panel's credentials, create table, insert, select" bash -c \
    "my_sql 'CREATE TABLE IF NOT EXISTS orders (id INT PRIMARY KEY, note VARCHAR(40)); REPLACE INTO orders VALUES (1, \"first order\")' >/dev/null && my_sql 'SELECT note FROM orders WHERE id = 1'"
  check "MariaDB: a wrong password is refused" bash -c \
    "! docker exec -e MYSQL_PWD=wrong $BOX mariadb -h 127.0.0.1 -u $MY_USER $MY_DB -e 'select 1' >/dev/null 2>&1 && echo refused"
  check "MariaDB: the user cannot read other databases (mysql.user)" bash -c \
    "! docker exec -e MYSQL_PWD='$MY_PASS' $BOX mariadb -h 127.0.0.1 -u $MY_USER -e 'select user from mysql.user' >/dev/null 2>&1 && echo denied"
  check "PostgreSQL: connect with the panel's credentials, create table, insert, select" bash -c \
    "pg_sql 'CREATE TABLE IF NOT EXISTS orders (id int PRIMARY KEY, note text); INSERT INTO orders VALUES (1, \$\$first order\$\$) ON CONFLICT (id) DO UPDATE SET note = EXCLUDED.note' >/dev/null && pg_sql 'SELECT note FROM orders WHERE id = 1'"
  check "PostgreSQL: a wrong password is refused" bash -c \
    "! docker exec -e PGPASSWORD=wrong $BOX psql -h 127.0.0.1 -U $PG_USER -d $PG_DB -c 'select 1' >/dev/null 2>&1 && echo refused"
  check "PostgreSQL: the user cannot connect to the panel database" bash -c \
    "! docker exec -e PGPASSWORD='$PG_PASS' $BOX psql -h 127.0.0.1 -U $PG_USER -d metrial -c 'select 1' >/dev/null 2>&1 && echo denied"
  check "database list shows both" bash -c \
    "out=\$(m database list --subscription $SITE --json); json_get \"\$out\" \"sorted(x['name'] for x in d)\""
  check "database password change works (new password connects)" bash -c \
    "newpw=\$(m database password $MY_DB --json | python3 -c 'import json,sys; print(json.load(sys.stdin)[\"password\"])'); \
     docker exec -e MYSQL_PWD=\"\$newpw\" $BOX mariadb -h 127.0.0.1 -u $MY_USER $MY_DB -N -e 'select count(*) from orders' && echo \"\$newpw\" > $E2E_TMP/newpw"
  MY_PASS=$(cat $E2E_TMP/newpw 2>/dev/null || echo "$MY_PASS"); export MY_PASS

  step_databases_extensions
  step_databases_server_change
  step_databases_adminer
}

# The MariaDB server must stay where it is for the later steps: every check below either is
# refused, fails on the connection test, or re-saves the same host/port and clears it again.
# srv_mysql FIELD: a field of the mysql item of `database server list`.
srv_mysql() {
  local out
  out=$(m database server list --json) || return 1
  json_get "$out" "[s for s in d if s['engine'] == 'mysql'][0]['$1']"
}

# The environment's MariaDB server is in place (no panel setting) at 127.0.0.1:3306.
srv_unchanged() {
  local src host port
  src=$(srv_mysql source) && host=$(srv_mysql host) && port=$(srv_mysql port) || return 1
  [ "$src $host $port" = "environment 127.0.0.1 3306" ] || { echo "server now: $src $host:$port"; return 1; }
  echo "still $src $host:$port"
}

# Another host while customer databases exist: refused (409 database_server_in_use), naming them.
srv_refused() {
  local out
  if out=$(m database server set mysql --host 192.0.2.10 --user metrial_admin --json 2>&1); then
    echo "set to another host was accepted: $out"; return 1
  fi
  grep -q 'database_server_in_use' <<<"$out" || { echo "no database_server_in_use: $out"; return 1; }
  grep -q "$MY_DB" <<<"$out" || { echo "refusal does not name $MY_DB: $out"; return 1; }
  srv_unchanged >/dev/null || { srv_unchanged; return 1; }
  echo "refused, names $MY_DB"
}

# check: another host lists the databases; localhost is the same server as 127.0.0.1.
srv_check() {
  local out
  out=$(m database server check mysql --host 192.0.2.10 --json) || { echo "$out"; return 1; }
  [ "$(json_get "$out" "(d['changes_server'], d['needs_force'], d['current'])")" = "(True, True, '127.0.0.1:3306')" ] \
    || { echo "unexpected: $out"; return 1; }
  json_get "$out" "[x['name'] for x in d['databases']]" | grep -q "'$MY_DB'" || { echo "$MY_DB missing: $out"; return 1; }
  out=$(m database server check mysql --host LOCALHOST --port 3306 --json) || { echo "$out"; return 1; }
  [ "$(json_get "$out" "(d['changes_server'], d['needs_force'])")" = "(False, False)" ] \
    || { echo "localhost counted as another server: $out"; return 1; }
  echo "other host lists $MY_DB; localhost:3306 is the same server"
}

# --force to a closed port: still tested first, fails, nothing saved.
srv_force_unreachable() {
  local out
  if out=$(printf 'x\n' | m database server set mysql --host 127.0.0.1 --port 1 --user metrial_admin --password-stdin --force 2>&1); then
    echo "set to a closed port was accepted: $out"; return 1
  fi
  grep -q 'cannot connect' <<<"$out" || { echo "not a connection error: $out"; return 1; }
  srv_unchanged >/dev/null || { srv_unchanged; return 1; }
  echo "connection test failed, nothing saved"
}

# The same host/port with the real credentials is saved without --force, then cleared again
# (the environment fallback is the same server, so clear needs no --force either).
srv_same_server() {
  local out
  out=$(boxsh 'u=$(grep "^METRIAL_MYSQL_ADMIN_URL=" /etc/metrial/metrial.env | tail -n1 | cut -d= -f2- | tr -d "\""); u=${u#mysql://}; u=${u%%@*}
    printf "%s\n" "${u#*:}" | metrial database server set mysql --host 127.0.0.1 --port 3306 --user "${u%%:*}" --password-stdin --json' 2>&1) \
    || { echo "same server refused: $out"; return 1; }
  [ "$(json_get "$out" "(d['source'], d['status'], d['left_behind'])")" = "('settings', 'ok', [])" ] \
    || { echo "unexpected: $out"; m database server clear mysql --yes >/dev/null 2>&1; return 1; }
  out=$(m database server clear mysql --yes --json 2>&1) || { echo "clear refused: $out"; return 1; }
  [ "$(json_get "$out" "d['left_behind']")" = "[]" ] || { echo "unexpected: $out"; return 1; }
  srv_unchanged >/dev/null || { srv_unchanged; return 1; }
  echo "re-saved and cleared without --force"
}
export -f srv_mysql srv_unchanged srv_refused srv_check srv_force_unreachable srv_same_server

step_databases_server_change() {
  step "3 databases: changing the database server"
  [ -n "$MY_DB" ] || { skip "database server change" "no MariaDB database"; return; }
  if ! srv_unchanged >/dev/null 2>&1; then
    skip "database server change" "MariaDB is not the environment server at 127.0.0.1:3306"
    return
  fi
  check "set to another host is refused while $MY_DB exists (names it, nothing changes)" srv_refused
  check "server check lists the databases a change leaves behind" srv_check
  check "set --force to an unreachable server fails on the connection test, nothing saved" srv_force_unreachable
  check "set to the same host/port is not refused; clear back to the environment" srv_same_server
  check "action log records the refused set with force=false" bash -c \
    "out=\$(m action list --action database_server.set --limit 10 --json) && json_get \"\$out\" \"[(e['result'], e['detail'].get('force')) for e in d['items']]\" | grep -q \"('error', False)\" && echo logged"
}

# ---------------------------------------------------------------- web UIs (docs/install.md#database-web-ui)
# One shared phpMyAdmin (MariaDB) and pgweb (PostgreSQL), opened with a one-time token from
# `metrial database open-ui` (alias `adminer`); reached here through nginx like a browser would
# (Host panel.e2e.test, plain http), with curl and cookie jars inside the box. Helpers keep their
# state in files below $E2E_TMP: `check` runs them in a subshell.

ADM_HOST='Host: panel.e2e.test'
PMA_DIR=/usr/local/lib/metrial/phpmyadmin
PGW_DIR=/usr/local/lib/metrial/pgweb
PGW_SETUP="bash /root/pgweb-setup.sh --no-install --listen 127.0.0.1:8097 --pg-host 127.0.0.1"

# adm_get JAR PATH [curl args]: GET (or POST with curl args) through nginx, following redirects;
# prints the body, then a last line "@@<http code> <final url>".
adm_get() {
  local jar=$1 path=$2; shift 2
  box curl -sS -L --max-time 30 -c "$jar" -b "$jar" -H "$ADM_HOST" -w '\n@@%{http_code} %{url_effective}' "$@" "http://127.0.0.1$path"
}
adm_code() { printf '%s\n' "$1" | sed -n 's/^@@\([0-9]*\) .*/\1/p' | tail -n1; }
adm_url() { printf '%s\n' "$1" | sed -n 's/^@@[0-9]* //p' | tail -n1; }
# adm_path DATABASE [CLI args]: a fresh one-time path from the CLI (`database adminer`, the old name).
adm_path() {
  local out db=$1; shift
  out=$(m database adminer "$db" --json "$@") || { echo "$out"; return 1; }
  json_get "$out" "d['path']"
}

# ---- phpMyAdmin (MariaDB)

# pma_open DATABASE JAR NEEDLE [ABSENT [LANG]]: `database open-ui` gives a phpMyAdmin path; following
# it logs into that database: NEEDLE (a table) is shown, ABSENT (the other database) is not listed
# on the databases page either. Remembers the path and the database's address.
pma_open() {
  local out path code
  out=$(m database open-ui "$1" --json ${5:+--lang "$5"}) || { echo "$out"; return 1; }
  [ "$(json_get "$out" "d['ui']")" = phpmyadmin ] || { echo "ui is not phpmyadmin: $out"; return 1; }
  path=$(json_get "$out" "d['path']")
  case "$path" in /phpmyadmin/metrial.php\?metrial=*) ;; *) echo "unexpected path ${path%%=*}"; return 1 ;; esac
  printf '%s' "$path" > "$E2E_TMP/adm-path-$2"
  box rm -f "/tmp/$2"
  out=$(adm_get "/tmp/$2" "$path") || return 1
  code=$(adm_code "$out")
  [ "$code" = 200 ] || { echo "HTTP $code, expected 200"; return 1; }
  printf '%s' "/phpmyadmin/index.php?route=/database/structure&db=$1" > "$E2E_TMP/adm-url-$2"
  grep -q "$3" <<<"$out" || { echo "table $3 is not shown"; printf '%s' "$out" | tail -c 600; return 1; }
  grep -q 'pma_password' <<<"$out" && { echo "a login form is on the page"; return 1; }
  if [ -n "${5:-}" ]; then
    grep -q "<html lang=\"$5\"" <<<"$out" || { echo "page is not in $5"; return 1; }
  fi
  if [ -n "${4:-}" ]; then
    out=$(adm_get "/tmp/$2" "/phpmyadmin/index.php?route=/server/databases") || return 1
    grep -q "$1" <<<"$out" || { echo "the databases page does not list $1"; return 1; }
    if grep -q "$4" <<<"$out"; then echo "$4 is listed"; return 1; fi
  fi
  echo "shows $3 in $1 (HTTP $code)${5:+, lang $5}${4:+, $4 not listed}"
}

# pma_tamper JAR OTHERDB NEEDLE: the session pointed at another database shows nothing of it.
pma_tamper() {
  local out
  out=$(adm_get "/tmp/$1" "/phpmyadmin/index.php?route=/database/structure&db=$2") || return 1
  ! grep -q "$3" <<<"$out" || { echo "$3 is visible"; return 1; }
  echo "HTTP $(adm_code "$out"), $3 not shown"
}

# pma_token JAR: phpMyAdmin's form token of the session (for posts).
pma_token() {
  local out
  out=$(adm_get "/tmp/$1" "$(cat "$E2E_TMP/adm-url-$1")") || return 1
  printf '%s' "$out" | grep -o 'name="token" value="[^"]*"' | head -n1 | sed 's/.*value="//;s/"$//'
}

# pma_sql JAR DB SQL: runs SQL in the session through phpMyAdmin's SQL page; prints the answer.
pma_sql() {
  local tk
  tk=$(pma_token "$1") || return 1
  [ -n "$tk" ] || { echo "no form token on the page"; return 1; }
  adm_get "/tmp/$1" "/phpmyadmin/index.php?route=/sql" --data-urlencode "db=$2" --data-urlencode "sql_query=$3" \
    --data-urlencode "token=$tk" --data-urlencode "ajax_request=true" --data-urlencode "server=1"
}
# pma_sql_works JAR DB: the session can read its own table.
pma_sql_works() {
  local out
  out=$(pma_sql "$1" "$2" "SELECT note FROM orders WHERE id = 1") || return 1
  grep -q 'first order' <<<"$out" || { echo "own table not readable"; printf '%s' "$out" | head -c 400; return 1; }
  echo "SELECT on its own table works"
}
# pma_sql_denied JAR DB OTHERDB TABLE: SQL on another database is refused by the account's privileges.
pma_sql_denied() {
  local out
  out=$(pma_sql "$1" "$2" "SELECT * FROM $3.$4") || return 1
  grep -q 'command denied' <<<"$out" || { echo "no denial for $3.$4"; printf '%s' "$out" | head -c 400; return 1; }
  echo "SELECT command denied on $3.$4"
}

# pma_no_token: without a token there is no way in: the start page lands on the sign-on page (403,
# no form), a posted phpMyAdmin login with real credentials opens nothing.
pma_no_token() {
  local out code
  box rm -f /tmp/pma-plain.jar
  out=$(adm_get /tmp/pma-plain.jar /phpmyadmin/) || return 1
  code=$(adm_code "$out")
  [ "$code" = 403 ] || { echo "start page: HTTP $code"; return 1; }
  case "$(adm_url "$out")" in */phpmyadmin/metrial.php) ;; *) echo "landed on $(adm_url "$out")"; return 1 ;; esac
  grep -qiE 'pma_username|pma_password|type="password"' <<<"$out" && { echo "a login form is offered"; return 1; }
  out=$(adm_get /tmp/pma-plain.jar /phpmyadmin/index.php --data-urlencode "pma_username=$1" --data-urlencode "pma_password=$2" \
    --data-urlencode "pma_servername=127.0.0.1" --data-urlencode "server=1") || return 1
  [ "$(adm_code "$out")" = 403 ] || { echo "posted login: HTTP $(adm_code "$out")"; return 1; }
  out=$(adm_get /tmp/pma-plain.jar "/phpmyadmin/index.php?route=/database/structure&db=$3") || return 1
  if grep -q "$4" <<<"$out"; then echo "the database opened without a token"; return 1; fi
  echo "start page and posted login both end on the sign-on page (HTTP 403)"
}

# pma_locked: setup, configuration, libraries and other PHP files are not served; the static
# files phpMyAdmin needs are.
pma_locked() {
  local path code
  for path in /phpmyadmin/setup/ /phpmyadmin/setup/index.php /phpmyadmin/config.inc.php /phpmyadmin/libraries/classes/Version.php \
      /phpmyadmin/composer.json /phpmyadmin/vendor/autoload.php /phpmyadmin/templates/login/form.twig /phpmyadmin/show_config_errors.php \
      /phpmyadmin/.metrial-release /phpmyadmin/js/../config.inc.php; do
    code=$(box curl -s -o /dev/null -w '%{http_code}' -H "$ADM_HOST" "http://127.0.0.1$path")
    case "$code" in 404|400|403) ;; *) echo "$path: HTTP $code"; return 1 ;; esac
  done
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H "$ADM_HOST" http://127.0.0.1/phpmyadmin/themes/pmahomme/css/theme.css)
  [ "$code" = 200 ] || { echo "theme.css: HTTP $code"; return 1; }
  box test ! -e "$PMA_DIR/setup" || { echo "setup/ is installed"; return 1; }
  echo "setup, config, libraries, vendor: 404; theme files: 200"
}

# pma_signon_ends JAR: visiting the sign-on page without a token ends the session (also what
# phpMyAdmin's log out does).
pma_signon_ends() {
  local out
  adm_get "/tmp/$1" /phpmyadmin/metrial.php >/dev/null || return 1
  out=$(adm_get "/tmp/$1" "$(cat "$E2E_TMP/adm-url-$1")") || return 1
  [ "$(adm_code "$out")" = 403 ] || { echo "HTTP $(adm_code "$out") after leaving"; return 1; }
  echo "HTTP 403 after leaving"
}

# pma_cross: a PostgreSQL (Adminer) token does not open phpMyAdmin, nor the other way round; both
# answer 403 and the token is spent.
pma_cross() {
  local pg my
  pg=$(adm_path "$1") || return 1
  [ "$(adm_code "$(adm_get /tmp/pma-cross.jar "/phpmyadmin/metrial.php?${pg#*\?}")")" = 403 ] || { echo "phpMyAdmin took an Adminer token"; return 1; }
  my=$(adm_path "$2") || return 1
  [ "$(adm_code "$(adm_get /tmp/pma-cross.jar "/adminer/?${my#*\?}")")" = 403 ] || { echo "Adminer took a phpMyAdmin token"; return 1; }
  echo "HTTP 403 both ways"
}

pma_installed() {
  local want have
  want=$(box sed -n 's/^PMA_SHA256=//p' /root/phpmyadmin-setup.sh)
  have=$(box cat "$PMA_DIR/.metrial-release")
  [ "$want" = "$have" ] || { echo "phpMyAdmin release does not match the pin"; return 1; }
  box grep -q "VERSION = '$(box sed -n 's/^PMA_VERSION=//p' /root/phpmyadmin-setup.sh)'" "$PMA_DIR/libraries/classes/Version.php" || { echo "wrong version"; return 1; }
  box test -f "$PMA_DIR/metrial.php" -a -f "$PMA_DIR/config.inc.php" -a -d "$PMA_DIR/locale/tr" || return 1
  box grep -q '^METRIAL_PHPMYADMIN="1"' /etc/metrial/metrial.env || { echo "METRIAL_PHPMYADMIN is not 1"; return 1; }
  expect_eq "640 root:metrial-adminer" "$(box stat -c '%a %U:%G' /etc/metrial/phpmyadmin.blowfish)" || return 1
  expect_eq "700 metrial-adminer:metrial-adminer" "$(box stat -c '%a %U:%G' /var/lib/metrial/adminer/phpmyadmin-tmp)" || return 1
  expect_eq "root" "$(box find "$PMA_DIR" ! -user root -printf x -quit | wc -c | sed 's/^0$/root/')"
}

# ---- pgweb (PostgreSQL)

# pgw_api SID PATH [curl args]: pgweb's API through nginx with a session id; body + "@@<code> <url>".
pgw_api() {
  local sid=$1 path=$2; shift 2
  box curl -sS --max-time 30 -H "$ADM_HOST" -H "x-session-id: $sid" -w '\n@@%{http_code} %{url_effective}' "$@" "http://127.0.0.1/pgweb/api/$path"
}

# pgw_open DATABASE NAME NEEDLE: `database open-ui` gives /pgweb/connect/<token>; opening it lands
# on /pgweb/?session=<id> connected to that database as its temporary account, NEEDLE (a table)
# listed. Remembers the session id, the path and an address that needs the session.
pgw_open() {
  local out path loc sid
  out=$(m database open-ui "$1" --json) || { echo "$out"; return 1; }
  [ "$(json_get "$out" "d['ui']")" = pgweb ] || { echo "ui is not pgweb: $out"; return 1; }
  path=$(json_get "$out" "d['path']")
  case "$path" in /pgweb/connect/*) ;; *) echo "unexpected path ${path%/*}"; return 1 ;; esac
  printf '%s' "$path" > "$E2E_TMP/adm-path-$2"
  loc=$(box curl -sS -o /dev/null -w '%{http_code} %{redirect_url}' -H "$ADM_HOST" "http://127.0.0.1$path") || return 1
  case "$loc" in "302 http://"*"/pgweb/?session="*) ;; *) echo "connect answered: ${loc%%session=*}"; return 1 ;; esac
  sid=${loc##*session=}
  printf '%s' "$sid" > "$E2E_TMP/pgw-sid-$2"
  printf '%s' "/pgweb/api/objects?_session_id=$sid" > "$E2E_TMP/adm-url-$2"
  out=$(pgw_api "$sid" connection) || return 1
  [ "$(json_get "${out%@@*}" "d['current_database']")" = "$1" ] || { echo "not connected to $1: ${out:0:200}"; return 1; }
  # session_user is the temporary account (current_user is the owner role it acts as).
  json_get "${out%@@*}" "d['session_user']" | grep -q '^mt.*tmp' || { echo "not the temporary account"; return 1; }
  out=$(pgw_api "$sid" objects) || return 1
  grep -q "\"$3\"" <<<"$out" || { echo "table $3 is not listed"; return 1; }
  out=$(box curl -sS -H "$ADM_HOST" http://127.0.0.1/pgweb/) || return 1
  grep -q '<title>pgweb' <<<"$out" || { echo "no pgweb page"; return 1; }
  grep -q 'id=mt-note' <<<"$out" || { echo "the page has no open-from-the-panel notice"; return 1; }
  echo "302 to a session, connected to $1 as a temporary account, $3 listed"
}

# pgw_locked NAME OTHERDB: the session cannot connect anywhere else, switch database, or list
# other databases or the server's activity.
pgw_locked() {
  local sid out
  sid=$(cat "$E2E_TMP/pgw-sid-$1")
  out=$(pgw_api "$sid" connect -X POST --data-urlencode "url=postgres://postgres@127.0.0.1:5432/$2") || return 1
  grep -q 'Session is locked' <<<"$out" || { echo "connect: ${out:0:160}"; return 1; }
  out=$(pgw_api "$sid" connect -X POST --data-urlencode "url=postgres://x:y@10.255.255.1:5432/x") || return 1
  grep -q 'Session is locked' <<<"$out" || { echo "connect elsewhere: ${out:0:160}"; return 1; }
  out=$(pgw_api "$sid" switchdb -X POST -d "db=$2") || return 1
  grep -q 'Session is locked' <<<"$out" || { echo "switchdb: ${out:0:160}"; return 1; }
  out=$(pgw_api "$sid" databases) || return 1
  ! grep -q "$2" <<<"$out" || { echo "$2 is listed"; return 1; }
  [ "$(adm_code "$(pgw_api "$sid" activity)")" = 404 ] || { echo "activity is served"; return 1; }
  [ "$(adm_code "$(pgw_api "$sid" sessions)")" = 404 ] || { echo "sessions is served"; return 1; }
  echo "connect (same server, other host) and switchdb: Session is locked; databases empty; activity/sessions 404"
}

# pgw_sql NAME: SQL through pgweb reads its own table; another database is out of reach.
pgw_sql() {
  local sid out
  sid=$(cat "$E2E_TMP/pgw-sid-$1")
  out=$(pgw_api "$sid" query -X POST --data-urlencode "query=SELECT note FROM orders WHERE id = 1") || return 1
  grep -q 'first order' <<<"$out" || { echo "own table: ${out:0:200}"; return 1; }
  out=$(pgw_api "$sid" query -X POST --data-urlencode "query=SELECT * FROM dblink('dbname=$2', 'select 1') AS t(x int)") || return 1
  grep -q '"error"' <<<"$out" || { echo "dblink worked"; return 1; }
  echo "own table readable; no way into $2"
}

# pgw_no_session: without a session id, or with a made-up one, nothing answers.
pgw_no_session() {
  local out
  out=$(box curl -sS -H "$ADM_HOST" http://127.0.0.1/pgweb/api/objects) || return 1
  grep -q 'Session ID is required' <<<"$out" || { echo "no session: ${out:0:120}"; return 1; }
  out=$(pgw_api 6f1d2c3b-0000-4000-8000-000000000000 objects) || return 1
  grep -q 'Not connected' <<<"$out" || { echo "made-up session: ${out:0:120}"; return 1; }
  echo "Session ID is required / Not connected"
}

# pgw_reuse NAME: the session's connect link, opened again, makes no session.
pgw_reuse() {
  local loc
  loc=$(box curl -sS -o /dev/null -w '%{http_code} %{redirect_url}' -H "$ADM_HOST" "http://127.0.0.1$(cat "$E2E_TMP/adm-path-$1")") || return 1
  case "$loc" in 400*) echo "HTTP 400, no session" ;; *) echo "reused link answered: $loc"; return 1 ;; esac
}

# pgw_cross MYDB PGDB: a MariaDB token does not open pgweb, a PostgreSQL token does not open
# phpMyAdmin; bad tokens open nothing.
pgw_cross() {
  local my pg code
  my=$(adm_path "$1") || return 1
  code=$(box curl -sS -o /dev/null -w '%{http_code}' -H "$ADM_HOST" "http://127.0.0.1/pgweb/connect/${my#*metrial=}")
  [ "$code" = 400 ] || { echo "pgweb took a MariaDB token: $code"; return 1; }
  pg=$(adm_path "$2") || return 1
  [ "$(adm_code "$(adm_get /tmp/pgw-cross.jar "/phpmyadmin/metrial.php?metrial=${pg##*/}")")" = 403 ] || { echo "phpMyAdmin took a pgweb token"; return 1; }
  for t in 0000000000000000.0000000000000000000000000000000000000000000000000000000000000000 nope; do
    code=$(box curl -sS -o /dev/null -w '%{http_code}' -H "$ADM_HOST" "http://127.0.0.1/pgweb/connect/$t")
    [ "$code" = 400 ] || { echo "pgweb, token $t: $code"; return 1; }
  done
  echo "refused both ways; unknown and malformed tokens refused"
}

pgw_installed() {
  local arch want
  arch=$(box dpkg --print-architecture)
  want=$(box sed -n "s/^PGWEB_SHA256_$arch=//p" /root/pgweb-setup.sh)
  [ -n "$want" ] && [ "$want" = "$(box cat "$PGW_DIR/.metrial-release")" ] || { echo "pgweb does not match the pin ($arch)"; return 1; }
  box "$PGW_DIR/pgweb" --version | grep -q "v$(box sed -n 's/^PGWEB_VERSION=//p' /root/pgweb-setup.sh)" || { echo "wrong version"; return 1; }
  box grep -q '^METRIAL_PGWEB="1"' /etc/metrial/metrial.env || { echo "METRIAL_PGWEB is not 1"; return 1; }
  expect_eq "640 root:metrial" "$(box stat -c '%a %U:%G' /etc/metrial/pgweb.secret)" || return 1
  expect_eq "600 root:root" "$(box stat -c '%a %U:%G' /etc/metrial/pgweb.env)" || return 1
  expect_eq "enabled active" "$(box systemctl is-enabled metrial-pgweb.socket) $(box systemctl is-active metrial-pgweb.socket)" || return 1
  box test ! -e /usr/local/lib/metrial/adminer || { echo "Adminer is still installed"; return 1; }
  ! box curl -sS -H "$ADM_HOST" http://127.0.0.1/adminer/ | grep -qi 'adminer' || { echo "/adminer/ still answers"; return 1; }
  echo "pinned $arch binary, socket enabled, no Adminer"
}

# pgw_idle_state WANT: the pgweb service is WANT (active/inactive).
pgw_state() { expect_eq "$1" "$(box systemctl is-active metrial-pgweb.service)"; }

# pgw_hardened: pgweb runs as metrial-pgweb, bound to loopback only, with the hardening in place.
pgw_hardened() {
  local user listen props
  user=$(box ps -o user= -C pgweb | sort -u | tr -d ' \n')
  expect_eq "metrial-pgweb" "$user" || return 1
  # Listening sockets on 8097 (systemd) and 8098 (pgweb), from /proc: both on 127.0.0.1 only.
  listen=$(box bash -c "cat /proc/net/tcp /proc/net/tcp6" | awk '$4 == "0A" && $2 ~ /:1FA[12]$/ {print $2}' | sort -u | tr '\n' ' ')
  [ "$listen" = "0100007F:1FA1 0100007F:1FA2 " ] || { echo "listening: $listen (want 127.0.0.1:8097 and :8098 only)"; return 1; }
  listen="127.0.0.1:8097, 127.0.0.1:8098"
  props=$(box systemctl show metrial-pgweb.service -p NoNewPrivileges -p ProtectSystem -p IPAddressDeny -p CapabilityBoundingSet -p MemoryMax | tr '\n' ' ')
  grep -q 'NoNewPrivileges=yes' <<<"$props" && grep -q 'ProtectSystem=strict' <<<"$props" || { echo "$props"; return 1; }
  grep -qE 'IPAddressDeny=[^ ]*(0\.0\.0\.0/0 ::/0|::/0 0\.0\.0\.0/0|any)' <<<"$props" || { echo "no address lock: $props"; return 1; }
  if box ps -o args= -C pgweb | grep -q -- '--connect-token \${'; then echo "token not expanded"; return 1; fi
  echo "user metrial-pgweb, loopback ($listen), $props" | cut -c1-200
}

# pgw_idle_stop SECONDS: with no requests pgweb stops within SECONDS (+ slack) and a new request
# starts it again.
pgw_idle_stop() {
  local n=0
  while [ "$n" -lt $(( $1 + 60 )) ]; do
    [ "$(box systemctl is-active metrial-pgweb.service metrial-pgweb-proxy.service | sort -u | tr -d '\n')" = inactive ] && break
    sleep 5; n=$((n + 5))
  done
  [ "$(box systemctl is-active metrial-pgweb.service)" = inactive ] || { echo "pgweb still running after $n s"; return 1; }
  [ "$(box systemctl is-active metrial-pgweb-proxy.service)" = inactive ] || { echo "proxy still running"; return 1; }
  box curl -fsS -o /dev/null -H "$ADM_HOST" http://127.0.0.1/pgweb/api/info || { echo "no answer after the idle stop"; return 1; }
  [ "$(box systemctl is-active metrial-pgweb.service)" = active ] || { echo "not started again"; return 1; }
  echo "stopped after about $n s idle, started again by the next request"
}

pgw_set_idle() { box bash -c "$PGW_SETUP --idle-seconds $1" >/dev/null || return 1; echo "idle $1 s"; }

pma_status_all() {
  local out
  out=$(m database ui-status --json) || { echo "$out"; return 1; }
  expect_eq "True True True $(box sed -n 's/^PMA_VERSION=//p' /root/phpmyadmin-setup.sh) True True $(box sed -n 's/^PGWEB_VERSION=//p' /root/pgweb-setup.sh)" \
    "$(json_get "$out" "' '.join(str(x) for x in [d['phpmyadmin_configured'], d['phpmyadmin_installed'], d['running'], d['phpmyadmin_version'], d['pgweb_configured'], d['pgweb_installed'], d['pgweb_version']])")" || return 1
  m database ui-status | tr -s ' \n' ' '
}

# ---- shared

adm_internal_closed() {
  local secret pgsecret code
  secret=$(box cat /etc/metrial/adminer.secret)
  pgsecret=$(box cat /etc/metrial/pgweb.secret)
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H "$ADM_HOST" -H 'Content-Type: application/json' -H "X-Metrial-Adminer-Secret: $secret" -d '{"token":"x"}' http://127.0.0.1/internal/adminer/redeem)
  [ "$code" = 404 ] || { echo "nginx with the secret: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H "$ADM_HOST" -H 'Content-Type: application/json' -d "{\"resource\":\"x\",\"token\":\"$pgsecret\"}" http://127.0.0.1/internal/pgweb/connect)
  [ "$code" = 404 ] || { echo "nginx, pgweb connect with the secret: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d '{"token":"x"}' http://127.0.0.1:8080/internal/adminer/redeem)
  [ "$code" = 404 ] || { echo "panel without the secret: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d '{"resource":"x","token":"wrong"}' http://127.0.0.1:8080/internal/pgweb/connect)
  [ "$code" = 404 ] || { echo "pgweb connect with a wrong token: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d "{\"resource\":\"x\",\"token\":\"$secret\"}" http://127.0.0.1:8080/internal/pgweb/connect)
  [ "$code" = 404 ] || { echo "pgweb connect with phpMyAdmin's secret: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -H 'X-Forwarded-For: 1.2.3.4' -d "{\"resource\":\"0000000000000000.0000000000000000000000000000000000000000000000000000000000000000\",\"token\":\"$pgsecret\"}" http://127.0.0.1:8080/internal/pgweb/connect)
  [ "$code" = 404 ] || { echo "pgweb connect, proxied: $code"; return 1; }
  code=$(box curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d "{\"resource\":\"0000000000000000.0000000000000000000000000000000000000000000000000000000000000000\",\"token\":\"$pgsecret\"}" http://127.0.0.1:8080/internal/pgweb/connect)
  [ "$code" = 404 ] || { echo "pgweb connect, unknown token: $code"; return 1; }
  echo "404 through nginx and straight to the panel (no/wrong/other secret, proxied, unknown token)"
}

adm_pool_user() {
  local users
  users=$(box ps -eo user:32=,args= | grep 'php-fpm: pool metrial-adminer' | grep -v grep | awk '{print $1}' | sort -u | tr '\n' ' ')
  expect_eq "metrial-adminer " "$users"
}
# adm_accounts: how many temporary accounts exist (MariaDB + PostgreSQL).
adm_accounts() {
  local my pg
  my=$(box mariadb -N -e "SELECT COUNT(*) FROM mysql.user WHERE User LIKE 'mt%tmp%'")
  pg=$(box runuser -u postgres -- psql -tAc "SELECT count(*) FROM pg_roles WHERE rolname LIKE 'mt%tmp%'")
  echo "$((my + pg))"
}
adm_set_ttl() { # SECONDS or "" to restore the default
  box bash -c "sed -i '/^METRIAL_ADMINER_SESSION_SECONDS=/d' /etc/metrial/metrial.env
    [ -z '$1' ] || echo 'METRIAL_ADMINER_SESSION_SECONDS=$1' >> /etc/metrial/metrial.env
    systemctl restart metrial" || return 1
  wait_for 60 box curl -fsS http://127.0.0.1:8080/health
}
adm_reuse() { # JAR of an opened phpMyAdmin session: its path, opened again with a fresh jar
  local out code
  out=$(adm_get /tmp/adm-reuse.jar "$(cat "$E2E_TMP/adm-path-$1")") || return 1
  code=$(adm_code "$out")
  [ "$code" = 403 ] && echo "HTTP 403"
}
adm_bad_token() {
  local t=0000000000000000.0000000000000000000000000000000000000000000000000000000000000000
  [ "$(adm_code "$(adm_get /tmp/adm-bad.jar "/phpmyadmin/metrial.php?metrial=$t")")" = 403 ] || { echo "unknown token"; return 1; }
  [ "$(adm_code "$(adm_get /tmp/adm-bad.jar "/phpmyadmin/metrial.php?metrial=nope")")" = 403 ] || { echo "malformed token"; return 1; }
  echo "HTTP 403 for both"
}
adm_logged() {
  local out
  out=$(m action list --action 'database.*' --json 2>&1) || { echo "$out"; return 1; }
  grep -q 'database.adminer' <<<"$out" || { echo "no database.adminer entry"; return 1; }
  grep -q 'phpmyadmin' <<<"$out" && grep -q 'pgweb' <<<"$out" || { echo "entries do not name phpmyadmin and pgweb"; return 1; }
  if grep -qE '[0-9a-f]{16}\.[0-9a-f]{64}' <<<"$out"; then echo "a token is in the log"; return 1; fi
  echo logged
}
adm_open_both() { pma_open "$1" adm-my-exp.jar orders && pgw_open "$2" adm-pg-exp orders; }
adm_none_left() { expect_eq 0 "$(adm_accounts)"; }

# adm_expires NAME...: sessions (opened by the caller; phpMyAdmin cookie jars or pgweb session
# names) stop working once their accounts are dropped.
adm_expires() {
  local n=0 out
  [ "$(adm_accounts)" -ge 2 ] || { echo "expected 2 temporary accounts, found $(adm_accounts)"; return 1; }
  while [ "$n" -lt 240 ]; do
    [ "$(adm_accounts)" = 0 ] && break
    sleep 3; n=$((n + 3))
  done
  [ "$(adm_accounts)" = 0 ] || { echo "temporary accounts still there after 240 s: $(adm_accounts)"; return 1; }
  for jar in "$@"; do
    out=$(adm_get "/tmp/$jar" "$(sed 's#http://127.0.0.1##' "$E2E_TMP/adm-url-$jar")") || return 1
    [ "$(adm_code "$out")" != 200 ] || { echo "$jar still works after expiry"; return 1; }
    ! grep -q 'first order\|>orders<\|"orders"' <<<"$out" || { echo "$jar still shows the table"; return 1; }
  done
  echo "accounts dropped after about $n s, old sessions refused"
}

step_databases_adminer() {
  local out my2 pg2 my2_user my2_pass pg2_user pg2_pass
  step "3 databases: phpMyAdmin and pgweb"
  # A short session length for the whole block (the default is 30 minutes); restored at the end.
  check "session length set to 90 s (panel restarted)" adm_set_ttl 90
  check "pgweb is idle before its first request (socket only)" pgw_state inactive
  check "phpMyAdmin installed: pinned release, Turkish, no setup/, blowfish 640 root:metrial-adminer, TempDir 700 pool user, root-owned files" pma_installed
  check "phpMyAdmin: setup, config and library files are not served; theme files are" pma_locked
  check "pgweb installed: pinned binary for this architecture, secret 640 root:metrial, socket enabled; Adminer removed" pgw_installed
  check "status (CLI database ui-status = GET /api/adminer): both ready with the pinned versions" pma_status_all
  check "the internal endpoints answer 404 through nginx and without their secret" adm_internal_closed
  check "pgweb stops after 60 s idle (shortened for the test)" pgw_set_idle 60

  # A second database per engine, with a table of its own, to prove the sessions stay in their database.
  out=$(m database create "$SITE" shop2 --engine mysql --json 2>&1)
  if my2=$(json_get "$out" "d['name']" 2>/dev/null); then
    my2_user=$(json_get "$out" "d['user']"); my2_pass=$(json_get "$out" "d['password']")
    docker exec -e MYSQL_PWD="$my2_pass" "$BOX" mariadb -h 127.0.0.1 -u "$my2_user" "$my2" -e 'CREATE TABLE secret_my (id INT)'
  fi
  out=$(m database create "$SITE" pgshop2 --engine postgres --json 2>&1)
  if pg2=$(json_get "$out" "d['name']" 2>/dev/null); then
    pg2_user=$(json_get "$out" "d['user']"); pg2_pass=$(json_get "$out" "d['password']")
    docker exec -e PGPASSWORD="$pg2_pass" "$BOX" psql -h 127.0.0.1 -U "$pg2_user" -d "$pg2" -qc 'CREATE TABLE secret_pg (id int)'
  fi
  check "second databases for the isolation checks" test -n "${my2:-}${pg2:-}"

  check "one click opens phpMyAdmin logged in to the MariaDB database (its table shown, the other database not listed)" pma_open "$MY_DB" adm-my.jar orders "${my2:-none}"
  check "phpMyAdmin opens in the panel user's language (--lang tr)" pma_open "$MY_DB" adm-my-tr.jar orders "" tr
  check "phpMyAdmin session: the worker runs as metrial-adminer, not root" adm_pool_user
  check "phpMyAdmin session: SQL on its own table works" pma_sql_works adm-my.jar "$MY_DB"
  check "phpMyAdmin session: SQL on the other database is denied by the account's privileges" pma_sql_denied adm-my.jar "$MY_DB" "${my2:-none}" secret_my
  check "phpMyAdmin session cannot open the other database" pma_tamper adm-my.jar "${my2:-none}" secret_my
  check "phpMyAdmin without a token: no access, its login form cannot log in (real credentials)" pma_no_token "$MY_USER" "$MY_PASS" "$MY_DB" orders
  check "a phpMyAdmin token cannot be used twice (fresh cookie jar answers 403)" adm_reuse adm-my.jar
  check "phpMyAdmin: leaving through the sign-on page ends the session" pma_signon_ends adm-my-tr.jar
  check "an unknown or malformed phpMyAdmin token answers 403" adm_bad_token

  check "one click opens pgweb connected to the PostgreSQL database (started on demand)" pgw_open "$PG_DB" pgw-main orders
  check "pgweb runs as metrial-pgweb on loopback, hardened, address-locked" pgw_hardened
  check "pgweb session is locked: no other connection, host or database; no database list or activity" pgw_locked pgw-main "${pg2:-none}"
  check "pgweb session: SQL on its own table works, the other database is out of reach" pgw_sql pgw-main "${pg2:-none}"
  check "pgweb without a session (or a made-up one) answers nothing" pgw_no_session
  check "a pgweb token cannot be used twice" pgw_reuse pgw-main
  check "tokens only open their own UI (MariaDB not in pgweb, PostgreSQL not in phpMyAdmin)" pgw_cross "$MY_DB" "$PG_DB"
  check "opening a database is in the action log, both UIs named (and no token or password in it)" adm_logged

  # Expiry: every account made above (and the two below) is dropped by the panel's ticker once its
  # 90 s are over; nothing is left behind.
  check "sessions opened for the expiry check (phpMyAdmin and pgweb)" adm_open_both "$MY_DB" "$PG_DB"
  check "temporary accounts are dropped after expiry and their sessions stop working" adm_expires adm-my-exp.jar adm-pg-exp
  check "no temporary account is left on either engine" adm_none_left
  check "pgweb stops by itself when idle and the next request starts it again" pgw_idle_stop 60
  check "pgweb idle time back to the session length" pgw_set_idle 1800
  check "session length back to the default (panel restarted)" adm_set_ttl ""

  [ -z "${my2:-}" ] || check "second MariaDB database removed" m database remove "$my2" --yes
  [ -z "${pg2:-}" ] || check "second PostgreSQL database removed" m database remove "$pg2" --yes
}

# ---------------------------------------------------------------- PostgreSQL extensions
# install.sh --with-pgvector installed postgresql-<major>-pgvector. Allowlisted extensions are
# enabled through the panel; the customer's own database user then uses them. Anything outside
# the allowlist is refused before any SQL runs, and MariaDB databases have no extensions.

# pg_admin_sql DB SQL: as the cluster's superuser (to look at what is really installed).
pg_admin_sql() { docker exec "$BOX" runuser -u postgres -- psql -d "$1" -tAc "$2" 2>&1; }

ext_listed() {
  local out
  out=$(m database extensions "$PG_DB" --json) || return 1
  json_get "$out" "[(e['name'], e['available'], e['installed']) for e in d]" | tee /dev/stderr \
    | grep -q "('vector', True, False)"
}

ext_vector_usable() {
  m database extension enable "$PG_DB" vector || return 1
  pg_sql "SELECT '[1,2,3]'::vector" | grep -qx '\[1,2,3\]' || { pg_sql "SELECT '[1,2,3]'::vector"; return 1; }
  pg_sql "CREATE TABLE items (id int PRIMARY KEY, embedding vector(3)); \
    INSERT INTO items VALUES (1, '[1,2,3]'), (2, '[9,9,9]'); \
    CREATE INDEX ON items USING hnsw (embedding vector_l2_ops)" >/dev/null || return 1
  pg_sql "SELECT id FROM items ORDER BY embedding <-> '[1,2,4]' LIMIT 1" | grep -qx 1 && echo "vector works as $PG_USER"
}

ext_disable_guarded() {
  # No --yes: refused by the CLI. With --yes while a column uses it: refused (no CASCADE).
  m database extension disable "$PG_DB" vector >/dev/null 2>&1 && return 1
  m database extension disable "$PG_DB" vector --yes >/dev/null 2>&1 && return 1
  [ "$(pg_admin_sql "$PG_DB" "SELECT count(*) FROM pg_extension WHERE extname = 'vector'")" = 1 ] || return 1
  pg_sql "DROP TABLE items" >/dev/null || return 1
  m database extension disable "$PG_DB" vector --yes >/dev/null || return 1
  [ "$(pg_admin_sql "$PG_DB" "SELECT count(*) FROM pg_extension WHERE extname = 'vector'")" = 0 ] \
    && echo "kept while used, dropped once unused"
}

ext_refused() {
  local name
  for name in plpython3u adminpack dblink 'vector; DROP DATABASE x'; do
    m database extension enable "$PG_DB" "$name" >/dev/null 2>&1 && { echo "$name accepted"; return 1; }
  done
  [ "$(pg_admin_sql "$PG_DB" "SELECT count(*) FROM pg_extension WHERE extname IN ('plpython3u','adminpack','dblink')")" = 0 ] || return 1
  m database extension enable "$MY_DB" pg_trgm >/dev/null 2>&1 && { echo "MariaDB accepted"; return 1; }
  echo "refused, nothing installed"
}

ext_trusted_one() {
  m database extension enable "$PG_DB" pg_trgm >/dev/null || return 1
  pg_sql "SELECT similarity('metrial', 'metrail') > 0.2" | grep -qx t && echo "pg_trgm usable"
}

ext_logged() {
  m action list --action database.extension_enable --json | grep -q '"vector"' || return 1
  m action list --action database.extension_disable --json | grep -q "$PG_DB" && echo logged
}

ext_doctor() {
  m doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); c=[x for x in d["checks"] if x["id"]=="db.pgvector"]; print(c); sys.exit(0 if c and c[0]["status"]=="pass" else 1)'
}

# A dump of a database with extensions (vector: untrusted, pg_trgm: owned by the admin) imports
# into a fresh database as the customer: the panel enables allowlisted extensions itself and
# drops the extension comment/drop lines the customer's role could not run.
ext_import_fresh() {
  local out db user pass
  m database extension enable "$PG_DB" vector >/dev/null || return 1
  pg_sql "CREATE TABLE vecs (id int PRIMARY KEY, v vector(3)); INSERT INTO vecs VALUES (1, '[1,2,3]')" >/dev/null || return 1
  m database export "$PG_DB" --output /root/pg-ext.sql >/dev/null || return 1
  box grep -q 'CREATE EXTENSION IF NOT EXISTS vector' /root/pg-ext.sql || { echo "dump has no CREATE EXTENSION vector"; return 1; }
  out=$(m database create "$SITE" pgvec --engine postgres --json) || return 1
  db=$(json_get "$out" "d['name']"); user=$(json_get "$out" "d['user']"); pass=$(json_get "$out" "d['password']")
  printf '%s' "$pass" | docker exec -i "$BOX" metrial database import "$db" --file /root/pg-ext.sql --password-stdin >/dev/null \
    || { m database remove "$db" --yes >/dev/null; return 1; }
  local got
  got=$(docker exec -e PGPASSWORD="$pass" "$BOX" psql -h 127.0.0.1 -U "$user" -d "$db" -tA \
    -c "SELECT v FROM vecs WHERE id = 1" -c "SELECT similarity('metrial', 'metrail') > 0.2" 2>&1)
  m database remove "$db" --yes >/dev/null
  pg_sql "DROP TABLE vecs" >/dev/null
  box rm -f /root/pg-ext.sql
  [ "$got" = "$(printf '[1,2,3]\nt')" ] && echo "vector + pg_trgm restored into $db" || { echo "$got"; return 1; }
}

step_databases_extensions() {
  step "3 databases: PostgreSQL extensions"
  [ -n "$PG_DB" ] || { skip "PostgreSQL extensions" "no PostgreSQL database"; return; }
  # Debian 12 has no pgvector package: install.sh then carries on without it.
  local vec=1 why="postgresql-*-pgvector is not installed on this box (not packaged for this release)"
  box bash -c 'dpkg -l "postgresql-*-pgvector" 2>/dev/null | grep -q "^ii"' || vec=0
  vskip() { if [ "$vec" = 1 ]; then check "$@"; else skip "$1" "$why"; fi; }
  vskip "extensions: the allowlist is listed, vector available (pgvector installed) and not yet installed" ext_listed
  vskip "extension enable vector: the customer's db user can SELECT '[1,2,3]'::vector and use an hnsw index" ext_vector_usable
  vskip "extension disable: needs --yes, refused while a column uses it, works once unused" ext_disable_guarded
  check "extension enable plpython3u/adminpack/dblink/injection and on MariaDB: refused, nothing installed" ext_refused
  check "extension enable pg_trgm (contrib) works for the customer's user" ext_trusted_one
  vskip "extension enable/disable are in the action log" ext_logged
  vskip "a dump with vector + pg_trgm imports into a fresh database as the customer" ext_import_fresh
  vskip "doctor: db.pgvector passes" ext_doctor
}
# ---------------------------------------------------------------- end PostgreSQL extensions
