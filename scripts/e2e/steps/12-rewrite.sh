# Rewrite rules (protect rewrite-*): a WordPress-like site moved from Apache with the WP Hide &
# Security Enhancer .htaccess. The rules are translated from the file (dry run, then --apply) and
# must send every hidden path where Apache did: theme assets, /media/ uploads, the login page
# under its new name, the REST API, the admin under /bi-admin/ (whose index file is an internal
# redirect the rules must not see again), while the real paths answer 404 or redirect. Then
# manual rules: order, a 308 redirect (no CR/LF from captures), a capture that climbs out of the
# document root, invalid rules refused. Removing every rule restores the default site.

RW_SITE=rw.test
RW_DOCROOT=/var/www/vhosts/$RW_SITE/httpdocs

# rweb PATH [curl args]: request the rewrite site through nginx.
rweb() {
  local path=$1; shift
  curl -sS --max-time 10 -H "Host: $RW_SITE" "$@" "http://$BOX_IP$path"
}
rstatus() { rweb "$1" -o /dev/null -w '%{http_code}'; }
rlocation() { rweb "$1" -o /dev/null -w '%{redirect_url}'; }
# rbody PATH EXPECTED: the body contains EXPECTED (prints the body).
rbody() {
  local out
  out=$(rweb "$1")
  printf '%s\n' "$out"
  printf '%s' "$out" | grep -qF -- "$2"
}
rw_ids() {
  json_get "$(m protect rewrite-list "$RW_SITE" --json)" "'\n'.join(str(r['id']) for r in d)"
}
rw_nginx_ok() { docker exec "$BOX" nginx -t 2>&1 | tail -n1 | grep 'successful'; }
export RW_SITE
export -f rweb rstatus rlocation rbody rw_ids rw_nginx_ok

# The WP Hide block of the sites moved from Plesk (both real files merged), then WordPress's own.
rw_htaccess() {
  cat <<'HTACCESS'
# BEGIN WP Hide & Security Enhancer
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteBase /
RewriteCond %{ENV:REDIRECT_STATUS} 200
RewriteRule ^ - [L]

RewriteRule ^acmetheme/hidden-style-file.css /wp-content/themes/mytheme/style.css [END,QSA]
RewriteRule ^acmetheme/(.+) /wp-content/themes/mytheme/$1 [END,QSA]
RewriteRule ^([_0-9a-zA-Z-]+/)?secret-login.php(.*) /wp-login.php$2 [END,QSA]
RewriteCond %{ENV:REDIRECT_STATUS} ^$
RewriteRule ^([_0-9a-zA-Z-]+/)?wp-login.php /index.php?wph-throw-404 [END]
RewriteCond %{REQUEST_URI} /bi-admin$
RewriteRule ^(.*)$ /bi-admin/ [R=301,END]
RewriteRule ^([_0-9a-zA-Z-]+/)?bi-admin/(.*) /wp-admin/$2 [END,QSA]
RewriteCond %{ENV:REDIRECT_STATUS} ^$
RewriteRule ^wp-admin(.+) /index.php?wph-throw-404 [L]
RewriteRule ^media/(.+) /wp-content/uploads/$1 [END,QSA]
RewriteRule ^wp-content/uploads/(.+) /media/$1 [R=301,END,QSA]
RewriteRule ^api-json/(.*)? /index.php?rest_route=/$1 [END,QSA]
RewriteRule ^([_0-9a-zA-Z-]+/)?secret-login(.*) /wp-login.php$2 [END,QSA]
RewriteCond %{HTTP_USER_AGENT} (builtwith|wapalyzer) [NC]
RewriteRule ^ /wp-content/plugins/x/empty.html [END]
RewriteCond %{ENV:REDIRECT_STATUS} ^$
RewriteRule ^wp-content/(.+) /index.php?wph-throw-404 [END]
</IfModule>
# END WP Hide & Security Enhancer

# BEGIN WordPress
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteRule .* - [E=HTTP_AUTHORIZATION:%{HTTP:Authorization}]
RewriteBase /
RewriteRule ^index\.php$ - [L]
RewriteCond %{REQUEST_FILENAME} !-f
RewriteCond %{REQUEST_FILENAME} !-d
RewriteRule . /index.php [L]
</IfModule>
# END WordPress
HTACCESS
}

