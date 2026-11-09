# Step 1: plan -> customer -> subscription; Linux user, docroot, nginx vhost, upload through the
# HTTP file API, static and PHP served by nginx / PHP-FPM. Then a subscription without a customer
# (the platform owner's own): hidden from a customer token, moved to the customer and back.

SITE=site.test
SUB_ID=""
SUB_USER=""

# web PATH [curl args]: request the site through nginx, from the host to the container's IP.
web() {
  local path=$1; shift
  curl -sS --max-time 10 -H "Host: $SITE" "$@" "http://$BOX_IP$path"
}

# api_upload SUBSCRIPTION_ID REMOTE_PATH BOX_FILE: chunked upload API, one chunk.
api_upload() {
  boxsh "
    set -e
    base=http://127.0.0.1:8080/api/subscriptions/$1/files
    size=\$(stat -c %s '$3')
    id=\$(curl -fsS -b $JAR -H 'Content-Type: application/json' -X POST \$base/uploads \
      -d '{\"path\":\"$2\",\"size\":'\$size'}' | python3 -c 'import json,sys; print(json.load(sys.stdin)[\"id\"])')
    curl -fsS -b $JAR -X PUT --data-binary @'$3' \"\$base/uploads/\$id?offset=0\" >/dev/null
    curl -fsS -b $JAR -X POST \$base/uploads/\$id/finish
  "
}

export SITE BOX_IP
export -f web api_upload

step_site() {
  step "1 site"
  local out
  check "plan create (no --php: defaults to the installed PHP)" m plan create e2e --disk-mb 2048 --domains 3 --databases 5 --mailboxes 5
  check "customer create" m customer create "E2E Customer" --email customer@e2e.test
  out=$(m subscription create "$SITE" --customer customer@e2e.test --plan e2e --json 2>&1)
  if SUB_ID=$(json_get "$out" "d['id']" 2>/dev/null) && SUB_USER=$(json_get "$out" "d['sys_user']"); then
    check "subscription create $SITE" echo "user $SUB_USER, id $SUB_ID"
  else
    check "subscription create $SITE" bash -c "echo '$out'; false"
    return
  fi
  check "Linux user $SUB_USER exists" box id "$SUB_USER"
  check "docroot /var/www/vhosts/$SITE/httpdocs owned by $SUB_USER" \
    bash -c "docker exec $BOX stat -c '%U:%G %a %n' /var/www/vhosts/$SITE/httpdocs | grep -q '^$SUB_USER:'"
  check "nginx vhost file written and nginx -t passes" \
    bash -c "docker exec $BOX test -f /etc/nginx/metrial.d/$SITE.conf && docker exec $BOX nginx -t 2>&1 | tail -n1"

  boxsh 'mkdir -p /root/e2e-files; echo "<h1>hello e2e</h1>" > /root/e2e-files/index.html;
         echo "<?php echo \"php-\" . (6*7) . \"-\" . PHP_SAPI;" > /root/e2e-files/info.php'
  check "upload index.html through the file API" api_upload "$SUB_ID" httpdocs/index.html /root/e2e-files/index.html
  check "upload info.php through the file API" api_upload "$SUB_ID" httpdocs/info.php /root/e2e-files/info.php
  check "uploaded file belongs to $SUB_USER" \
    bash -c "docker exec $BOX stat -c '%U' /var/www/vhosts/$SITE/httpdocs/index.html | grep -qx $SUB_USER && echo $SUB_USER"
  check "curl -H 'Host: $SITE' returns index.html" bash -c "web / | grep -q 'hello e2e' && web / | head -c 60"
  check "PHP file is executed by PHP-FPM" bash -c "out=\$(web /info.php); [ \"\$out\" = 'php-42-fpm-fcgi' ] && echo \"\$out\" || { echo \"got: \$out\"; false; }"
  check "unknown Host gets the catch-all page, not the site" \
    bash -c "curl -sS --max-time 10 -H 'Host: other.test' http://$BOX_IP/ | grep -q 'No site is configured' && echo catch-all"
  check "action log has subscription.create" bash -c "m action list --subscription $SITE --json | grep -q 'subscription.create' && echo logged"
  step_site_serving
  step_site_blocks
  step_site_ratelimit
  step_site_owner
}

