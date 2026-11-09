# Step 5: suspend stops the site serving its content; resume brings it back.

step_suspend() {
  step "5 suspend/resume"
  [ -n "$SUB_ID" ] || { skip "suspend" "no subscription from step 1"; return; }
  check "before: site serves index.html" bash -c "web / | grep -q 'hello e2e' && echo serving"
  check "subscription suspend" m subscription suspend "$SITE"
  check "suspended: content is no longer served (HTTP $(web / -o /dev/null -w '%{http_code}'))" bash -c \
    "code=\$(web / -o /tmp/e2e-susp.html -w '%{http_code}'); ! grep -q 'hello e2e' /tmp/e2e-susp.html && [ \"\$code\" != 200 ] && echo \"HTTP \$code\""
  check "suspended: PHP is not executed either" bash -c "! web /info.php | grep -q 'php-42'; echo blocked"
  check "suspended: subscription status is suspended" bash -c \
    "out=\$(m subscription show $SITE --json); json_get \"\$out\" \"d['status']\" | grep -qx suspended && echo suspended"
  check "subscription resume" m subscription resume "$SITE"
  check "resumed: site serves index.html again" bash -c "wait_for 10 bash -c \"curl -sS -H 'Host: $SITE' http://$BOX_IP/ | grep -q 'hello e2e'\" && echo serving"
  check "resumed: PHP runs again" bash -c "out=\$(web /info.php); [ \"\$out\" = php-42-fpm-fcgi ] && echo \"\$out\""
}
