# Step 6b: sites behind Cloudflare. There is no real Cloudflare here: the test-only
# METRIAL_CLOUDFLARE_TEST_RANGES makes the box's own network address (and the DNS container's)
# count as a Cloudflare edge, for nginx's realip (the helper renders the file) and for the
# panel's "behind Cloudflare" detection. Requests from 127.0.0.1 stay "not Cloudflare".

CF_REALIP=/etc/nginx/conf.d/metrial-realip.conf
CF_BAD=/root/e2e-cfbad
CF_PORT=18089

cf_hosts() { # NAME... : drop these names from the box's /etc/hosts (a bind mount: no sed -i)
  local pat
  pat=$(printf ' %s$|' "$@"); pat=${pat%|}
  boxsh "grep -vE '${pat//./\\.}' /etc/hosts > /tmp/hosts.e2e; cat /tmp/hosts.e2e > /etc/hosts; rm -f /tmp/hosts.e2e"
}

cf_env() { # VALUE|"": set or drop the test ranges in metrial.env, restart panel + helper
  boxsh "sed -i '/^METRIAL_CLOUDFLARE_TEST_RANGES=/d' /etc/metrial/metrial.env
    [ -z '$1' ] || echo 'METRIAL_CLOUDFLARE_TEST_RANGES=\"$1\"' >> /etc/metrial/metrial.env
    systemctl restart metrial-helper metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
  # The panel re-applies at startup; once more in case it raced the helper's restart.
  m cloudflare apply >/dev/null 2>&1
}

cf_refresh_with() { # V4FILE V6FILE: `metrial cloudflare refresh` against lists served in the box
  docker exec -i -e METRIAL_CLOUDFLARE_IPS_V4_URL="http://127.0.0.1:$CF_PORT/$1" \
    -e METRIAL_CLOUDFLARE_IPS_V6_URL="http://127.0.0.1:$CF_PORT/$2" "$BOX" metrial cloudflare refresh 2>&1
}

cf_refused() { # V4FILE V6FILE NEEDLE: refresh fails with NEEDLE and the file stays the same
  local before after out
  before=$(box sha256sum "$CF_REALIP")
  if out=$(cf_refresh_with "$1" "$2"); then
    echo "accepted: $out"
    return 1
  fi
  after=$(box sha256sum "$CF_REALIP")
  [ "$before" = "$after" ] || { echo "file changed"; return 1; }
  echo "$out" | grep -q "$3" || { echo "unexpected: $out"; return 1; }
  m cloudflare show --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["source"]=="shipped" and d["refresh_error"], d' || return 1
  echo "$out" | tail -n1
}

cf_php_ip() { # ADDRESS [HEADER]: REMOTE_ADDR PHP sees for a request to the site via ADDRESS:443
  box curl -sk --max-time 10 --resolve "$SITE:443:$1" ${2:+-H "CF-Connecting-IP: $2"} "https://$SITE/cfip.php"
}

cf_helper_refuses() { # V4 V6: the helper itself refuses these ranges from the panel's user
  local out
  out=$(box runuser -u metrial -- python3 -I /opt/privsep_probe.py /run/metrial/helper.sock \
    '{"cloudflare":{"apply":{"ranges":{"v4":["'"$1"'"],"v6":["'"$2"'"]}}}}')
  echo "$out" | grep -q '"kind":"refused"' || { echo "not refused: $out"; return 1; }
  echo "$out" | head -c 160
}

export CF_REALIP CF_PORT
export -f cf_refresh_with cf_refused cf_php_ip cf_helper_refuses

