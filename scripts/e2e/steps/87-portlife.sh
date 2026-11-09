# Step 8d: published ports stay up with the slirp4netns network backend.
#
# With slirp4netns (Debian 13 with AppArmor, e.g. server1) the host side of a published port is
# Podman's rootlessport process, not pasta. It must live as long as the pod (stack) or the
# container (site), in the pod unit's or the app unit's cgroup, and survive a restart of a single
# service. The box has no AppArmor, so the backend is forced (METRIAL_CONTAINER_NETWORK=
# slirp4netns) for this step and set back to auto afterwards.
#
# Checked: a stack service exposed on a domain and a site container answer through nginx after
# 90 s, then 20 requests over 60 s all succeed; the forwarder is in the pod's or app's unit; a
# restart of the stack's service keeps the stack's port.

PL_SITE=pl.test
PL_CT=ct.pl.test
PL_STACK=$PL_SITE/pl
export PL_SITE PL_CT PL_STACK

pl_get() { # DOMAIN TEXT: one request through nginx
  curl -sS --max-time 5 -H "Host: $1" "http://$BOX_IP/" | grep -q "$2"
}

pl_network_env() { # auto|slirp4netns: METRIAL_CONTAINER_NETWORK for the panel and the helper
  boxsh "sed -i '/^METRIAL_CONTAINER_NETWORK=/d' /etc/metrial/metrial.env; echo 'METRIAL_CONTAINER_NETWORK=\"$1\"' >> /etc/metrial/metrial.env; systemctl reset-failed metrial-helper metrial; systemctl restart metrial-helper metrial"
  wait_for 30 box systemctl is-active -q metrial-helper && wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null && echo "METRIAL_CONTAINER_NETWORK=$1"
}

pl_doctor_slirp() {
  local out
  out=$(m doctor --json) || return 1
  json_get "$out" "[x for x in d['checks'] if x['id'] == 'containers.network']" | tee /dev/stderr | grep -q slirp4netns
}

pl_forwarder_in() { # UNIT: rootlessport and slirp4netns run in UNIT's cgroup
  local procs
  procs=$(box bash -c "cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value $1)/cgroup.procs | xargs -r ps -o comm= -p" | sort -u | tr '\n' ' ')
  case $procs in *rootlessport*) ;; *) echo "no rootlessport in $1: $procs"; return 1 ;; esac
  case $procs in *slirp4netns*) ;; *) echo "no slirp4netns in $1: $procs"; return 1 ;; esac
  echo "$1: $procs"
}

pl_long() { # wait 90 s, then 20 requests to both domains over 60 s: all must succeed
  local i fail=0
  sleep 90
  for i in $(seq 1 20); do
    pl_get "$PL_SITE" pl-stack || { echo "request $i to $PL_SITE failed"; fail=1; }
    pl_get "$PL_CT" 'Welcome to nginx' || { echo "request $i to $PL_CT failed"; fail=1; }
    sleep 3
  done
  [ "$fail" = 0 ] && echo "40/40 after 90 s"
}
export -f pl_get

step_portlife() {
  step "8d published ports under slirp4netns (forwarder lifetime)"
  check "METRIAL_CONTAINER_NETWORK=slirp4netns" pl_network_env slirp4netns
  check "doctor: containers.network is slirp4netns" pl_doctor_slirp
  local out user id
  out=$(m subscription create "$PL_SITE" --plan e2e --json 2>&1)
  if ! user=$(json_get "$out" "d['sys_user']" 2>/dev/null); then
    check "subscription create $PL_SITE" bash -c "echo '$out'; false"
    pl_network_env auto >/dev/null
    return
  fi
  boxsh "cat > /root/pl.yaml" <<'Y'
services:
  web:
    image: docker.io/library/busybox:1.36
    restart: always
    command: [sh, -c, 'mkdir -p /w && echo pl-stack > /w/index.html && exec httpd -f -p 8080 -h /w']
Y
  check "stack create + up + expose $PL_SITE -> web:8080" bash -c \
    "m stack create $PL_SITE pl --file /root/pl.yaml >/dev/null && m stack up $PL_STACK >/dev/null && m stack expose $PL_STACK $PL_SITE --service web --port 8080 | grep route"
  id=$(json_get "$(m stack show "$PL_STACK" --json)" "d['id']" 2>/dev/null)
  check "site container $PL_CT (nginx:alpine, published port)" bash -c \
    "m domain add $PL_SITE $PL_CT --kind subdomain >/dev/null && m app set $PL_CT --runtime container --source image --image nginx:alpine --container-port 80 | grep source"
  check "both answer through nginx" bash -c \
    "wait_for 180 pl_get $PL_SITE pl-stack && wait_for 180 pl_get $PL_CT 'Welcome to nginx' && echo served"
  check "stack: forwarder in the pod unit" pl_forwarder_in "metrial-stack-$id.service"
  check "site container: forwarder in the app unit" pl_forwarder_in "metrial-app-$PL_CT.service"
  check "after 90 s: 20 requests to each over 60 s all succeed" pl_long
  check "restart of the stack's service keeps the published port" bash -c \
    "docker exec $BOX systemctl restart metrial-stack-$id.web.service && wait_for 30 pl_get $PL_SITE pl-stack && sleep 10 && pl_get $PL_SITE pl-stack && echo served after restart"
  check "subscription remove $PL_SITE" m subscription remove "$PL_SITE" --yes
  check "no process of $user left" bash -c \
    "wait_for 30 bash -c '! docker exec $BOX pgrep -u $user >/dev/null 2>&1' && echo none"
  check "METRIAL_CONTAINER_NETWORK=auto again" pl_network_env auto
}
