# Step: the first-run setup (docs/install.md#first-run-setup). There is no real DNS here, so this
# checks the state machine: what install.sh passed to the panel, saving values, the helper moving
# the panel to another host name with a certificate from Pebble (and rolling back when the order
# fails), the mail name reaching Postfix and the mail certificate, myhostname and the panel host
# surviving an install.sh re-run, the plan defaults and the wizard flags. Nothing calls the IP echo
# service or probes port 25 outbound (the box drops outbound SMTP anyway).

SETUP_HOST=panel2.e2e.test
# Set here too: with --only setup the tls group never ran, and setup_pebble runs in a subshell.
PEBBLE_DIR=${PEBBLE_DIR:-$CACHE/pebble-$PREFIX}
export PEBBLE_DIR

setup_json() { m setup status --json; }
setup_get() { json_get "$(setup_json)" "$1"; }

setup_pebble() { # Pebble from the tls group, or start it; the helper and the panel use it
  if ! docker ps --format '{{.Names}}' | grep -qx "$PEBBLE"; then
    # shellcheck source=60-tls.sh
    . "$E2E/steps/60-tls.sh"
    start_pebble >/dev/null 2>&1 || return 1
  fi
  boxsh 'grep -q "^METRIAL_ACME_DIRECTORY_URL=" /etc/metrial/metrial.env || cat >> /etc/metrial/metrial.env <<ENVEOF

# e2e: private ACME server
METRIAL_ACME_DIRECTORY_URL="https://pebble:14000/dir"
METRIAL_ACME_CA_ROOT="/etc/metrial/pebble.minica.pem"
ENVEOF
systemctl restart metrial-helper metrial'
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
  echo "Pebble at https://pebble:14000/dir"
}

setup_bootstrapped() {
  local s; s=$(setup_json) || return 1
  json_get "$s" "(lambda st: 'acme=%s mail=%s (%s) panel_managed=%s host=%s' % (st['acme_email'], st['mail_host'], d['mail']['hostname'], d['panel']['managed'], d['panel']['host']))({x['key']: x['status'] for x in d['steps']})" \
    | tee /dev/stderr | grep -q "acme=done mail=done (panel.e2e.test) panel_managed=True host=panel.e2e.test" || return 1
  # A private address from the installer (NAT) is never saved as the public one.
  json_get "$(m setup bootstrap --public-ipv6 fd00::5 --json)" "d['ignored']" | grep -q public_ipv6 || { echo "private IPv6 not ignored"; return 1; }
}

setup_private_ip() {
  m setup public-ip "$BOX_IP" >/dev/null || return 1
  local s; s=$(setup_json)
  json_get "$s" "'%s %s saved=%s step=%s' % (d['public_address']['ipv4'], d['public_address']['state'], d['public_address']['saved'], [x['status'] for x in d['steps'] if x['key'] == 'public_address'][0])" \
    | tee /dev/stderr | grep -q "^$BOX_IP private saved=True step=done"
}

setup_defaults() {
  local p; p=$(m setup default-plan --name e2e-defaults --json) || return 1
  json_get "$p" "'%s/%s/%s/%s' % (d['max_domains'], d['max_databases'], d['max_mailboxes'], d['disk_mb'])" | tee /dev/stderr | grep -qx '10/10/50/10240' \
    && m plan remove e2e-defaults --yes >/dev/null
}

smtp_cert() { # the certificate Postfix offers on 587 (STARTTLS): subject and SAN
  box bash -c "echo QUIT | timeout 10 openssl s_client -connect 127.0.0.1:587 -starttls smtp -servername ${1:-x} 2>/dev/null | openssl x509 -noout -subject -ext subjectAltName 2>/dev/null | tr '\n' ' '"
}

setup_mail_selfsigned() {
  m setup mail-host mail.e2e.test >/dev/null || return 1
  [ "$(box postconf -h myhostname)" = mail.e2e.test ] || { echo "myhostname: $(box postconf -h myhostname)"; return 1; }
  [ "$(box cat /etc/mailname)" = mail.e2e.test ] || { echo "mailname: $(box cat /etc/mailname)"; return 1; }
  wait_for 10 bash -c "smtp_cert | grep -q 'DNS:mail.e2e.test'" || { echo "cert: $(smtp_cert)"; return 1; }
  echo "myhostname, /etc/mailname and the self-signed mail certificate: mail.e2e.test"
}

