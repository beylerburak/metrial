# Step 6: TLS from a Pebble ACME test server (never a real CA). A challtestsrv container answers
# DNS for every name with the box's address, so Pebble's HTTP-01 validation reaches nginx.

PEBBLE_DIR=$CACHE/pebble-$PREFIX

start_pebble() {
  mkdir -p "$PEBBLE_DIR"
  cat > "$PEBBLE_DIR/pebble.json" <<'JSON'
{"pebble":{"listenAddress":"0.0.0.0:14000","managementListenAddress":"0.0.0.0:15000","certificate":"test/certs/localhost/cert.pem","privateKey":"test/certs/localhost/key.pem","httpPort":80,"tlsPort":443,"ocspResponderURL":"","externalAccountBindingRequired":false}}
JSON
  docker rm -f "$DNS" "$PEBBLE" >/dev/null 2>&1
  docker run -d --name $DNS --network "$NET" ghcr.io/letsencrypt/pebble-challtestsrv:latest >/dev/null || return 1
  local dns_ip
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' $DNS)
  wait_for 20 docker exec "$BOX" curl -fsS -X POST -d "{\"ip\":\"$BOX_IP\"}" "http://$dns_ip:8055/set-default-ipv4" >/dev/null || return 1
  docker exec "$BOX" curl -fsS -X POST -d '{"ip":""}' "http://$dns_ip:8055/set-default-ipv6" >/dev/null || return 1
  # The network alias `pebble` matches the SAN of Pebble's own certificate.
  docker run -d --name $PEBBLE --network "$NET" --network-alias pebble \
    -e PEBBLE_VA_NOSLEEP=1 -e PEBBLE_VA_ALWAYS_VALID=0 \
    -v "$PEBBLE_DIR/pebble.json:/test/custom.json:ro" \
    ghcr.io/letsencrypt/pebble:latest -config /test/custom.json -dnsserver "$dns_ip:8053" >/dev/null || return 1
  wait_for 20 docker cp $PEBBLE:/test/certs/pebble.minica.pem "$PEBBLE_DIR/pebble.minica.pem" || return 1
  docker cp "$PEBBLE_DIR/pebble.minica.pem" "$BOX:/root/pebble.minica.pem"
  # The helper (ProtectHome) reads the trust anchor, so it lives under /etc like a real one would.
  docker exec "$BOX" install -m 644 /root/pebble.minica.pem /etc/metrial/pebble.minica.pem
  wait_for 20 docker exec "$BOX" curl -fsS --cacert /root/pebble.minica.pem https://pebble:14000/dir >/dev/null || return 1
  # Pebble's issuing root (its CA changes on every start) for verifying the site from outside.
  docker exec "$BOX" curl -fsS --cacert /root/pebble.minica.pem https://pebble:15000/roots/0 > "$PEBBLE_DIR/root.pem"
}

acme_env() { # the panel orders from Pebble; the reachability probe may fetch this network's addresses
  local subnet
  subnet=$(docker network inspect -f '{{(index .IPAM.Config 0).Subnet}}' "$NET") || return 1
  boxsh "grep -q '^METRIAL_ACME_DIRECTORY_URL=' /etc/metrial/metrial.env && exit 0; cat >> /etc/metrial/metrial.env <<ENVEOF

# e2e: private ACME server
METRIAL_ACME_DIRECTORY_URL=\"https://pebble:14000/dir\"
METRIAL_ACME_CA_ROOT=\"/etc/metrial/pebble.minica.pem\"
METRIAL_PROBE_TEST_RANGES=\"$subnet\"
ENVEOF
systemctl restart metrial-helper metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health
}
acme_pebble() { # Pebble running and the panel pointed at it, whichever group comes first
  if [ -z "$(docker ps -q -f "name=^$PEBBLE\$")" ]; then start_pebble || return 1; fi
  acme_env
}
tls_site_hosts() { # the order names www.<domain> only when it resolves for the panel (like a real DNS record)
  boxsh "for n in $SITE www.$SITE; do grep -q \" \$n\\\$\" /etc/hosts || echo \"$BOX_IP \$n\" >> /etc/hosts; done"
}

tls_web() { # PATH [curl args]: https request to the site through nginx, verified with Pebble's root
  local path=$1; shift
  curl -sS --max-time 10 --cacert "$PEBBLE_DIR/root.pem" --resolve "$SITE:443:$BOX_IP" "$@" "https://$SITE$path"
}
export PEBBLE_DIR
export -f tls_web

