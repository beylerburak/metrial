# Step: private domains (docs/private-domains.md). No real Tailscale: an interface named
# tailscale0 with addresses of its ranges, whose far end lives in a network namespace of the box and
# plays the tailnet device. The public side is a second container on the docker network
# ($ATTACKER), which also routes the Tailscale addresses to the box like a neighbour on the local
# network would. Needs the site group's subscription.

PV_STATIC=priv.test
PV_SUB=admin.priv.test
PV_APP=privapp.test
PV_NODE=privnode.test
PV_PLAIN=pubstatic.test
PV_TLS=pubtls.test
PV_REDIRECT=go-pubtls.test
PV_COPY=copy-priv.test
PV_TS4=100.101.102.103
PV_TS6=fd7a:115c:a1e0::1
export PV_STATIC PV_SUB PV_APP PV_NODE PV_PLAIN PV_TLS PV_REDIRECT PV_COPY PV_TS4 PV_TS6

# on pub|ts CMD...: run on the public side or on the tailnet device.
on() {
  local where=$1; shift
  case "$where" in
    pub) docker exec "$ATTACKER" "$@" ;;
    ts) docker exec "$BOX" ip netns exec tailnet "$@" ;;
  esac
}

# ts_up V4 V6: tailscale0 with these addresses, its peer (.50 / ::50) in the namespace "tailnet".
ts_up() {
  boxsh "set -e
    ip netns list | grep -qw tailnet || ip netns add tailnet
    ip link add tailscale0 type veth peer name ts-peer
    ip link set ts-peer netns tailnet
    ip addr add $1/24 dev tailscale0
    ip -6 addr add $2/64 dev tailscale0 nodad
    ip link set tailscale0 up
    ip netns exec tailnet sh -e -c '
      ip link set lo up
      ip addr add 100.101.102.50/24 dev ts-peer
      ip -6 addr add fd7a:115c:a1e0::50/64 dev ts-peer nodad
      ip link set ts-peer up'
    echo tailscale0 $1 $2"
}
ts_down() { box ip link del tailscale0 && echo "tailscale0 removed"; }

# neighbour_route: the public container sends the Tailscale addresses to the box.
neighbour_route() {
  box sh -c 'sysctl -qw net.ipv6.conf.eth0.disable_ipv6=0 && ip -6 addr replace fd00:e2e::1/64 dev eth0 nodad' || return 1
  docker run --rm --privileged --network "container:$ATTACKER" busybox:1.36 sh -c "
    sysctl -qw net.ipv6.conf.eth0.disable_ipv6=0 &&
    ip -6 addr add fd00:e2e::2/64 dev eth0 2>/dev/null
    ip route replace $PV_TS4/32 via $BOX_IP &&
    ip -6 route replace $PV_TS6/128 via fd00:e2e::1" || return 1
  # The first packets over a new route wait for neighbour discovery: go on once both answer.
  wait_for 30 route_answers "$PV_TS4" && wait_for 30 route_answers "$PV_TS6" && echo routed
}
# route_answers ADDRESS: the box answers it, with a page or a refusal (not a timeout).
route_answers() {
  local a=$1
  case "$a" in *:*) a="[$a]" ;; esac
  on pub curl -s --max-time 2 -o /dev/null "http://$a/"
  case $? in 0|7|52) ;; *) return 1 ;; esac
}

# probe WHERE ADDRESS http|https HOST [PATH [curl args]]: one line, curl's exit code and a
# checksum of body, status, redirect target and certificate chain.
probe() {
  local where=$1 addr=$2 scheme=$3 host=$4 path=${5:-/} port=80 out rc
  shift 4; [ $# -gt 0 ] && shift
  [ "$scheme" = https ] && port=443
  case "$addr" in *:*) addr="[$addr]" ;; esac
  out=$(on "$where" curl -sk --max-time 8 --resolve "$host:$port:$addr" \
    -w '\n%{http_code} %{redirect_url}\n%{certs}' "$@" "$scheme://$host$path" 2>/dev/null); rc=$?
  printf 'rc=%s %s\n' "$rc" "$(printf '%s' "$out" | md5sum | cut -c1-32)"
}
# get WHERE ADDRESS http|https HOST [PATH]: the body.
get() {
  local where=$1 addr=$2 scheme=$3 host=$4 path=${5:-/} port=80
  [ "$scheme" = https ] && port=443
  case "$addr" in *:*) addr="[$addr]" ;; esac
  on "$where" curl -sk --max-time 8 --resolve "$host:$port:$addr" "$scheme://$host$path"
}