panel_https() { # HOST: /health over https with Pebble's root
  curl -fsS --max-time 10 --cacert "$PEBBLE_DIR/root.pem" --resolve "$1:443:$BOX_IP" "https://$1/health"
}
export -f panel_https smtp_cert setup_json

setup_move_panel() {
  local out; out=$(m setup panel-host "$SETUP_HOST" --json) || { echo "$out"; return 1; }
  json_get "$out" "'%s %s %s' % (d['url'], d['state']['tls'], d['state']['host'])" | tee /dev/stderr | grep -qx "https://$SETUP_HOST store $SETUP_HOST" || return 1
  wait_for 15 panel_https "$SETUP_HOST" >/dev/null || { echo "https://$SETUP_HOST does not answer"; return 1; }
  box grep -q "server_name $SETUP_HOST;" /etc/nginx/conf.d/metrial-panel.conf || return 1
  box grep -q '^PANEL_TLS=store:' /etc/metrial/panel-host.env || return 1
  # The old name is no longer the panel's: port 80 answers with the catch-all page.
  curl -sS --max-time 5 -H 'Host: panel.e2e.test' "http://$BOX_IP/health" | grep -q 'No site' || { echo "old host still served"; return 1; }
  [ "$(m settings get public_url)" = "https://$SETUP_HOST" ] || { echo "public_url: $(m settings get public_url)"; return 1; }
  echo "panel on https://$SETUP_HOST (Pebble), old name dropped, public URL updated"
}

setup_mail_panel_cert() {
  m setup mail-host "$SETUP_HOST" >/dev/null || return 1
  json_get "$(setup_json)" "d['mail']['certificate_covers']" | grep -qx True || { echo "certificate_covers is not true"; return 1; }
  wait_for 10 bash -c "smtp_cert | grep -q 'DNS:$SETUP_HOST'" || { echo "cert: $(smtp_cert)"; return 1; }
  docker cp "$PEBBLE_DIR/root.pem" "$BOX:/root/pebble-root.pem" || return 1
  box bash -c "echo QUIT | timeout 10 openssl s_client -connect 127.0.0.1:587 -starttls smtp -CAfile /root/pebble-root.pem -verify_hostname $SETUP_HOST 2>&1 | grep -q 'Verify return code: 0'" \
    || { echo "the SMTP certificate does not verify against Pebble for $SETUP_HOST"; return 1; }
  echo "SMTP serves the panel certificate for $SETUP_HOST: $(smtp_cert)"
}

setup_rollback() {
  local dns_ip before after out
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$DNS")
  box curl -fsS -X POST -d '{"host":"nope.e2e.test.","addresses":["192.0.2.1"]}' "http://$dns_ip:8055/add-a" >/dev/null || return 1
  before=$(box md5sum /etc/nginx/conf.d/metrial-panel.conf /etc/metrial/panel-host.env)
  if out=$(m setup panel-host nope.e2e.test 2>&1); then echo "the change succeeded: $out"; return 1; fi
  after=$(box md5sum /etc/nginx/conf.d/metrial-panel.conf /etc/metrial/panel-host.env)
  [ "$before" = "$after" ] || { echo "vhost or state changed"; return 1; }
  printf '%s' "$out" | grep -q "stays on $SETUP_HOST" || { echo "message: $out"; return 1; }
  wait_for 15 panel_https "$SETUP_HOST" >/dev/null || { echo "panel lost https"; return 1; }
  echo "refused and rolled back: $(printf '%s' "$out" | tail -n1 | cut -c1-100)"
}

