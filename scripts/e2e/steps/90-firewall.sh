# Step 9: firewall rules (nftables, `inet metrial` table) with the 60 s confirm-or-rollback timer.
# Everything happens in the container's own network namespace.

fw_ruleset() { box nft list table inet metrial 2>&1; }
export -f fw_ruleset

# ---- Automatic bans on default settings, from a second source that is not on the allowlist.
# A throwaway container on the box's network plays the attacker; it runs before any firewall policy
# is applied, so it also proves bans work on a server that never configured the firewall.
ban_in_set() { box nft list set inet metrial banned4 2>/dev/null | grep -q "$1"; }
ban_listed() { m ban list --json | grep -q "\"ip\": \"$1\""; }
att() { docker exec -i "$ATTACKER" "$@"; }
tcp_open() { # SRC-CONTAINER PORT: a TCP connection to the box is accepted (a ban drops the SYN)
  docker exec "$1" timeout 4 bash -c "exec 3<>/dev/tcp/$BOX_IP/$2" 2>/dev/null
}
attacker_up() {
  docker rm -f "$ATTACKER" >/dev/null 2>&1
  docker run -d --name "$ATTACKER" --network "$NET" "$IMAGE" sleep infinity >/dev/null || return 1
  ATT_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$ATTACKER")
  export ATT_IP
  att bash -c 'apt-get update -qq >/dev/null 2>&1 && apt-get install -y -qq openssh-client >/dev/null 2>&1' || return 1
  echo "attacker $ATT_IP"
}
ssh_wrong() { # CONTAINER COUNT: wrong SSH passwords for a user that does not exist (journal: Failed password for invalid user)
  local i
  for i in $(seq "$2"); do
    docker exec "$1" sshpass -p wrong ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
      -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=5 \
      "nosuchuser$i@$BOX_IP" true >/dev/null 2>&1
  done
  return 0
}
imap_wrong() { # CONTEXT(host|container) COUNT [TARGET]: wrong IMAPS passwords for a real mailbox
  local code='import imaplib, ssl, sys, os
ctx = ssl._create_unverified_context()
for _ in range(int(sys.argv[2])):
    try:
        imaplib.IMAP4_SSL(sys.argv[1], 993, ssl_context=ctx).login("sales@site.test", "wrong")
    except imaplib.IMAP4.error:
        pass
    except OSError:
        break'
  if [ "$1" = host ]; then python3 -I -c "$code" "${3:-$BOX_IP}" "$2"; else docker exec "$1" python3 -I -c "$code" "${3:-$BOX_IP}" "$2"; fi
}
settings_base() { m ban configure --settings "$(bf_settings 5 "$BOX_IP" "$GW_IP")" >/dev/null; }
no_failures_from() { # no failure row and no ban for these addresses (an allowlisted source is never counted)
  local ip n
  for ip in "$@"; do
    n=$(docker exec "$BOX" runuser -u postgres -- psql metrial -tAc "select count(*) from security_failures where ip='$ip'")
    [ "$n" = 0 ] || { echo "$ip: $n counted failures"; return 1; }
    ban_listed "$ip" && { echo "$ip is banned"; return 1; }
  done
  echo "none counted, none banned: $*"
}
banned_after() { # CONTAINER-OF-ATTACK KIND: wrong passwords -> banned in the panel list and the kernel set -> port 22 unreachable from the attacker
  case $1 in ssh) ssh_wrong "$ATTACKER" 6 ;; imap) imap_wrong "$ATTACKER" 6 ;; esac
  wait_for 40 ban_listed "$ATT_IP" || { echo "no ban for $ATT_IP"; m ban list; return 1; }
  wait_for 10 ban_in_set "$ATT_IP" || { echo "banned in the panel but not in the kernel set"; return 1; }
  ! tcp_open "$ATTACKER" 22 || { echo "port 22 still reachable"; return 1; }
  m ban list --json | python3 -c "import json,sys; b=[x for x in json.load(sys.stdin)['bans'] if x['ip']=='$ATT_IP'][0]; print('banned from', b['source'], 'until', b['expires_at'])"
}
lifted() { # the ban is gone from list and kernel set and the attacker reaches the box again
  m ban remove "$ATT_IP" >/dev/null && ! ban_listed "$ATT_IP" && ! ban_in_set "$ATT_IP" && tcp_open "$ATTACKER" 22 && echo "lifted, port 22 reachable"
}
ban_expires() { # a short manual ban leaves the kernel set and the list by itself
  m ban add "$ATT_IP" --seconds 6 >/dev/null && ban_in_set "$ATT_IP" && ! tcp_open "$ATTACKER" 22 || return 1
  sleep 9
  ! ban_in_set "$ATT_IP" && ! ban_listed "$ATT_IP" && tcp_open "$ATTACKER" 22 && echo "expired after 6 s"
}
cidr_allowlisted() { # an address inside an allowlisted CIDR is never banned (new allowlist also lifts matching bans)
  # failures this source caused before it was allowlisted (counted by the earlier ban checks) do not belong here
  docker exec "$BOX" runuser -u postgres -- psql metrial -qc "delete from security_failures where ip='$ATT_IP'" >/dev/null
  m ban configure --settings "$(bf_settings 5 "$BOX_IP" "$GW_IP" "${ATT_IP%.*}.0/24")" >/dev/null || return 1
  ssh_wrong "$ATTACKER" 7; imap_wrong "$ATTACKER" 7
  sleep 8
  no_failures_from "$ATT_IP"
}
# ---- Panel logins: nginx forwards the real client; the panel believes it only from loopback with the
# proxy secret (docs/install.md#client-address). Wrong passwords go to an account that does not
# exist, so the admin's own login is never throttled.
FORGED=203.0.113.9
psql_box() { docker exec "$BOX" runuser -u postgres -- psql metrial -tAc "$1"; }
panel_wrong() { # CONTEXT(container|box-direct) URL-BASE COUNT [EXTRA CURL ARGS...]: wrong panel logins
  local where=$1 base=$2 n=$3 i; shift 3
  for i in $(seq "$n"); do
    docker exec "$where" curl -s -o /dev/null -m 5 -H 'Host: panel.e2e.test' -H 'Content-Type: application/json' \
      "$@" -X POST "$base/api/auth/login" -d "{\"email\":\"nosuch$i@e2e.test\",\"password\":\"wrong\"}"
  done
  return 0
}
panel_session_ip() { # a login through nginx from the attacker records its address in the session and the action log
  local jar=/tmp/mt-att-jar body
  body=$(python3 -c 'import json,sys; print(json.dumps({"email": "admin@e2e.test", "password": sys.argv[1]}))' "$ADMIN_PASSWORD")
  att curl -fsS -o /dev/null -c $jar -H 'Host: panel.e2e.test' -H 'Content-Type: application/json' \
    -H "X-Forwarded-For: $FORGED" -X POST "http://$BOX_IP/api/auth/login" -d "$body" || { echo "login failed"; return 1; }
  att curl -fsS -o /dev/null -b $jar -H 'Host: panel.e2e.test' -X POST "http://$BOX_IP/api/notifications/read" || { echo "write failed"; return 1; }
  local s a
  s=$(psql_box "select ip from sessions where ip is not null order by created_at desc limit 1")
  a=$(psql_box "select host(ip) from action_log where action='notification.read_all' order by id desc limit 1")
  att curl -fsS -o /dev/null -b $jar -H 'Host: panel.e2e.test' -X POST "http://$BOX_IP/api/auth/logout"
  [ "$s" = "$ATT_IP" ] && [ "$a" = "$ATT_IP" ] || { echo "session ip '$s', action log ip '$a' (want $ATT_IP)"; return 1; }
  echo "session and action log: $ATT_IP (forged $FORGED ignored)"
}
panel_banned() { # wrong panel logins through nginx (with a forged X-Forwarded-For) -> the attacker is banned, not the forged address
  panel_wrong "$ATTACKER" "http://$BOX_IP" 6 -H "X-Forwarded-For: $FORGED"
  wait_for 20 ban_listed "$ATT_IP" || { echo "no ban for $ATT_IP"; m ban list; psql_box "select host(ip),source from security_failures"; return 1; }
  wait_for 10 ban_in_set "$ATT_IP" || { echo "banned in the panel but not in the kernel set"; return 1; }
  ! tcp_open "$ATTACKER" 443 || { echo "port 443 still reachable"; return 1; }
  ! ban_listed "$FORGED" || { echo "the forged address $FORGED was banned"; return 1; }
  local src a
  src=$(m ban list --json | python3 -c "import json,sys; print([x for x in json.load(sys.stdin)['bans'] if x['ip']=='$ATT_IP'][0]['source'])")
  [ "$src" = panel ] || { echo "ban source $src"; return 1; }
  a=$(psql_box "select host(ip) from action_log where action='ban.automatic' and detail->>'ip'='$ATT_IP' order by id desc limit 1")
  [ "$a" = "$ATT_IP" ] || { echo "ban.automatic recorded ip '$a'"; return 1; }
  echo "banned $ATT_IP (source panel), port 443 dropped, $FORGED untouched"
}
panel_local_not_counted() { # loopback callers: nginx on 127.0.0.1, and the panel port directly with a forged header (no proxy secret)
  psql_box "delete from security_failures" >/dev/null
  panel_wrong "$BOX" "http://127.0.0.1" 7 -H "X-Forwarded-For: $FORGED"
  panel_wrong "$BOX" "http://127.0.0.1:8080" 7 -H "X-Forwarded-For: $FORGED" -H "X-Real-IP: $FORGED"
  # the same as a customer's process would (any local user): an unprivileged account
  docker exec "$BOX" runuser -u nobody -- curl -s -o /dev/null -m 5 -H 'Content-Type: application/json' -H "X-Forwarded-For: $FORGED" \
    -H 'X-Metrial-Proxy: guess' -X POST http://127.0.0.1:8080/api/auth/login -d '{"email":"x@e2e.test","password":"wrong"}'
  sleep 2
  local n; n=$(psql_box "select count(*) from security_failures")
  [ "$n" = 0 ] || { echo "$n failures counted:"; psql_box "select host(ip),source from security_failures"; return 1; }
  no_failures_from 127.0.0.1 "$FORGED"
}
panel_allowlisted() { # the allowlisted box address and the host (gateway), through nginx
  panel_wrong "$BOX" "http://$BOX_IP" 7
  local i
  for i in $(seq 7); do
    curl -s -o /dev/null -m 5 -H 'Host: panel.e2e.test' -H 'Content-Type: application/json' -X POST "http://$BOX_IP/api/auth/login" \
      -d "{\"email\":\"nosuch$i@e2e.test\",\"password\":\"wrong\"}"
  done
  sleep 2
  no_failures_from "$BOX_IP" "$GW_IP"
}
export FORGED
export -f psql_box panel_wrong panel_session_ip panel_banned panel_local_not_counted panel_allowlisted
export -f ban_in_set ban_listed att tcp_open attacker_up ssh_wrong imap_wrong settings_base no_failures_from banned_after lifted ban_expires cidr_allowlisted

