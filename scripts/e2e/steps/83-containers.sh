# Step 8a: the `container` runtime. A tiny Dockerfile app deployed with per-site git (its live
# release lands in the site's document root, the default build context) is built with rootless
# Podman as the subscription user and served through nginx on its domain; its processes run as
# that user, its volume lands in the home, it restarts on failure, a deployment and a rollback
# rebuild it from the live release, a registry image is pulled and served, an image outside the allowed form is refused,
# and removing the subscription removes the user's Podman and image storage.
#
# The box runs install.sh --containers. Image storage (/var/lib/metrial/containers) is a Docker
# volume (see e2e-server.sh): rootless overlayfs cannot use the box's own overlay root as upper
# layer, and on a real server that folder is an ordinary disk.

CT_SITE=ct.test
CT_IMG=img.ct.test

# The units and processes of a container site.
ct_unit() { echo "metrial-app-$1.service"; }
ct_pids() { # all pids in the app unit's cgroup
  box bash -c "cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value $(ct_unit "$1"))/cgroup.procs 2>/dev/null"
}

ct_serves() { # DOMAIN TEXT
  curl -sS --max-time 10 -H "Host: $1" "http://$BOX_IP/" | grep -q "$2"
}

ct_doctor() {
  local out
  out=$(m doctor --json) || return 1
  json_get "$out" "(lambda c: 'ok: ' + ', '.join(sorted(c)) if c and all(v == 'pass' for v in c.values()) and len(c) == 5 else 'checks: %s' % c)({x['id']: x['status'] for x in d['checks'] if x['id'].startswith('containers')})" | tee /dev/stderr | grep -q '^ok'
}