# answers WHERE ADDRESS: what the public sites, the panel and an unknown name answer.
answers() {
  local s h p
  while read -r s h p; do
    echo "$s $h$p $(probe "$1" "$2" "$s" "$h" "$p")"
  done <<LIST
http $SITE /
http $SITE /info.php
http $PV_PLAIN /
http $PV_TLS /
https $PV_TLS /
http $PV_REDIRECT /x
http panel.e2e.test /health
http unknown.test /
https unknown.test /
LIST
}
# same_answers: the public sites answer as recorded, on the public address and, with "all", on
# both Tailscale addresses.
same_answers() {
  local where addr now
  for where in "pub $BOX_IP" ${1:+"ts $PV_TS4" "ts $PV_TS6"}; do
    read -r where addr <<<"$where"
    now=$(answers "$where" "$addr")
    diff <(printf '%s\n' "$now") "$E2E_TMP/pv-answers" || { echo "different over $addr"; return 1; }
  done
  echo "unchanged"
}

nginx_sums() {
  box bash -c "find /etc/nginx -type f \( -name '*.conf' -o -path '*/sites-enabled/*' \) | sort | xargs md5sum"
}

# unknown_name HOST: from the public side HOST gets exactly what a name nobody has gets: over
# HTTP and HTTPS, with a forged peer address in every header, and under another site's SNI.
unknown_name() {
  local h=$1 a b s extra=(
    -H 'X-Forwarded-For: 100.101.102.50' -H 'X-Real-IP: 100.101.102.50'
    -H 'CF-Connecting-IP: 100.101.102.50' -H 'Forwarded: for=100.101.102.50')
  for s in http https; do
    a=$(probe pub "$BOX_IP" $s "$h"); b=$(probe pub "$BOX_IP" $s unknown.test)
    [ "$a" = "$b" ] || { echo "$s $h differs from an unknown name: $a / $b"; return 1; }
    a=$(probe pub "$BOX_IP" $s "$h" / "${extra[@]}")
    [ "$a" = "$b" ] || { echo "$s $h with forged headers: $a / $b"; return 1; }
  done
  # Domain fronting: SNI of a public site, Host of the private one, and the reverse.
  a=$(probe pub "$BOX_IP" https "$PV_TLS" / -H "Host: $h")
  b=$(probe pub "$BOX_IP" https "$PV_TLS" / -H 'Host: unknown.test')
  [ "$a" = "$b" ] || { echo "SNI $PV_TLS, Host $h: $a / $b"; return 1; }
  a=$(probe pub "$BOX_IP" https "$h" / -H "Host: $PV_TLS")
  b=$(probe pub "$BOX_IP" https unknown.test / -H "Host: $PV_TLS")
  [ "$a" = "$b" ] || { echo "SNI $h, Host $PV_TLS: $a / $b"; return 1; }
  for s in "$h" "$PV_TLS"; do
    ! get pub "$BOX_IP" http "$s" | grep -q SECRET || { echo "content over http ($s)"; return 1; }
  done
  ! { echo | on pub timeout 8 openssl s_client -connect "$BOX_IP:443" -servername "$h" 2>/dev/null \
      | grep -q 'BEGIN CERTIFICATE'; } || { echo "a certificate for SNI $h"; return 1; }
  echo "$h: unknown to the public side"
}

# no_neighbour HOST: the routed Tailscale addresses refuse the public container: no page, no
# certificate.
no_neighbour() {
  local h=$1 addr a got
  for addr in "$PV_TS4" "$PV_TS6"; do
    for a in http https; do
      # rc=7: the box answered with a reset (a timeout would mean the route never got there).
      got=$(probe pub "$addr" $a "$h")
      case "$got" in
        rc=7\ *) ;;
        *) echo "$a $h over $addr from the local network: $got $(get pub "$addr" $a "$h" | head -c 80)"; return 1 ;;
      esac
    done
    case "$addr" in *:*) a="[$addr]" ;; *) a=$addr ;; esac
    ! { echo | on pub timeout 8 openssl s_client -connect "$a:443" -servername "$h" 2>/dev/null \
        | grep -q 'BEGIN CERTIFICATE'; } || { echo "certificate of $h over $addr"; return 1; }
  done
  echo "$h: refused over both routed Tailscale addresses"
}

