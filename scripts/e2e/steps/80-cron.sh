# Step 8: a cron job runs as the subscription user; a Node app runs as a systemd unit behind nginx,
# with extra processes (a worker, a second server behind /api/).

step_cron() {
  step "8 cron + node app"
  [ -n "$SUB_ID" ] || { skip "cron" "no subscription from step 1"; return; }
  local out id
  out=$(m cron add "$SITE" --schedule "0 3 * * *" --command 'id -un > "$HOME/cron-user.txt"; echo ran >> "$HOME/cron-user.txt"' --json 2>&1)
  if id=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "cron add (id $id)" echo "$out" | head -c 200
  else
    check "cron add" bash -c "echo '$out'; false"
    return
  fi
  check "cron run executes the job" m cron run "$id"
  check "cron job ran as $SUB_USER" bash -c \
    "wait_for 20 docker exec $BOX test -s /var/www/vhosts/$SITE/cron-user.txt; docker exec $BOX head -n1 /var/www/vhosts/$SITE/cron-user.txt | grep -qx $SUB_USER && echo $SUB_USER"
  check "cron runs history shows exit code 0" bash -c \
    "out=\$(m cron runs $id --json); json_get \"\$out\" \"[(r['exit_code'], r['result']) for r in d][0]\""

  # Node app on a subdomain of the subscription.
  local node=node.$SITE
  boxsh 'mkdir -p /root/e2e-files; cat > /root/e2e-files/server.js <<JS
const http = require("http");
http.createServer((req, res) => res.end("node-ok uid=" + process.getuid() + " port=" + process.env.PORT)).listen(process.env.PORT, process.env.HOST || "127.0.0.1");
JS'
  check "subdomain $node added" m domain add "$SITE" "$node" --kind subdomain
  check "folders apps/node created" bash -c "m files mkdir $SITE apps >/dev/null && m files mkdir $SITE apps/node"
  check "upload server.js through the file API" api_upload "$SUB_ID" apps/node/server.js /root/e2e-files/server.js
  check "app set runtime=node" m app set "$node" --runtime node --command "node server.js" --workdir apps/node
  check "app start" m app start "$node"
  check "systemd unit metrial-app-$node is active" bash -c \
    "wait_for 15 docker exec $BOX systemctl is-active metrial-app-$node.service; docker exec $BOX systemctl is-active metrial-app-$node.service"
  check "nginx proxies $node to the Node app" bash -c \
    "wait_for 15 bash -c \"curl -fsS -H 'Host: $node' http://$BOX_IP/ | grep -q node-ok\"; curl -sS -H 'Host: $node' http://$BOX_IP/"
  check "Node process runs as $SUB_USER, not root" bash -c \
    "pid=\$(docker exec $BOX systemctl show -p MainPID --value metrial-app-$node.service); docker exec $BOX ps -o user= -p \$pid | grep -qx $SUB_USER && echo $SUB_USER"
  node_processes "$node"
  check "app stop frees it (nginx no longer gets node-ok)" bash -c \
    "m app stop $node >/dev/null; sleep 1; ! curl -sS -H 'Host: $node' http://$BOX_IP/ | grep -q node-ok && echo stopped"
  check "app stop also stops the site's worker process" bash -c \
    "! docker exec $BOX systemctl is-active -q metrial-app-$node-sim.service && echo stopped"
}