# head_of PATH: status line and headers of a GET through nginx.
head_of() { web "$1" -o /dev/null -D -; }
# has_header PATH 'Header: value' (case-insensitive name, exact value).
has_header() {
  local h
  h=$(head_of "$1" | tr -d '\r')
  printf '%s\n' "$h" | grep -qiF -- "$2" && printf '%s\n' "$h" | grep -iF -- "${2%%:*}:" | head -n1 \
    || { printf '%s\n' "$h"; false; }
}
status_of() { web "$1" -o /dev/null -w '%{http_code}'; }
# PUT /api/domains/:id/app with a header value containing a newline; prints the HTTP status.
api_newline_header() {
  local id
  id=$(json_get "$(m app show "$SITE" --json)" "d['domain_id']") || return 1
  boxsh "cat > /tmp/e2e-hdr.json <<'JSON'
{\"headers\": [{\"name\": \"X-Robots-Tag\", \"value\": \"a\\nadd_header Set-Cookie b\"}]}
JSON
curl -sS -o /tmp/e2e-hdr.out -w '%{http_code}' -b $JAR -H 'Content-Type: application/json' \
  -X PUT http://127.0.0.1:8080/api/domains/$id/app --data-binary @/tmp/e2e-hdr.json" | grep -qx 400 \
    && box cat /tmp/e2e-hdr.out
}
export -f head_of has_header status_of api_newline_header

# URL mode, response headers and asset cache of a domain (app set), then back to the defaults.
step_site_serving() {
  local pp='camera=(), geolocation=(self "https://maps.e2e.test")'
  boxsh 'cd /root/e2e-files; echo "<h1>about page</h1>" > about.html; echo "body{color:red}" > style.css;
         echo "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" > logo.svg'
  for f in about.html style.css logo.svg; do
    check "upload $f" api_upload "$SUB_ID" "httpdocs/$f" "/root/e2e-files/$f"
  done
  check "files mode: /about is a 404" bash -c "expect_eq 404 \$(status_of /about)"
  check "app set --url-mode clean_urls" m app set "$SITE" --url-mode clean_urls
  # nginx -s reload returns before the workers switch: wait for the new config to answer.
  check "clean URL /about serves about.html" bash -c "wait_for 10 bash -c \"web /about | grep -q 'about page'\" && web /about"
  check "app set headers (stdin) + asset cache" boxsh "printf '%s\n' 'X-Robots-Tag: noindex, nofollow' 'Permissions-Policy: $pp' \
    | metrial app set $SITE --headers-file - --asset-cache sensible"
  check "nginx -t passes with headers and cache" bash -c "docker exec $BOX nginx -t 2>&1 | tail -n1"
  check "X-Robots-Tag on the HTML page" bash -c "wait_for 10 has_header / 'X-Robots-Tag: noindex, nofollow'"
  check "Permissions-Policy keeps its quotes" has_header / "Permissions-Policy: $pp"
  check "X-Robots-Tag on an asset (style.css)" has_header /style.css 'X-Robots-Tag: noindex, nofollow'
  check "X-Robots-Tag on a 404 (always)" has_header /missing.html 'X-Robots-Tag: noindex, nofollow'
  check "css cached 7 days" has_header /style.css 'Cache-Control: max-age=604800'
  check "svg cached 1 year" has_header /logo.svg 'Cache-Control: max-age=31536000'
  check "PHP still runs with the options" bash -c "web /info.php | grep -q php-42 && web /info.php"
  check "dotfiles stay denied before the asset cache (/.x.css)" bash -c "expect_eq 403 \$(status_of /.x.css)"
  check "app show lists url mode and headers" bash -c "m app show $SITE | grep -E 'clean_urls|X-Robots-Tag' | tr '\n' ' ' | grep -q X-Robots && m app show $SITE | grep 'url mode'"

  check "spa refused for the PHP runtime" bash -c "! m app set $SITE --url-mode spa 2>&1 && m app set $SITE --url-mode spa 2>&1 | tail -n1"
  check "app set --runtime static --url-mode spa" m app set "$SITE" --runtime static --url-mode spa
  check "SPA: unknown route serves index.html (200)" bash -c "wait_for 10 bash -c '[ \$(status_of /some/deep/route) = 200 ]'; expect_eq 200 \$(status_of /some/deep/route) && web /some/deep/route | grep -q 'hello e2e' && echo index.html"
  check "SPA: a missing asset stays 404" bash -c "expect_eq 404 \$(status_of /missing.js)"
  check "SPA: header on the fallback page" has_header /some/route 'X-Robots-Tag: noindex, nofollow'

  local conf=/etc/nginx/metrial.d/$SITE.conf before
  before=$(box sha256sum "$conf")
  check "Set-Cookie header refused" bash -c "! printf 'Set-Cookie: a=b\n' | m app set $SITE --headers-file - 2>&1 && printf 'Set-Cookie: a=b\n' | m app set $SITE --headers-file - 2>&1 | tail -n1"
  check "Connection (hop-by-hop) refused" bash -c "! printf 'Connection: close\n' | m app set $SITE --headers-file - >/dev/null 2>&1 && echo refused"
  check "\$variable in a value refused" bash -c "! printf 'X-Robots-Tag: \$http_cookie\n' | m app set $SITE --headers-file - >/dev/null 2>&1 && echo refused"
  check "backslash escape in a value refused" bash -c "! printf '%s\n' 'X-Robots-Tag: a\\\" always; add_header Set-Cookie \"b' | m app set $SITE --headers-file - >/dev/null 2>&1 && echo refused"
  check "newline in a value refused (HTTP API: 400)" api_newline_header
  check "vhost unchanged after the refusals" bash -c "expect_eq '$before' \"\$(docker exec $BOX sha256sum $conf)\" >/dev/null && echo unchanged"
  check "quote injection stays inside the value (no Set-Cookie)" bash -c \
    "printf '%s\n' 'X-Robots-Tag: x\" always; add_header Set-Cookie \"a=b' | m app set $SITE --headers-file - >/dev/null \
     && docker exec $BOX nginx -t >/dev/null 2>&1 && wait_for 10 bash -c 'head_of / | grep -qi \"^x-robots-tag: x\"' \
     && ! head_of / | grep -qi '^set-cookie' && head_of / | grep -i '^x-robots-tag'"
  check "action log has app.set with header names" bash -c "m action list --subscription $SITE --json | grep -q 'X-Robots-Tag' && echo logged"
  check "back to php / files / no headers / no cache" m app set "$SITE" --runtime php --url-mode files --no-headers --asset-cache off
  check "defaults again: /about is a 404, no X-Robots-Tag" bash -c "wait_for 10 bash -c '[ \$(status_of /about) = 404 ]'; expect_eq 404 \$(status_of /about) && ! head_of / | grep -qi x-robots-tag && echo clean"
}

# block_ids: ids of the site's block rules, one per line.
block_ids() {
  json_get "$(m protect block-list "$SITE" --json)" "'\n'.join(str(r['id']) for r in d)"
}
export -f block_ids

# Block-path rules (protect block-*): exact 404 and prefix 403 win over PHP, then removed again.
step_site_blocks() {
  as_user "$SUB_USER" "cd /var/www/vhosts/$SITE/httpdocs && echo '<?php echo \"login-page\";' > wp-login.php \
    && mkdir -p wp-content/uploads private && echo '<?php echo \"uploaded-php\";' > wp-content/uploads/x.php \
    && echo plain-text > wp-content/uploads/a.txt && echo secret > private/index.html"
  check "before: /wp-login.php runs PHP (200)" bash -c "expect_eq 200 \$(status_of /wp-login.php) && web /wp-login.php"
  check "before: PHP in uploads runs (200)" bash -c "expect_eq 200 \$(status_of /wp-content/uploads/x.php)"
  check "protect block-add exact /wp-login.php (404)" m protect block-add "$SITE" /wp-login.php --match exact --status 404
  check "protect block-add prefix /wp-content/uploads *.php (403)" \
    m protect block-add "$SITE" /wp-content/uploads --match prefix --ext php --status 403
  check "protect block-add prefix /private (403)" m protect block-add "$SITE" /private --match prefix --status 403
  check "unsafe block path refused" bash -c "! m protect block-add $SITE '/a;return 200' 2>&1 && echo refused"
  check "nginx -t passes with block rules" bash -c "docker exec $BOX nginx -t 2>&1 | tail -n1"
  check "/wp-login.php answers 404" bash -c "wait_for 10 bash -c '[ \$(status_of /wp-login.php) = 404 ]'; expect_eq 404 \$(status_of /wp-login.php)"
  check "//wp-login.php and /wp-login%2ephp are blocked too" \
    bash -c "expect_eq 404 \$(status_of //wp-login.php) && expect_eq 404 \$(status_of /wp-login%2ephp)"
  check "PHP in uploads answers 403 (beats location ~ \\.php\$)" bash -c "expect_eq 403 \$(status_of /wp-content/uploads/x.php)"
  check "PHP in uploads with a path after it answers 403" bash -c "expect_eq 403 \$(status_of /wp-content/uploads/x.php/info)"
  check "non-PHP file in uploads still 200" bash -c "expect_eq 200 \$(status_of /wp-content/uploads/a.txt)"
  check "/private and /private/ answer 403" bash -c "expect_eq 403 \$(status_of /private) && expect_eq 403 \$(status_of /private/)"
  check "non-blocked PHP (/info.php) still 200" bash -c "expect_eq 200 \$(status_of /info.php) && web /info.php"
  check "action log has protect.block_add" bash -c "m action list --subscription $SITE --action protect.block_add --json | grep -q wp-login && echo logged"
  check "block-remove without --yes refused" bash -c "! m protect block-remove $SITE \$(block_ids | head -n1) 2>&1 && echo refused"
  check "protect block-remove every rule" bash -c "for id in \$(block_ids); do m protect block-remove $SITE \$id --yes >/dev/null || exit 1; done; m protect block-list $SITE"
  check "removed: /wp-login.php runs PHP again (200)" \
    bash -c "wait_for 10 bash -c '[ \$(status_of /wp-login.php) = 200 ]'; expect_eq 200 \$(status_of /wp-login.php) && web /wp-login.php"
  check "removed: PHP in uploads 200 again" bash -c "expect_eq 200 \$(status_of /wp-content/uploads/x.php)"
  as_user "$SUB_USER" "cd /var/www/vhosts/$SITE/httpdocs && rm -rf wp-login.php wp-content private"
}

# codes N PATH...: N parallel requests (round-robin over the paths), one status code per line.
codes() {
  local n=$1; shift
  local urls=() i
  for ((i = 0; i < n; i++)); do urls+=("http://$BOX_IP${@:$((i % $# + 1)):1}"); done
  printf '%s\n' "${urls[@]}" | xargs -P 20 -n 1 curl -sS --max-time 10 -H "Host: $SITE" -o /dev/null -w '%{http_code}\n'
}
# protect_set JSON: the site's protection (prints the stored settings).
protect_set() { m protect set "$SITE" --settings "$1" --json; }
export -f codes protect_set

# Rate limit (protect set level): dynamic requests over the limit get 429; static assets, image
# optimizer URLs and ACME challenges never count; the default level lets a heavy page through.
step_site_ratelimit() {
  as_user "$SUB_USER" "cd /var/www/vhosts/$SITE/httpdocs && mkdir -p _astro wp-content/themes/t \
    && echo 'x' > _astro/app.Bx9.js && echo 'a{}' > wp-content/themes/t/style.css && echo 'i' > _image"
  check "default level is normal (30 r/s, burst 120)" bash -c "m protect show $SITE --json | grep -q '\"level\": *\"normal\"' && m protect show $SITE --json | tr -d '\n '"
  check "default: 100 parallel dynamic requests all 200" bash -c "out=\$(codes 100 /info.php | sort | uniq -c); echo \"\$out\"; ! echo \"\$out\" | grep -vq ' 200$'"
  check "custom without rate/burst refused" bash -c "! protect_set '{\"level\":\"custom\"}' >/dev/null 2>&1 && echo refused"
  check "custom rate 0 refused" bash -c "! protect_set '{\"level\":\"custom\",\"rate\":0,\"burst\":5}' >/dev/null 2>&1 && echo refused"
  check "protect set custom rate 1 burst 5" protect_set '{"level":"custom","rate":1,"burst":5}'
  check "nginx -t passes with the limit zones" bash -c "docker exec $BOX nginx -t 2>&1 | tail -n1"
  check "custom: 40 dynamic requests from one IP get 429s" bash -c "wait_for 10 bash -c 'codes 30 /info.php | grep -q 429'; out=\$(codes 40 /info.php / | sort | uniq -c); echo \"\$out\"; echo \"\$out\" | grep -q ' 429$'"
  check "custom: 200 static asset requests from one IP all 200" bash -c "out=\$(codes 200 /style.css /logo.svg /_astro/app.Bx9.js /wp-content/themes/t/style.css /_image | sort | uniq -c); echo \"\$out\"; ! echo \"\$out\" | grep -vq ' 200$'"
  check "custom: ACME challenge exempt while the IP is limited (404, not 429)" bash -c "codes 20 /info.php >/dev/null; out=\$(codes 20 /.well-known/acme-challenge/e2e-token | sort | uniq -c); echo \"\$out\"; ! echo \"\$out\" | grep -vq ' 404$'"
  check "429s are in the site log (logs tail --status 429)" bash -c "m logs tail $SITE --kind access --status 429 --lines 5 | grep -q ' 429 ' && echo found"
  check "action log has protect.set" bash -c "m action list --subscription $SITE --action protect.set --json | grep -q protect.set && echo logged"
  check "protect set strict" protect_set '{"level":"strict"}'
  check "strict: 10 r/s burst 40 in the vhost" bash -c "docker exec $BOX grep -E 'rate=10r/s|burst=40 nodelay' /etc/nginx/metrial.d/$SITE.conf"
  check "protect set off: no limit_req in the vhost" bash -c "protect_set '{\"level\":\"off\"}' >/dev/null && ! docker exec $BOX grep -qE 'limit_req( zone|_zone)' /etc/nginx/metrial.d/$SITE.conf && echo none"
  check "back to the default protection" protect_set '{}'
  as_user "$SUB_USER" "cd /var/www/vhosts/$SITE/httpdocs && rm -rf _astro wp-content _image"
}

# mcp_as TOKEN TOOL ARGS_JSON: one MCP tools/call over HTTP; prints the JSON-RPC answer.
mcp_as() {
  boxsh "curl -sS --max-time 20 -H 'Authorization: Bearer $1' -H 'Content-Type: application/json' \
    -H 'Accept: application/json, text/event-stream' http://127.0.0.1:8080/mcp \
    -d '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"$2\",\"arguments\":$3}}'"
}

# owner_is SUBSCRIPTION EXPECTED: the subscription's customer_id (None = platform).
owner_is() {
  local out
  out=$(m subscription show "$1" --json) || return 1
  expect_eq "$2" "$(json_get "$out" "d['customer_id']")"
}

# visible_to TOKEN SUBSCRIPTION_ID yes|no: whether a customer token reaches the subscription.
visible_to() {
  local out err
  out=$(mcp_as "$1" subscription_show "{\"subscription\":$2}") || return 1
  err=$(json_get "$out" "d['result']['isError']")
  case "$3" in
    yes) expect_eq False "$err" ;;
    no) expect_eq True "$err" && json_get "$out" "d['result']['content'][0]['text']" ;;
  esac
}
export -f mcp_as owner_is visible_to

