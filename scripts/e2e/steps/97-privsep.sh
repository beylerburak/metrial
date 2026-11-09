# Step 11: privilege separation (docs/privilege-separation.md). The panel's web process runs as
# `metrial` without capabilities; the root helper answers only root and `metrial`, refuses
# hand-crafted requests that a correct panel never sends, and the panel still works through it
# (the other groups are the regression suite; they drive the CLI, which also goes through the
# helper, and the HTTP API). Ends with an in-place upgrade from a root-mode install.

PS_SOCK=/run/metrial/helper.sock
PS_SITE=privsep.test
PS_OTHER=privsep-other.test

# probe AS_USER 'REQUEST-JSON' [BOX_FILE]: send a raw request to the helper as AS_USER.
probe() {
  box runuser -u "$1" -- python3 -I /opt/privsep_probe.py "$PS_SOCK" "$2" ${3:+"$3"}
}
# refused AS_USER 'REQUEST-JSON': the helper answered with a refusal (boundary check).
refused() {
  local out
  out=$(probe "$@") || { echo "$out"; return 1; }
  echo "$out" | grep -q '"kind":"refused"' || { echo "not refused: $out"; return 1; }
  echo "$out" | head -c 160
}
# denied AS_USER 'REQUEST-JSON': an error answer (refused, or the engine's invalid-path check).
denied() {
  local out
  out=$(probe "$@") || { echo "$out"; return 1; }
  echo "$out" | grep -q '^{"err"' && echo "$out" | grep -qE '"kind":"(refused|invalid)"' \
    || { echo "not denied: $out"; return 1; }
  echo "$out" | head -c 160
}
panel_pid() { box systemctl show metrial.service -p MainPID --value; }
helper_pid() { box systemctl show metrial-helper.service -p MainPID --value; }
proc_field() { # PID FIELD
  box awk -v f="$2:" '$1==f {print $2}' "/proc/$1/status"
}
caps_zero() {
  local pid; pid=$(panel_pid)
  local eff prm amb
  eff=$(proc_field "$pid" CapEff); prm=$(proc_field "$pid" CapPrm); amb=$(proc_field "$pid" CapAmb)
  [ "$eff" = 0000000000000000 ] && [ "$prm" = 0000000000000000 ] && [ "$amb" = 0000000000000000 ] \
    && echo "CapEff=$eff CapPrm=$prm CapAmb=$amb" \
    || { echo "CapEff=$eff CapPrm=$prm CapAmb=$amb"; return 1; }
}
sub_user() { # DOMAIN -> sys_user
  json_get "$(m subscription show "$1" --json)" "d['sys_user']"
}
export PS_SOCK
export -f probe refused denied panel_pid helper_pid proc_field caps_zero sub_user

