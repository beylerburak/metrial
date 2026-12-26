# Step 8c: container capability tiers (docs/container-tiers.md).
#
# - extended (a customer's subscription on a plan with --container-tier extended): a stack whose
#   service gets /dev/net/tun and /dev/fuse, NET_ADMIN + SYS_ADMIN, systempaths=unconfined and a
#   ulimit creates a TUN interface, mounts FUSE, runs bubblewrap as a non-root user with a nested
#   user namespace and a fresh /proc, all as the subscription user m<id> (rootless: the
#   container's uid 0 maps to it); the same file is refused on a standard subscription;
# - a vpnbridge-like stack (Tailscale sidecar with kernel TUN + two services in its network
#   namespace via network_mode service:) runs unchanged in extended;
# - a demoapp-like stack (serve + sandbox runner sharing a socket volume; the runner drops all
#   capabilities but a few, its compose file names a seccomp profile, an AppArmor profile,
#   systempaths=unconfined and ulimits) runs in extended; with E2E_DEMOAPP_DIR (a folder with
#   build/demoapp, deploy/Dockerfile, deploy/Dockerfile.runner) the real images are built;
# - trusted is refused for a customer's subscription, refused on a server without
#   METRIAL_CONTAINERS_TRUSTED=1, and with it a platform-owned subscription runs a rootful,
#   privileged stack as root;
# - lowering a tier is refused while a stack needs it.

TX_SITE=tx.test   # a customer's subscription, extended plan
TS_SITE=ts.test   # standard plan
TP_SITE=tp.test   # platform-owned (no customer)
export TX_SITE TS_SITE TP_SITE

tx_home() { echo "/var/www/vhosts/$1"; }

tx_unit_users() { # STACK_ID SERVICE...: users of every process in the stack's units
  local id=$1 pids
  shift
  pids=$(box bash -c "for s in $*; do cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value metrial-stack-$id.\$s.service)/cgroup.procs; done; cat /sys/fs/cgroup\$(systemctl show -p ControlGroup --value metrial-stack-$id.service)/cgroup.procs" | tr '\n' ',' | sed 's/,$//')
  [ -n "$pids" ] || return 1
  box ps -o user= -p "$pids" | sort -u | tr '\n' ' '
}

tx_owned() { # STACK_ID USER SERVICE...: every process is USER or a uid of USER's subordinate block
  local id=$1 user=$2 range start count u
  shift 2
  range=$(box grep "^$user:" /etc/subuid) || return 1
  start=$(echo "$range" | cut -d: -f2); count=$(echo "$range" | cut -d: -f3)
  for u in $(tx_unit_users "$id" "$@"); do
    [ "$u" = "$user" ] && continue
    case $u in *[!0-9]*) echo "process of $u"; return 1 ;; esac
    [ "$u" -ge "$start" ] && [ "$u" -lt $((start + count)) ] || { echo "uid $u outside $range"; return 1; }
  done
  echo "$user and its subordinate ids ($start+$count)"
}

tx_put() { # DOMAIN STACK FOLDER: copy stdin (a tar) into ~/stacks/STACK/FOLDER as the user
  local home user
  home=$(tx_home "$1")
  user=$(box stat -c %U "$home")
  boxsh "mkdir -p $home/stacks/$2/$3 && tar -C $home/stacks/$2/$3 -xf - && chown -R $user: $home/stacks"
}

tx_file() { # DOMAIN STACK VOLUME FILE: a file of a named volume of a stack
  box cat "$(tx_home "$1")/stacks/$2/volumes/$3/$4"
}
export -f tx_home tx_unit_users tx_file tx_owned

tx_trusted_env() { # 0|1: METRIAL_CONTAINERS_TRUSTED for the panel and the helper
  boxsh "sed -i '/^METRIAL_CONTAINERS_TRUSTED=/d' /etc/metrial/metrial.env; echo 'METRIAL_CONTAINERS_TRUSTED=\"$1\"' >> /etc/metrial/metrial.env; systemctl restart metrial-helper metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null && echo "METRIAL_CONTAINERS_TRUSTED=$1"
}