step_cloudflare() {
  step "6b cloudflare"
  [ -n "$SUB_ID" ] || { skip "cloudflare" "no subscription from step 1"; return; }
  check "real-IP file written at startup: Cloudflare ranges, CF-Connecting-IP, nginx -t" bash -c \
    "box grep -qx 'set_real_ip_from 173.245.48.0/20;' $CF_REALIP && box grep -qx 'set_real_ip_from 2400:cb00::/32;' $CF_REALIP \
     && box grep -qx 'real_ip_header CF-Connecting-IP;' $CF_REALIP && ! box grep -q 'real_ip_recursive\|test only' $CF_REALIP \
     && echo \"\$(box grep -c set_real_ip_from $CF_REALIP) ranges\" && box nginx -t 2>&1 | tail -n1"
  check "cloudflare show: on, shipped list" bash -c \
    "m cloudflare show --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"enabled\"] and d[\"source\"]==\"shipped\" and len(d[\"ranges_v4\"])>=10, d; print(len(d[\"ranges_v4\"]), \"v4,\", len(d[\"ranges_v6\"]), \"v6\")'"

  # Bad lists served from inside the box (no internet needed).
  boxsh "mkdir -p $CF_BAD && cd $CF_BAD && printf '173.245.48.0/20\n10.0.0.0/8\n' > private && printf '0.0.0.0/0\n' > wide \
    && printf '173.245.48.1/20\n' > hostbits && printf '173.245.48.0/20;\n' > inject && printf '2400:cb00::/32\n' > v6 \
    && printf '173.245.48.0/20\n103.21.244.0/22\n' > good4 && (nohup python3 -m http.server $CF_PORT --bind 127.0.0.1 >/dev/null 2>&1 &)"
  wait_for 10 box curl -fsS "http://127.0.0.1:$CF_PORT/v6" >/dev/null
  check "refresh refuses a list with a private range (previous list kept)" cf_refused private v6 "not a public range"
  check "refresh refuses 0.0.0.0/0" cf_refused wide v6 "prefix shorter"
  check "refresh refuses a non-canonical range" cf_refused hostbits v6 "host bits"
  check "refresh refuses config syntax in an entry" cf_refused inject v6 "173.245.48.0/20;"
  docker cp "$E2E/privsep_probe.py" "$BOX:/opt/privsep_probe.py" >/dev/null && box chmod 644 /opt/privsep_probe.py
  check "helper refuses 127.0.0.0/8 from the panel user" cf_helper_refuses 127.0.0.0/8 2400:cb00::/32
  check "helper refuses ::/0 from the panel user" cf_helper_refuses 173.245.48.0/20 ::/0
  check "refresh accepts a valid list and rewrites the file" bash -c \
    "cf_refresh_with good4 v6 | tail -n1 && [ \$(box grep -c set_real_ip_from $CF_REALIP) = 3 ] && m cloudflare show --json | grep -q '\"source\": *\"fetched\"'"
  check "action log has cloudflare.refresh (failed and ok)" bash -c \
    "m action list --action 'cloudflare.*' --json | python3 -c 'import json,sys; d=json.load(sys.stdin); r=[e[\"result\"] for e in (d[\"items\"] if isinstance(d,dict) else d) if e[\"action\"]==\"cloudflare.refresh\"]; assert \"ok\" in r and \"error\" in r, r; print(r)'"
  check "cloudflare set --enabled off removes the file, on writes it again" bash -c \
    "m cloudflare set --enabled off >/dev/null && ! box test -e $CF_REALIP && m cloudflare set --enabled on >/dev/null && box test -s $CF_REALIP && echo toggled"

  # Visitor IP: the box's network address plays Cloudflare.
  local dns_ip
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$DNS" 2>/dev/null)
  cf_env "$BOX_IP/32${dns_ip:+ $dns_ip/32}"
  check "test range is in the file (test only)" bash -c "box grep '# test only' $CF_REALIP"
  boxsh "echo '<?php echo \$_SERVER[\"REMOTE_ADDR\"];' > /root/e2e-files/cfip.php"
  check "upload cfip.php" api_upload "$SUB_ID" httpdocs/cfip.php /root/e2e-files/cfip.php
  check "PHP REMOTE_ADDR is CF-Connecting-IP from a Cloudflare peer" bash -c \
    "out=\$(cf_php_ip $BOX_IP 198.51.100.77); [ \"\$out\" = 198.51.100.77 ] && echo \$out || { echo \"got: \$out\"; false; }"
  check "CF-Connecting-IP from a non-Cloudflare peer is ignored" bash -c \
    "out=\$(cf_php_ip 127.0.0.1 198.51.100.78); [ \"\$out\" = 127.0.0.1 ] && echo \$out || { echo \"got: \$out\"; false; }"
  check "site access log shows the visitor, not the edge" bash -c \
    "box grep -rh '^198.51.100.77 .*cfip.php' /var/www/vhosts/$SITE/logs/ /var/log/nginx/ 2>/dev/null | tail -n1 | cut -c1-100 | grep . \
     && ! box grep -rqh '^$BOX_IP .*cfip.php' /var/www/vhosts/$SITE/logs/ 2>/dev/null"

  # Behind Cloudflare: detection, reachability probe, order through the probe.
  cf_hosts "$SITE" "www.$SITE"
  boxsh "echo '$BOX_IP $SITE' >> /etc/hosts; echo '$BOX_IP www.$SITE' >> /etc/hosts"
  check "domain dns: $SITE is behind Cloudflare" bash -c \
    "m domain dns $SITE --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"behind_cloudflare\"] and d[\"status\"]==\"cloudflare\", d; print(d[\"status\"])' \
     && m domain show $SITE --json | grep -q '\"behind_cloudflare\": *true'"
  check "ssl probe: test file served through $SITE and www.$SITE" bash -c \
    "m ssl probe $SITE --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"reachable\"] and len(d[\"checks\"])==2 and all(c[\"ok\"] for c in d[\"checks\"]), d; print([c[\"name\"] for c in d[\"checks\"]])' \
     && box grep -rhE 'acme-challenge/metrial-probe-[0-9a-f]+ HTTP/1.1. 200' /var/www/vhosts/$SITE/logs/ /var/log/nginx/ 2>/dev/null | tail -n1 | cut -c1-120"
  check "probe file removed afterwards" bash -c \
    "n=\$(box sh -c 'ls /var/lib/metrial/tls/challenges/ 2>/dev/null | grep -c metrial-probe-'); [ \"\$n\" = 0 ] && echo 'no probe left'"
  check "ssl issue behind Cloudflare runs the probe first and succeeds" bash -c \
    "m ssl issue $SITE >/dev/null && m action list --action ssl.issue --json | grep -q '\"probe\": *\"ok\"' && echo 'probe ok, issued'"
  # www now answers on a host without a web server: the probe stops the order with a reason.
  cf_hosts "www.$SITE"
  [ -n "$dns_ip" ] && boxsh "echo '$dns_ip www.$SITE' >> /etc/hosts"
  check "unreachable www: probe explains, issue refused before Let's Encrypt" bash -c \
    "out=\$(m ssl probe $SITE 2>&1); rc=\$?; [ \$rc != 0 ] && echo \"\$out\" | grep -q 'NOT reachable' && echo \"\$out\" | grep -q 'unreachable' \
     && ! err=\$(m ssl issue $SITE 2>&1) && echo \"\$err\" | grep -q \"Let's Encrypt cannot reach\" && echo \"\$err\" | tail -n1 | cut -c1-160"
  check "ssl.probe is in the action log" bash -c "m action list --action ssl.probe --json | grep -q '\"reachable\": *false' && echo logged"

  # Back to normal for the next steps.
  cf_hosts "$SITE" "www.$SITE"
  boxsh "pkill -f 'http.server $CF_PORT' || true; rm -rf $CF_BAD /root/e2e-files/cfip.php"
  cf_env ""
  m domain dns "$SITE" >/dev/null 2>&1
  check "test range gone after restart (helper re-applies at startup)" bash -c "! box grep -q '# test only' $CF_REALIP && echo clean"
  check "doctor: real-IP file matches" bash -c "m doctor | grep 'nginx.cloudflare_realip'"
}
