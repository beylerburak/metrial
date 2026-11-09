# Install scripts/install.sh into the fresh container and check the result.

step_install() {
  step "install"
  ADMIN_PASSWORD=$(head -c 18 /dev/urandom | od -An -tx1 | tr -d ' \n')
  printf '%s' "$ADMIN_PASSWORD" | docker exec -i "$BOX" bash -c 'umask 077; cat > /root/.e2e-admin-pass'
  printf '%s\n' "$ADMIN_PASSWORD" | docker exec -i "$BOX" bash -c 'umask 077; cat > /root/.e2e-admin-pass-nl'

  MAIL_OPT=--mail
  export MAIL_OPT

  say "Dry run changes nothing"
  check "install.sh --dry-run exits 0 and writes nothing" install_dry_run

  say "install.sh (apt, nginx.org, PHP, PostgreSQL, MariaDB, mail; takes a few minutes)"
  local log=$E2E_TMP/install.log
  if docker exec "$BOX" /root/install.sh --yes --binary /root/metrial --hostname panel.e2e.test \
      --email e2e@example.test --mariadb --postgres-customers --with-pgvector --build-tools --trusted-containers $MAIL_OPT \
      --admin-email admin@e2e.test --admin-password-file /root/.e2e-admin-pass >"$log" 2>&1; then
    check "install.sh exits 0" tail -n 3 "$log"
  else
    check "install.sh exits 0" bash -c "tail -n 40 '$log'; false"
    echo "install failed, the rest cannot run" >&2
    print_summary
    exit 1
  fi
  check "proxy secret: 640 root:metrial secret, 600 nginx include in the panel vhost, settings in metrial.env" proxy_secret_ok
  check "an older server (no proxy secret, METRIAL_TRUST_PROXY=1) is prepared for the upgrade check" make_old_server
  check "install.sh is idempotent (second run exits 0)" install_again
  check "the re-run upgraded the older server: secret, include, settings back, METRIAL_TRUST_PROXY dropped" proxy_secret_ok
  check "panel answers /health through nginx" bash -c \
    "docker exec $BOX curl -fsS -H 'Host: panel.e2e.test' http://127.0.0.1/health"
  check "metrial.service is active" bash -c "docker exec $BOX systemctl is-active metrial"
  check "metrial doctor has no failures" doctor_ok
  check "admin can log in over HTTP" bash -c "api_login"
  check "brute-force protection is on by default (5 failures in 300 s, ban 3600 s)" bruteforce_default
  e2e_allowlist
}

# Brute-force protection is on out of the box; the e2e client addresses go on its allowlist so the
# steps that type wrong passwords on purpose cannot ban the client and break later steps. The ban
# checks (steps/90-firewall.sh) use a second, non-allowlisted container.
bf_settings() { # THRESHOLD [IP-or-CIDR ...]: JSON for `metrial ban configure` (default timings)
  local threshold=$1 list="" a; shift
  for a in "$@"; do list+="${list:+,}\"$a\""; done
  printf '{"enabled":true,"threshold":%s,"window_seconds":300,"ban_seconds":3600,"allowlist":[%s]}' "$threshold" "$list"
}
bruteforce_default() {
  local out; out=$(m ban list --json) || return 1
  json_get "$out" "(lambda s: ('on' if s == {'enabled': True, 'threshold': 5, 'window_seconds': 300, 'ban_seconds': 3600, 'allowlist': []} else 'unexpected: %s' % s))(d['settings'])" | grep -qx on && echo "enabled, untouched defaults"
}
e2e_allowlist() { # the box talks to itself on BOX_IP; the host (webmail, SMTP clients) comes from the network's gateway
  GW_IP=$(docker network inspect -f '{{(index .IPAM.Config 0).Gateway}}' "$NET")
  export GW_IP
  check "e2e client addresses ($BOX_IP, $GW_IP) are on the brute-force allowlist" bash -c \
    "m ban configure --settings '$(bf_settings 5 "$BOX_IP" "$GW_IP")' | grep -q '\"$GW_IP\"' && echo 'allowlist: $BOX_IP $GW_IP'"
}

