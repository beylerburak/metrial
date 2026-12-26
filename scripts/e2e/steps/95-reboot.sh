# Step 10: the firewall after a reboot. `docker restart` throws away the container's network
# namespace and boots systemd afresh, so every nftables rule is gone, as after a real reboot
# (nftables.service is disabled on Debian/Ubuntu). Expected: the last *confirmed* policy comes back
# before the network is up, an unconfirmed change does not, SSH and the panel stay reachable and
# the box is never open. Needs only the install (this step applies and confirms its own policy).

FW_PORT_A=8443
FW_PORT_B=9443
fw_policy() { # PORT
  printf '{"enabled":true,"mail":true,"panel_port":8080,"panel_allowlist":["127.0.0.0/8"],"rules":[{"port":%s,"protocol":"tcp","cidr":"0.0.0.0/0","action":"allow"}]}' "$1"
}

# restart_box: docker restart, wait until systemd and the panel are up, refresh BOX_IP.
restart_box() {
  docker restart -t 30 "$BOX" >/dev/null || return 1
  BOX_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$BOX")
  export BOX_IP
  wait_for 120 bash -c "s=\$(docker exec $BOX systemctl is-system-running 2>/dev/null); [ \"\$s\" = running ] || [ \"\$s\" = degraded ]" || return 1
  wait_for 120 docker exec "$BOX" curl -fsS http://127.0.0.1:8080/health >/dev/null
}
# from_outside PORT: a TCP connection from the host to the box (through the container's input chain).
from_outside() { timeout 4 bash -c "exec 3<>/dev/tcp/$BOX_IP/$1"; }
ssh_banner() { timeout 5 bash -c "exec 3<>/dev/tcp/$BOX_IP/22; head -c 12 <&3" | grep -q '^SSH-2.0'; }
fw_input() { box nft list chain inet metrial input 2>&1; }
export -f restart_box from_outside ssh_banner fw_input fw_policy