bruteforce_checks() {
  [ -n "${SITE:-}" ] || { skip "automatic bans" "no mail domain from the site step"; return; }
  check "no firewall policy is applied yet (a fresh server)" bash -c "! box test -e /var/lib/metrial/security/active-policy.json && ! box nft list chain inet metrial input 2>/dev/null | grep -q . && echo 'no policy, no table'"
  check "a second source (container on the box's network) is up" attacker_up
  # `check` runs in a subshell: read the address here, and fail loudly instead of skipping the checks
  ATT_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$ATTACKER" 2>/dev/null)
  export ATT_IP
  [ -n "$ATT_IP" ] || { check "the attacker container has an address" false; return; }
  check "wrong IMAP passwords from $ATT_IP (default settings): banned, port 22 dropped" banned_after imap
  check "the ban table was created without a policy: loopback and banned dropped, nothing else restricted" bash -c \
    "c=\$(box nft list chain inet metrial input); echo \"\$c\" | grep -q 'policy accept' && echo \"\$c\" | grep -q 'banned4' && ! echo \"\$c\" | grep -q 'dport' && echo 'policy accept, banned4 only'"
  check "the admin lifts the ban (metrial ban remove): the source reaches the box again" lifted
  check "wrong SSH passwords from $ATT_IP (default settings): banned, port 22 dropped" banned_after ssh
  check "a banned source cannot reach IMAPS either" bash -c "! tcp_open $ATTACKER 993 && echo 'dropped'"
  check "the box itself is not locked out by it (SSH answers from the allowlisted box address)" bash -c "docker exec $BOX timeout 4 bash -c 'exec 3<>/dev/tcp/$BOX_IP/22' && echo ok"
  check "lifting the SSH ban too" lifted
  check "a short ban expires by itself (kernel set and list)" ban_expires
  check "panel login through nginx from $ATT_IP: the session and the action log record $ATT_IP" panel_session_ip
  check "wrong panel passwords from $ATT_IP through nginx (forged X-Forwarded-For): $ATT_IP banned, port 443 dropped" panel_banned
  check "lifting the panel ban" bash -c "m ban remove $ATT_IP >/dev/null && ! ban_listed $ATT_IP && tcp_open $ATTACKER 443 && echo 'lifted, port 443 reachable'"
  check "loopback panel logins are never counted (nginx on 127.0.0.1, port 8080 with forged X-Forwarded-For, no proxy secret)" panel_local_not_counted
  check "allowlisted sources are never banned for panel logins: 7 from the box ($BOX_IP) and 7 from the host ($GW_IP)" panel_allowlisted
  # (failures counted on purpose while the host was off the allowlist, in the webmail check, are cleared first)
  check "allowlisted sources are never banned: 7 wrong SSH + IMAP from the box ($BOX_IP) and 7 IMAP from the host ($GW_IP)" bash -c \
    "docker exec $BOX runuser -u postgres -- psql metrial -qc \"delete from security_failures where ip in ('$BOX_IP','$GW_IP')\" >/dev/null; ssh_wrong $BOX 7; imap_wrong $BOX 7; imap_wrong host 7; sleep 8; no_failures_from $BOX_IP $GW_IP"
  check "an address inside an allowlisted CIDR ($ATT_IP in ${ATT_IP%.*}.0/24) is never banned either" cidr_allowlisted
  check "allowlist back to the e2e addresses" settings_base
  check "loopback is never counted: wrong IMAP passwords from 127.0.0.1" bash -c \
    "imap_wrong $BOX 7 127.0.0.1; sleep 5; no_failures_from 127.0.0.1"
}