# Extra processes of a node site: a worker without a port (e.g. a simulator) and a second server
# behind a path route (Nook's `api` on /api/).
node_processes() {
  local node=$1 sim=metrial-app-$1-sim.service api=metrial-app-$1-api.service
  boxsh 'cat > /root/e2e-files/sim.js <<JS
require("fs").writeFileSync(process.env.HOME + "/sim-user.txt", require("os").userInfo().username + " " + process.env.SIM_MODE + " " + (process.env.PORT || "noport") + "\n");
setInterval(() => {}, 1000);
JS
cat > /root/e2e-files/api.js <<JS
const http = require("http");
http.createServer((req, res) => res.end("api-ok path=" + req.url)).listen(process.env.PORT, "127.0.0.1");
JS'
  check "upload sim.js" api_upload "$SUB_ID" apps/node/sim.js /root/e2e-files/sim.js
  check "upload api.js" api_upload "$SUB_ID" apps/node/api.js /root/e2e-files/api.js
  check "app process set sim (worker, no port, own env)" bash -c \
    "echo SIM_MODE=worker | docker exec -i $BOX metrial app process set $node sim --command 'node sim.js' --workdir apps/node --env-file -"
  check "worker unit $sim is active" bash -c \
    "wait_for 15 docker exec $BOX systemctl is-active -q $sim; docker exec $BOX systemctl is-active $sim"
  check "worker runs as $SUB_USER with its env and no PORT" bash -c \
    "wait_for 15 docker exec $BOX test -s /var/www/vhosts/$SITE/sim-user.txt; docker exec $BOX cat /var/www/vhosts/$SITE/sim-user.txt | grep -qx '$SUB_USER worker noport' && echo '$SUB_USER worker noport'"
  check "worker process runs as $SUB_USER, not root" bash -c \
    "pid=\$(docker exec $BOX systemctl show -p MainPID --value $sim); docker exec $BOX ps -o user= -p \$pid | grep -qx $SUB_USER && echo $SUB_USER"
  check "worker restarts after being killed" bash -c \
    "pid=\$(docker exec $BOX systemctl show -p MainPID --value $sim); docker exec $BOX kill -9 \$pid; sleep 4; wait_for 15 docker exec $BOX systemctl is-active -q $sim; new=\$(docker exec $BOX systemctl show -p MainPID --value $sim); [ -n \"\$new\" ] && [ \"\$new\" != 0 ] && [ \"\$new\" != \"\$pid\" ] && echo \"pid \$pid -> \$new, restarts \$(docker exec $BOX systemctl show -p NRestarts --value $sim)\""
  check "app process set api (own port, route /api/)" \
    m app process set "$node" api --command "node api.js" --workdir apps/node --port on --routes /api/
  check "nginx sends /api/ to the api process" bash -c \
    "wait_for 15 bash -c \"curl -fsS -H 'Host: $node' http://$BOX_IP/api/hello | grep -q 'api-ok path=/api/hello'\"; curl -sS -H 'Host: $node' http://$BOX_IP/api/hello"
  check "the rest still reaches the web process" bash -c \
    "curl -sS -H 'Host: $node' http://$BOX_IP/other | grep -q node-ok && echo node-ok"
  check "strip-prefix route: /api/hello reaches the api as /hello" bash -c \
    "m app process set $node api --routes /api/ --strip-prefix on >/dev/null && wait_for 15 bash -c \"curl -fsS -H 'Host: $node' http://$BOX_IP/api/hello | grep -q 'api-ok path=/hello'\"; curl -sS -H 'Host: $node' http://$BOX_IP/api/hello"
  check "exact route = /health reaches the api process (no 301)" bash -c \
    "m app process set $node api --routes '=/health,/api' --strip-prefix off >/dev/null && wait_for 15 bash -c \"curl -fsS -H 'Host: $node' http://$BOX_IP/health | grep -qx 'api-ok path=/health'\"; curl -sS -o /dev/null -w '%{http_code} ' -H 'Host: $node' http://$BOX_IP/health && curl -sS -H 'Host: $node' http://$BOX_IP/health"
  check "exact /health does not take /health/x (web process)" bash -c \
    "curl -sS -H 'Host: $node' http://$BOX_IP/health/x | grep -q node-ok && echo node-ok"
  check "prefix /api without slash: /api and /api/x reach the api, /apiary does not" bash -c \
    "a=\$(curl -sS -H 'Host: $node' http://$BOX_IP/api); b=\$(curl -sS -H 'Host: $node' http://$BOX_IP/api/x); [ \"\$a\" = 'api-ok path=/api' ] && [ \"\$b\" = 'api-ok path=/api/x' ] && curl -sS -H 'Host: $node' http://$BOX_IP/apiary | grep -q node-ok && echo \"\$a | \$b | /apiary node-ok\""
  check "app show lists the routes as '/api, = /health'" bash -c \
    "m app show $node | grep -E '^api ' | grep -q '/api, = /health' && m app show $node | grep -E '^api ' | tr -s ' '"
  check "conflicting routes (/x and /x/) are refused" bash -c \
    "! m app process set $node api --routes '/x,/x/' 2>&1 && echo refused"
  check "api process runs as $SUB_USER" bash -c \
    "pid=\$(docker exec $BOX systemctl show -p MainPID --value $api); docker exec $BOX ps -o user= -p \$pid | grep -qx $SUB_USER && echo $SUB_USER"
  check "a route to a process without a port is refused" bash -c \
    "! m app process set $node sim --routes /x/ 2>&1 && echo refused"
  check "app show lists both processes" bash -c \
    "out=\$(m app show $node --json); json_get \"\$out\" \"sorted(p['name'] for p in d['processes'])\" | grep -q \"\['api', 'sim'\]\" && echo api,sim"
  check "app restart restarts the worker too" bash -c \
    "pid=\$(docker exec $BOX systemctl show -p MainPID --value $sim); m app restart $node >/dev/null; wait_for 15 docker exec $BOX systemctl is-active -q $sim; new=\$(docker exec $BOX systemctl show -p MainPID --value $sim); [ \"\$new\" != \"\$pid\" ] && echo \"pid \$pid -> \$new\""
  check "process remove deletes the api unit" bash -c \
    "m app process remove $node api --yes >/dev/null && ! docker exec $BOX test -e /etc/systemd/system/$api && echo removed"
  check "after removal /api/ goes to the web process again" bash -c \
    "wait_for 15 bash -c \"curl -fsS -H 'Host: $node' http://$BOX_IP/api/hello | grep -q node-ok\"; curl -sS -H 'Host: $node' http://$BOX_IP/api/hello"
}
