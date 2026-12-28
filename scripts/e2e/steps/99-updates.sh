# Step: updates (docs/updates.md). A locally signed release list, served on the box's loopback and
# trusted through the root-only test override, drives real upgrades of the installed panel: two
# "releases" are built from this source (a good one and one that migrates and then fails to start),
# and the helper is asked directly on its socket for everything a compromised panel might try.

UPD_PORT=8099
UPD_STALL_PORT=8098
UPD_SOCK=/run/metrial/helper.sock
UPD_BIN=/usr/local/lib/metrial/metrial
# The version the harness installed: this source's.
UPD_BASE=$(sed -n '/^\[package\]/,/^\[dependencies\]/s/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml")
UPD_GOOD=0.3.0
UPD_BROKEN=0.4.0

# upd_variant NAME VERSION MIGRATIONS [broken]: build this source as a later release, with those
# extra migrations (a release has the earlier releases' ones too).
upd_variant() {
  local name=$1 version=$2 migrations=$3 broken=${4:-} src=$E2E_TMP/src-$1 migration
  if [ "${REUSE:-0}" = 1 ] && [ -x "$E2E_TMP/bin-$name" ]; then echo "reusing bin-$name"; return 0; fi
  rm -rf -- "$src" && mkdir -p "$src" || return 1
  (cd "$ROOT" && git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$src") || return 1
  sed -i "0,/^version = \".*\"/s//version = \"$version\"/" "$src/Cargo.toml" || return 1
  sed -i "0,/^## \[0\./s//## [$version] - 2027-01-10\n\n- e2e release $version\n\n&/" "$src/CHANGELOG.md" || return 1
  for migration in $migrations; do
    echo "CREATE TABLE e2e_update_$migration (id bigint);" >"$src/migrations/0${migration}_e2e_update.sql"
  done
  if [ -n "$broken" ]; then
    sed -i 's|^    core::schema::migrate(&db).await.expect("migration failed");|&\n    if std::env::args().len() == 1 \|\| std::env::args().nth(1).as_deref() == Some("serve") {\n        eprintln!("e2e: this build does not start");\n        std::process::exit(1);\n    }|' "$src/src/main.rs"
    grep -q 'e2e: this build' "$src/src/main.rs" || { echo "could not patch main.rs"; return 1; }
  fi
  E2E_SRC=$src BUILDER=$PREFIX-build "$E2E/build.sh" || return 1
  cp "$CACHE/target/release/metrial" "$E2E_TMP/bin-$name" && rm -rf -- "$src"
  "$E2E_TMP/bin-$name" --version 2>/dev/null || echo "built $version"
}

# upd_key NAME: a throwaway Ed25519 key; prints the public key as the panel takes it.
upd_key() {
  openssl genpkey -algorithm ed25519 -out "$E2E_TMP/$1.pem" 2>/dev/null || return 1
  openssl pkey -in "$E2E_TMP/$1.pem" -pubout -outform DER | tail -c 32 | base64 -w0
}

# upd_publish VERSION BINARY [KEY] [PYTHON-EDIT-OF-d] [alter]: build releases.json with the release
# script, sign it like the release workflow and put it on the box's server.
upd_publish() {
  local version=$1 binary=$2 key=${3:-release} edit=${4:-} alter=${5:-} dir=$E2E_TMP/pub arch
  rm -rf -- "$dir" && mkdir -p "$dir" || return 1
  for arch in x86_64 aarch64; do cp "$binary" "$dir/metrial-$version-$arch-linux" || return 1; done
  printf '## [%s] - 2027-01-10\n\n- e2e release %s\n\n## [0.1.0] - 2026-12-26\n\nFirst.\n' \
    "$version" "$version" >"$dir/CHANGELOG.md"
  [ "$version" != 0.1.0 ] || printf '## [0.1.0] - 2026-12-26\n\nFirst.\n' >"$dir/CHANGELOG.md"
  python3 -I "$ROOT/scripts/release-manifest.py" build --version "$version" --binaries "$dir" \
    --changelog "$dir/CHANGELOG.md" --out "$dir/releases.json" \
    --base-url "http://127.0.0.1:$UPD_PORT" || return 1
  if [ -n "$edit" ]; then
    python3 -I -c "import json,sys; p=sys.argv[1]; d=json.load(open(p)); $edit; json.dump(d,open(p,'w'))" \
      "$dir/releases.json" || return 1
  fi
  openssl pkeyutl -sign -rawin -inkey "$E2E_TMP/$key.pem" -in "$dir/releases.json" | base64 -w0 \
    >"$dir/releases.json.sig" || return 1
  [ -z "$alter" ] || echo >>"$dir/releases.json"
  box bash -c 'rm -rf /root/updates && mkdir -p /root/updates' || return 1
  docker cp "$dir/." "$BOX:/root/updates/" >/dev/null && echo "published $version"
}

upd_get() { api GET /updates; }
# upd_field 'python expression on d': of GET /api/updates.
upd_field() { json_get "$(upd_get)" "$1"; }
# A check that really asks the server (more than the rate limit after the last one).
upd_check() { sleep 31; api POST /updates/check; }
upd_post_code() { # version: HTTP status of POST /api/updates/install; the body goes to /tmp/e2e-upd.json
  boxsh "curl -sS -o /tmp/e2e-upd.json -w '%{http_code}' -b $JAR -H 'Content-Type: application/json' \
    -X POST http://127.0.0.1:8080/api/updates/install -d '{\"version\":\"$1\"}'"
}
upd_socket() { # JSON of the update area, sent as the panel's user
  box runuser -u metrial -- python3 -I /opt/privsep_probe.py "$UPD_SOCK" "{\"update\":$1}"
}
upd_socket_install() { upd_socket "{\"install\":{\"version\":\"$1\"}}"; }
# socket_refuses VERSION TEXT
socket_refuses() {
  local out; out=$(upd_socket_install "$1") || { echo "$out"; return 1; }
  case "$out" in '{"err"'*"$2"*) echo "$out" | head -c 200 ;; *) echo "not refused: $out"; return 1 ;; esac
}
upd_run() { # the recorded run as the state file has it
  box python3 -I -c 'import json; print(json.load(open("/var/lib/metrial/update/state.json"))["run"])'
}
upd_state_is() { # VERSION STATE, over HTTP (errors while the panel restarts are retried)
  local out; out=$(upd_get 2>/dev/null) || return 1
  [ "$(json_get "$out" "'%s %s' % (d['run']['version'], d['run']['state'])" 2>/dev/null)" = "$1 $2" ]
}
upd_wait() { # VERSION STATE
  wait_for 240 upd_state_is "$1" "$2" && upd_field "d['run']" || { upd_run; box journalctl -u metrial-update -n 30 --no-pager; return 1; }
}
upd_version() { box "$UPD_BIN" --version; }
upd_is_version() { local v; v=$(upd_version); case "$v" in "metrial $1 "*) echo "$v" ;; *) echo "installed: $v, wanted $1"; return 1 ;; esac; }
upd_sum() { box sha256sum "$UPD_BIN" | cut -d' ' -f1; }
upd_panel_up() {
  wait_for 60 box curl -fsS http://127.0.0.1:8080/health >/dev/null \
    && box systemctl is-active metrial metrial-helper | tr '\n' ' '
}
# The site may redirect to HTTPS by now (step tls).
upd_site_up() {
  curl -fsSLk --max-time 10 --resolve "$SITE:80:$BOX_IP" --resolve "$SITE:443:$BOX_IP" \
    "http://$SITE/index.html" | grep -o 'hello e2e'
}
# upd_logged ACTION ACTOR RESULT
upd_logged() {
  json_get "$(m action list --action "$1" --limit 1 --json)" \
    "'%s %s %s' % ((e := d['items'][0])['actor_label'], e['result'], e['error'] or '')" \
    | grep -E "^$2 $3( |$)"
}
upd_psql() { box runuser -u postgres -- psql -d metrial -Atc "$1"; }