step_privsep() {
  step "11 privilege separation"
  # Not /tmp: it is a tmpfs on some systems and would hide what docker cp put underneath.
  docker cp "$E2E/privsep_probe.py" "$BOX:/opt/privsep_probe.py" >/dev/null
  box chmod 644 /opt/privsep_probe.py

  check "metrial-helper.service and metrial.service are active" \
    bash -c "box systemctl is-active metrial-helper metrial | sort -u | tr '\n' ' ' | grep -qx 'active ' && echo active"
  check "panel process runs as metrial" \
    bash -c "u=\$(box ps -o user= -p \$(panel_pid)); expect_eq metrial \"\$u\""
  check "panel process has no capabilities (CapEff/CapPrm/CapAmb 0)" caps_zero
  check "panel unit: User=metrial, empty capability bounding set, NoNewPrivileges" bash -c \
    "box systemctl show metrial -p User -p CapabilityBoundingSet -p NoNewPrivileges | sort | tr '\n' ' ' | grep -q 'CapabilityBoundingSet= NoNewPrivileges=yes User=metrial' && echo ok"
  check "helper runs as root" bash -c "u=\$(box ps -o user= -p \$(helper_pid)); expect_eq root \"\$u\""
  check "socket is 0660 root:metrial in a 0750 root:metrial folder" bash -c \
    "expect_eq '660 root metrial|750 root metrial' \"\$(box stat -c '%a %U %G' $PS_SOCK)|\$(box stat -c '%a %U %G' /run/metrial)\""
  check "secret key is 0640 root:metrial" bash -c \
    "expect_eq '640 root metrial' \"\$(box stat -c '%a %U %G' /etc/metrial/secret.key)\""
  check "backup folder belongs to metrial" bash -c \
    "expect_eq 'metrial metrial' \"\$(box stat -c '%U %G' /var/lib/metrial/backups)\""
  check "doctor: privsep checks pass" bash -c \
    "m doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); c=[x for x in d[\"checks\"] if x[\"id\"].startswith(\"privsep.\")]; bad=[x for x in c if x[\"status\"]!=\"pass\"]; print(len(c), \"checks\", bad); sys.exit(1 if bad or len(c)<3 else 0)'"
  check "the panel user cannot read private keys, the firewall state or app secrets" bash -c \
    "! box runuser -u metrial -- sh -c 'cat /var/lib/metrial/tls/*/*/privkey.pem' >/dev/null 2>&1 && ! box runuser -u metrial -- ls /var/lib/metrial/security /etc/metrial/app-env >/dev/null 2>&1 && ! box runuser -u metrial -- cat /etc/shadow >/dev/null 2>&1 && echo denied"

  # Two subscriptions: their users are the customers the socket must be closed to. The plan,
  # the customer and api_upload come from the site group (created here when run alone).
  declare -F api_upload >/dev/null || . "$E2E/steps/10-site.sh"
  m plan create e2e --disk-mb 2048 --domains 3 --databases 5 --mailboxes 5 >/dev/null 2>&1
  m customer create "E2E Customer" --email customer@e2e.test >/dev/null 2>&1
  m subscription create "$PS_SITE" --customer customer@e2e.test --plan e2e --json >/dev/null 2>&1
  m subscription create "$PS_OTHER" --customer customer@e2e.test --plan e2e --json >/dev/null 2>&1
  local u1 u2
  u1=$(sub_user "$PS_SITE" 2>/dev/null); u2=$(sub_user "$PS_OTHER" 2>/dev/null)
  check "two subscriptions for the probes ($u1, $u2)" bash -c "[ -n '$u1' ] && [ -n '$u2' ] && box id $u1 && box id $u2 >/dev/null"

  say "Who may connect"
  check "the panel user gets an answer (meta.ping)" bash -c "probe metrial '{\"meta\":\"ping\"}' | grep -q '\"uid\":0' && echo pong"
  check "customer $u1 cannot open the socket" bash -c \
    "out=\$(probe $u1 '{\"meta\":\"ping\"}'); rc=\$?; [ \$rc = 2 ] && echo \"\$out\" | grep -qi 'permission denied' && echo \"\$out\""
  check "nobody cannot open the socket" bash -c \
    "out=\$(probe nobody '{\"meta\":\"ping\"}'); rc=\$?; [ \$rc = 2 ] && echo \"\$out\" | grep -qi 'CONNECT_ERROR.*permission denied' && echo \"\$out\""
  # A user in group metrial passes the file permissions; SO_PEERCRED still turns it away.
  box bash -c 'id mt-intruder >/dev/null 2>&1 || useradd --system -M -s /usr/sbin/nologin -G metrial mt-intruder'
  check "a member of group metrial (not the panel user) is dropped by the peer check" bash -c \
    "out=\$(probe mt-intruder '{\"meta\":\"ping\"}'); rc=\$?; [ \$rc = 3 ] && echo \"\$out\" && box journalctl -u metrial-helper --no-pager | grep -q 'refused connection from uid' && echo logged"
  box userdel mt-intruder >/dev/null 2>&1

  say "Hand-crafted requests as the panel user"
  check "unknown operation (shell) is refused" refused metrial '{"shell":{"cmd":"id"}}'
  check "unknown field is refused" refused metrial '{"git":{"public_key":{"domain":"'"$PS_SITE"'","user":"'"$u1"'","path":"/root"}}}'
  check "user root for a site is refused" refused metrial '{"git":{"public_key":{"domain":"'"$PS_SITE"'","user":"root"}}}'
  check "another customer's user for a site is refused" refused metrial '{"git":{"public_key":{"domain":"'"$PS_SITE"'","user":"'"$u2"'"}}}'
  check "domain with shell metacharacters is refused" refused metrial '{"git":{"public_key":{"domain":"a.test;id","user":"'"$u1"'"}}}'
  privsep_crafted "$u1" "$u2"
  check "refusals are logged by the helper" bash -c \
    "box journalctl -u metrial-helper --no-pager | grep -c 'refused' | grep -qv '^0$' && echo logged"
  check "nothing outside the homes was touched (/etc/shadow, root's home)" bash -c \
    "box stat -c '%U %a' /etc/shadow | grep -q '^root' && ! box test -e /etc/metrial-pwned && echo intact"

  say "The panel through its HTTP API (as metrial, via the helper)"
  api_login >/dev/null 2>&1
  local sid
  sid=$(json_get "$(m subscription show "$PS_SITE" --json)" "d['id']" 2>/dev/null)
  boxsh "printf 'privsep %s\n' \$(date +%s) > /root/privsep.txt"
  check "upload through the file API lands as $u1" bash -c \
    "api_upload $sid httpdocs/privsep.txt /root/privsep.txt >/dev/null && expect_eq $u1 \"\$(box stat -c %U /var/www/vhosts/$PS_SITE/httpdocs/privsep.txt)\""
  check "download through the file API" bash -c \
    "boxsh \"curl -fsS -b $JAR 'http://127.0.0.1:8080/api/subscriptions/$sid/files/download?path=httpdocs/privsep.txt'\" | grep -q '^privsep '&& echo ok"
  check "suspend and resume through the HTTP API" bash -c \
    "api POST /subscriptions/$sid/suspend | grep -q '\"suspended\"' && api POST /subscriptions/$sid/resume | grep -q '\"active\"' && echo ok"

  privsep_upgrade "$u1"

  m subscription remove "$PS_SITE" --yes >/dev/null 2>&1
  m subscription remove "$PS_OTHER" --yes >/dev/null 2>&1
}

