# Step 8b: compose stacks. A compose file in a site's per-site git release (three services: a
# "db" with a healthcheck, a "web" built from a Dockerfile that waits for db to be healthy, a
# sidecar in web's network namespace, all sharing one named volume) runs as one Podman pod of
# the subscription user with one unit per service. Checked: service-name DNS, the shared
# volume under the home, depends_on service_healthy, network_mode service:, a domain route
# through nginx plus a path route (/dbapi/ -> db, prefix stripped), every process as the user, secrets only in root-only env files, refusals of
# privileged and host networking, a redeploy after git deploy, down/up, removal.

CS_SITE=cs.test
CS_STACK=$CS_SITE/app
export CS_SITE CS_STACK

cs_serves() { # TEXT: the routed domain answers with TEXT
  curl -sS --max-time 10 -H "Host: $CS_SITE" "http://$BOX_IP/index.html" | grep -q "$1"
}

cs_repo() { # VERSION: commit the stack and push it to /srv/e2e-cs.git
  local owner=${CS_USER:-}
  boxsh "set -e
    git config --global --get-all safe.directory | grep -qx /srv/e2e-cs.git || git config --global --add safe.directory /srv/e2e-cs.git
    mkdir -p /srv/e2e-cs/web && cd /srv/e2e-cs
    [ -d .git ] || git init -q -b main
    cat > web/Dockerfile <<'D'
FROM docker.io/library/busybox:1.36
COPY index.html /app/index.html
D
    echo '$1' > web/index.html
    cat > compose.yaml <<'Y'
services:
  db:
    image: docker.io/library/busybox:1.36
    restart: unless-stopped
    init: true
    command: [sh, -c, 'mkdir -p /www && echo db-\${GREETING:-none} > /www/db.txt && echo ready > /shared/db-ready && sleep 3 && exec httpd -f -p 8081 -h /www']
    volumes: [shared:/shared]
    healthcheck:
      test: [CMD, wget, -qO-, http://127.0.0.1:8081/db.txt]
      interval: 2s
      retries: 30
  web:
    build: ./web
    restart: unless-stopped
    init: true
    depends_on:
      db:
        condition: service_healthy
    environment:
      SECRET_TOKEN: \${TOKEN:?set TOKEN}
    command: [sh, -c, 'cp /app/index.html /shared/index.html; printf %s \"\$\$SECRET_TOKEN\" > /shared/token.txt; id -u > /shared/uid.txt; wget -qO /shared/from-db.txt http://db:8081/db.txt; cp /shared/db-ready /shared/seen-ready.txt; echo web-started; exec httpd -f -v -p 8080 -h /shared']
    volumes: [shared:/shared]
    mem_limit: 128m
    labels: [traefik.enable=true]
  sidecar:
    image: docker.io/library/busybox:1.36
    restart: unless-stopped
    network_mode: service:web
    depends_on: [web]
    init: true
    command: [sh, -c, 'while true; do wget -qO /shared/sidecar.tmp http://localhost:8080/index.html && mv /shared/sidecar.tmp /shared/sidecar.txt; sleep 2; done']
    volumes: [shared:/shared]
volumes:
  shared:
Y
    git add -A && git -c user.email=e2e@e2e.test -c user.name=e2e commit -q --allow-empty -m '$1'
    if [ -d /srv/e2e-cs.git ]; then git push -q /srv/e2e-cs.git main; else git clone -q --bare . /srv/e2e-cs.git; fi
    chmod -R a+rX /srv/e2e-cs.git
    if [ -n '$owner' ]; then chown -R '$owner': /srv/e2e-cs.git; fi
    echo pushed"
}

cs_units() { # the pod and the service units are active
  local id=$1 u
  for u in "metrial-stack-$id.service" "metrial-stack-$id.db.service" "metrial-stack-$id.web.service" "metrial-stack-$id.sidecar.service"; do
    [ "$(box systemctl is-active "$u")" = active ] || { echo "$u: $(box systemctl is-active "$u")"; return 1; }
  done
  echo "pod + db, web, sidecar active"
}

cs_vol() { echo "/var/www/vhosts/$CS_SITE/stacks/app/volumes/shared"; }

cs_runs_as_user() { # every process in the stack's units belongs to the subscription user
  local id=$1 pids users
  pids=$(box bash -c "for u in metrial-stack-$id.service metrial-stack-$id.db.service metrial-stack-$id.web.service metrial-stack-$id.sidecar.service; do cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value \$u)/cgroup.procs; done" | tr '\n' ',' | sed 's/,$//')
  [ -n "$pids" ] || { echo "no processes"; return 1; }
  users=$(box ps -o user=,comm= -p "$pids")
  echo "$users" | grep -q httpd || { echo "no httpd: $users"; return 1; }
  echo "$users" | awk '{print $1}' | sort -u | tr '\n' ' '
  ! echo "$users" | awk '{print $1}' | grep -vqx "$CS_USER"
}

cs_refused() { # FILE NEEDLE: check and create fail with a validation error naming the key
  local out rc
  out=$(m stack check "$CS_SITE" --file "$1" 2>&1); rc=$?
  [ "$rc" = 2 ] && echo "$out" | grep -q "$2" || { echo "check: rc=$rc $out"; return 1; }
  out=$(m stack create "$CS_SITE" bad --file "$1" 2>&1); rc=$?
  [ "$rc" = 2 ] && echo "$out" | grep -q "$2" || { echo "create: rc=$rc $out"; return 1; }
  ! m stack list "$CS_SITE" --json | grep -q '"name": *"bad"' || { echo "stack bad was saved"; return 1; }
  echo "refused: $2"
}

cs_path() { # TEXT: /dbapi/db.txt of the routed domain answers with TEXT (db's own /db.txt)
  curl -sS --max-time 10 -H "Host: $CS_SITE" "http://$BOX_IP/dbapi/db.txt" | grep -q "$1"
}

cs_rs_active() { # ID SERVICE
  [ "$(box systemctl is-active "metrial-stack-$1.$2.service")" = active ]
}

cs_rs_kill() { # ID SERVICE: SIGKILL the container as the subscription user
  box runuser -u "$CS_USER" -- bash -c "cd /tmp; XDG_RUNTIME_DIR=/run/metrial-containers/$CS_USER podman --root /var/lib/metrial/containers/$CS_USER/storage --runroot /run/metrial-containers/$CS_USER --cgroup-manager=cgroupfs --events-backend=file kill -s KILL s$1-$2" >/dev/null
}

cs_rs_restarted() { # ID SERVICE: systemd restarted the unit and it is active again
  local u=metrial-stack-$1.$2.service
  [ "$(box systemctl show -p NRestarts --value "$u")" -ge 1 ] && [ "$(box systemctl is-active "$u")" = active ]
}

export -f cs_serves cs_path cs_units cs_vol cs_runs_as_user cs_repo cs_refused cs_rs_active cs_rs_kill cs_rs_restarted

step_compose() {
  step "8b compose stacks (rootless Podman pod)"
  check "a git repository with compose.yaml and a Dockerfile service" cs_repo version-one
  if ! box grep -q '^METRIAL_GIT_ALLOW_FILE=' /etc/metrial/metrial.env; then
    check "file:// repositories allowed for the test" bash -c \
      "docker exec $BOX bash -c 'echo METRIAL_GIT_ALLOW_FILE=\"1\" >> /etc/metrial/metrial.env; systemctl restart metrial' && wait_for 30 docker exec $BOX curl -fsS http://127.0.0.1:8080/health"
  fi
  local out
  out=$(m subscription create "$CS_SITE" --plan e2e --json 2>&1)
  if ! CS_USER=$(json_get "$out" "d['sys_user']" 2>/dev/null); then
    check "subscription create $CS_SITE" bash -c "echo '$out'; false"
    return
  fi
  export CS_USER
  boxsh "chown -R $CS_USER: /srv/e2e-cs.git"
  check "git connect + deploy $CS_SITE (compose.yaml in the live release)" bash -c \
    "m git connect $CS_SITE --url file:///srv/e2e-cs.git --branch main >/dev/null && m git deploy $CS_SITE >/dev/null && docker exec $BOX test -f /var/www/vhosts/$CS_SITE/httpdocs/compose.yaml && echo released"
  boxsh "printf 'TOKEN=s3cret-compose-e2e\nGREETING=hello\n' > /root/cs.env"
  check "stack check lists db, web, sidecar and ignores labels" bash -c \
    "out=\$(m stack check $CS_SITE --site $CS_SITE --path compose.yaml --env-file /root/cs.env); echo \"\$out\" | grep -q '^sidecar' && echo \"\$out\" | grep -q 'labels is ignored' && echo \"\$out\" | grep -c 'busybox'"
  check "stack create from the site's release (secret TOKEN)" bash -c \
    "m stack create $CS_SITE app --site $CS_SITE --path compose.yaml --env-file /root/cs.env --secret TOKEN | grep -E '^(stack|source)'"
  local id
  id=$(json_get "$(m stack show "$CS_STACK" --json)" "d['id']" 2>/dev/null)
  export CS_ID=$id
  check "pod and service units active" bash -c "wait_for 180 cs_units $id && cs_units $id"
  check "depends_on service_healthy: web waited for db's healthcheck" bash -c \
    "docker exec $BOX journalctl -u metrial-stack-$id.web.service --no-pager | grep -q 'db is healthy' && docker exec $BOX cat $(cs_vol)/seen-ready.txt"
  check "service-name DNS: web fetched http://db:8081 (variable GREETING interpolated)" bash -c \
    "wait_for 30 docker exec $BOX grep -qx db-hello $(cs_vol)/from-db.txt && docker exec $BOX cat $(cs_vol)/from-db.txt"
  check "network_mode service:web: the sidecar reaches web on localhost" bash -c \
    "wait_for 30 docker exec $BOX grep -q version-one $(cs_vol)/sidecar.txt && echo sidecar.txt=version-one"
  check "named volume shared by three services, a folder of the home owned by $CS_USER" bash -c \
    "docker exec $BOX stat -c '%U %n' $(cs_vol)/uid.txt | grep -q '^$CS_USER ' && docker exec $BOX ls $(cs_vol) | tr '\n' ' '"
  check "every process of the stack runs as $CS_USER" cs_runs_as_user "$id"
  check "secret reaches the container, never a unit file" bash -c \
    "docker exec $BOX grep -qx s3cret-compose-e2e $(cs_vol)/token.txt && ! docker exec $BOX grep -rq s3cret-compose-e2e /etc/systemd/system/ && docker exec $BOX stat -c '%a %U' /etc/metrial/app-env/metrial-stack-$id.web.env"
  check "mem_limit on the web unit (MemoryMax=128M)" bash -c \
    "docker exec $BOX systemctl show -p MemoryMax --value metrial-stack-$id.web.service | grep -qx 134217728 && echo 128M"
  check "stack expose $CS_SITE -> web:8080" bash -c \
    "m stack expose $CS_STACK $CS_SITE --service web --port 8080 | grep route"
  check "nginx serves $CS_SITE from the stack" bash -c \
    "wait_for 180 cs_serves version-one && curl -sS -H 'Host: $CS_SITE' http://$BOX_IP/index.html"
  check "stack expose $CS_SITE /dbapi/ -> db:8081 (strip prefix)" bash -c \
    "m stack expose $CS_STACK $CS_SITE --service db --port 8081 --path dbapi --strip-prefix on | grep -F 'route: $CS_SITE/dbapi/ -> db:8081 strip prefix'"
  check "nginx: /dbapi/ reaches db, / still web" bash -c \
    "wait_for 180 cs_path db-hello || { docker exec $BOX grep -n 'location\\|proxy_pass' /etc/nginx/metrial.d/$CS_SITE.conf; curl -sS -i -H 'Host: $CS_SITE' http://$BOX_IP/dbapi/db.txt | head -5; docker exec $BOX ss -ltn | grep 127.0.0.1; exit 1; }; wait_for 120 cs_serves version-one && docker exec $BOX grep -q 'location /dbapi/' /etc/nginx/metrial.d/$CS_SITE.conf && curl -sS -H 'Host: $CS_SITE' http://$BOX_IP/dbapi/db.txt"
  check "the / route cannot go while a path route exists" bash -c \
    "out=\$(m stack unexpose $CS_SITE --path / 2>&1); rc=\$?; [ \$rc != 0 ] && echo \"\$out\" | grep -q 'path routes' && echo refused"
  check "stack unexpose --path /dbapi/: only that route goes" bash -c \
    "m stack unexpose $CS_SITE --path /dbapi/ >/dev/null && wait_for 120 bash -c '! cs_path db-hello' && wait_for 120 cs_serves version-one && echo /dbapi/ gone, / served"
  boxsh "printf 'services:\n  web:\n    image: nginx\n    privileged: true\n' > /root/cs-priv.yaml; printf 'services:\n  web:\n    image: nginx\n    network_mode: host\n' > /root/cs-host.yaml"
  check "privileged refused (check and create)" cs_refused /root/cs-priv.yaml "privileged is not supported"
  check "host network refused (check and create)" cs_refused /root/cs-host.yaml "network_mode host is not supported"
  check "a new commit + git deploy rebuilds and restarts the stack" bash -c \
    "CS_USER=$CS_USER cs_repo version-two >/dev/null && m git deploy $CS_SITE >/dev/null && wait_for 240 cs_serves version-two && echo version-two"
  check "action log: stack.create, stack.expose and stack.rebuild by the system" bash -c \
    "a=\$(m action list --subscription $CS_SITE --json); for x in stack.create stack.expose stack.rebuild; do echo \"\$a\" | grep -q \"\\\"\$x\\\"\" || { echo missing \$x; exit 1; }; done; echo logged"
  check "stack logs per service" bash -c \
    "m stack logs $CS_STACK --service web --lines 400 | grep -q web-started && echo web-started"
  check "stack down: units stop, $CS_SITE no longer served" bash -c \
    "m stack down $CS_STACK >/dev/null; sleep 2; [ \"\$(docker exec $BOX systemctl is-active metrial-stack-$id.web.service)\" != active ] && ! cs_serves version && echo down"
  check "stack up: served again" bash -c \
    "m stack up $CS_STACK >/dev/null && wait_for 240 cs_serves version-two && echo up"
  check "stack remove: units and route gone, volume folder kept" bash -c \
    "m stack remove $CS_STACK --yes >/dev/null && ! docker exec $BOX ls /etc/systemd/system/ | grep -q 'metrial-stack-$id' && docker exec $BOX test -d $(cs_vol) && ! cs_serves version-two && echo removed"
  # Restart policy: a service without a restart key comes back after a hard kill (default
  # on-failure); `restart: "no"` stays down.
  boxsh "printf 'services:\n  auto:\n    image: docker.io/library/busybox:1.36\n    init: true\n    command: [sleep, \"3600\"]\n  stay:\n    image: docker.io/library/busybox:1.36\n    init: true\n    restart: \"no\"\n    command: [sleep, \"3600\"]\n' > /root/cs-rs.yaml"
  check "stack create rs: a service without restart key, one with restart no" bash -c \
    "m stack create $CS_SITE rs --file /root/cs-rs.yaml | grep -E '^stack'"
  local rid
  rid=$(json_get "$(m stack show "$CS_SITE/rs" --json)" "d['id']" 2>/dev/null)
  export CS_RID=$rid
  check "stack show: restart policy per service (default marked)" bash -c \
    "out=\$(m stack show $CS_SITE/rs); echo \"\$out\" | grep -E '^auto .*on-failure \\(default\\)' && echo \"\$out\" | grep -E '^stay .* no +standard' && m stack show $CS_SITE/rs --json | grep -q '\"restart_default\": *true'"
  check "rs units active: auto Restart=on-failure, stay Restart=no" bash -c \
    "wait_for 120 cs_rs_active $rid auto && wait_for 60 cs_rs_active $rid stay && docker exec $BOX systemctl show -p Restart --value metrial-stack-$rid.auto.service | grep -qx on-failure && docker exec $BOX systemctl show -p Restart --value metrial-stack-$rid.stay.service | grep -qx no && echo policies"
  check "auto: killed hard (podman kill -s KILL), it comes back within 30 s" bash -c \
    "cs_rs_kill $rid auto && wait_for 30 cs_rs_restarted $rid auto && echo restarted"
  check "stay (restart no): killed hard, it stays down" bash -c \
    "cs_rs_kill $rid stay && sleep 15 && [ \"\$(docker exec $BOX systemctl is-active metrial-stack-$rid.stay.service)\" != active ] && [ \"\$(docker exec $BOX systemctl show -p NRestarts --value metrial-stack-$rid.stay.service)\" = 0 ] && echo stayed down"
  check "stack remove rs" bash -c "m stack remove $CS_SITE/rs --yes >/dev/null && echo removed"
  check "subscription remove $CS_SITE" m subscription remove "$CS_SITE" --yes
  check "no process of $CS_USER left" bash -c \
    "wait_for 30 bash -c '! docker exec $BOX pgrep -u $CS_USER >/dev/null 2>&1' && echo none"
}
