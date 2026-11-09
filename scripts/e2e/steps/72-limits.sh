# Step 7b: plan limits, 0 = unlimited for every limit. A plan with all limits 0 takes several
# domains, databases and mailboxes; a count limit N is enforced at N (the error code names it).

LIM_SITE=unlimited.test

step_limits() {
  step "7b plan limits (0 = unlimited)"
  local out sid
  check "plan create with every limit 0" m plan create e2e-unlimited --disk-mb 0 --traffic-mb 0 \
    --domains 0 --databases 0 --mailboxes 0 --cpu-percent 0 --memory-mb 0 --tasks-max 0 \
    --backup-max-count 0 --backup-max-mb 0
  check "plan list shows the limits as unlimited" bash -c \
    "n=\$(m plan list | awk '\$2 == \"e2e-unlimited\" { for (i = 4; i <= 13; i++) if (\$i == \"unlimited\") c++; print c + 0 }'); expect_eq 10 \"\$n\""
  out=$(m subscription create "$LIM_SITE" --plan e2e-unlimited --json 2>&1)
  if ! sid=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "subscription create $LIM_SITE on the unlimited plan" bash -c "echo '$out'; false"
    m plan remove e2e-unlimited --yes >/dev/null 2>&1
    return
  fi
  check "subscription create $LIM_SITE on the unlimited plan (main domain counts)" echo "id $sid"
  local i
  for i in 1 2 3 4; do
    check "domain add extra$i.$LIM_SITE (unlimited domains)" \
      m domain add "$LIM_SITE" "extra$i.$LIM_SITE" --kind subdomain
  done
  check "subscription has 5 domains" bash -c \
    "n=\$(m domain list $LIM_SITE --json | python3 -c 'import json,sys; print(len(json.load(sys.stdin)))'); expect_eq 5 \"\$n\""
  for i in 1 2 3; do
    check "database create lim$i (unlimited databases)" m database create "$LIM_SITE" "lim$i" --engine mysql
  done
  if box test -f /etc/dovecot/dovecot.conf; then
    check "mail enable $LIM_SITE" m mail enable "$LIM_SITE"
    for i in 1 2 3; do
      check "mailbox create box$i@$LIM_SITE (unlimited mailboxes, no disk limit)" \
        m mailbox create "box$i@$LIM_SITE"
    done
  else
    skip "mailboxes on the unlimited plan" "mail stack not installed"
  fi

  # N is enforced at N: 5 domains used, limit 5 -> the sixth is refused with domain_limit.
  check "plan update --domains 5" m plan update e2e-unlimited --domains 5
  check "sixth domain refused at limit 5 (domain_limit)" bash -c \
    "out=\$(m domain add $LIM_SITE extra5.$LIM_SITE --kind subdomain --json 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'the plan allows 5 domain' && echo refused"
  check "plan update --domains 0 (unlimited again)" m plan update e2e-unlimited --domains 0
  check "sixth domain accepted again" m domain add "$LIM_SITE" "extra5.$LIM_SITE" --kind subdomain

  check "subscription remove $LIM_SITE" m subscription remove "$LIM_SITE" --yes
  check "plan remove e2e-unlimited" m plan remove e2e-unlimited --yes
}