# Requests per area whose arguments are wrong in a way only an attacker would send them. Each
# must come back as an error (refused at the boundary, or rejected by the engine's own checks)
# and leave no trace.
privsep_crafted() {
  local u1=$1 u2=$2
  local lim='{"text_bytes":4096,"upload_bytes":4096,"archive_bytes":4096,"entries":10,"depth":4}'
  local conf='{"name":"'"$PS_SITE"'","main":"'"$PS_SITE"'","sys_user":"'"$u1"'","target":{"Files":{"docroot":"../../etc"}},"www":false,"force_https":false,"hsts":false,"http3":false,"cert":null,"suspended":false,"php":false,"app":null,"webmail":false}'
  local cert='{"name":"'"$PS_SITE"'","main":"'"$PS_SITE"'","sys_user":"'"$u1"'","target":{"Files":{"docroot":"httpdocs"}},"www":false,"force_https":true,"hsts":false,"http3":false,"cert":{"private_key":"/etc/shadow","fullchain":"/etc/shadow","info":{"domains":["'"$PS_SITE"'"],"expires_at":0}},"suspended":false,"php":false,"app":null,"webmail":false}'
  check "files: read ../../etc/shadow is refused" denied metrial \
    '{"files":{"site":{"domain":"'"$PS_SITE"'","user":"'"$u1"'"},"limits":'"$lim"',"op":{"read_text":{"path":"../../etc/shadow"}}}}'
  check "files: another customer's site with this customer's user is refused" refused metrial \
    '{"files":{"site":{"domain":"'"$PS_OTHER"'","user":"'"$u1"'"},"limits":'"$lim"',"op":{"list":{"path":""}}}}'
  check "site: docroot ../../etc is refused" refused metrial \
    '{"site":{"vhost_prepare":{"conf":'"$conf"'}}}'
  check "site: certificate path /etc/shadow is refused" refused metrial \
    '{"site":{"vhosts_apply":{"sites":[{"conf":'"$cert"',"protection":{},"auth":null}]}}}'
  check "site: provisioning a site for root is refused" refused metrial \
    '{"site":{"provision":{"spec":{"domain":"pwn.test","sys_user":"root","php_version":null}}}}'
  check "site: removing a site with another customer's user is refused (folder stays)" bash -c \
    "refused metrial '{\"site\":{\"remove\":{\"domain\":\"$PS_SITE\",\"user\":\"$u2\"}}}' && box test -d /var/www/vhosts/$PS_SITE/httpdocs && echo 'still there'"
  check "units: a cron job as root is refused" refused metrial \
    '{"units":{"cron_install":{"job":{"main":"'"$PS_SITE"'","id":1,"user":"root","schedule":"* * * * *","command":"touch /etc/metrial-pwned","timeout_secs":60,"limits":{"memory_mb":null,"cpu_percent":null,"tasks_max":null}},"enabled":true}}}'
  check "panel: a host with a path or shell characters, or a short name, is refused" bash -c \
    "refused metrial '{\"panel\":{\"set_host\":{\"host\":\"../../etc/x;id\",\"tls\":false,\"contact\":null}}}' && refused metrial '{\"panel\":{\"set_host\":{\"host\":\"server1\",\"tls\":false,\"contact\":null}}}' && echo refused"
  check "panel: an unknown field (a path) is refused" refused metrial \
    '{"panel":{"set_host":{"host":"x.e2e.test","tls":false,"contact":null,"vhost":"/etc/passwd"}}}'
  check "mail: a mail host name with a newline (postconf injection) is refused" refused metrial \
    '{"mail":{"set_hostname":{"name":"a.test\\nrelayhost=evil"}}}'
  check "access: a terminal for another customer's user is refused" refused metrial \
    '{"access":{"terminal":{"domain":"'"$PS_SITE"'","user":"'"$u2"'","rows":24,"cols":80}}}'
  check "logs: log kind ../../etc/shadow is refused" refused metrial \
    '{"logs":{"read":{"main":"'"$PS_SITE"'","domain":"'"$PS_SITE"'","user":"'"$u1"'","query":{"kind":"../../etc/shadow"}}}}'
  check "mail: DKIM selector ../x is refused" refused metrial \
    '{"mail":{"dkim_generate":{"domain":"'"$PS_SITE"'","selector":"../x"}}}'
  check "firewall: a ban with an nft injection is refused" refused metrial \
    '{"firewall":{"ban":{"ip":"1.2.3.4; flush ruleset","seconds":60}}}'
  check "the firewall table is still there" bash -c "box nft list tables | grep -q 'inet metrial' && echo present || echo 'no table (firewall never applied)'"
}

