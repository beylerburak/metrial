# Step: nginx's and PHP-FPM's logs live in a root-owned tree outside every home. A customer who
# replaces logs/, logs/access.log or logs/php-slow.log with a symlink must not make a root process
# (nginx master on start/reload/restart, FPM master writing the slow log, logrotate, the metrial
# helper) open anything through it. Also: the upgrade from the old layout, one nginx reload.
# The recording nginx wrapper writes under /var/log: the helper has a private /tmp.
# Self-contained (own plan and subscriptions), so it also runs alone: --only sitelogs

LG=logsec.test
LG2=logsec2.test
LG_EXTRA=extra.logsec.test
LG_ROOT=/var/log/metrial/sites
LG_VHOST=/etc/nginx/metrial.d
LG_USER=""

# lgweb HOST PATH [curl args]
lgweb() {
  local host=$1 path=$2; shift 2
  curl -sS --max-time 20 -H "Host: $host" "$@" "http://$BOX_IP$path"
}
export -f lgweb

lg_workers() { box pgrep -f 'nginx: worker process' | sort | tr '\n' ' '; }
export -f lg_workers

# Everything nginx is told about as a log file, on the server.
lg_nginx_logs() { box nginx -T 2>/dev/null | grep -E '^[[:space:]]*(access_log|error_log)[[:space:]]'; }
export -f lg_nginx_logs