# served HOST MARKER: the tailnet device gets the page over HTTP and HTTPS, IPv4 and IPv6.
served() {
  local h=$1 addr s out
  for addr in "$PV_TS4" "$PV_TS6"; do
    for s in http https; do
      out=$(get ts "$addr" $s "$h")
      grep -q "$2" <<<"$out" || { echo "$s $h over $addr: ${out:0:200}"; return 1; }
    done
  done
  echo "$h served to the tailnet over http and https, IPv4 and IPv6"
}

# listen_lines: the catch-all and the panel listen on both Tailscale addresses too, and no server
# block has a line twice.
listen_lines() {
  local f
  for f in 00-metrial-default.conf metrial-panel.conf; do
    box grep -q "listen $PV_TS4:80.*# metrial:tailnet" "/etc/nginx/conf.d/$f" \
      && box grep -qF "listen [$PV_TS6]:80" "/etc/nginx/conf.d/$f" || { echo "$f has no Tailscale listen line"; return 1; }
  done
  boxsh 'for f in /etc/nginx/conf.d/*.conf /etc/nginx/metrial.d/*.conf; do
    awk -v f="$f" "/^server/ { delete s } /listen .*# metrial:/ { if (s[\$0]++) { print f\": \"\$0; bad=1 } } END { exit bad }" "$f" || exit 1
  done' && echo "once each"
}

# closed_port PORT: nothing but the server itself reaches it.
closed_port() {
  local a
  for a in "pub $BOX_IP" "ts $PV_TS4" "pub $PV_TS4"; do
    read -r where addr <<<"$a"
    ! on "$where" curl -s --max-time 4 -o /dev/null "http://$addr:$1/" \
      || { echo "port $1 answers on $addr ($where)"; return 1; }
  done
  box curl -s --max-time 4 "http://127.0.0.1:$1/" | grep -q SECRET || { echo "the app is not there"; return 1; }
  echo "port $1: loopback only"
}

# watch_start HOST...: poll the public side until watch_stop; anything else than what an unknown
# name gets is recorded.
watch_start() {
  : >"$E2E_TMP/pv-leaks"; : >"$E2E_TMP/pv-polls"; touch "$E2E_TMP/pv-watch"
  local http https
  http=$(probe pub "$BOX_IP" http unknown.test); https=$(probe pub "$BOX_IP" https unknown.test)
  (
    while [ -e "$E2E_TMP/pv-watch" ]; do
      for h in "$@"; do
        a=$(probe pub "$BOX_IP" http "$h"); b=$(probe pub "$BOX_IP" https "$h")
        echo . >>"$E2E_TMP/pv-polls"
        # rc=7/28: nginx reloading; anything it answers must be the unknown name's answer.
        case "$a" in "$http"|rc=7\ *|rc=28\ *) ;; *) echo "http $h $a $(get pub "$BOX_IP" http "$h" | head -c 120)" >>"$E2E_TMP/pv-leaks" ;; esac
        case "$b" in "$https"|rc=7\ *|rc=28\ *) ;; *) echo "https $h $b" >>"$E2E_TMP/pv-leaks" ;; esac
      done
    done
  ) &
  PV_WATCH=$!
}
# watch_start_content HOST...: as watch_start, but only the old content counts: a fresh project's
# placeholder page is public until something makes it private.
watch_start_content() {
  : >"$E2E_TMP/pv-leaks"; : >"$E2E_TMP/pv-polls"; touch "$E2E_TMP/pv-watch"
  (
    while [ -e "$E2E_TMP/pv-watch" ]; do
      for h in "$@"; do
        for s in http https; do
          ! get pub "$BOX_IP" $s "$h" | grep -q SECRET || echo "$s $h served content" >>"$E2E_TMP/pv-leaks"
        done
        echo . >>"$E2E_TMP/pv-polls"
      done
    done
  ) &
  PV_WATCH=$!
}
watch_stop() {
  rm -f "$E2E_TMP/pv-watch"; wait "$PV_WATCH" 2>/dev/null
}
never_public() {
  local n; n=$(wc -l <"$E2E_TMP/pv-polls")
  [ "$n" -ge 3 ] || { echo "only $n polls"; return 1; }
  [ ! -s "$E2E_TMP/pv-leaks" ] || { sort "$E2E_TMP/pv-leaks" | uniq -c | head; return 1; }
  echo "never public in $n polls"
}