proxy_secret_ok() {
  box bash -c '
    set -e
    [ "$(stat -c "%a %U:%G" /etc/metrial/proxy.secret)" = "640 root:metrial" ] || { echo "secret: $(stat -c "%a %U:%G" /etc/metrial/proxy.secret)"; exit 1; }
    [ "$(stat -c "%a %U" /etc/metrial/nginx-proxy.conf)" = "600 root" ] || { echo "include mode"; exit 1; }
    [ "$(tr -dc 0-9a-f < /etc/metrial/proxy.secret | wc -c)" = 64 ] || { echo "secret length"; exit 1; }
    grep -q "X-Metrial-Proxy \"$(cat /etc/metrial/proxy.secret)\"" /etc/metrial/nginx-proxy.conf || { echo "include does not hold the secret"; exit 1; }
    grep -q "include /etc/metrial/nginx-proxy.conf;" /etc/metrial/nginx-panel.conf || { echo "panel locations lack the include"; exit 1; }
    grep -q "include /etc/metrial/nginx-panel.conf;" /etc/nginx/conf.d/metrial-panel.conf || { echo "vhost lacks the panel locations"; exit 1; }
    grep -qx "METRIAL_TRUSTED_PROXIES=\"127.0.0.1,::1\"" /etc/metrial/metrial.env || { echo "no METRIAL_TRUSTED_PROXIES"; exit 1; }
    grep -qx "METRIAL_PROXY_SECRET_FILE=\"/etc/metrial/proxy.secret\"" /etc/metrial/metrial.env || { echo "no METRIAL_PROXY_SECRET_FILE"; exit 1; }
    ! grep -q "^METRIAL_TRUST_PROXY=" /etc/metrial/metrial.env || { echo "METRIAL_TRUST_PROXY kept"; exit 1; }
    echo "secret, include and settings in place"
  '
}
make_old_server() { # the panel vhost, env file and /etc/metrial as an installer without the proxy secret left them
  box bash -c '
    set -e
    sed -i "/include \/etc\/metrial\/nginx-proxy.conf;/d" /etc/metrial/nginx-panel.conf
    sed -i "/^METRIAL_TRUSTED_PROXIES=/d; /^METRIAL_PROXY_SECRET_FILE=/d" /etc/metrial/metrial.env
    printf "METRIAL_TRUST_PROXY=\"1\"\n" >> /etc/metrial/metrial.env
    rm -f /etc/metrial/proxy.secret /etc/metrial/nginx-proxy.conf
    nginx -t -q && systemctl reload nginx && systemctl restart metrial
    ! grep -q nginx-proxy /etc/metrial/nginx-panel.conf && echo "old vhost, no secret, METRIAL_TRUST_PROXY=1"
  '
}

install_dry_run() {
  local before after
  before=$(box bash -c 'ls /etc/metrial /etc/nginx/conf.d 2>&1; ls /usr/local/bin' | md5sum)
  box /root/install.sh --dry-run --yes --binary /root/metrial --hostname panel.e2e.test >/dev/null 2>&1 || return 1
  after=$(box bash -c 'ls /etc/metrial /etc/nginx/conf.d 2>&1; ls /usr/local/bin' | md5sum)
  [ "$before" = "$after" ] && echo "unchanged"
}

install_again() {
  box /root/install.sh --yes --binary /root/metrial --hostname panel.e2e.test \
    --email e2e@example.test --mariadb --postgres-customers --with-pgvector --build-tools --containers $MAIL_OPT >$E2E_TMP/install2.log 2>&1
  local rc=$?
  tail -n 2 $E2E_TMP/install2.log
  return $rc
}

doctor_ok() {
  local out
  out=$(m doctor --json) || { m doctor; return 1; }
  json_get "$out" "'pass=%s warn=%s fail=%s' % (d['pass'], d['warn'], d['fail'])"
}

# Cookie jar for HTTP API calls made from inside the box (the panel listens on 127.0.0.1:8080).
JAR=/tmp/mt-e2e-jar
api_login() {
  boxsh "curl -fsS -c $JAR -H 'Content-Type: application/json' -X POST http://127.0.0.1:8080/api/auth/login \
    -d \"\$(python3 -c 'import json; print(json.dumps({\"email\": \"admin@e2e.test\", \"password\": open(\"/root/.e2e-admin-pass\").read().strip()}))')\" | head -c 200"
}
# api METHOD PATH [json]: HTTP call as the logged-in admin, prints the body.
api() {
  local method=$1 path=$2 body=${3:-}
  if [ -n "$body" ]; then
    boxsh "curl -sS -b $JAR -H 'Content-Type: application/json' -X $method http://127.0.0.1:8080/api$path -d '$body'"
  else
    boxsh "curl -sS -b $JAR -X $method http://127.0.0.1:8080/api$path"
  fi
}

export JAR
export -f api api_login bf_settings bruteforce_default