step_sitelogs() {
  step "11 sitelogs"
  local out home victim_dir workers_before calls
  m plan list | grep -qw e2e-logsec || m plan create e2e-logsec --disk-mb 512 --domains 3 >/dev/null
  out=$(m subscription create "$LG" --plan e2e-logsec --json 2>&1)
  if ! LG_USER=$(json_get "$out" "d['sys_user']" 2>/dev/null); then
    check "subscription create $LG" bash -c "echo '$out'; false"
    return
  fi
  check "subscription create $LG ($LG_USER)" true
  check "additional domain $LG_EXTRA" m domain add "$LG" "$LG_EXTRA" --kind subdomain
  home=/var/www/vhosts/$LG
  as_user "$LG_USER" "printf '<?php sleep(7); echo \"slow-done\";' > $home/httpdocs/slow.php; printf 'hi' > $home/httpdocs/index.html"

  # ---- the tree
  check "log root is root:root 755" \
    bash -c "box stat -c '%U:%G %a' $LG_ROOT | grep -qx 'root:root 755' && echo ok"
  check "site folder is root:$LG_USER 750" \
    bash -c "box stat -c '%U:%G %a' $LG_ROOT/$LG | grep -qx 'root:$LG_USER 750' && echo ok"
  check "extra domain folder is root:$LG_USER 750" \
    bash -c "box stat -c '%U:%G %a' $LG_ROOT/$LG/$LG_EXTRA | grep -qx 'root:$LG_USER 750' && echo ok"
  check "log files are root:$LG_USER 640" bash -c \
    "n=\$(box stat -c '%U:%G %a' $LG_ROOT/$LG/access.log $LG_ROOT/$LG/error.log $LG_ROOT/$LG/php-slow.log \
       $LG_ROOT/$LG/$LG_EXTRA/access.log $LG_ROOT/$LG/$LG_EXTRA/error.log | grep -cx 'root:$LG_USER 640'); expect_eq 5 \"\$n\""
  check "nothing in the home is a log of nginx or the slow log" \
    bash -c "! box sh -c 'ls $home/logs/access.log $home/logs/error.log $home/logs/php-slow.log $home/logs/$LG_EXTRA 2>/dev/null' | grep -q ."

  # ---- what nginx and PHP-FPM are told
  check "nginx -T names no log file under the vhosts root; the tree's are there" \
    bash -c "l=\$(lg_nginx_logs); ! printf '%s' \"\$l\" | grep -q /var/www/vhosts \
      && printf '%s' \"\$l\" | grep -q '$LG_ROOT/$LG/access.log' && printf '%s' \"\$l\" | grep -q '$LG_ROOT/$LG/$LG_EXTRA/error.log' && echo ok"
  check "PHP pool: slowlog in the tree, no log path under the vhosts root" bash -c \
    "p=\$(box sh -c 'cat /etc/php/*/fpm/pool.d/metrial-$LG.conf'); printf '%s' \"\$p\" | grep -qx 'slowlog = $LG_ROOT/$LG/php-slow.log' \
      && ! printf '%s' \"\$p\" | grep -E '^(slowlog|access.log)' | grep -q /var/www/vhosts && echo ok"
  check "no pool of any site sets access.log" \
    bash -c "! box sh -c 'grep -rhE \"^[[:space:]]*access.log\" /etc/php/*/fpm/pool.d/ 2>/dev/null' | grep -q ."

  # ---- a request ends up in the tree, readable as the subscription user
  check "a request is written to the tree's access.log" \
    bash -c "lgweb $LG /logsec-probe-1 -o /dev/null; wait_for 5 box grep -q logsec-probe-1 $LG_ROOT/$LG/access.log && echo logged"
  check "a request for the extra domain is written to its own folder" \
    bash -c "lgweb $LG_EXTRA /logsec-probe-extra -o /dev/null; wait_for 5 box grep -q logsec-probe-extra $LG_ROOT/$LG/$LG_EXTRA/access.log && echo logged"
  check "metrial logs tail (reads as the user, through the group) shows it" \
    bash -c "m logs tail $LG --kind access --lines 50 | grep -q logsec-probe-1 && echo shown"
  check "the extra domain's log tail shows only its own request" \
    bash -c "out=\$(m logs tail $LG_EXTRA --kind access --lines 50); printf '%s' \"\$out\" | grep -q logsec-probe-extra && ! printf '%s' \"\$out\" | grep -q logsec-probe-1 && echo ok"
  check "the customer cannot write the tree, but can read the log" \
    bash -c "! as_user $LG_USER 'echo x >> $LG_ROOT/$LG/access.log' 2>/dev/null && as_user $LG_USER 'grep -q logsec-probe-1 $LG_ROOT/$LG/access.log' && echo ok"
  check "another subscription's user cannot read it" bash -c "
    m subscription create $LG2 --plan e2e-logsec >/dev/null 2>&1; u2=\$(m subscription show $LG2 --json | python3 -c 'import json,sys; print(json.load(sys.stdin)[\"sys_user\"])')
    ! as_user \$u2 'cat $LG_ROOT/$LG/access.log' 2>/dev/null && echo refused"

  # ---- the attack: symlinks where nginx's and FPM's roots used to open files
  victim=/etc/cron.d
  boxsh "rm -f $victim/logsec-*; ls $victim | sort | md5sum > /tmp/lg-cron-before"
  boxsh "install -d /srv/logsec-victim && echo keep > /srv/logsec-victim/php-error.log && chmod 644 /srv/logsec-victim/php-error.log && echo keep > /srv/logsec-victim/target && chmod 644 /srv/logsec-victim/target"
  as_user "$LG_USER" "cd $home && ln -sf $victim/logsec-access logs/access.log && ln -sf $victim/logsec-error logs/error.log \
    && ln -sf $victim/logsec-slow logs/php-slow.log && mkdir -p logs/$LG_EXTRA && ln -sf $victim/logsec-extra logs/$LG_EXTRA/access.log \
    && mv logs logs.real && ln -s $victim logs"
  check "customer replaced logs/ and the log files with symlinks into /etc/cron.d" \
    bash -c "box test -L $home/logs && box test -L $home/logs.real/access.log && echo set"
  check "nginx reload and restart open nothing through them" bash -c "
    box nginx -s reload && sleep 1 && box systemctl restart nginx && sleep 1 && lgweb $LG /logsec-probe-2 -o /dev/null
    [ \"\$(box sh -c 'ls $victim | sort | md5sum')\" = \"\$(box cat /tmp/lg-cron-before)\" ] && ! box sh -c 'ls $victim/logsec-*' 2>/dev/null && echo untouched"
  check "the request is still logged in the tree" \
    bash -c "wait_for 5 box grep -q logsec-probe-2 $LG_ROOT/$LG/access.log && echo logged"
  check "PHP-FPM reload and a slow request (7 s > 5 s): slow log in the tree, nothing through the symlinks" bash -c "
    box sh -c 'systemctl reload php*-fpm' && sleep 1
    [ \"\$(lgweb $LG /slow.php)\" = slow-done ] && wait_for 10 box grep -q slow.php $LG_ROOT/$LG/php-slow.log
    ! box sh -c 'ls $victim/logsec-*' 2>/dev/null && echo 'slowlog in the tree'"
  check "the slow log is readable through metrial (php-slow kind)" \
    bash -c "m logs tail $LG --kind php-slow --lines 5 | grep -q slow.php && echo shown"
  check "the metrial helper (restart: prepare, rotation, re-render check) opens nothing through them" bash -c "
    box systemctl restart metrial && wait_for 60 box curl -fsS http://127.0.0.1:8080/health >/dev/null
    sleep 5
    [ \"\$(box sh -c 'ls $victim | sort | md5sum')\" = \"\$(box cat /tmp/lg-cron-before)\" ] && echo untouched"

  # ---- logrotate: tree as root (no su), home's php-error.log as the user only
  check "policy: tree stanza without su, home stanza only php-error.log with su" bash -c "
    p=\$(box cat /etc/logrotate.d/metrial-$LG)
    printf '%s' \"\$p\" | grep -q '\"$LG_ROOT/$LG/\*.log\" \"$LG_ROOT/$LG/\*/\*.log\"' \
      && printf '%s' \"\$p\" | grep -q '\"$home/logs/php-error.log\"' && [ \"\$(printf '%s' \"\$p\" | grep -c '^    su ')\" = 1 ] \
      && ! printf '%s' \"\$p\" | grep -q '$home/logs/\*' && echo ok"
  # php-error.log of the hostile home: logs/ now points at a root-owned folder.
  as_user "$LG_USER" "cd $home && rm logs && ln -s /srv/logsec-victim logs"
  check "logrotate -f: tree rotated as root; php-error.log behind a customer symlink to a root file untouched" bash -c "
    box sh -c 'echo logsec-rotate-me >> $LG_ROOT/$LG/access.log'
    out=\$(box logrotate -f -v /etc/logrotate.d/metrial-$LG 2>&1); echo \"\$out\" | tail -n 3
    box test -f $LG_ROOT/$LG/access.log.1 && ! printf '%s' \"\$out\" | grep -qi 'insecure permissions' \
      && [ \"\$(box cat /srv/logsec-victim/php-error.log)\" = keep ] && ! box test -e /srv/logsec-victim/php-error.log.1 && echo rotated"
  check "rotated copy and log keep root:$LG_USER ownership; nginx keeps writing, the reader still reads" bash -c "
    box stat -c '%U:%G %a' $LG_ROOT/$LG/access.log | grep -qx 'root:$LG_USER 640' || { box stat -c '%U:%G %a' $LG_ROOT/$LG/access.log; false; }
    lgweb $LG /logsec-probe-3 -o /dev/null; wait_for 5 box grep -q logsec-probe-3 $LG_ROOT/$LG/access.log
    m logs tail $LG --kind access --lines 20 | grep -q logsec-probe-3 && echo ok"
  as_user "$LG_USER" "cd $home && rm logs && mv logs.real logs && rm -f logs/access.log logs/error.log logs/php-slow.log logs/$LG_EXTRA/access.log"

  # ---- upgrade from the old layout: vhost and pool name the home, no tree yet
  as_user "$LG_USER" "printf 'legacy\n' > $home/logs/access.log"
  boxsh "stat -c '%U %Y' $home/logs/access.log > /tmp/lg-legacy-stat; sha1sum $home/logs/access.log > /tmp/lg-legacy-sum"
  boxsh "sed -i 's#$LG_ROOT/$LG/#$home/logs/#g' $LG_VHOST/$LG.conf; sed -i 's#$LG_ROOT/$LG/$LG_EXTRA/#$home/logs/$LG_EXTRA/#g' $LG_VHOST/$LG_EXTRA.conf; \
         sed -i 's#^slowlog = .*#slowlog = $home/logs/php-slow.log#' /etc/php/*/fpm/pool.d/metrial-$LG.conf; \
         rm -rf $LG_ROOT/$LG $LG_ROOT/$LG2"
  # A recording wrapper around nginx: the helper's `nginx -t` / `nginx -s reload` calls are counted.
  docker exec -i "$BOX" bash -c 'cat > /usr/sbin/nginx.wrap && chmod 755 /usr/sbin/nginx.wrap && mv /usr/sbin/nginx /usr/sbin/nginx.real && mv /usr/sbin/nginx.wrap /usr/sbin/nginx && : > /var/log/lg-nginx-calls' <<'WRAP'
#!/bin/sh
echo "$*" >> /var/log/lg-nginx-calls
exec /usr/sbin/nginx.real "$@"
WRAP
  workers_before=$(lg_workers)
  check "restart: the tree is back for every subscription" bash -c "
    box systemctl restart metrial
    wait_for 90 box test -f $LG_ROOT/$LG/$LG_EXTRA/error.log && wait_for 90 box test -f $LG_ROOT/$LG2/access.log && echo created"
  check "restart: both stale vhosts and the pool point at the tree again" bash -c "
    wait_for 60 box grep -q '$LG_ROOT/$LG/access.log' $LG_VHOST/$LG.conf
    wait_for 60 box grep -q '$LG_ROOT/$LG/$LG_EXTRA/access.log' $LG_VHOST/$LG_EXTRA.conf
    ! lg_nginx_logs | grep -q /var/www/vhosts && box sh -c 'grep -qx \"slowlog = $LG_ROOT/$LG/php-slow.log\" /etc/php/*/fpm/pool.d/metrial-$LG.conf' && echo ok"
  sleep 4
  calls=$(box cat /var/log/lg-nginx-calls)
  check "the re-render cost one nginx test and one reload" \
    bash -c "t=\$(printf '%s\n' '$calls' | grep -cx -- '-t'); r=\$(printf '%s\n' '$calls' | grep -cx -- '-s reload'); echo \"-t x\$t, reload x\$r\"; [ \$t = 1 ] && [ \$r = 1 ]"
  check "workers were replaced by that reload, a request is logged in the tree" \
    bash -c "[ \"$workers_before\" != \"\$(lg_workers)\" ] && lgweb $LG /logsec-probe-4 -o /dev/null; wait_for 5 box grep -q logsec-probe-4 $LG_ROOT/$LG/access.log && echo logged"
  boxsh ": > /var/log/lg-nginx-calls"
  workers_before=$(lg_workers)
  check "a second restart changes nothing: no nginx test, no reload" bash -c "
    box systemctl restart metrial; sleep 8
    [ -z \"\$(box cat /var/log/lg-nginx-calls)\" ] && [ \"$workers_before\" = \"\$(lg_workers)\" ] && echo 'no reload'"
  check "the old home log is unchanged and still owned by the user (root never opened it)" bash -c "
    [ \"\$(box stat -c '%U %Y' $home/logs/access.log)\" = \"\$(box cat /tmp/lg-legacy-stat)\" ] \
      && box sha1sum -c /tmp/lg-legacy-sum >/dev/null && echo unchanged"
  boxsh "mv /usr/sbin/nginx.real /usr/sbin/nginx"


  # ---- removal: a subscription created and removed without a helper restart in between (after a
  # restart the helper's private mount namespace still holds the SFTP jail mount of older
  # subscriptions and the removal's umount fails; that is access.rs, not logs, so the earlier
  # ones are only removed best-effort at the end).
  m subscription create logsec3.test --plan e2e-logsec >/dev/null 2>&1
  check "a new site gets its tree" bash -c "box test -f $LG_ROOT/logsec3.test/access.log && echo created"
  check "subscription remove deletes the tree of the site only" bash -c "
    m subscription remove logsec3.test --yes >/dev/null && ! box test -e $LG_ROOT/logsec3.test && box test -d $LG_ROOT/$LG && echo removed"
  m subscription remove "$LG2" --yes >/dev/null 2>&1
  m subscription remove "$LG" --yes >/dev/null 2>&1
  boxsh "rm -rf /srv/logsec-victim /tmp/lg-* /var/log/lg-nginx-calls; rm -f /etc/cron.d/logsec-*"
}