export -f on probe get

# closes_at_once NAME: once the switch to private has returned, nothing put into the site is ever
# public, not even from an nginx worker that has not stopped yet. Ends private.
closes_at_once() {
  local i rc=0
  for i in $(seq 1 12); do
    m domain private "$1" off --yes >/dev/null && echo open | m files put "$1" - httpdocs/late.html >/dev/null || return 1
    rm -f "$E2E_TMP/pv-late"; touch "$E2E_TMP/pv-watch"
    docker exec "$BOX" sh -c "rm -f /tmp/pv-stop; while [ ! -e /tmp/pv-stop ]; do curl -s -m 2 --resolve $1:80:$BOX_IP http://$1/late.html; done" >"$E2E_TMP/pv-late" 2>/dev/null &
    sleep 0.3
    # In the box and in one go: nothing may pass between the switch and the new content.
    docker exec "$BOX" sh -c "metrial domain private $1 on >/dev/null && echo LATE > /var/www/vhosts/$1/httpdocs/late.html; sleep 0.3; touch /tmp/pv-stop"
    wait $!
    grep -q open "$E2E_TMP/pv-late" || { echo "round $i: the site was not public before"; return 1; }
    ! grep -q LATE "$E2E_TMP/pv-late" || { echo "round $i: content written after the switch was public"; rc=1; break; }
  done
  rm -f "$E2E_TMP/pv-watch"
  m files put "$1" - httpdocs/late.html </dev/null >/dev/null
  [ $rc = 0 ] && echo "closed at once in $i rounds"
  return $rc
}

pv_site() { # NAME MARKER: a platform project with a page
  m subscription create "$1" --plan e2e >/dev/null || return 1
  echo "$2" | m files put "$1" - httpdocs/index.html >/dev/null && echo "$1"
}