step_reboot() {
  step "10 reboot (firewall policy)"
  local out gen
  api_login >/dev/null 2>&1   # fresh session (also with --reuse, which skips the install step)
  # Through the panel's HTTP API (the hardened service needs CAP_NET_ADMIN for nft), not the CLI.
  out=$(api PUT /firewall "$(fw_policy $FW_PORT_A)")
  gen=$(json_get "$out" "d['pending']" 2>/dev/null)
  [ -n "$gen" ] && [ "$gen" != None ] || { check "apply a policy to test with (HTTP API)" bash -c "echo '$out' | head -c 400; false"; return; }
  check "confirm policy A (allow $FW_PORT_A) through the HTTP API" bash -c "api POST /firewall/confirm '{\"generation\":\"$gen\"}' | grep -q '\"pending\":null' && echo confirmed"
  check "ban 203.0.113.9 for an hour (HTTP API)" bash -c "api POST /bans '{\"ip\":\"203.0.113.9\",\"seconds\":3600}' | grep -q 203.0.113.9 && box nft list set inet metrial banned4 | grep -q 203.0.113.9 && echo banned"
  check "before the restart: rules active and nothing open" bash -c "fw_input | grep -q $FW_PORT_A && fw_input | grep -q 'drop' && echo 'input chain ends in drop'"

  say "Restart 1: confirmed policy A"
  check "box restarted (systemd and panel up again)" restart_box
  check "metrial-firewall.service is enabled and ran" bash -c "box systemctl is-enabled metrial-firewall.service && box systemctl is-active metrial-firewall.service"
  check "nftables.service stays disabled (its flush ruleset would wipe our table)" bash -c "! box systemctl is-enabled nftables.service >/dev/null 2>&1 && echo disabled"
  check "policy A is back: $FW_PORT_A allowed, chain ends in drop" bash -c "fw_input | grep -q $FW_PORT_A && fw_input | tail -n 3 | grep -q drop && echo restored"
  check "SSH answers from outside after the reboot" ssh_banner
  check "panel answers through nginx from outside" bash -c "curl -fsS --max-time 5 -H 'Host: panel.e2e.test' http://$BOX_IP/health"
  check "a port that is not allowed is dropped (7777 listener unreachable, 22 reachable)" bash -c "
    docker exec -d $BOX python3 -m http.server 7777 --bind 0.0.0.0
    sleep 1
    docker exec $BOX curl -fsS -o /dev/null http://127.0.0.1:7777/ || exit 1   # listening (loopback is allowed)
    ! from_outside 7777 && from_outside 22 && echo 'closed port dropped, ssh open'"
  check "the ban is back in the kernel set (restored from the database)" bash -c "wait_for 30 bash -c 'docker exec $BOX nft list set inet metrial banned4 | grep -q 203.0.113.9' && echo restored"
  check "firewall show: enabled, active, nothing pending" bash -c "
    out=\$(m firewall show --json); json_get \"\$out\" \"'active=%s pending=%s' % (d['active'], d['pending'])\" | grep -x 'active=True pending=None'"
  check "metrial doctor: firewall.boot passes" bash -c "
    out=\$(m doctor --json); json_get \"\$out\" \"[c['status']+': '+c['message'] for c in d['checks'] if c['id']=='firewall.boot'][0]\" | grep -q '^pass'"

  say "Restart 2: policy B applied but never confirmed"
  out=$(m firewall apply --settings "$(fw_policy $FW_PORT_B)" --json 2>&1)
  check "policy B is active and pending" bash -c "fw_input | grep -q $FW_PORT_B && json_get '$out' \"d['pending']\" | grep -q ."
  check "box restarted with B still unconfirmed" restart_box
  check "back to confirmed policy A: $FW_PORT_A allowed, $FW_PORT_B not" bash -c "fw_input | grep -q $FW_PORT_A && ! fw_input | grep -q $FW_PORT_B && fw_input | tail -n 3 | grep -q drop && echo 'A restored, B discarded'"
  check "SSH answers from outside after the second reboot" ssh_banner
  check "panel answers through nginx from outside" bash -c "curl -fsS --max-time 5 -H 'Host: panel.e2e.test' http://$BOX_IP/health"
  check "firewall show: policy A, nothing pending, B dropped" bash -c "
    out=\$(m firewall show --json); json_get \"\$out\" \"'pending=%s ports=%s' % (d['pending'], [r['port'] for r in d['settings']['rules']])\" | grep -x \"pending=None ports=\\[$FW_PORT_A\\]\""
  check "the discarded change is in the action log (firewall.rollback)" bash -c "
    m action list --action firewall.rollback --json | python3 -c 'import json,sys; a=json.load(sys.stdin); print(len(a), \"entries\"); sys.exit(0 if a else 1)'"
  check "a new change can be applied and confirmed again" bash -c "
    out=\$(m firewall apply --settings '$(fw_policy $FW_PORT_A)' --json); gen=\$(json_get \"\$out\" \"d['pending']\"); m firewall confirm \$gen >/dev/null && echo confirmed"
  step_impostor
}

# A customer's process must not stand in for the panel (docs/security.md, "Customers cannot stand in
# for the server's own services"). The impostor retries the panel's port forever, also from boot.
as_nginx() { box setpriv --reuid www-data --regid www-data --clear-groups curl -s -m 3 "$@"; }
export -f as_nginx
step_impostor() {
  step "10b a customer's process on the panel's port"
  box bash -c 'id m999901 >/dev/null 2>&1 || useradd -m m999901
    cat > /usr/local/bin/impostor.py <<P
import http.server, time
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s): s.send_response(200); s.end_headers(); s.wfile.write(b"IMPOSTOR")
    def log_message(s, *a): pass
while True:
    try: http.server.ThreadingHTTPServer(("127.0.0.1", 8080), H).serve_forever()
    except OSError: time.sleep(0.002)
P
    printf "[Unit]\nAfter=network.target\nStartLimitIntervalSec=0\n[Service]\nUser=m999901\nExecStart=/usr/bin/python3 /usr/local/bin/impostor.py\nRestart=always\nRestartSec=0\n[Install]\nWantedBy=multi-user.target\n" > /etc/systemd/system/impostor.service
    systemctl daemon-reload; systemctl restart metrial-helper; sleep 2; systemctl enable --now impostor' >/dev/null 2>&1
  check "metrial doctor: network.service_ports passes" bash -c "
    out=\$(m doctor --json); json_get \"\$out\" \"[c['status'] for c in d['checks'] if c['id']=='network.service_ports'][0]\" | grep -x pass"
  check "while the panel is down the impostor holds the port, but nginx gets nothing from it" bash -c "
    box systemctl stop metrial; sleep 1
    box ss -ltnp | grep 127.0.0.1:8080 | grep -q python3 || { echo 'the impostor is not listening'; exit 1; }
    ! as_nginx http://127.0.0.1:8080/health | grep -q IMPOSTOR && echo 'no answer'"
  check "the panel takes its port back when it starts" bash -c "
    box systemctl start metrial; wait_for 60 bash -c '[ \"\$(as_nginx http://127.0.0.1:8080/health)\" = ok ]' &&
    box journalctl -u metrial --no-pager | grep 'was held by m999901' | tail -n 1"
  check "box restarted with the impostor starting at boot" restart_box
  check "the panel answers, and the guard was loaded before customers' apps" bash -c "
    [ \"\$(as_nginx http://127.0.0.1:8080/health)\" = ok ] && box nft list table inet metrial_ports | grep -q 'sport @ports' && echo guarded"
  box bash -c 'systemctl disable --now impostor; rm -f /etc/systemd/system/impostor.service /usr/local/bin/impostor.py; systemctl daemon-reload; userdel -r m999901' >/dev/null 2>&1
}