step_tls() {
  step "6 tls (pebble)"
  [ -n "$SUB_ID" ] || { skip "tls" "no subscription from step 1"; return; }
  local err
  if ! err=$(start_pebble 2>&1); then
    skip "TLS against Pebble" "could not start Pebble: $err"
    return
  fi
  check "Pebble and its DNS answer ($PEBBLE, $DNS)" echo "directory https://pebble:14000/dir"
  tls_site_hosts
  # A real server's rule first: the probe opens no connection to a private address.
  check "ssl probe does not fetch a name with a private address" bash -c \
    "out=\$(m ssl probe $SITE 2>&1) && { echo \"\$out\"; exit 1; }; echo \"\$out\" | grep 'does not resolve to a public address' | tail -n1"
  acme_env
  check "ssl issue $SITE (ACME HTTP-01 against Pebble)" bash -c "m ssl issue $SITE >/dev/null && m ssl list"
  check "ssl list shows the certificate" bash -c "m ssl list | grep -q '$SITE' && m domain show $SITE | grep '^ssl'"
  check "force-https and HSTS can be switched on" bash -c "m ssl set $SITE --force-https on --hsts on >/dev/null && box nginx -t 2>&1 | tail -n1"
  check "https://$SITE serves the site with the Pebble CA (verify ok)" bash -c \
    "tls_web / | grep -q 'hello e2e' && echo | openssl s_client -connect $BOX_IP:443 -servername $SITE -CAfile $PEBBLE_DIR/root.pem 2>&1 | grep -m1 'Verify return code'"
  check "certificate covers $SITE and www.$SITE" bash -c \
    "echo | openssl s_client -connect $BOX_IP:443 -servername $SITE 2>/dev/null | openssl x509 -noout -ext subjectAltName | tr -d '\n' | grep -q 'DNS:$SITE' && tls_web / -o /dev/null -w 'www ok\n' && curl -sS --cacert $PEBBLE_DIR/root.pem --resolve www.$SITE:443:$BOX_IP -o /dev/null -w 'www.$SITE HTTP %{http_code}\n' https://www.$SITE/"
  check "HSTS header is sent" bash -c "tls_web / -I | grep -i strict-transport-security"
  check "http:// redirects to https" bash -c "code=\$(web / -o /dev/null -w '%{http_code}'); case \$code in 301|302|307|308) echo \"HTTP \$code\" ;; *) echo \"HTTP \$code\"; false ;; esac"
  check "ssl renew runs cleanly" bash -c "m ssl renew"
  tls_always_https
  tls_www
  tls_webmail
}

# Cloudflare "Always Use HTTPS" in front: every plain-HTTP request, the ACME challenge included, is
# redirected to https:// (a server-level return in the port-80 block stands in for the edge rule).
# Let's Encrypt (and Pebble) follow the redirect to 443, so the HTTPS block must serve the file.
# A name Pebble never validated (it reuses valid authorizations), with a temporary self-signed
# certificate so it has an HTTPS block (the origin behind Cloudflare has one too).
AH_DOM=ahttps.test

always_https_on() {
  boxsh "f=/etc/nginx/metrial.d/$AH_DOM.conf; grep -q 'e2e-always-https' \$f || sed -i '0,/    listen \[::\]:80;/s//    listen [::]:80;\n    return 301 https:\/\/\$host\$request_uri; # e2e-always-https/' \$f; nginx -t 2>&1 | tail -n1 && nginx -s reload"
}

tls_always_https_issue() {
  local log=/var/log/metrial/sites/$AH_DOM/access.log code
  m subscription create "$AH_DOM" --plan e2e >/dev/null || return 1
  # The probe resolves the name like Let's Encrypt would (here: the box's own resolver).
  boxsh "grep -q ' $AH_DOM\$' /etc/hosts || echo '$BOX_IP $AH_DOM' >> /etc/hosts"
  m ssl self-signed "$AH_DOM" >/dev/null || return 1
  always_https_on >/dev/null || return 1
  sleep 1
  code=$(curl -sS -o /dev/null -w '%{http_code}' --resolve "$AH_DOM:80:$BOX_IP" "http://$AH_DOM/.well-known/acme-challenge/x")
  [ "$code" = 301 ] || { echo "the challenge path is not redirected (HTTP $code)"; return 1; }
  m ssl probe "$AH_DOM" --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["reachable"] and all(c["ok"] and any(r.startswith("https://") for r in c["redirects"]) for c in d["checks"]), d' || return 1
  box bash -c ": > $log"
  m ssl issue "$AH_DOM" >/dev/null || return 1
  m ssl list | grep "$AH_DOM" | grep -qi pebble || { echo "not issued by Pebble"; m ssl list | grep "$AH_DOM"; return 1; }
  # Pebble's validation hit the redirect on 80 and fetched the file on 443.
  box bash -c "grep -v metrial-probe $log | grep -qE 'GET /\.well-known/acme-challenge/[A-Za-z0-9_-]+ HTTP/[0-9.]+. 301'" \
    || { echo "no redirected challenge request in the access log"; box tail -n 20 "$log"; return 1; }
  box bash -c "grep -v metrial-probe $log | grep -qE 'GET /\.well-known/acme-challenge/[A-Za-z0-9_-]+ HTTP/[0-9.]+. 200'" \
    || { echo "no challenge served on 443"; box tail -n 20 "$log"; return 1; }
  echo "issued through the HTTPS redirect (301 on 80, 200 on 443)"
}