ct_repo() { # write the app and push it to the bare repository /srv/e2e-ct.git
  local owner=${CT_USER:-}
  boxsh "set -e
    git config --global --get-all safe.directory | grep -qx /srv/e2e-ct.git || git config --global --add safe.directory /srv/e2e-ct.git
    mkdir -p /srv/e2e-ct && cd /srv/e2e-ct
    [ -d .git ] || git init -q -b main
    cat > Dockerfile <<'D'
FROM docker.io/library/busybox:1.36
ARG GREETING=none
RUN mkdir -p /www && echo \"\$GREETING\" > /www/greeting.txt
COPY index.html /www/index.html
CMD [\"sh\", \"-c\", \"id -u > /data/uid.txt; printf %s \\\"\$TOKEN\\\" > /data/token.txt; echo container-started; exec httpd -f -v -p \$PORT -h /www\"]
D
    echo '$1' > index.html
    git add -A && git -c user.email=e2e@e2e.test -c user.name=e2e commit -q --allow-empty -m '$1'
    if [ -d /srv/e2e-ct.git ]; then git push -q /srv/e2e-ct.git main; else git clone -q --bare . /srv/e2e-ct.git; fi
    chmod -R a+rX /srv/e2e-ct.git
    # git refuses a repository owned by someone else (safe.directory): the clone runs as the user.
    if [ -n '$owner' ]; then chown -R '$owner': /srv/e2e-ct.git; fi
    echo pushed"
}

ct_allow_file_repos() { # file:// repositories are refused on a server unless the env allows them
  boxsh 'grep -q "^METRIAL_GIT_ALLOW_FILE=" /etc/metrial/metrial.env || echo "METRIAL_GIT_ALLOW_FILE=\"1\"" >> /etc/metrial/metrial.env
    systemctl restart metrial'
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null && echo "panel back"
}

ct_runs_as_user() { # every process of the unit belongs to the subscription user, none to root
  local pids users
  pids=$(ct_pids "$CT_SITE" | tr '\n' ',' | sed 's/,$//')
  [ -n "$pids" ] || { echo "no processes"; return 1; }
  users=$(box ps -o user=,comm= -p "$pids")
  echo "$users" | tr '\n' ' '
  echo "$users" | grep -q 'httpd' || { echo "no httpd"; return 1; }
  ! echo "$users" | awk '{print $1}' | grep -vqx "$CT_USER"
}

ct_kill_restarts() { # kill -9 the app's httpd; systemd restarts the unit and it serves again
  local before pid
  before=$(box systemctl show -p NRestarts --value "$(ct_unit "$CT_SITE")")
  pid=$(box bash -c "for p in \$(cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value $(ct_unit "$CT_SITE"))/cgroup.procs); do [ \"\$(cat /proc/\$p/comm)\" = httpd ] && echo \$p; done" | head -n1)
  [ -n "$pid" ] || { echo "no httpd pid"; return 1; }
  box kill -9 "$pid"
  wait_for 30 bash -c "[ \"\$(docker exec $BOX systemctl show -p NRestarts --value $(ct_unit "$CT_SITE"))\" -gt $before ]" || return 1
  wait_for 30 ct_serves "$CT_SITE" "version-one" || return 1
  echo "NRestarts $before -> $(box systemctl show -p NRestarts --value "$(ct_unit "$CT_SITE")"), serving again"
}

ct_refused() { # IMAGE: app set must fail with a validation error and change nothing
  local out rc
  out=$(m app set "$CT_SITE" --source image --image "$1" 2>&1); rc=$?
  [ "$rc" = 2 ] && echo "$out" | grep -q "registry reference" && echo "refused: $1"
}

ct_purged() {
  box bash -c "
    ! test -e /var/lib/metrial/containers/$CT_USER || { echo storage left; exit 1; }
    ! test -e /etc/systemd/system/metrial-podman-$CT_USER.service || { echo holder left; exit 1; }
    ! test -e /etc/systemd/system/metrial-build-$CT_SITE.service || { echo build unit left; exit 1; }
    ! pgrep -u $CT_USER >/dev/null 2>&1 || { echo processes left; ps -u $CT_USER; exit 1; }
    ! id $CT_USER >/dev/null 2>&1 || { echo user left; exit 1; }
    echo 'storage, units, processes and user gone'"
}

export -f ct_unit ct_pids ct_serves ct_kill_restarts ct_runs_as_user ct_repo

step_containers() {
  step "8a containers (rootless Podman)"
  check "doctor: Podman, uidmap, network, user namespaces, storage" ct_doctor
  check "a local git repository with a Dockerfile app" ct_repo version-one
  check "file:// repositories allowed for the test (METRIAL_GIT_ALLOW_FILE)" ct_allow_file_repos
  local out
  out=$(m subscription create "$CT_SITE" --plan e2e --json 2>&1)
  if ! CT_USER=$(json_get "$out" "d['sys_user']" 2>/dev/null); then
    check "subscription create $CT_SITE" bash -c "echo '$out'; false"
    return
  fi
  export CT_USER
  boxsh "chown -R $CT_USER: /srv/e2e-ct.git"
  check "git connect + deploy $CT_SITE (live release in httpdocs)" bash -c \
    "m git connect $CT_SITE --url file:///srv/e2e-ct.git --branch main >/dev/null && m git deploy $CT_SITE >/dev/null && docker exec $BOX test -f /var/www/vhosts/$CT_SITE/httpdocs/Dockerfile && echo 'httpdocs/Dockerfile released'"
  boxsh "printf 'GREETING=hello-from-env\nTOKEN=s3cret-token-e2e\n' > /root/ct.env"
  check "app set runtime=container (build from the live release, volume data:/data, secret TOKEN)" bash -c \
    "m app set $CT_SITE --runtime container --container-port 8080 --volumes data:/data --memory-mb 256 --env-file /root/ct.env --secret TOKEN | grep -E '^(runtime|source)'"
  check "unit $(ct_unit "$CT_SITE") is active" bash -c \
    "wait_for 30 docker exec $BOX systemctl is-active $(ct_unit "$CT_SITE")"
  check "nginx serves $CT_SITE from the container" bash -c \
    "wait_for 30 ct_serves $CT_SITE version-one && curl -sS -H 'Host: $CT_SITE' http://$BOX_IP/"
  check "build args come from the site environment" bash -c \
    "curl -sS -H 'Host: $CT_SITE' http://$BOX_IP/greeting.txt | grep -qx hello-from-env && echo hello-from-env"
  check "every process of the app runs as $CT_USER, none as root" ct_runs_as_user
  check "volume file lands in the home, owned by $CT_USER (root inside = $CT_USER outside)" bash -c \
    "docker exec $BOX stat -c '%U %n' /var/www/vhosts/$CT_SITE/volumes/data/uid.txt | grep -q '^$CT_USER ' && docker exec $BOX cat /var/www/vhosts/$CT_SITE/volumes/data/uid.txt"
  check "secret reaches the container, never the unit files" bash -c \
    "docker exec $BOX cat /var/www/vhosts/$CT_SITE/volumes/data/token.txt | grep -qx s3cret-token-e2e && ! docker exec $BOX grep -rq s3cret-token-e2e /etc/systemd/system/ && echo 'env file only'"
  check "image storage outside the home, owned by $CT_USER" bash -c \
    "docker exec $BOX stat -c '%U %a %n' /var/lib/metrial/containers/$CT_USER | grep '^$CT_USER 700 '"
  check "memory limit on the unit (MemoryMax=256M)" bash -c \
    "docker exec $BOX systemctl show -p MemoryMax --value $(ct_unit "$CT_SITE") | grep -qx 268435456 && echo 256M"
  check "restart on failure: kill -9 of the container process" ct_kill_restarts
  check "a new commit + deploy rebuilds and restarts the container" bash -c \
    "CT_USER=$CT_USER ct_repo version-two >/dev/null && m git deploy $CT_SITE >/dev/null && wait_for 60 ct_serves $CT_SITE version-two && echo version-two"
  check "git rollback rebuilds the container from the previous release" bash -c \
    "m git rollback $CT_SITE >/dev/null && wait_for 60 ct_serves $CT_SITE version-one && echo version-one"
  check "action log: app.restart by the system after the deploy and the rollback" bash -c \
    "n=\$(m action list --subscription $CT_SITE --json | grep -o '\"app.restart\"' | wc -l); echo \"\$n restarts\"; [ \"\$n\" -ge 2 ]"
  check "a new deploy makes version-two live again" bash -c \
    "m git deploy $CT_SITE >/dev/null && wait_for 60 ct_serves $CT_SITE version-two && echo version-two"
  check "app logs show the build and the container" bash -c \
    "out=\$(m app logs $CT_SITE --lines 400); echo \"\$out\" | grep -q 'STEP' && echo \"\$out\" | grep -q container-started && echo 'build + run lines'"
  check "docker:// image refused" ct_refused "docker://evil/image"
  check "local registry image refused" ct_refused "127.0.0.1:5000/app"
  check "option-like image refused" ct_refused "--privileged"
  check "$CT_SITE still serves after the refusals" bash -c "ct_serves $CT_SITE version-two && echo ok"
  check "registry image: $CT_IMG runs docker.io/library/nginx:alpine" bash -c \
    "m domain add $CT_SITE $CT_IMG --kind subdomain >/dev/null && m app set $CT_IMG --runtime container --source image --image nginx:alpine --container-port 80 | grep source"
  check "nginx serves $CT_IMG from the pulled image" bash -c \
    "wait_for 60 ct_serves $CT_IMG 'Welcome to nginx' && echo 'Welcome to nginx'"
  check "app stop: $CT_SITE no longer served" bash -c \
    "m app stop $CT_SITE >/dev/null; sleep 1; ! ct_serves $CT_SITE version && echo stopped"
  check "action log has app.set for the container" bash -c \
    "m action list --subscription $CT_SITE --json | grep -q '\"app.set\"' && echo logged"
  check "subscription remove $CT_SITE" m subscription remove "$CT_SITE" --yes
  check "the user's Podman and image storage are gone" ct_purged
}