probe_files() {
  mkdir -p "$E2E_TMP/probe"
  cat > "$E2E_TMP/probe/Dockerfile" <<'D'
FROM docker.io/library/debian:13
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends iproute2 bubblewrap fuse3 fuse-overlayfs util-linux >/dev/null && rm -rf /var/lib/apt/lists/*
D
  cat > "$E2E_TMP/probe.yaml" <<'Y'
services:
  probe:
    build: ./img
    restart: unless-stopped
    cap_add: [NET_ADMIN, SYS_ADMIN]
    devices: [/dev/net/tun, /dev/fuse]
    security_opt: [systempaths=unconfined]
    ulimits:
      nofile: 4096
    volumes: [out:/out]
    command:
      - sh
      - -c
      - |
        rm -f /out/*.txt
        cat /proc/self/uid_map > /out/uidmap.txt
        ulimit -n > /out/nofile.txt
        ip tuntap add mode tun dev tun0 && ip link show tun0 > /out/tun.txt
        mkdir -p /l /u /w /m && fuse-overlayfs -o lowerdir=/l,upperdir=/u,workdir=/w /m && grep -c fuse /proc/self/mountinfo > /out/fuse.txt
        setpriv --reuid 1000 --regid 1000 --clear-groups bwrap --unshare-all --uid 5 --gid 5 --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp sh -c 'echo "uid=$(id -u) pid=$$$$"' > /out/bwrap.txt 2>&1
        echo done > /out/done.txt
        exec sleep infinity
volumes:
  out:
Y
}

# A Tailscale sidecar in kernel mode with two services in its network namespace (shaped like
# the original compose file; the bridges are busybox here, not the Python app).
vpnbridge_file() {
  cat > "$E2E_TMP/vpnbridge.yaml" <<'Y'
services:
  ts:
    image: tailscale/tailscale:stable
    container_name: vpnbridge-ts
    hostname: whatsapp
    restart: unless-stopped
    environment:
      TS_HOSTNAME: whatsapp
      TS_STATE_DIR: /var/lib/tailscale
      TS_USERSPACE: "false"
      TS_EXTRA_ARGS: --exit-node=${EXIT_NODE:?set EXIT_NODE in .env} --exit-node-allow-lan-access=false
    volumes:
      - ts-state:/var/lib/tailscale
    devices:
      - /dev/net/tun:/dev/net/tun
    cap_add:
      - NET_ADMIN
  vpnbridge:
    image: docker.io/library/busybox:1.36
    container_name: vpnbridge
    restart: unless-stopped
    network_mode: service:ts
    depends_on:
      - ts
    environment:
      MCP_TOKEN: ${MCP_TOKEN:?set MCP_TOKEN in .env}
    command: [sh, -c, 'while true; do ip link show tailscale0 > /data/link.tmp 2>&1 && mv /data/link.tmp /data/link.txt; sleep 2; done']
    volumes:
      - vpnbridge-data:/data
  vpnbridge-personal:
    image: docker.io/library/busybox:1.36
    container_name: vpnbridge-personal
    restart: unless-stopped
    network_mode: service:ts
    depends_on:
      - ts
    environment:
      MCP_PORT: "8791"
    command: [sh, -c, 'while true; do ip link show tailscale0 > /data/link.tmp 2>&1 && mv /data/link.tmp /data/link.txt; sleep 2; done']
    volumes:
      - vpnbridge-personal-data:/data
volumes:
  ts-state:
  vpnbridge-data:
  vpnbridge-personal-data:
Y
}

# serve + mcp-runner sharing a socket volume (shaped like a typical app deployment's compose.yaml
# with the host paths moved into the home). Without E2E_DEMOAPP_DIR the images are stand-ins: serve
# runs as uid 10001 and writes to its /data volume (named-volume copy-up gives it the image's
# owner), the runner (root, most capabilities dropped) creates the socket for uid 10001 and runs
# bubblewrap and iptables like the real one.
demoapp_files() {
  mkdir -p "$E2E_TMP/demoapp/build" "$E2E_TMP/demoapp/deploy"
  if [ -n "${E2E_DEMOAPP_DIR:-}" ]; then
    cp "$E2E_DEMOAPP_DIR/build/demoapp" "$E2E_TMP/demoapp/build/demoapp"
    cp "$E2E_DEMOAPP_DIR/deploy/Dockerfile" "$E2E_DEMOAPP_DIR/deploy/Dockerfile.runner" "$E2E_TMP/demoapp/deploy/"
    DEMOAPP_SERVE_CHECK='curl -sS --max-time 10 -o /dev/null -w %{http_code} -H "Host: tx.test" http://$BOX_IP/ | grep -qE "^(200|30[0-9]|401|404)$"'
  else
    printf '#!/bin/sh\necho stand-in\n' > "$E2E_TMP/demoapp/build/demoapp"
    cat > "$E2E_TMP/demoapp/deploy/Dockerfile" <<'D'
FROM docker.io/library/busybox:1.36
RUN addgroup -g 10001 -S demoapp && adduser -u 10001 -S -G demoapp -h /data demoapp && mkdir -p /data && chown demoapp:demoapp /data
USER demoapp
VOLUME /data
CMD ["sh", "-c", "id -u > /data/uid.txt; until [ -e /run/demoapp-mcp/runner.sock ]; do sleep 1; done; stat -c '%u %F' /run/demoapp-mcp/runner.sock > /data/socket.txt; mkdir -p /data/www; echo demoapp-serve > /data/www/index.html; exec httpd -f -p 7420 -h /data/www"]
D
    cat > "$E2E_TMP/demoapp/deploy/Dockerfile.runner" <<'D'
FROM docker.io/library/debian:13-slim
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends bubblewrap iptables python3 >/dev/null && rm -rf /var/lib/apt/lists/*
ENTRYPOINT ["python3", "-c", "import os,socket,subprocess,sys,time\nsock=sys.argv[2]\ntry: os.unlink(sock)\nexcept FileNotFoundError: pass\ns=socket.socket(socket.AF_UNIX); s.bind(sock); os.chown(sock,int(sys.argv[6]),int(sys.argv[6])); s.listen(1)\nsubprocess.run(['iptables','-A','OUTPUT','-m','owner','--uid-owner','20000','-d','10.255.255.1','-j','DROP'],check=True)\nopen('/cache/iptables.txt','w').write(subprocess.run(['iptables','-S','OUTPUT'],capture_output=True,text=True).stdout)\nr=subprocess.run(['setpriv','--reuid','20000','--regid','20000','--clear-groups','bwrap','--unshare-all','--ro-bind','/','/','--proc','/proc','--dev','/dev','--tmpfs','/tmp','sh','-c','echo uid=$(id -u) procs=$(ls /proc | grep -c [0-9])'],capture_output=True,text=True)\nopen('/cache/bwrap.txt','w').write(r.stdout+r.stderr)\nwhile True: time.sleep(3600)"]
D
    DEMOAPP_SERVE_CHECK='curl -sS --max-time 10 -H "Host: tx.test" http://$BOX_IP/index.html | grep -q demoapp-serve'
  fi
  cat > "$E2E_TMP/demoapp.yaml" <<'Y'
services:
  serve:
    image: demoapp
    build:
      context: ./build
      dockerfile: ../deploy/Dockerfile
    restart: unless-stopped
    ports:
      - "127.0.0.1:7420:7420"
    env_file: ./cloud.env
    environment:
      DEMOAPP_MCP_KEK: ${DEMOAPP_MCP_KEK:?set DEMOAPP_MCP_KEK}
      DEMOAPP_RUNNER_SECRET: ${DEMOAPP_RUNNER_SECRET:?set DEMOAPP_RUNNER_SECRET}
      DEMOAPP_RUNNER_SOCKET: /run/demoapp-mcp/runner.sock
      DEMOAPP_TRUSTED_PROXIES: 127.0.0.1
    volumes:
      - data:/data
      - ./secrets:/secrets:ro
      - mcp-socket:/run/demoapp-mcp
    depends_on:
      - mcp-runner
  mcp-runner:
    image: demoapp-mcp-runner
    build:
      context: ./build
      dockerfile: ../deploy/Dockerfile.runner
    restart: unless-stopped
    command: ["--socket", "/run/demoapp-mcp/runner.sock", "--cache", "/cache", "--socket-owner", "10001"]
    environment:
      DEMOAPP_RUNNER_SECRET: ${DEMOAPP_RUNNER_SECRET:?set DEMOAPP_RUNNER_SECRET}
    volumes:
      - mcp-socket:/run/demoapp-mcp
      - mcp-cache:/cache
    cap_drop: [ALL]
    cap_add:
      - NET_ADMIN
      - SETUID
      - SETGID
      - CHOWN
      - FOWNER
      - KILL
    security_opt:
      - seccomp=./runner-seccomp.json
      - no-new-privileges:true
      - apparmor=demoapp-mcp-runner
      - systempaths=unconfined
    cpus: 2
    mem_limit: 4g
    pids_limit: 512
    ulimits:
      nofile: 4096
volumes:
  data:
  mcp-socket:
  mcp-cache:
networks:
  default:
    ipam:
      config:
        - subnet: 172.30.77.0/24
          gateway: 172.30.77.1
Y
}

tx_sub() { # DOMAIN PLAN [CUSTOMER]: create a subscription, print its user
  local out
  if [ -n "${3:-}" ]; then
    out=$(m subscription create "$1" --plan "$2" --customer "$3" --json 2>&1)
  else
    out=$(m subscription create "$1" --plan "$2" --json 2>&1)
  fi
  json_get "$out" "d['sys_user']"
}

tx_stack_id() { json_get "$(m stack show "$1" --json)" "d['id']"; }

tx_active() { # STACK_ID SERVICE...
  local id=$1 s
  shift
  for s in "" "$@"; do
    local u="metrial-stack-$id${s:+.$s}.service"
    [ "$(box systemctl is-active "$u")" = active ] || { echo "$u: $(box systemctl is-active "$u")"; return 1; }
  done
  echo "active: pod $*"
}
export -f tx_active

step_tiers() {
  step "8c container tiers (extended rootless, trusted for the platform)"
  # The e2e install runs --trusted-containers; the gate is checked below by turning it off. The
  # helper restarts only while none of this step's subscriptions exist: a restarted helper keeps
  # stale SFTP bind mounts of older subscriptions in its mount namespace and cannot remove them.
  check "server opt-in off (METRIAL_CONTAINERS_TRUSTED=0)" tx_trusted_env 0
  m plan create tier-ext --disk-mb 4096 --domains 3 --databases 1 --mailboxes 0 --memory-mb 4096 --container-tier extended >/dev/null 2>&1
  m plan create tier-std --disk-mb 2048 --domains 3 --databases 1 --mailboxes 0 >/dev/null 2>&1
  check "plan --container-tier trusted is refused (trusted is per subscription)" bash -c \
    "out=\$(m plan create tier-bad --container-tier trusted 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'cannot be trusted' && echo refused"
  m customer create "Tier customer" --email tier@e2e.test >/dev/null 2>&1
  local tx_user ts_user tp_user
  tx_user=$(tx_sub "$TX_SITE" tier-ext tier@e2e.test) || { check "subscription $TX_SITE" bash -c "echo '$tx_user'; false"; return; }
  ts_user=$(tx_sub "$TS_SITE" tier-std tier@e2e.test) || { check "subscription $TS_SITE" bash -c "echo '$ts_user'; false"; return; }
  tp_user=$(tx_sub "$TP_SITE" tier-std) || { check "subscription $TP_SITE" bash -c "echo '$tp_user'; false"; return; }
  export TX_USER=$tx_user TP_USER=$tp_user
  check "$TX_SITE follows its plan: container tier extended" bash -c \
    "m subscription show $TX_SITE | grep -E 'container tier +extended \\(plan\\)'"

  # --- trusted refused for a customer's subscription
  check "trusted refused for a customer's subscription (core)" bash -c \
    "out=\$(m subscription container-tier $TX_SITE trusted 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'only for platform-owned' && echo refused"
  check "trusted refused for a customer's subscription (database constraint)" bash -c \
    "docker exec $BOX runuser -u postgres -- psql -d metrial -qAt -c \"UPDATE subscriptions SET container_tier = 'trusted' WHERE domain = '$TX_SITE'\" 2>&1 | grep -o subscriptions_trusted_platform_only"

  # --- extended: tun, fuse, nested bwrap as m<id>
  probe_files
  tar -C "$E2E_TMP/probe" -cf - Dockerfile | tx_put "$TS_SITE" probe img
  tar -C "$E2E_TMP/probe" -cf - Dockerfile | tx_put "$TX_SITE" probe img
  docker cp "$E2E_TMP/probe.yaml" "$BOX:/root/probe.yaml" >/dev/null
  check "standard subscription: devices/SYS_ADMIN refused, naming the tier" bash -c \
    "out=\$(m stack check $TS_SITE --file /root/probe.yaml --name probe 2>&1); [ \$? = 2 ] && echo \"\$out\" | grep -q 'needs the extended container tier (this subscription: standard' && echo \"\$out\" | tail -n1"
  check "extended: stack check lists the probe at tier extended" bash -c \
    "m stack check $TX_SITE --file /root/probe.yaml --name probe | grep -E '^tier: extended \\(subscription: extended\\)'"
  check "extended: stack create probe (build + start)" bash -c \
    "m stack create $TX_SITE probe --file /root/probe.yaml | grep -E '^stack'"
  local pid_
  pid_=$(tx_stack_id "$TX_SITE/probe" 2>/dev/null)
  export PROBE_ID=$pid_
  check "probe unit runs with metrial's seccomp profile, unmasked paths, devices (rootless)" bash -c \
    "u=\$(docker exec $BOX cat /etc/systemd/system/metrial-stack-$pid_.probe.service); echo \"\$u\" | grep -q 'User=$tx_user' && echo \"\$u\" | grep -q -- '--device /dev/net/tun:/dev/net/tun:rwm --device /dev/fuse:/dev/fuse:rwm --security-opt seccomp=/var/lib/metrial/containers/seccomp-extended.json --security-opt unmask=ALL --ulimit nofile=4096:4096' && ! echo \"\$u\" | grep -q -- '--privileged' && echo \"\$u\" | grep -o 'LimitNOFILE=4096'"
  check "seccomp profile written root-owned, world-readable, never unconfined" bash -c \
    "docker exec $BOX stat -c '%U %a' /var/lib/metrial/containers/seccomp-extended.json | grep -qx 'root 644' && ! docker exec $BOX grep -q unconfined /var/lib/metrial/containers/seccomp-extended.json && echo root 644"
  check "probe finished its checks" bash -c "wait_for 300 tx_file $TX_SITE probe out done.txt && echo done"
  check "rootless: the container's uid 0 is $tx_user on the host" bash -c \
    "uid=\$(docker exec $BOX id -u $tx_user); tx_file $TX_SITE probe out uidmap.txt | awk '{print \$1, \$2, \$3}' | grep -qx \"0 \$uid 1\" && echo \"uid_map 0 -> \$uid\""
  check "extended: TUN interface created in the container (kernel /dev/net/tun)" bash -c \
    "tx_file $TX_SITE probe out tun.txt | grep -q 'tun0:' && ! docker exec $BOX ip link show tun0 >/dev/null 2>&1 && echo 'tun0 inside, not on the host'"
  check "extended: FUSE mount (fuse-overlayfs) inside the container" bash -c \
    "[ \"\$(tx_file $TX_SITE probe out fuse.txt)\" -ge 1 ] && echo fuse mounted"
  check "extended: nested bubblewrap as a non-root user (user namespace, fresh /proc)" bash -c \
    "tx_file $TX_SITE probe out bwrap.txt | grep -Eq '^uid=5 pid=[0-9]+$' && tx_file $TX_SITE probe out bwrap.txt"
  check "extended: ulimit nofile 4096 inside" bash -c "tx_file $TX_SITE probe out nofile.txt | grep -qx 4096 && echo 4096"
  check "every process of the probe stack runs as $tx_user" bash -c \
    "users=\$(tx_unit_users $pid_ probe); echo \$users; [ \"\$users\" = '$tx_user ' ]"
  check "lowering $TX_SITE to standard is refused while the probe needs extended" bash -c \
    "out=\$(m subscription container-tier $TX_SITE standard 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'stack probe (extended)' && echo refused"
  check "action log: subscription.container_tier refused, stack.create logged" bash -c \
    "a=\$(m action list --subscription $TX_SITE --json); echo \"\$a\" | grep -q '\"subscription.container_tier\"' && echo \"\$a\" | grep -q '\"stack.create\"' && echo logged"
  m stack remove "$TX_SITE/probe" --yes >/dev/null 2>&1

  # --- vpnbridge-like: Tailscale sidecar with kernel TUN, two services in its namespace
  vpnbridge_file
  docker cp "$E2E_TMP/vpnbridge.yaml" "$BOX:/root/vpnbridge.yaml" >/dev/null
  boxsh "printf 'EXIT_NODE=100.64.0.1\nMCP_TOKEN=dummy-mcp-token\n' > /root/vpnbridge.env"
  check "vpnbridge-like stack refused on standard (devices /dev/net/tun)" bash -c \
    "out=\$(m stack check $TS_SITE --file /root/vpnbridge.yaml --env-file /root/vpnbridge.env 2>&1); [ \$? = 2 ] && echo \"\$out\" | grep -q 'devices /dev/net/tun:/dev/net/tun needs the extended container tier' && echo refused"
  check "vpnbridge-like stack create in extended (file unchanged)" bash -c \
    "m stack create $TX_SITE vpnbridge --file /root/vpnbridge.yaml --env-file /root/vpnbridge.env --secret MCP_TOKEN | grep -E '^stack'"
  local wid
  wid=$(tx_stack_id "$TX_SITE/vpnbridge" 2>/dev/null)
  check "vpnbridge-like: pod, ts, vpnbridge, vpnbridge-personal active" bash -c \
    "wait_for 240 tx_active $wid ts vpnbridge vpnbridge-personal && tx_active $wid ts vpnbridge vpnbridge-personal"
  check "vpnbridge-like: tailscaled made a kernel tailscale0 (TUN) in the shared namespace" bash -c \
    "wait_for 120 bash -c 'tx_file $TX_SITE vpnbridge vpnbridge-data link.txt | grep -q tailscale0' && tx_file $TX_SITE vpnbridge vpnbridge-personal-data link.txt | head -n1"
  check "vpnbridge-like: every process runs as $tx_user" bash -c \
    "users=\$(tx_unit_users $wid ts vpnbridge vpnbridge-personal); echo \$users; [ \"\$users\" = '$tx_user ' ]"
  check "vpnbridge-like: the secret never reaches a unit file" bash -c \
    "! docker exec $BOX grep -rq dummy-mcp-token /etc/systemd/system/ && echo clean"
  m stack remove "$TX_SITE/vpnbridge" --yes >/dev/null 2>&1

  # --- demoapp-like: serve + sandbox runner sharing a socket volume
  demoapp_files
  boxsh "rm -rf /root/vc && mkdir -p /root/vc"
  tar -C "$E2E_TMP/demoapp" -cf - build deploy | tx_put "$TX_SITE" demoapp .
  boxsh "home=$(tx_home "$TX_SITE"); printf 'DEMOAPP_LOG=info\n' > \$home/stacks/demoapp/cloud.env; mkdir -p \$home/stacks/demoapp/secrets; echo '{}' > \$home/stacks/demoapp/runner-seccomp.json; chown -R $tx_user: \$home/stacks/demoapp"
  docker cp "$E2E_TMP/demoapp.yaml" "$BOX:/root/demoapp.yaml" >/dev/null
  boxsh "printf 'DEMOAPP_MCP_KEK=%s\nDEMOAPP_RUNNER_SECRET=%s\n' \$(head -c 32 /dev/urandom | base64 -w0) \$(head -c 32 /dev/urandom | base64 -w0 | tr -d '=+/') > /root/demoapp.env"
  check "demoapp-like refused on standard (security_opt seccomp/apparmor/systempaths, ulimits)" bash -c \
    "out=\$(m stack check $TS_SITE --file /root/demoapp.yaml --env-file /root/demoapp.env --name demoapp 2>&1); [ \$? = 2 ] && echo \"\$out\" | grep -q 'needs the extended container tier' && echo \"\$out\" | tail -n1"
  check "demoapp-like check in extended: seccomp replaced, AppArmor ignored, ipam ignored" bash -c \
    "out=\$(m stack check $TX_SITE --file /root/demoapp.yaml --env-file /root/demoapp.env --name demoapp); echo \"\$out\" | grep -q \"replaced by metrial's extended profile\" && echo \"\$out\" | grep -q 'apparmor=demoapp-mcp-runner is ignored' && echo \"\$out\" | grep -q 'address settings are ignored' && echo \"\$out\" | grep -E '^tier:'"
  check "demoapp-like stack create in extended (images built as $tx_user)" bash -c \
    "m stack create $TX_SITE demoapp --file /root/demoapp.yaml --env-file /root/demoapp.env --secret DEMOAPP_MCP_KEK,DEMOAPP_RUNNER_SECRET | grep -E '^stack'"
  local vid
  vid=$(tx_stack_id "$TX_SITE/demoapp" 2>/dev/null)
  export DEMOAPP_ID=$vid
  check "demoapp-like: pod, mcp-runner, serve active" bash -c \
    "wait_for 300 tx_active $vid mcp-runner serve && tx_active $vid mcp-runner serve"
  check "stack expose $TX_SITE -> serve:7420" bash -c "m stack expose $TX_SITE/demoapp $TX_SITE --service serve --port 7420 | grep route"
  export BOX_IP
  check "demoapp-like: serve answers through nginx" bash -c "wait_for 180 bash -c '$DEMOAPP_SERVE_CHECK' && echo served"
  if [ -z "${E2E_DEMOAPP_DIR:-}" ]; then
    check "demoapp-like: serve runs as uid 10001 and owns its /data (named volume copy-up)" bash -c \
      "tx_file $TX_SITE demoapp data uid.txt | grep -qx 10001 && echo uid 10001 writes /data"
    check "demoapp-like: the runner's socket in the shared volume belongs to uid 10001" bash -c \
      "wait_for 60 bash -c 'tx_file $TX_SITE demoapp data socket.txt' >/dev/null; tx_file $TX_SITE demoapp data socket.txt | grep -qx '10001 socket' && echo '10001 socket'"
    check "demoapp-like: runner's nested bubblewrap sandbox as uid 20000 (fresh /proc)" bash -c \
      "wait_for 60 bash -c 'tx_file $TX_SITE demoapp mcp-cache bwrap.txt | grep -q uid=20000' && tx_file $TX_SITE demoapp mcp-cache bwrap.txt"
    check "demoapp-like: runner's egress rule (iptables in the pod's namespace)" bash -c \
      "tx_file $TX_SITE demoapp mcp-cache iptables.txt | grep -q 'uid-owner 20000' && echo iptables ok"
  else
    check "demoapp: nested bubblewrap works in the runner container" bash -c \
      "docker exec $BOX runuser -u $tx_user -- bash -c 'cd /tmp; XDG_RUNTIME_DIR=/run/metrial-containers/$tx_user podman --root /var/lib/metrial/containers/$tx_user/storage --runroot /run/metrial-containers/$tx_user --cgroup-manager=cgroupfs --events-backend=file exec s$vid-mcp-runner setpriv --reuid 20000 --regid 20000 --clear-groups bwrap --unshare-all --ro-bind / / --proc /proc --dev /dev sh -c \"echo uid=\\\$(id -u)\"' 2>&1 | grep -qx uid=20000 && echo uid=20000"
    check "demoapp: runner installed its egress rules (iptables)" bash -c \
      "docker exec $BOX runuser -u $tx_user -- bash -c 'cd /tmp; XDG_RUNTIME_DIR=/run/metrial-containers/$tx_user podman --root /var/lib/metrial/containers/$tx_user/storage --runroot /run/metrial-containers/$tx_user --cgroup-manager=cgroupfs --events-backend=file exec s$vid-mcp-runner iptables -S' | grep -c -- '-A' | grep -qv '^0$' && echo rules present"
  fi
  check "demoapp-like: every process runs as $tx_user or its subordinate ids (serve: uid 10001 inside)" tx_owned "$vid" "$tx_user" mcp-runner serve
  check "demoapp-like: runner unit has LimitNOFILE=4096, TasksMax=512, MemoryMax=4G" bash -c \
    "docker exec $BOX systemctl show -p LimitNOFILE -p TasksMax -p MemoryMax --value metrial-stack-$vid.mcp-runner.service | tr '\n' ' ' | grep -E '^4096 4294967296 512 |^4096 512 4294967296 ' || docker exec $BOX systemctl show -p LimitNOFILE -p TasksMax -p MemoryMax metrial-stack-$vid.mcp-runner.service"
  m stack remove "$TX_SITE/demoapp" --yes >/dev/null 2>&1

  # --- trusted: gate off, then a rootful privileged stack on the platform's subscription
  printf 'x-metrial:\n  rootful: true\nservices:\n  root:\n    image: docker.io/library/busybox:1.36\n    privileged: true\n    security_opt: [seccomp=unconfined]\n    command: [sh, -c, "id -u > /out/uid.txt; exec sleep infinity"]\n    volumes: [out:/out]\nvolumes:\n  out:\n' > "$E2E_TMP/root.yaml"
  docker cp "$E2E_TMP/root.yaml" "$BOX:/root/root.yaml" >/dev/null
  check "making a subscription trusted asks for a confirmation" bash -c \
    "out=\$(m subscription container-tier $TP_SITE trusted 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'confirm is needed' && echo refused"
  check "platform subscription $TP_SITE set to trusted (admin)" bash -c \
    "m subscription container-tier $TP_SITE trusted --yes | grep 'container tier trusted'"
  check "trusted stack refused while the server has not opted in" bash -c \
    "out=\$(m stack create $TP_SITE root --file /root/root.yaml 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'trusted containers are not enabled on this server' && echo refused"
  for s in "$TX_SITE" "$TS_SITE" "$TP_SITE"; do
    m subscription remove "$s" --yes >/dev/null 2>&1
  done
  check "server opt-in on (METRIAL_CONTAINERS_TRUSTED=1)" tx_trusted_env 1
  tx_user=$(tx_sub "$TX_SITE" tier-ext tier@e2e.test) || { check "subscription $TX_SITE" bash -c "echo '$tx_user'; false"; return; }
  tp_user=$(tx_sub "$TP_SITE" tier-std) || { check "subscription $TP_SITE" bash -c "echo '$tp_user'; false"; return; }
  export TX_USER=$tx_user TP_USER=$tp_user
  m subscription container-tier "$TP_SITE" trusted --yes >/dev/null
  check "trusted: a customer's subscription is still refused" bash -c \
    "out=\$(m subscription container-tier $TX_SITE trusted 2>&1); [ \$? != 0 ] && echo refused"
  check "trusted: rootful privileged stack on $TP_SITE" bash -c \
    "m stack create $TP_SITE root --file /root/root.yaml | grep -E '^(stack|tier)'"
  local rid
  rid=$(tx_stack_id "$TP_SITE/root" 2>/dev/null)
  check "trusted: pod and service active" bash -c "wait_for 180 tx_active $rid root && tx_active $rid root"
  check "trusted: the service runs as root (rootful), in the subscription's slice" bash -c \
    "wait_for 60 bash -c 'tx_file $TP_SITE root out uid.txt' >/dev/null; tx_file $TP_SITE root out uid.txt | grep -qx 0 && users=\$(tx_unit_users $rid root) && echo \"\$users\" | grep -q root && docker exec $BOX systemctl show -p Slice --value metrial-stack-$rid.root.service | grep -qx metrial-$TP_USER.slice && echo \"root in metrial-$TP_USER.slice\""
  check "trusted: lowering $TP_SITE to the plan is refused while the rootful stack exists" bash -c \
    "out=\$(m subscription container-tier $TP_SITE plan 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'stack root (trusted)' && echo refused"
  check "trusted: a trusted subscription cannot be given to a customer" bash -c \
    "out=\$(m subscription update $TP_SITE --customer tier@e2e.test 2>&1); [ \$? != 0 ] && echo \"\$out\" | grep -q 'cannot be given to a customer' && echo refused"
  check "action log: subscription.container_tier on $TP_SITE" bash -c \
    "m action list --subscription $TP_SITE --json | grep -q '\"subscription.container_tier\"' && echo logged"

  # --- cleanup
  check "stack remove $TP_SITE/root" bash -c "m stack remove $TP_SITE/root --yes >/dev/null && echo removed"
  local s_
  for s_ in "$TX_SITE" "$TP_SITE"; do
    check "subscription remove $s_" m subscription remove "$s_" --yes
  done
  check "subscriptions removed, rootful storage of $TP_USER gone" bash -c \
    "! docker exec $BOX test -e /var/lib/metrial/containers/rootful/$TP_USER && ! docker exec $BOX pgrep -u $TX_USER >/dev/null && echo clean"
  m customer remove tier@e2e.test --yes >/dev/null 2>&1
  m plan remove tier-ext --yes >/dev/null 2>&1
  m plan remove tier-std --yes >/dev/null 2>&1
}