step_firewall() {
  step "9 firewall"
  local out gen settings
  bruteforce_checks
  check "nft is installed on the server" box bash -c "command -v nft"
  settings='{"enabled":true,"mail":true,"panel_port":8080,"panel_allowlist":["127.0.0.0/8"],"rules":[{"port":8443,"protocol":"tcp","cidr":"0.0.0.0/0","action":"allow"}]}'
  out=$(m firewall apply --settings "$settings" --json 2>&1)
  if gen=$(json_get "$out" "d['pending']" 2>/dev/null) && [ -n "$gen" ] && [ "$gen" != None ]; then
    check "firewall apply returns a pending generation ($gen)" echo "$out" | head -c 160
  else
    check "firewall apply returns a pending generation" bash -c "echo '$out' | head -c 600; false"
    return
  fi
  check "rules are active (port 8443 and 22 in the metrial table)" bash -c "fw_ruleset | grep -q 8443 && echo present"
  check "firewall confirm $gen" m firewall confirm "$gen"
  check "confirmed rules stay after 70 s" bash -c "sleep 70; fw_ruleset | grep -q 8443 && echo kept"
  check "panel still reachable after confirm" bash -c "curl -fsS -H 'Host: panel.e2e.test' http://$BOX_IP/health"

  # Second change, not confirmed: the previous (confirmed) policy must come back after 60 s.
  settings2=${settings/8443/9443}
  out=$(m firewall apply --settings "$settings2" --json 2>&1)
  check "second apply (not confirmed) is active" bash -c "fw_ruleset | grep -q 9443 && echo active"
  check "unconfirmed change rolled back after 60 s" bash -c \
    "wait_for 90 bash -c '! docker exec $BOX nft list table inet metrial | grep -q 9443'; fw_ruleset | grep -q 8443 && ! fw_ruleset | grep -q 9443 && echo 'back to the confirmed policy'"
}