step_rewrite() {
  step "rewrite rules"
  m plan list | grep -qw e2e-rw || m plan create e2e-rw --disk-mb 512 --domains 2 >/dev/null
  check "subscription create $RW_SITE" m subscription create "$RW_SITE" --plan e2e-rw
  as_user "$(box stat -c %U "$RW_DOCROOT")" "cd $RW_DOCROOT && rm -f index.html \
    && mkdir -p wp-admin wp-content/themes/mytheme/js wp-content/uploads/2025/01 \
    && printf '%s' '<?php if (isset(\$_GET[\"wph-throw-404\"])) { http_response_code(404); echo \"wp-404\"; exit; } echo \"wp-index rest_route=\" . (\$_GET[\"rest_route\"] ?? \"-\") . \" per_page=\" . (\$_GET[\"per_page\"] ?? \"-\");' > index.php \
    && printf '%s' '<?php echo \"login-page action=\" . (\$_GET[\"action\"] ?? \"-\") . \" uri=\" . \$_SERVER[\"REQUEST_URI\"];' > wp-login.php \
    && printf '%s' '<?php echo \"admin-dashboard\";' > wp-admin/index.php \
    && printf '%s' '<?php echo \"admin-edit\";' > wp-admin/edit.php \
    && echo 'body{color:teal}' > wp-content/themes/mytheme/style.css \
    && echo 'theme-js' > wp-content/themes/mytheme/js/app.js \
    && echo 'jpeg-bytes' > wp-content/uploads/2025/01/photo.jpg"
  rw_htaccess | docker exec -i "$BOX" bash -c "cat > /tmp/rw.htaccess"
  boxsh "install -o \$(stat -c %U $RW_DOCROOT) -m 0644 /tmp/rw.htaccess $RW_DOCROOT/.htaccess"
  check "before: /secret-login is WordPress's index.php, not the login (nginx ignores .htaccess)" \
    bash -c "rbody /secret-login wp-index && ! rweb /secret-login | grep -q login-page"
  check "before: /wp-login.php runs PHP" bash -c "rbody /wp-login.php login-page"

  check "rewrite-import dry run lists the rules" bash -c \
    "out=\$(m protect rewrite-import $RW_SITE); printf '%s\n' \"\$out\"; printf '%s' \"\$out\" | grep -q 'dry run' \
     && printf '%s' \"\$out\" | grep -q 'regex ^/media/(.+) -> /wp-content/uploads/\$1'"
  check "dry run reviews the user-agent block, skips nothing else" bash -c \
    "out=\$(m protect rewrite-import $RW_SITE --json); json_get \"\$out\" \"(len(d['rewrites']), len(d['review']), d['applied'])\" | grep -x '(12, 2, False)'"
  check "dry run saved nothing" bash -c "m protect rewrite-list $RW_SITE | grep -x 'no rewrite rules'"
  check "rewrite-import --apply adds 12 rules" bash -c \
    "out=\$(m protect rewrite-import $RW_SITE --apply --json); json_get \"\$out\" \"d['added_rewrites']\" | grep -x 12"
  check "rewrite-import --apply again adds nothing (resumable)" bash -c \
    "out=\$(m protect rewrite-import $RW_SITE --apply --json); json_get \"\$out\" \"d['added_rewrites']\" | grep -x 0"
  check "nginx -t passes with the rules" rw_nginx_ok
  check "rules render behind the once-per-request gate" bash -c \
    "box grep -c 'if (\$mt_rw_pass) { break; }' /etc/nginx/metrial.d/$RW_SITE.conf"

  # Where requests go.
  check "hidden theme asset /acmetheme/js/app.js (200)" bash -c \
    "wait_for 10 bash -c '[ \$(rstatus /acmetheme/js/app.js) = 200 ]'; rbody /acmetheme/js/app.js theme-js"
  check "hidden style file /acmetheme/hidden-style-file.css (200)" bash -c "rbody /acmetheme/hidden-style-file.css 'color:teal'"
  check "/media/ image (200)" bash -c "rbody /media/2025/01/photo.jpg jpeg-bytes"
  check "/wp-content/uploads/ redirects 301 to /media/" bash -c \
    "expect_eq 301 \$(rstatus /wp-content/uploads/2025/01/photo.jpg) && rlocation /wp-content/uploads/2025/01/photo.jpg | grep '/media/2025/01/photo.jpg\$'"
  check "/secret-login runs wp-login.php (PHP, query kept)" bash -c "rbody '/secret-login?action=lostpassword' 'login-page action=lostpassword uri=/secret-login'"
  check "/secret-login.php runs wp-login.php too" bash -c "rbody /secret-login.php login-page"
  check "direct /wp-login.php is a 404 while /secret-login works" bash -c \
    "expect_eq 404 \$(rstatus /wp-login.php) && rbody /wp-login.php wp-404 && expect_eq 200 \$(rstatus /secret-login)"
  check "/api-json/ reaches index.php with rest_route (and the query)" bash -c \
    "rbody '/api-json/wp/v2/pages?per_page=5' 'rest_route=/wp/v2/pages per_page=5'"
  check "/bi-admin redirects 301 to /bi-admin/" bash -c "expect_eq 301 \$(rstatus /bi-admin) && rlocation /bi-admin | grep '/bi-admin/\$'"
  check "/bi-admin/ serves wp-admin/index.php (its index redirect skips the rules)" bash -c "rbody /bi-admin/ admin-dashboard"
  check "/bi-admin/edit.php runs PHP" bash -c "rbody /bi-admin/edit.php admin-edit"
  check "direct /wp-admin/ is a 404" bash -c "expect_eq 404 \$(rstatus /wp-admin/)"
  check "direct /wp-content/themes/... is a 404" bash -c "expect_eq 404 \$(rstatus /wp-content/themes/mytheme/style.css)"
  check "front page still WordPress (index.php)" bash -c "rbody / wp-index"
  check "ACME challenge path is never rewritten" bash -c \
    "expect_eq 404 \$(rstatus /.well-known/acme-challenge/none) && ! rweb /.well-known/acme-challenge/none | grep -q wp-"
  check "action log has protect.rewrite_import" bash -c \
    "m action list --subscription $RW_SITE --action protect.rewrite_import --json | grep -q rewrite_import && echo logged"

  # Manual rules: order, redirects, a capture that leaves the document root.
  check "rewrite-add exact /secret-login at position 1" m protect rewrite-add "$RW_SITE" /secret-login /index.php --position 1
  check "the first rule wins (/secret-login now index.php)" bash -c \
    "wait_for 10 bash -c 'rweb /secret-login | grep -q wp-index'; rbody /secret-login wp-index && m protect rewrite-list $RW_SITE | sed -n 2p | grep -q '/secret-login'"
  check "rewrite-add prefix /old/ -> /new/\$1 (308)" m protect rewrite-add "$RW_SITE" /old/ '/new/$1' --match prefix --redirect 308
  check "308 keeps the rest and the query" bash -c \
    "wait_for 10 bash -c '[ \$(rstatus /old/a/b) = 308 ]'; rlocation '/old/a/b?x=1' | grep '/new/a/b?x=1\$'"
  check "a CR/LF in the path never reaches the Location header" bash -c \
    "h=\$(rweb '/old/a%0d%0aSet-Cookie:%20x=1' -o /dev/null -D -); printf '%s\n' \"\$h\" | head -n1; ! printf '%s' \"\$h\" | grep -qi '^set-cookie'"
  check "rewrite-add regex ^/dl(.*) -> /wp-content/\$1" m protect rewrite-add "$RW_SITE" '^/dl(.*)' '/wp-content/$1' --position 1
  check "rewrite-add regex ^/x(.*) -> /\$1" m protect rewrite-add "$RW_SITE" '^/x(.*)' '/$1' --position 1
  boxsh "echo '<?php echo \"OUTSIDE\";' > /var/www/vhosts/$RW_SITE/out.php; chown \$(stat -c %U $RW_DOCROOT) /var/www/vhosts/$RW_SITE/out.php"
  check "a capture that climbs out of the docroot answers 400 (static and .php)" bash -c \
    "wait_for 10 bash -c '[ \$(rstatus /x..) = 400 ]'; expect_eq 400 \$(rstatus '/dl..') \
     && expect_eq 400 \$(rstatus '/x..') && expect_eq 400 \$(rstatus '/x../out.php') && ! rweb '/x../out.php' | grep -q OUTSIDE"
  check "nginx -t passes after the manual rules" rw_nginx_ok

  local conf=/etc/nginx/metrial.d/$RW_SITE.conf before
  before=$(box sha256sum "$conf")
  for bad in "^/a;return 200|/b" "^/a{2}|/b" "/a|/b\$uri" "^/(?=x)|/b" "^/(a)|/b\$2" "/a|https://evil.test/" "^/(a+)+|/b" "/a b|/b"; do
    check "invalid rule refused: ${bad%%|*} -> ${bad#*|}" bash -c "! m protect rewrite-add $RW_SITE '${bad%%|*}' '${bad#*|}' 2>&1"
  done
  check "duplicate pattern refused" bash -c "! m protect rewrite-add $RW_SITE /secret-login /x 2>&1"
  check "vhost unchanged after the refusals" bash -c "expect_eq '$before' \"\$(docker exec $BOX sha256sum $conf)\" >/dev/null && echo unchanged"
  check "nginx -t still passes" rw_nginx_ok

  check "rewrite-remove without --yes refused" bash -c "! m protect rewrite-remove $RW_SITE \$(rw_ids | head -n1) 2>&1"
  check "rewrite-remove every rule" bash -c \
    "for id in \$(rw_ids); do m protect rewrite-remove $RW_SITE \$id --yes >/dev/null || exit 1; done; m protect rewrite-list $RW_SITE"
  check "nginx -t passes after removal" rw_nginx_ok
  check "removed: default site again (/wp-login.php runs, /media/ and /secret-login are index.php)" bash -c \
    "wait_for 10 bash -c '[ \$(rstatus /wp-login.php) = 200 ]'; expect_eq 200 \$(rstatus /wp-login.php) \
     && rweb /media/2025/01/photo.jpg | grep -q wp-index && rweb /secret-login | grep -q wp-index \
     && ! box grep -q mt_rw_pass $conf && echo default"
  check "action log has protect.rewrite_remove" bash -c \
    "m action list --subscription $RW_SITE --action protect.rewrite_remove --json | grep -q rewrite_remove && echo logged"
  check "subscription remove $RW_SITE" m subscription remove "$RW_SITE" --yes
}