step_site_owner() {
  local out pid cid tok domain=platform.test
  out=$(m subscription create "$domain" --plan e2e --json 2>&1)
  if ! pid=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "subscription create $domain without a customer" bash -c "echo '$out'; false"
    return
  fi
  check "subscription create $domain without a customer: platform-owned" owner_is "$domain" None
  check "platform-owned site is served" box test -f "/etc/nginx/metrial.d/$domain.conf"
  cid=$(json_get "$(m customer show customer@e2e.test --json)" "d['id']")
  out=$(m token create e2e-owner --customer customer@e2e.test --json 2>&1)
  if ! tok=$(json_get "$out" "d['token']" 2>/dev/null); then
    check "customer token create" bash -c "echo '$out'; false"
    m subscription remove "$domain" --yes >/dev/null 2>&1
    return
  fi
  check "customer token reaches its own subscription" visible_to "$tok" "$SUB_ID" yes
  check "customer token cannot see the platform-owned subscription" visible_to "$tok" "$pid" no
  check "customer token's subscription list leaves it out" \
    bash -c "out=\$(mcp_as '$tok' subscription_list '{}'); echo \"\$out\" | grep -q '$SITE' && ! echo \"\$out\" | grep -q '$domain' && echo hidden"
  check "move $domain to the customer" m subscription update "$domain" --customer customer@e2e.test
  check "$domain belongs to the customer" owner_is "$domain" "$cid"
  check "customer token now reaches it" visible_to "$tok" "$pid" yes
  check "move $domain back to the platform (--customer none)" m subscription update "$domain" --customer none
  check "$domain is platform-owned again" owner_is "$domain" None
  check "customer token cannot see it any more" visible_to "$tok" "$pid" no
  check "action log has both owner changes" \
    bash -c "n=\$(m action list --subscription $domain --action subscription.update --json | grep -o '\"owner\"' | wc -l); [ \"\$n\" -ge 2 ] && echo \"\$n owner changes\""
  check "customer remove still refused while the customer has subscriptions" \
    bash -c "! m customer remove customer@e2e.test --yes 2>&1 && echo refused"
  m token revoke e2e-owner --yes >/dev/null 2>&1
  check "subscription remove $domain" m subscription remove "$domain" --yes
}