# In-place upgrade: turn the box back into a root-mode install (old unit, root-owned key and
# backups, no helper), check that the panel runs as root, then re-run install.sh.
privsep_upgrade() {
  local u1=$1
  say "Upgrade from a root-mode install"
  boxsh '
    set -e
    cat > /etc/systemd/system/metrial.service <<UNIT
[Unit]
Description=metrial hosting panel (root mode, before privilege separation)
After=network-online.target postgresql.service
Requires=postgresql.service
[Service]
Type=simple
EnvironmentFile=/etc/metrial/metrial.env
WorkingDirectory=/var/lib/metrial
ExecStart=/usr/local/lib/metrial/metrial serve
User=root
[Install]
WantedBy=multi-user.target
UNIT
    systemctl disable --now metrial-helper.service >/dev/null 2>&1
    rm -f /etc/systemd/system/metrial-helper.service
    chown root:root /etc/metrial/secret.key && chmod 600 /etc/metrial/secret.key
    chown -R root:root /var/lib/metrial/backups
    systemctl daemon-reload && systemctl restart metrial
  ' >/dev/null 2>&1
  check "root mode: the panel runs as root without a helper" bash -c \
    "wait_for 30 docker exec $BOX curl -fsS http://127.0.0.1:8080/health >/dev/null; u=\$(box ps -o user= -p \$(panel_pid)); expect_eq root \"\$u\" && ! box test -S $PS_SOCK && echo 'no helper'"
  local log=$E2E_TMP/install-upgrade.log
  check "install.sh upgrades it in place" bash -c \
    "box /root/install.sh --yes --binary /root/metrial --hostname panel.e2e.test --email e2e@example.test --mariadb --postgres-customers --build-tools $MAIL_OPT >$log 2>&1; rc=\$?; tail -n 2 $log; exit \$rc"
  check "after the upgrade: panel as metrial, helper as root" bash -c \
    "expect_eq 'metrial root' \"\$(box ps -o user= -p \$(panel_pid)) \$(box ps -o user= -p \$(helper_pid))\""
  check "after the upgrade: no capabilities" caps_zero
  check "after the upgrade: key 640 root:metrial, backups metrial" bash -c \
    "expect_eq '640 root metrial|metrial' \"\$(box stat -c '%a %U %G' /etc/metrial/secret.key)|\$(box stat -c '%U' /var/lib/metrial/backups)\""
  check "after the upgrade: existing sites and files are intact" bash -c \
    "box test -f /var/www/vhosts/$PS_SITE/httpdocs/privsep.txt && expect_eq $u1 \"\$(box stat -c %U /var/www/vhosts/$PS_SITE/httpdocs/privsep.txt)\""
  check "after the upgrade: stored secrets still open (doctor secrets.match)" bash -c \
    "m doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); bad=[c for c in d[\"checks\"] if c[\"id\"].startswith((\"secrets.\",\"privsep.\")) and c[\"status\"]==\"fail\"]; print(bad or \"ok\"); sys.exit(1 if bad else 0)'"
}