tls_always_https() {
  check "Always Use HTTPS in front (challenge redirected to https): ssl probe reachable, ssl issue succeeds with Pebble" tls_always_https_issue
  m subscription remove "$AH_DOM" --yes >/dev/null 2>&1
  boxsh "grep -v ' $AH_DOM\$' /etc/hosts > /tmp/hosts.ah; cat /tmp/hosts.ah > /etc/hosts; rm -f /tmp/hosts.ah"
}
export -f always_https_on tls_always_https_issue
export AH_DOM

san_is() { # NAME SAN: the certificate served for NAME lists exactly SAN (retried: reload)
  local got="" i
  for i in 1 2 3 4 5 6 7 8 9 10; do
    got=$(echo | openssl s_client -connect "$BOX_IP:443" -servername "$1" 2>/dev/null | openssl x509 -noout -ext subjectAltName 2>/dev/null | tr -d ' \n' | sed 's/:critical/:/')
    [ "$got" = "X509v3SubjectAlternativeName:$2" ] && { echo "SAN $2"; return 0; }
    sleep 1
  done
  echo "SAN of $1: ${got:-none}"
  return 1
}
export -f san_is

# www.<name> only for registrable domains, and only in orders when it resolves.
tls_www() {
  local sub=app.wwwcheck.test apex=nowww.test
  m subscription create "$sub" --plan e2e >/dev/null 2>&1
  m subscription create "$apex" --plan e2e >/dev/null 2>&1
  check "subdomain-like main domain $sub: vhost without www" bash -c \
    "box grep -q 'server_name $sub;' /etc/nginx/metrial.d/$sub.conf && ! box grep -q 'www.$sub' /etc/nginx/metrial.d/$sub.conf && m domain show $sub | grep -E '^www +off'"
  check "apex $SITE keeps www in its vhost" bash -c \
    "box grep -q 'server_name $SITE www.$SITE;' /etc/nginx/metrial.d/$SITE.conf && m domain show $SITE | grep -E '^www +on'"
  check "ssl issue $sub: certificate names only $sub (no www order)" bash -c \
    "m ssl issue $sub >/dev/null && m ssl list | grep -q '$sub' && san_is $sub DNS:$sub"
  check "apex $apex with www but no DNS for www.$apex: issued without www, logged" bash -c \
    "m ssl issue $apex >/dev/null && m action list --action ssl.issue --json | grep -q 'www.$apex has no DNS record' \
     && san_is $apex DNS:$apex"
  check "$apex: HTTP still answers www (next order), HTTPS names only $apex" bash -c \
    "[ \$(box grep -c 'server_name $apex www.$apex;' /etc/nginx/metrial.d/$apex.conf) = 1 ] && box grep -q 'server_name $apex;' /etc/nginx/metrial.d/$apex.conf && box nginx -t 2>&1 | tail -n1"
  check "domain set $apex --www off: vhost without www, logged" bash -c \
    "m domain set $apex --www off >/dev/null && ! box grep -q 'www.$apex' /etc/nginx/metrial.d/$apex.conf && m action list --action domain.update --json | grep -q '\"www\": *false' && echo 'www off'"
  check "domain set $sub --www on: vhost answers www.$sub on HTTP" bash -c \
    "m domain set $sub --www on >/dev/null && box grep -q 'server_name $sub www.$sub;' /etc/nginx/metrial.d/$sub.conf && curl -sS -o /dev/null -w '%{http_code}\n' -H 'Host: www.$sub' http://$BOX_IP/ | grep -qE '^(200|308)$' && echo 'www.$sub served'"
  # www.$sub resolves for the panel (so it is ordered) but Pebble's DNS sends it nowhere.
  local dns_ip
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$DNS")
  boxsh "echo '$BOX_IP www.$sub' >> /etc/hosts; curl -fsS -X POST -d '{\"host\":\"www.$sub.\",\"addresses\":[\"127.0.0.1\"]}' http://$dns_ip:8055/add-a"
  check "a failed order names the failing host and its reason" bash -c \
    "if err=\$(m ssl issue $sub 2>&1); then echo \"issued: \$err\"; false; else echo \"\$err\" | grep -q 'could not validate www.$sub' && echo \"\$err\" | tail -n1 | cut -c1-220; fi"
  boxsh "curl -fsS -X POST -d '{\"host\":\"www.$sub.\"}' http://$dns_ip:8055/clear-a"
  m subscription remove "$sub" --yes >/dev/null 2>&1
  m subscription remove "$apex" --yes >/dev/null 2>&1
  boxsh "grep -v ' www.$sub\$' /etc/hosts > /tmp/hosts.www; cat /tmp/hosts.www > /etc/hosts; rm -f /tmp/hosts.www"
}