# Put the box back on the binary the harness installed, with nothing of an earlier run of this step.
upd_reset() {
  box bash -c "systemctl stop e2e-updates e2e-stall metrial-update 2>/dev/null
    sed -i '/^METRIAL_UPDATE_/d' /etc/metrial/metrial.env
    rm -rf /var/lib/metrial/update
    install -m 755 /root/metrial $UPD_BIN.new && mv $UPD_BIN.new $UPD_BIN"
  upd_psql "DROP TABLE IF EXISTS e2e_update_900, e2e_update_901;
    DELETE FROM _sqlx_migrations WHERE version IN (900, 901);
    DELETE FROM panel_settings WHERE key LIKE 'update\_%';
    DELETE FROM notifications WHERE kind = 'system.update_available'" >/dev/null
  box bash -c 'systemctl reset-failed metrial metrial-helper 2>/dev/null; systemctl restart metrial'
  upd_panel_up >/dev/null
}

step_updates() {
  step "updates"
  upd_reset
  api_login >/dev/null
  docker cp "$E2E/privsep_probe.py" "$BOX:/opt/privsep_probe.py" >/dev/null && box chmod 644 /opt/privsep_probe.py

  say "Two newer releases built from this source ($UPD_GOOD; $UPD_BROKEN fails to start)"
  check "build release $UPD_GOOD" upd_variant good "$UPD_GOOD" 900
  check "build release $UPD_BROKEN (migrates, then exits)" upd_variant broken "$UPD_BROKEN" "900 901" broken
  [ -x "$E2E_TMP/bin-good" ] && [ -x "$E2E_TMP/bin-broken" ] || { skip "updates" "no release binaries"; return; }
  local good=$E2E_TMP/bin-good broken=$E2E_TMP/bin-broken first=$E2E_TMP/bin-first
  docker cp "$BOX:/root/metrial" "$first" >/dev/null

  # ---- the test override: root-owned environment only
  local public
  public=$(upd_key release) && upd_key stranger >/dev/null
  boxsh "printf 'METRIAL_UPDATE_MANIFEST_URL=\"http://127.0.0.1:$UPD_PORT/releases.json\"\nMETRIAL_UPDATE_PUBLIC_KEY=\"$public\"\n' >> /etc/metrial/metrial.env
    mkdir -p /root/updates
    systemd-run --quiet --unit=e2e-updates python3 -I -m http.server $UPD_PORT --bind 127.0.0.1 --directory /root/updates
    cat > /root/e2e-stall.py <<'PY'
import http.server, time
class Stall(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.send_header('Content-Length', '1000000'); self.end_headers()
        time.sleep(3600)
http.server.ThreadingHTTPServer(('127.0.0.1', $UPD_STALL_PORT), Stall).serve_forever()
PY
    systemd-run --quiet --unit=e2e-stall python3 -I /root/e2e-stall.py
    systemctl restart metrial"
  upd_panel_up >/dev/null
  api_login >/dev/null

  check "no release list yet (404): a check error, nothing available, the installed notes are there" bash -c "
    api POST /updates/check | python3 -c 'import json,sys; d=json.load(sys.stdin)
assert d[\"check_error\"] and not d[\"available\"] and d[\"latest\"] is None, d
assert d[\"can_install\"] and d[\"releases\"][0][\"state\"]==\"installed\", d
print(d[\"check_error\"])'"
  check "the updates API needs a login" bash -c \
    "expect_eq 401 \$(boxsh \"curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8080/api/updates\")"

  # ---- a release appears
  upd_publish "$UPD_GOOD" "$good" >/dev/null
  check "check now: $UPD_GOOD is available, with its notes, state new" bash -c "
    printf '%s' \"\$(upd_check)\" | python3 -c 'import json,sys; d=json.load(sys.stdin)
r=d[\"releases\"][0]
assert d[\"available\"] and d[\"latest\"][\"version\"]==\"$UPD_GOOD\" and d[\"check_error\"] is None and d[\"checked_at\"], d
assert r[\"version\"]==\"$UPD_GOOD\" and r[\"state\"]==\"new\" and \"e2e release\" in r[\"notes\"], r
print(d[\"latest\"])'"
  upd_check >/dev/null
  check "one notification for the version, however often it is checked" bash -c "expect_eq 1 \$(upd_psql \"SELECT count(*) FROM notifications WHERE kind = 'system.update_available'\")"
  check "metrial upgrade --check names it" bash -c "m upgrade --check | grep -E 'available: $UPD_GOOD'"
  check "metrial changelog $UPD_GOOD shows its notes" bash -c "m changelog $UPD_GOOD | grep 'e2e release $UPD_GOOD'"
  check "MCP update_status" bash -c "printf '%s\n' \
    '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"e2e\",\"version\":\"1\"}}}' \
    '{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}' \
    '{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"update_status\",\"arguments\":{}}}' \
    | m mcp 2>/dev/null | grep '\"id\":2' | grep -o '$UPD_GOOD' | head -n1 | grep ."
  check "PUT /api/updates switches the daily check off and on, and logs it" bash -c "
    api PUT /updates '{\"check_enabled\":false}' | grep -q '\"check_enabled\":false' &&
    api PUT /updates '{\"check_enabled\":true}' | grep -q '\"check_enabled\":true' && upd_logged update.settings admin@e2e.test ok"

  # ---- what the helper refuses when asked directly (a compromised panel)
  local before; before=$(upd_sum)
  upd_publish "$UPD_GOOD" "$good" stranger >/dev/null
  check "helper refuses a list signed with another key" socket_refuses "$UPD_GOOD" "signature is not valid"
  upd_publish "$UPD_GOOD" "$good" release "" alter >/dev/null
  check "helper refuses an altered list" socket_refuses "$UPD_GOOD" "signature is not valid"
  upd_publish "$UPD_GOOD" "$good" >/dev/null
  check "helper refuses the installed version" socket_refuses "$UPD_BASE" "never downgrade"
  check "helper refuses an older version" socket_refuses 0.0.9 "never downgrade"
  check "helper refuses a version that is not the newest" socket_refuses 0.2.5 "not the newest"
  check "helper refuses a URL or checksum in the request" bash -c "
    out=\$(upd_socket '{\"install\":{\"version\":\"$UPD_GOOD\",\"url\":\"http://127.0.0.1/x\"}}'); echo \"\$out\" | grep '\"kind\":\"refused\"' | head -c 160"
  check "nothing was installed or started by the refused requests" bash -c \
    "expect_eq $before \$(upd_sum) >/dev/null && box grep -o '\"run\":null' /var/lib/metrial/update/state.json"

  # ---- a `.env` in the current directory (a customer's folder) must not reach root
  upd_publish "$UPD_GOOD" "$good" stranger >/dev/null
  local stranger
  stranger=$(openssl pkey -in "$E2E_TMP/stranger.pem" -pubout -outform DER | tail -c 32 | base64 -w0)
  check "root ignores a planted .env that names another signing key" boxsh "set -e
    sed -i '/^METRIAL_UPDATE_PUBLIC_KEY=/d' /etc/metrial/metrial.env
    mkdir -p /tmp/e2e-planted && cd /tmp/e2e-planted
    echo 'METRIAL_UPDATE_PUBLIC_KEY=$stranger' > .env
    out=\$(metrial upgrade --latest 2>&1) && { echo \"installed: \$out\"; exit 1; }
    printf 'METRIAL_UPDATE_PUBLIC_KEY=\"$public\"\\n' >> /etc/metrial/metrial.env
    echo \"\$out\" | grep 'signature is not valid'"
  check "... and nothing was installed" bash -c "expect_eq $before \$(upd_sum)"

  # ---- the shell's path
  upd_publish "$UPD_GOOD" "$good" >/dev/null
  check "metrial upgrade --latest installs $UPD_GOOD" m upgrade --latest
  check "the installed binary is $UPD_GOOD and the panel runs" bash -c "upd_is_version $UPD_GOOD && upd_panel_up"
  check "its run is recorded as succeeded" bash -c "upd_run | grep -E \"'state': 'succeeded'\""
  check "action log: system.upgrade by cli, ok" upd_logged system.upgrade cli ok
  check "the new release's migration ran" bash -c "upd_psql \"SELECT to_regclass('e2e_update_900')\" | grep e2e_update_900"
  upd_publish "$UPD_BASE" "$first" >/dev/null
  check "an older release list is refused after a newer one was seen" socket_refuses "$UPD_GOOD" "older release list"
  check "metrial upgrade --rollback: the previous binary starts on the newer database" bash -c "
    m upgrade --rollback >/dev/null && upd_is_version $UPD_BASE && upd_panel_up >/dev/null &&
    box journalctl -u metrial --no-pager | grep 'of a newer metrial' | tail -n1"

  # ---- from the panel
  api_login >/dev/null
  upd_publish "$UPD_GOOD" "$good" >/dev/null
  upd_check >/dev/null
  check "POST /api/updates/install answers 202 with a running run" bash -c "
    expect_eq 202 \$(upd_post_code $UPD_GOOD) && box python3 -I -c 'import json; r=json.load(open(\"/tmp/e2e-upd.json\"))[\"run\"]; assert r[\"state\"]==\"running\" and r[\"version\"]==\"$UPD_GOOD\", r; print(r)'"
  check "the run succeeds although both of the panel's units restart" upd_wait "$UPD_GOOD" succeeded
  check "the panel is $UPD_GOOD and says so; the session survived" bash -c "
    upd_is_version $UPD_GOOD >/dev/null && upd_panel_up >/dev/null &&
    expect_eq '$UPD_GOOD False' \"\$(upd_field \"'%s %s' % (d['current']['version'], d['available'])\")\""
  check "the site is still served" upd_site_up
  check "action log: system.upgrade_start by the admin" upd_logged system.upgrade_start admin@e2e.test ok
  check "action log: system.upgrade by the admin, ok" bash -c "wait_for 30 upd_logged system.upgrade admin@e2e.test ok"
  check "state.json 640 root:metrial; dumps only for root" bash -c "
    box stat -c '%a %U:%G %n' /var/lib/metrial/update /var/lib/metrial/update/state.json /var/lib/metrial/update/dumps | tr '\n' ';' &&
    expect_eq '750 root:metrial 640 root:metrial 700 root:root' \"\$(box stat -c '%a %U:%G' /var/lib/metrial/update /var/lib/metrial/update/state.json /var/lib/metrial/update/dumps | tr '\n' ' ' | sed 's/ \$//')\" &&
    ! box runuser -u metrial -- ls /var/lib/metrial/update/dumps 2>/dev/null"
  check "the dump before the upgrade restores to a list of the panel's tables" bash -c "
    box bash -c 'f=\$(ls /var/lib/metrial/update/dumps/*.dump | tail -n1); stat -c %a \$f | grep -qx 600 && pg_restore -l \$f | grep -c \"TABLE DATA\"'"

  # ---- a release that does not start: shell and panel
  before=$(upd_sum)
  upd_publish "$UPD_BROKEN" "$broken" >/dev/null
  check "metrial upgrade --latest of a broken release fails and restores" bash -c "
    out=\$(m upgrade --latest 2>&1) && { echo 'succeeded?'; exit 1; }; echo \"\$out\" | grep 'restored and restarted' | tail -n1"
  check "the previous binary is back and healthy on the migrated database" bash -c "
    expect_eq $before \$(upd_sum) >/dev/null && upd_panel_up >/dev/null && upd_psql \"SELECT to_regclass('e2e_update_901')\" | grep e2e_update_901"
  api_login >/dev/null
  upd_check >/dev/null
  check "install the broken release from the panel: 202" bash -c "expect_eq 202 \$(upd_post_code $UPD_BROKEN)"
  check "the run is reported as failed" upd_wait "$UPD_BROKEN" failed
  check "... naming the restore; the panel still runs $UPD_GOOD" bash -c "
    upd_field \"d['run']['error']\" | grep 'restored and restarted' &&
    expect_eq '$UPD_GOOD' \"\$(upd_field \"d['current']['version']\")\" && expect_eq $before \$(upd_sum) && upd_panel_up"
  check "the site is still served" upd_site_up
  check "action log: the failed upgrade, with the admin" bash -c "wait_for 30 upd_logged system.upgrade admin@e2e.test error"
  check "only the newest 3 database dumps are kept" bash -c "expect_eq 3 \$(box bash -c 'ls /var/lib/metrial/update/dumps | wc -l')"
  check "metrial doctor has no failures" bash -c "m doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print(\"pass=%s warn=%s fail=%s\" % (d[\"pass\"], d[\"warn\"], d[\"fail\"])); sys.exit(d[\"fail\"])'"

  # ---- a list that does not match its download
  upd_publish 0.5.0 "$first" >/dev/null
  check "an older binary offered as 0.5.0: the run starts" bash -c "upd_socket_install 0.5.0 | grep -o '\"state\":\"running\"'"
  check "... and fails: not the released version" bash -c "upd_wait 0.5.0 failed && upd_run | grep 'not the released version' | head -c 200"
  check "nothing changed" bash -c "expect_eq $before \$(upd_sum)"
  local pid; pid=$(box systemctl show metrial -p MainPID --value)
  upd_publish 0.6.0 "$good" release "d['releases'][0]['assets']['x86_64']['sha256']='0'*64; d['releases'][0]['assets']['aarch64']['sha256']='0'*64" >/dev/null
  check "wrong sha256: the run starts" bash -c "upd_socket_install 0.6.0 | grep -o '\"state\":\"running\"'"
  check "... and fails on the checksum" bash -c "upd_wait 0.6.0 failed && upd_run | grep 'SHA-256' | head -c 200"
  check "nothing changed, the panel was not restarted" bash -c \
    "expect_eq $before \$(upd_sum) && expect_eq $pid \$(box systemctl show metrial -p MainPID --value)"

  # ---- one at a time, and a run that vanishes
  upd_publish 0.7.0 "$good" release "[a.update(url='http://127.0.0.1:$UPD_STALL_PORT/x') for a in d['releases'][0]['assets'].values()]" >/dev/null
  api_login >/dev/null
  upd_check >/dev/null
  check "install a release whose download hangs: 202" bash -c "expect_eq 202 \$(upd_post_code 0.7.0)"
  check "a second install from the panel: 409" bash -c "expect_eq 409 \$(upd_post_code 0.7.0)"
  check "... from the socket: already running" bash -c "upd_socket_install 0.7.0 | grep 'already running' | head -c 160"
  check "... from the shell: already running" bash -c "! m upgrade --latest >/tmp/$PREFIX/busy 2>&1 && grep 'already running' /tmp/$PREFIX/busy"
  check "the helper restarting does not stop the update" bash -c "
    box systemctl restart metrial-helper && upd_panel_up >/dev/null && box systemctl is-active metrial-update"
  check "kill the update's unit" box systemctl kill --signal=KILL metrial-update.service
  check "a run whose unit vanished becomes failed" bash -c "upd_wait 0.7.0 failed && upd_run | grep 'without reporting' | head -c 200"
  check "action log: that failure too, with the admin" bash -c \
    "wait_for 30 upd_logged system.upgrade admin@e2e.test 'error.*without reporting'"

  # ---- the manual restore of docs/updates.md
  check "a dump taken before an upgrade restores by the documented steps" boxsh 'set -e
    f=$(ls /var/lib/metrial/update/dumps/*.dump | tail -n1)
    systemctl stop metrial metrial-helper
    runuser -u postgres -- dropdb metrial
    runuser -u postgres -- createdb -O metrial -E UTF8 metrial
    . /etc/metrial/metrial.env
    p=${DATABASE_URL#*://metrial:}
    PGPASSWORD=${p%%@*} pg_restore -h 127.0.0.1 -U metrial -d metrial --no-owner --exit-on-error "$f"
    systemctl start metrial-helper metrial
    echo restored'
  check "... and the panel serves it" bash -c "upd_panel_up >/dev/null && m subscription list | grep $SITE"

  upd_reset
  api_login >/dev/null
}

export UPD_PORT UPD_STALL_PORT UPD_SOCK UPD_BIN
export -f upd_publish upd_get upd_field upd_check upd_post_code upd_socket upd_socket_install socket_refuses \
  upd_run upd_state_is upd_wait upd_version upd_is_version upd_sum upd_panel_up upd_site_up upd_logged upd_psql
