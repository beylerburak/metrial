# What a step group takes from an earlier one, for runs without that group (--only) or against a
# running box (--reuse). Sourced by scripts/e2e-server.sh. A fixture adopts what the box already has
# and creates the rest; it makes no checks of its own, those belong to the group it stands in for.

# Values later groups need that only the creating group knows (database logins, mailbox password).
STATE_FILE=/root/.e2e-state
STATE_VARS="MY_DB MY_USER MY_PASS PG_DB PG_USER PG_PASS MAIL_PW"

save_state() {
  local v
  for v in $STATE_VARS; do [ -z "${!v:-}" ] || printf '%s=%q\n' "$v" "${!v}"; done \
    | docker exec -i "$BOX" bash -c "umask 077; cat > $STATE_FILE"
}
load_state() {
  local v
  # shellcheck disable=SC1090
  . <(box cat "$STATE_FILE" 2>/dev/null)
  for v in $STATE_VARS; do [ -z "${!v:-}" ] || export "${v?}"; done
}

# fixture_site: the subscription $SITE of the site group with index.html and info.php.
fixture_site() {
  # shellcheck source=steps/10-site.sh
  . "$E2E/steps/10-site.sh"
  local out
  if ! out=$(m subscription show "$SITE" --json 2>/dev/null); then
    m plan create e2e --disk-mb 2048 --domains 3 --databases 5 --mailboxes 5 >/dev/null || return 1
    m customer create "E2E Customer" --email customer@e2e.test >/dev/null || return 1
    out=$(m subscription create "$SITE" --customer customer@e2e.test --plan e2e --json) || return 1
  fi
  SUB_ID=$(json_get "$out" "d['id']") && SUB_USER=$(json_get "$out" "d['sys_user']") || return 1
  boxsh 'mkdir -p /root/e2e-files; echo "<h1>hello e2e</h1>" > /root/e2e-files/index.html;
         echo "<?php echo \"php-\" . (6*7) . \"-\" . PHP_SAPI;" > /root/e2e-files/info.php'
  m files put "$SITE" /root/e2e-files/index.html httpdocs/index.html >/dev/null &&
    m files put "$SITE" /root/e2e-files/info.php httpdocs/info.php >/dev/null &&
    api_login >/dev/null
}

# fixture_databases: the MariaDB and PostgreSQL databases of the databases group.
fixture_databases() {
  # shellcheck source=steps/30-databases.sh
  . "$E2E/steps/30-databases.sh"
  load_state
  if [ -z "$MY_DB" ]; then
    local out
    out=$(m database create "$SITE" shop --engine mysql --json) || return 1
    MY_DB=$(json_get "$out" "d['name']"); MY_USER=$(json_get "$out" "d['user']"); MY_PASS=$(json_get "$out" "d['password']")
    out=$(m database create "$SITE" pgshop --engine postgres --json) || return 1
    PG_DB=$(json_get "$out" "d['name']"); PG_USER=$(json_get "$out" "d['user']"); PG_PASS=$(json_get "$out" "d['password']")
    export MY_DB MY_USER MY_PASS PG_DB PG_USER PG_PASS
    save_state
  fi
  my_sql 'CREATE TABLE IF NOT EXISTS orders (id INT PRIMARY KEY, note VARCHAR(40))' >/dev/null &&
    pg_sql 'CREATE TABLE IF NOT EXISTS orders (id int PRIMARY KEY, note text)' >/dev/null
}

# fixture_tls: Pebble as the panel's ACME server and a certificate for $SITE.
fixture_tls() {
  # shellcheck source=steps/60-tls.sh
  . "$E2E/steps/60-tls.sh"
  acme_pebble || return 1
  tls_site_hosts
  m ssl list | grep -q "$SITE" || m ssl issue "$SITE" >/dev/null
}