# --- Uploaded PEM bundles and webmail.<domain> certificates ---

# A private CA (root + intermediate) in the box for "uploaded" certificates: /root/e2e-ca.
e2e_ca() {
  boxsh 'set -e; D=/root/e2e-ca; [ -f $D/mid.pem ] && exit 0; mkdir -p $D; cd $D
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout root.key -out root.pem -days 30 -subj "/CN=e2e Root" \
  -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign 2>/dev/null
openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout mid.key -out mid.csr -subj "/CN=e2e Intermediate" 2>/dev/null
printf "basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n" > mid.ext
openssl x509 -req -in mid.csr -CA root.pem -CAkey root.key -CAcreateserial -days 30 -extfile mid.ext -out mid.pem 2>/dev/null'
}

# e2e_bundle NAME SAN...: Plesk-style bundle /root/e2e-ca/NAME.bundle (key, CSR, intermediate,
# then the leaf: CSR block and out-of-order chain) signed by the e2e CA.
e2e_bundle() {
  local name=$1; shift
  local san="" s
  for s in "$@"; do san="${san:+$san,}DNS:$s"; done
  boxsh "set -e; cd /root/e2e-ca
openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout $name.key -out $name.csr -subj /CN=$1 2>/dev/null
printf 'subjectAltName=$san\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n' > $name.ext
openssl x509 -req -in $name.csr -CA mid.pem -CAkey mid.key -CAcreateserial -days 20 -extfile $name.ext -out $name.pem 2>/dev/null
{ echo 'Plesk certificate bundle'; cat $name.key $name.csr mid.pem; echo '# leaf'; cat $name.pem; } > $name.bundle"
}

# no_cert_for NAME: a TLS handshake with SNI NAME gets no certificate (refused), never another name's.
no_cert_for() {
  local out
  out=$(echo | timeout 10 openssl s_client -connect "$BOX_IP:443" -servername "$1" 2>&1)
  if printf '%s' "$out" | grep -q 'BEGIN CERTIFICATE'; then
    printf '%s' "$out" | openssl x509 -noout -ext subjectAltName 2>/dev/null
    echo "a certificate was presented for $1"
    return 1
  fi
  echo "no certificate for $1 (handshake refused)"
}
export -f no_cert_for