setup_reinstall_keeps() {
  local log=$E2E_TMP/install-setup.log
  box /root/install.sh --yes --binary /root/metrial --hostname panel.e2e.test \
    --email e2e@example.test --mariadb --postgres-customers --build-tools $MAIL_OPT >"$log" 2>&1 || { tail -n 20 "$log"; return 1; }
  grep -q "kept the panel host $SETUP_HOST" "$log" || { echo "no note about the kept host"; return 1; }
  [ "$(box postconf -h myhostname)" = "$SETUP_HOST" ] || { echo "myhostname reset to $(box postconf -h myhostname)"; return 1; }
  box grep -qx "METRIAL_MAIL_HOSTNAME=\"$SETUP_HOST\"" /etc/metrial/metrial.env || { echo "env mail name"; return 1; }
  box grep -qx "METRIAL_PUBLIC_URL=\"https://$SETUP_HOST\"" /etc/metrial/metrial.env || { echo "env public url"; return 1; }
  box grep -q '^PANEL_TLS=store:' /etc/metrial/panel-host.env || { echo "certificate dropped"; return 1; }
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
  wait_for 15 panel_https "$SETUP_HOST" >/dev/null || { echo "https lost after the re-run"; return 1; }
  echo "re-run kept $SETUP_HOST, its certificate and myhostname"
}

setup_flags() {
  m setup skip customer >/dev/null || return 1
  json_get "$(setup_json)" "'customer' in d['skipped']" | grep -qx True || { echo "not skipped"; return 1; }
  ! m setup skip nonsense >/dev/null 2>&1 || { echo "unknown step accepted"; return 1; }
  m setup complete >/dev/null && [ "$(setup_get "d['show']")" = False ] || { echo "complete"; return 1; }
  m setup reopen >/dev/null && [ "$(setup_get "d['show']")" = True ] || { echo "reopen"; return 1; }
  m setup dismiss >/dev/null && [ "$(setup_get "d['show']")" = False ] || { echo "dismiss"; return 1; }
  m setup unskip customer >/dev/null
  echo "skip, complete, reopen, dismiss"
}

setup_logged() {
  local out; out=$(m action list --action 'setup.*' --limit 200 --json) || return 1
  for a in setup.bootstrap setup.public_ip setup.mail_host setup.panel_host setup.skip setup.complete; do
    printf '%s' "$out" | grep -q "\"$a\"" || { echo "no $a in the action log"; return 1; }
  done
  echo "setup.* actions in the action log (failed panel_host included)"
}

setup_api() {
  api_login >/dev/null || return 1
  local s; s=$(api GET /setup)
  json_get "$s" "','.join(x['key'] for x in d['steps'])" | grep -qx 'public_address,panel_address,mail_host,acme_email,defaults,customer'
}

setup_restore() {
  m setup panel-host panel.e2e.test >/dev/null || return 1
  m setup mail-host panel.e2e.test >/dev/null || return 1
  wait_for 15 panel_https panel.e2e.test >/dev/null || return 1
  echo "back on panel.e2e.test"
}

step_setup() {
  step "setup (first-run wizard)"
  check "install.sh passed its values: ACME email and mail name saved, private IP not, vhost managed" setup_bootstrapped
  check "GET /api/setup lists the steps in order" setup_api
  check "a private public address is saved and reported as behind NAT" setup_private_ip
  check "setup default-plan uses the new defaults (10 domains, 10 databases, 50 mailboxes, 10 GB)" setup_defaults
  check "setup mail-host: Postfix myhostname, /etc/mailname, self-signed certificate for the name" setup_mail_selfsigned
  local err
  if ! err=$(setup_pebble 2>&1); then
    skip "panel host change with a certificate" "Pebble: $err"
  else
    check "Pebble for the panel certificate" echo "$err"
    check "setup panel-host $SETUP_HOST: helper rewrites the vhost, certificate from Pebble, https" setup_move_panel
    check "mail name = panel host: SMTP serves the panel certificate" setup_mail_panel_cert
    check "a failing certificate order rolls back (vhost and state unchanged, https kept)" setup_rollback
    check "install.sh re-run keeps the panel host, its certificate and myhostname" setup_reinstall_keeps
    check "back to panel.e2e.test" setup_restore
  fi
  check "wizard flags: skip, complete, reopen, dismiss" setup_flags
  check "setup actions are in the action log" setup_logged
  check "metrial doctor has no failures after setup" doctor_ok
}