step_private() {
  step "private domains"
  local out id port sport
  [ -n "${SUB_ID:-}" ] || { skip "private domains" "no subscription from step 1"; return; }

  # ---- public sites, the projects that will be private, the baseline
  check "public static site" pv_site "$PV_PLAIN" plain-page
  check "... runtime static" m app set "$PV_PLAIN" --runtime static
  check "public TLS site with a redirect domain" pv_site "$PV_TLS" tls-page
  check "... self-signed certificate" m ssl self-signed "$PV_TLS"
  check "... redirect domain" m domain add "$PV_TLS" "$PV_REDIRECT" --kind redirect --to https://example.com/ --code 302
  check "a static site that will be private" pv_site "$PV_STATIC" SECRET-static
  check "... self-signed certificate" m ssl self-signed "$PV_STATIC"
  check "... with a subdomain of its own files" bash -c "
    m domain add $PV_STATIC $PV_SUB --kind subdomain >/dev/null && m ssl self-signed $PV_SUB >/dev/null &&
    docker exec $BOX bash -c 'echo SECRET-sub > \$(ls -d /var/www/vhosts/$PV_STATIC/$PV_SUB*/ | head -n1)index.html' && echo added"
  check "a node app that listens on every address" pv_site "$PV_NODE" unused
  boxsh "cat > /root/pv-server.js <<'JS'
require('http').createServer((q, s) => s.end('SECRET-node')).listen(process.env.PORT, '0.0.0.0');
JS"
  check "... running" bash -c "
    m files put $PV_NODE /root/pv-server.js httpdocs/server.js >/dev/null &&
    m app set $PV_NODE --runtime node --command 'node server.js' --workdir httpdocs >/dev/null &&
    m ssl self-signed $PV_NODE >/dev/null && echo started"
  port=$(json_get "$(m app show "$PV_NODE" --json)" "d['port']")
  check "a compose stack" pv_site "$PV_APP" unused
  boxsh "printf 'services:\n  web:\n    image: docker.io/library/busybox:1.36\n    init: true\n    command: [sh, -c, \"mkdir /www && echo SECRET-stack > /www/index.html && exec httpd -f -p 8080 -h /www\"]\n' > /root/pv-stack.yaml"
  check "... created and routed" bash -c "
    m stack create $PV_APP app --file /root/pv-stack.yaml >/dev/null &&
    wait_for 120 bash -c 'm stack expose $PV_APP/app $PV_APP --service web --port 8080' >/dev/null &&
    m ssl self-signed $PV_APP >/dev/null && echo routed"
  sport=$(box grep -ho 'proxy_pass http://127.0.0.1:[0-9]*' "/etc/nginx/metrial.d/$PV_APP.conf" | head -n1 | grep -o '[0-9]*$')

  docker rm -f "$ATTACKER" >/dev/null 2>&1
  docker run -d --name "$ATTACKER" --network "$NET" --sysctl net.ipv6.conf.all.disable_ipv6=0 \
    --entrypoint sleep "$IMAGE" infinity >/dev/null
  check "no Tailscale address: making a domain private is refused" bash -c "
    out=\$(m domain private $PV_STATIC on 2>&1); rc=\$?; [ \$rc != 0 ] && echo \"\$out\" | tail -n1"
  check "tailscale0 with a tailnet device behind it" ts_up "$PV_TS4" "$PV_TS6"
  check "the neighbour routes the Tailscale addresses to the box" neighbour_route
  check "before: the neighbour reaches the sites on the routed addresses (control)" bash -c "
    wait_for 60 bash -c 'docker exec $ATTACKER curl -fsS --max-time 4 -H \"Host: $PV_PLAIN\" http://$PV_TS4/ | grep -q plain-page' &&
    docker exec $ATTACKER curl -fsS -g --max-time 4 -H 'Host: $PV_PLAIN' 'http://[$PV_TS6]/' | grep -q plain-page && echo reached"
  check "before: the app ports answer from the public side (control)" bash -c "
    wait_for 60 bash -c 'docker exec $ATTACKER curl -s --max-time 4 http://$BOX_IP:$port/ | grep -q SECRET-node' && echo 'node port $port open'"
  sleep 3
  answers pub "$BOX_IP" >"$E2E_TMP/pv-answers"
  nginx_sums >"$E2E_TMP/pv-sums"
  cat "$E2E_TMP/pv-answers"
  check "baseline: public and tailnet addresses answer alike" same_answers all
  check "baseline: the pages are the expected ones" bash -c "
    docker exec $ATTACKER curl -s -H 'Host: $PV_PLAIN' http://$BOX_IP/ | grep -q plain-page &&
    docker exec $ATTACKER curl -sk --resolve $PV_TLS:443:$BOX_IP https://$PV_TLS/ | grep -q tls-page && echo pages"

  # ---- one private domain on and off
  check "domain private $PV_STATIC on" m domain private "$PV_STATIC" on
  sleep 3
  check "public sites and panel answer the same on public and tailnet addresses" same_answers all
  check "the private site is served to the tailnet" served "$PV_STATIC" SECRET-static
  check "public side: unknown name" unknown_name "$PV_STATIC"
  check "public side over the routed addresses: nothing, no certificate" no_neighbour "$PV_STATIC"
  check "a project user on the server gets nothing on the Tailscale address" bash -c "
    ! docker exec $BOX runuser -u $SUB_USER -- curl -sk --max-time 5 -H 'Host: $PV_STATIC' http://$PV_TS4/ | grep -q SECRET && echo refused"
  check "doctor: nginx.private passes" bash -c "
    out=\$(m doctor --json); json_get \"\$out\" \"[c['status'] for c in d['checks'] if c['id']=='nginx.private']\" | grep -x \"\\['pass'\\]\""
  check "domain private off" m domain private "$PV_STATIC" off --yes
  sleep 3
  check "every nginx config is byte for byte as before" bash -c "diff <(docker exec $BOX bash -c \"find /etc/nginx -type f \\( -name '*.conf' -o -path '*/sites-enabled/*' \\) | sort | xargs md5sum\") $E2E_TMP/pv-sums && echo identical"
  check "public again: the page is public" bash -c "docker exec $ATTACKER curl -s -H 'Host: $PV_STATIC' http://$BOX_IP/ | grep -q SECRET-static && echo public"

  # ---- the static site and both apps private
  check "domain private on: static site, node app, stack" bash -c "
    m domain private $PV_STATIC on >/dev/null && m domain private $PV_SUB on >/dev/null &&
    m domain private $PV_NODE on >/dev/null && m domain private $PV_APP on >/dev/null && echo private"
  # No wait: the command itself closes the app ports.
  check "node app port: closed from outside as soon as the command ends" closed_port "$port"
  check "stack port: closed from outside" closed_port "$sport"
  sleep 3
  check "public sites and panel still answer the same" same_answers all
  check "node app served to the tailnet" served "$PV_NODE" SECRET-node
  check "stack served to the tailnet" served "$PV_APP" SECRET-stack
  for id in "$PV_STATIC" "$PV_SUB" "$PV_NODE" "$PV_APP"; do
    check "public side: $id" unknown_name "$id"
    check "local network: $id" no_neighbour "$id"
  done

  # ---- a file metrial cannot read
  boxsh "printf '# caf\\351\\n' > /etc/nginx/metrial.d/zz-latin1.conf"
  check "a non-UTF-8 file in the site folder does not stop site changes" bash -c "
    m app set $PV_PLAIN --url-mode clean_urls >/dev/null && m app set $PV_PLAIN --url-mode files >/dev/null &&
    m domain private $PV_SUB off --yes >/dev/null && m domain private $PV_SUB on >/dev/null && echo changed"
  check "doctor names it" bash -c "m doctor --json | grep -q zz-latin1 && echo reported"
  box rm -f /etc/nginx/metrial.d/zz-latin1.conf

  # ---- the panel vhost and the installer
  check "panel vhost applied again" m setup panel-host panel.e2e.test --no-tls
  sleep 3
  check "... listen lines right: public and tailnet answer the same" same_answers all
  check "installer re-run" install_again
  sleep 3
  check "... public and tailnet answer the same" same_answers all
  check "... private site still private" unknown_name "$PV_STATIC"
  check "... and served to the tailnet" served "$PV_STATIC" SECRET-static
  check "... the catch-all and the panel carry the Tailscale listen lines, each block once" listen_lines

  # ---- Tailscale goes away and comes back elsewhere
  check "tailscale0 removed" ts_down
  check "nginx -t, reload and a full restart work" bash -c "docker exec $BOX nginx -t && docker exec $BOX systemctl reload nginx && docker exec $BOX systemctl restart nginx && docker exec $BOX systemctl is-active nginx"
  sleep 2
  check "public sites answer" same_answers
  check "private sites are not public" unknown_name "$PV_STATIC"
  check "a site change works without the address and the vhost stays private" bash -c "
    m app set $PV_STATIC --url-mode clean_urls >/dev/null && m app set $PV_STATIC --url-mode files >/dev/null &&
    docker exec $BOX head -n1 /etc/nginx/metrial.d/$PV_STATIC.conf | grep -q 'metrial: private' && echo private"
  check "doctor: fails on the missing address" bash -c "m doctor --json | grep -q 'without a Tailscale address' && echo reported"
  check "interface back with other addresses" ts_up 100.101.102.200 fd7a:115c:a1e0::200
  check "the panel follows on its own (within 6 minutes)" bash -c "
    wait_for 360 docker exec $BOX grep -q 'listen 100.101.102.200:443' /etc/nginx/metrial.d/$PV_STATIC.conf && echo followed"
  PV_TS4=100.101.102.200 PV_TS6=fd7a:115c:a1e0::200
  export PV_TS4 PV_TS6
  sleep 3
  check "private site served on the new addresses" served "$PV_STATIC" SECRET-static
  check "public sites on the new addresses" same_answers all
  check "the neighbour routes the new addresses" neighbour_route
  check "... refused there too: no page, no certificate" no_neighbour "$PV_STATIC"

  # ---- the switch is in force when it returns
  check "a site to switch" pv_site late.test open
  check "... closed the moment the switch returns" closes_at_once late.test
  check "... removed again" m subscription remove late.test --yes

  # ---- backups
  out=$(m backup create "$PV_STATIC" --mode archive --json 2>&1)
  if ! id=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "backup of the private project" bash -c "printf '%s' '$out' | head -c 400; false"
  else
    check "backup $id of the private project" echo ok
    watch_start "$PV_STATIC" "$PV_SUB"
    check "full restore over itself" m backup restore "$id" "$PV_STATIC" --yes --mode full
    sleep 2; watch_stop
    check "... never public" never_public
    check "... still private and served" served "$PV_STATIC" SECRET-static
    m domain remove "$PV_SUB" --yes >/dev/null
    watch_start "$PV_STATIC" "$PV_SUB"
    check "full restore after its subdomain was removed" m backup restore "$id" "$PV_STATIC" --yes --mode full
    sleep 2; watch_stop
    check "... never public" never_public
    check "... a certificate again (restores carry none)" m ssl self-signed "$PV_SUB"
    check "... the subdomain is private and served again" served "$PV_SUB" SECRET-sub
    watch_start "$PV_COPY" "admin.$PV_COPY"
    check "restore as a copy" m backup restore "$id" "$PV_STATIC" --yes --mode full --clone-domain "$PV_COPY"
    sleep 2; watch_stop
    check "... the copy was never public" never_public
    check "... certificates for the copy" bash -c "m ssl self-signed $PV_COPY >/dev/null && m ssl self-signed admin.$PV_COPY >/dev/null && echo issued"
    check "... the copy is private and served" served "$PV_COPY" SECRET-static
    check "... its subdomain too" served "admin.$PV_COPY" SECRET-sub
    watch_start "$PV_STATIC" "$PV_SUB" "$PV_COPY" "admin.$PV_COPY"
    check "both projects removed" bash -c "m subscription remove $PV_COPY --yes >/dev/null && m subscription remove $PV_STATIC --yes >/dev/null && echo removed"
    sleep 2; watch_stop
    check "... never public while being removed" never_public
    # The backup outlives its project. A new project of that name is public, and empty, until the
    # restore: none of the old content may ever show.
    check "a new project of the same name" bash -c "m subscription create $PV_STATIC --plan e2e >/dev/null && echo created"
    watch_start_content "$PV_STATIC" "$PV_SUB"
    check "full restore after the project was deleted" m backup restore "$id" "$PV_STATIC" --yes --mode full
    sleep 2; watch_stop
    check "... none of the old content was ever public" never_public
    check "... a certificate again" bash -c "m ssl self-signed $PV_STATIC >/dev/null && echo issued"
    check "... private and served" served "$PV_STATIC" SECRET-static
    check "... unknown to the public side" unknown_name "$PV_STATIC"
    check "... removed again" m subscription remove "$PV_STATIC" --yes
  fi

  # ---- reboot with private domains on
  # shellcheck source=95-reboot.sh
  . "$E2E/steps/95-reboot.sh"
  check "box rebooted (no tailscale0 yet at boot)" restart_box
  check "nginx is up" box systemctl is-active nginx
  check "public sites answer" same_answers
  check "the private app is not public" unknown_name "$PV_NODE"
  check "tailscale0 appears after boot" ts_up "$PV_TS4" "$PV_TS6"
  # No reload: the specific listen lines apply to the address as soon as it exists.
  check "node app served to the tailnet" bash -c "wait_for 90 docker exec $BOX ip netns exec tailnet curl -fsk --max-time 4 --resolve $PV_NODE:443:$PV_TS4 https://$PV_NODE/ && echo served"
  check "public sites answer on every address" same_answers all
  check "the neighbour routes again" neighbour_route
  check "node app: local network refused" no_neighbour "$PV_NODE"
  check "node app port still closed" bash -c "
    ! docker exec $ATTACKER curl -s --max-time 4 http://\$(docker inspect -f '{{(index .NetworkSettings.Networks \"$NET\").IPAddress}}' $BOX):$port/ && echo closed"

  # ---- the last private domain goes
  check "last private domains removed: no tailnet line, guard or rule left" bash -c "
    m subscription remove $PV_NODE --yes >/dev/null && m subscription remove $PV_APP --yes >/dev/null || exit 1
    ! docker exec $BOX grep -rqs 'metrial:tailnet\|metrial:private' /etc/nginx/conf.d /etc/nginx/metrial.d &&
    ! docker exec $BOX test -e /etc/nginx/conf.d/metrial-tailnet.conf && echo clean"
  m subscription remove "$PV_PLAIN" --yes >/dev/null 2>&1
  m subscription remove "$PV_TLS" --yes >/dev/null 2>&1
  box ip link del tailscale0 >/dev/null 2>&1
  docker rm -f "$ATTACKER" >/dev/null 2>&1
}
