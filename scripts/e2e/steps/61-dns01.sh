# Step 6b: manual DNS-01 (wildcard) against Pebble with a name server list whose IPv6 entry is
# unreachable from the box (the e2e network has no IPv6 route): the panel must check the TXT
# records over IPv4 only and finish the order. Needs Pebble from the tls step.

step_dns01() {
  step "6b dns01 (wildcard, IPv6 unreachable)"
  if ! docker inspect "$PEBBLE" >/dev/null 2>&1 || ! box grep -q '^METRIAL_ACME_DIRECTORY_URL=' /etc/metrial/metrial.env; then
    skip "DNS-01" "Pebble is not running (run the tls group first)"
    return
  fi
  local dom=wild-dns.test dns_ip out name v
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$DNS")
  boxsh "sed -i '/^METRIAL_ACME_DNS_SERVERS=/d' /etc/metrial/metrial.env
echo 'METRIAL_ACME_DNS_SERVERS=\"[2001:db8::53]:8053,$dns_ip:8053\"' >> /etc/metrial/metrial.env
systemctl restart metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
  sleep 3 # the privileged helper restarts with the panel
  # Created after the restart: the helper's mount namespace then sees the SFTP bind mount go away
  # on removal (the e2e container's root mount is not shared).
  m subscription create "$dom" --plan e2e >/dev/null 2>&1
  check "box has no global IPv6 route (IPv4-only host)" bash -c \
    "[ -z \"\$(box ip -6 route show default 2>/dev/null)\" ] && echo 'no default IPv6 route'"
  out=$(m ssl issue "$dom" --wildcard --json 2>&1)
  check "ssl issue $dom --wildcard (manual) returns the TXT records" bash -c \
    "printf '%s' '$out' | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"status\"]==\"pending\" and d[\"records\"]; print(len(d[\"records\"]), \"records\")'"
  printf '%s' "$out" | python3 -c 'import json,sys; [print(r["name"], r["value"]) for r in json.load(sys.stdin).get("records", [])]' 2>/dev/null |
    while read -r name v; do
      box curl -fsS -X POST -d "{\"host\":\"$name.\",\"value\":\"$v\"}" "http://$dns_ip:8055/set-txt" >/dev/null
    done
  check "ssl verify $dom: TXT seen over IPv4, the IPv6 name server skipped, certificate issued" bash -c \
    "m ssl verify $dom | tee /dev/stderr | grep -qi 'expires' && m ssl list | grep '$dom'"
  check "the wildcard certificate is served for $dom" bash -c "san_is $dom 'DNS:*.$dom,DNS:$dom' || san_is $dom 'DNS:$dom,DNS:*.$dom'"
  box curl -fsS -X POST -d "{\"host\":\"_acme-challenge.$dom.\"}" "http://$dns_ip:8055/clear-txt" >/dev/null 2>&1
  check "subscription $dom removed again" bash -c "m subscription remove $dom --yes >/dev/null && ! box test -e /etc/nginx/metrial.d/$dom.conf && echo removed"
  boxsh "sed -i '/^METRIAL_ACME_DNS_SERVERS=/d' /etc/metrial/metrial.env; systemctl restart metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
}