tls_webmail() {
  if ! box grep -q '^METRIAL_WEBMAIL="1"' /etc/metrial/metrial.env; then
    skip "webmail certificates" "webmail is not installed in this run"
    return
  fi
  local cov=wmcov.test own=wmown.test none=wmnone.test dns_ip
  dns_ip=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$DNS")
  check "private test CA in the box" e2e_ca
  for d in $cov $own $none; do m subscription create "$d" --plan e2e >/dev/null 2>&1; done

  # (a) PEM bundles with a CSR block and the chain out of order are accepted and stored clean.
  e2e_bundle cov "*.$cov" "$cov"
  check "ssl upload $cov: bundle with CSR, intermediate before the leaf, text (wildcard SAN)" bash -c \
    "m ssl upload $cov --key /root/e2e-ca/cov.bundle --cert /root/e2e-ca/cov.bundle >/dev/null && m ssl list | grep -q '$cov' && echo stored"
  check "the stored files are the key alone and leaf + intermediate (no CSR)" bash -c \
    "f=\$(box bash -c 'ls -t /var/lib/metrial/tls/$cov/*/fullchain.pem | head -n1'); [ -n \"\$f\" ] && ! box grep -q REQUEST \$f && ! box grep -q PRIVATE \$f && [ \$(box grep -c 'BEGIN CERTIFICATE' \$f) = 2 ] && ! box grep -q CERTIFICATE \${f%fullchain.pem}privkey.pem && echo \"\$f\""
  e2e_bundle oldhost mail.oldhost.test
  check "mail-host upload: Plesk bundle with a CSR block is accepted" bash -c \
    "m mail-host add mail.oldhost.test >/dev/null && m mail-host upload mail.oldhost.test --key /root/e2e-ca/oldhost.bundle --cert /root/e2e-ca/oldhost.bundle >/dev/null && m mail-host list | grep 'mail.oldhost.test'"
  m mail-host remove mail.oldhost.test --yes >/dev/null 2>&1

  # (b) An uploaded certificate covering webmail.<domain> (wildcard) serves it.
  check "mail enable $cov: webmail.$cov is served with the uploaded wildcard certificate" bash -c \
    "m mail enable $cov >/dev/null && san_is webmail.$cov 'DNS:*.$cov,DNS:$cov' && m mail webmail-cert $cov | grep -q \"domain's certificate\""

  # (c) Apex not validatable (Pebble's DNS sends it elsewhere), webmail.<domain> resolves here:
  # webmail gets a certificate of its own, issued automatically when mail is enabled.
  boxsh "curl -fsS -X POST -d '{\"host\":\"$own.\",\"addresses\":[\"127.0.0.1\"]}' http://$dns_ip:8055/add-a; grep -q ' webmail.$own\$' /etc/hosts || echo '$BOX_IP webmail.$own' >> /etc/hosts"
  check "mail enable $own (no domain certificate): webmail.$own gets its own Pebble certificate" bash -c \
    "m mail enable $own >/dev/null && { san_is webmail.$own DNS:webmail.$own || { m mail webmail-cert $own; m action list --action webmail_cert.issue --json | tail -c 2000; box grep -n -A3 'webmail.$own' /etc/nginx/metrial.d/$own.conf | head -40; false; }; } && m mail webmail-cert $own | grep -q 'of its own'"
  check "the order is in the action log (webmail_cert.issue, http-01)" bash -c \
    "m action list --action webmail_cert.issue --json | grep -q 'webmail.$own' && m action list --action webmail_cert.issue --json | grep -q 'http-01' && echo logged"
  check "https://webmail.$own verifies with Pebble's root" bash -c \
    "curl -sS --cacert $PEBBLE_DIR/root.pem --resolve webmail.$own:443:$BOX_IP -o /dev/null -w 'HTTP %{http_code}\n' https://webmail.$own/"
  e2e_bundle own "$own" "www.$own"
  check "ssl upload $own (domain + www only): webmail keeps its own certificate" bash -c \
    "m ssl upload $own --key /root/e2e-ca/own.bundle --cert /root/e2e-ca/own.bundle >/dev/null && san_is $own DNS:$own,DNS:www.$own && san_is webmail.$own DNS:webmail.$own"
  check "mail webmail-cert --issue renews it on demand" bash -c \
    "m mail webmail-cert $own --issue | grep -q 'of its own' && san_is webmail.$own DNS:webmail.$own"

  # (d) No certificate can be had (webmail.<domain> does not reach this server): plain HTTP, and
  # the domain's certificate is never presented for that name.
  e2e_bundle none "$none" "www.$none"
  check "ssl upload $none and mail enable: webmail.$none is not served with $none's certificate" bash -c \
    "m ssl upload $none --key /root/e2e-ca/none.bundle --cert /root/e2e-ca/none.bundle >/dev/null && m mail enable $none >/dev/null && san_is $none DNS:$none,DNS:www.$none && no_cert_for webmail.$none"
  check "webmail-cert --issue for an unreachable name fails with the reason, nothing ordered" bash -c \
    "if out=\$(m mail webmail-cert $none --issue 2>&1); then echo \"\$out\"; false; else echo \"\$out\" | tail -n1 | cut -c1-200; m mail webmail-cert $none | grep -q 'plain HTTP'; fi"

  boxsh "curl -fsS -X POST -d '{\"host\":\"$own.\"}' http://$dns_ip:8055/clear-a; grep -v ' webmail.$own\$' /etc/hosts > /tmp/hosts.wm; cat /tmp/hosts.wm > /etc/hosts; rm -f /tmp/hosts.wm"
  for d in $cov $own $none; do m subscription remove "$d" --yes >/dev/null 2>&1; done
  check "removing the subscriptions removes the webmail certificate store" bash -c \
    "! box test -e /var/lib/metrial/tls/webmail.$own && echo gone"
}
