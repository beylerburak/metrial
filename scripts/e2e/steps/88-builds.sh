# Step 8c: builds of a pnpm monorepo (docs/git-deploy.md): five sites of one repository build
# at once from one push; the server-wide queue keeps at most two running, warms the shared pnpm
# store with one build first and holds builds back for memory; each build runs in its own
# capped unit, so a memory-hungry one is killed with a clear message while the others succeed;
# a later push to one workspace package redeploys only the site that depends on it.

# bq_log: the queue snapshots the poller wrote (one JSON document per line).
bq_poll_start() {
  boxsh "rm -f /tmp/bq.log; nohup bash -c 'while :; do metrial build queue --json | tr -d \"\\n\"; echo; sleep 0.4; done' >/tmp/bq.log 2>&1 & echo \$! >/tmp/bq.pid"
}
bq_poll_stop() { boxsh 'kill $(cat /tmp/bq.pid) 2>/dev/null; true'; }

# bq_memory_start MB: the panel sees MB of free memory minus what the builds use, whatever else
# the test machine does. A file over /proc/meminfo, for the panel's mount namespace and the CLI.
bq_memory_start() {
  boxsh "cat > /tmp/bq-mem.sh <<'SH'
pid=\$(systemctl show metrial -p MainPID --value)
write() {
  used=0
  for v in \$(systemctl show 'metrial-deploy-*' -p MemoryCurrent --value 2>/dev/null); do
    case \$v in *[!0-9]*) ;; *) used=\$((used + v / 1024)) ;; esac
  done
  text=\$(sed \"s/^MemAvailable:.*/MemAvailable: \$((\$1 * 1024 - used)) kB/\" /proc/meminfo)
  printf '%s\\n' \"\$text\" | dd of=/run/metrial/bq-meminfo conv=notrunc status=none
}
sed 's/\$/                    /' /proc/meminfo > /run/metrial/bq-meminfo
write \$1
nsenter -t \$pid -m mount --bind /run/metrial/bq-meminfo /proc/meminfo || exit 1
mount --bind /run/metrial/bq-meminfo /proc/meminfo || exit 1
touch /tmp/bq-mem.ready
while :; do write \$1; sleep 0.2; done
SH
    rm -f /tmp/bq-mem.ready; nohup bash /tmp/bq-mem.sh $1 >/tmp/bq-mem.log 2>&1 & echo \$! >/tmp/bq-mem.pid
    for i in \$(seq 50); do [ -e /tmp/bq-mem.ready ] && exit 0; sleep 0.1; done; cat /tmp/bq-mem.log; exit 1"
}
bq_memory_stop() {
  boxsh 'kill $(cat /tmp/bq-mem.pid) 2>/dev/null; nsenter -t $(systemctl show metrial -p MainPID --value) -m umount /proc/meminfo; umount /proc/meminfo; rm -f /run/metrial/bq-meminfo'
}

# bq_stat PY: evaluates PY over `snaps` (list of queue views) in the box.
bq_stat() {
  boxsh "python3 - <<'PY'
import json
snaps = []
for line in open('/tmp/bq.log'):
    try:
        snaps.append(json.loads(line))
    except Exception:
        pass
$1
PY"
}

# all_done IDS...: every deployment finished; prints id:status pairs.
all_done() {
  local id s out=""
  for id in "$@"; do
    s=$(json_get "$(m deployment show "$id" --json)" "d['status']")
    case "$s" in succeeded|failed) out="$out $id:$s" ;; *) return 1 ;; esac
  done
  echo "$out"
}

# hook_post PATH JSON: posts a push payload to the webhook from inside the box.
hook_post() {
  docker exec -i "$BOX" curl -sS -X POST -H 'Content-Type: application/json' \
    -H 'X-GitHub-Event: push' --data-binary @- "http://127.0.0.1:8080$1" <<<"$2"
}

# dep_status ID: status of a deployment.
dep_status() { json_get "$(m deployment show "$1" --json)" "d['status']"; }

# mcp_as comes from step 1; defined here too for `--only builds --reuse`.
declare -F mcp_as >/dev/null || mcp_as() {
  boxsh "curl -sS --max-time 20 -H 'Authorization: Bearer $1' -H 'Content-Type: application/json' \
    -H 'Accept: application/json, text/event-stream' http://127.0.0.1:8080/mcp \
    -d '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"$2\",\"arguments\":$3}}'"
}

export -f bq_stat all_done hook_post dep_status mcp_as

step_builds() {
  step "8c builds: capped units, memory-aware queue, shared pnpm store, workspace deploys"
  # With --reuse the subscription of step 1 is still there.
  SITE=${SITE:-site.test}
  if [ -z "${SUB_ID:-}" ] && out=$(m subscription show "$SITE" --json 2>/dev/null); then
    SUB_ID=$(json_get "$out" "d['id']"); SUB_USER=$(json_get "$out" "d['sys_user']")
  fi
  [ -n "${SUB_ID:-}" ] || { skip "builds" "no subscription from step 1"; return; }
  local repo=/srv/e2e-pnpm.git work=/srv/e2e-pnpm s out
  local sites="a b c d hog"

  check "allow file:// repositories for the test" boxsh "
    grep -qx METRIAL_GIT_ALLOW_FILE=1 /etc/metrial/metrial.env || echo METRIAL_GIT_ALLOW_FILE=1 >> /etc/metrial/metrial.env
    systemctl restart metrial && sleep 1 && systemctl is-active metrial-helper metrial"
  wait_for 30 m subscription list >/dev/null
  check "pnpm installed" boxsh "command -v pnpm >/dev/null || npm install -g --silent pnpm@9 >/dev/null 2>&1; pnpm --version"

  # sites/a and sites/b use packages/ui, sites/c uses packages/other, sites/d nothing; every
  # site holds 600 MB for 3 s while building, so the queue learns a real peak. sites/hog
  # allocates until something stops it.
  check "pnpm monorepo with five sites and two packages" boxsh "
    set -e
    rm -rf $repo $work; mkdir -p $repo $work; chown $SUB_USER: $repo $work
    runuser -u $SUB_USER -- env HOME=/tmp/e2e-pnpm-home bash -ec '
      git init -q --bare -b main $repo
      cd $work; git init -q -b main .
      printf \"{\\\"name\\\":\\\"mono\\\",\\\"private\\\":true}\n\" > package.json
      printf \"packages:\n  - sites/*\n  - packages/*\n\" > pnpm-workspace.yaml
      printf \"# e2e\n\" > .npmrc
      mkdir -p packages/ui packages/other
      printf \"{\\\"name\\\":\\\"@e2e/ui\\\",\\\"version\\\":\\\"1.0.0\\\",\\\"dependencies\\\":{\\\"is-number\\\":\\\"7.0.0\\\"}}\n\" > packages/ui/package.json
      echo \"module.exports = 1\" > packages/ui/index.js
      printf \"{\\\"name\\\":\\\"@e2e/other\\\",\\\"version\\\":\\\"1.0.0\\\"}\n\" > packages/other/package.json
      echo \"module.exports = 2\" > packages/other/index.js
      for s in a b c d; do
        mkdir -p sites/\$s
        case \$s in a|b) dep=\",\\\"dependencies\\\":{\\\"@e2e/ui\\\":\\\"workspace:*\\\"}\" ;; c) dep=\",\\\"dependencies\\\":{\\\"@e2e/other\\\":\\\"workspace:*\\\"}\" ;; *) dep= ;; esac
        printf \"{\\\"name\\\":\\\"site-%s\\\",\\\"private\\\":true%s}\n\" \$s \"\$dep\" > sites/\$s/package.json
        echo \$s-v1 > sites/\$s/index.html
      done
      mkdir -p sites/hog; echo hog > sites/hog/index.html
      pnpm install --lockfile-only >/dev/null
      git add -A; git -c user.name=e2e -c user.email=e2e@e2e.test commit -qm v1
      git push -q $repo HEAD:main'
    ls $work/pnpm-lock.yaml"

  check "plan e2e: more domains, 8 GB memory, 8 GB disk" m plan update e2e --domains 20 --memory-mb 8192 --disk-mb 8192
  local build='pnpm install --frozen-lockfile --prefer-offline && node -e "const b=Buffer.alloc(600*1024*1024,1); setTimeout(()=>console.log(b.length),3000)" && mkdir -p dist && cp index.html dist/'
  local hog='node -e "const a=[]; for(;;) a.push(Buffer.alloc(32*1024*1024,1))"'
  for s in $sites; do
    check "site $s.$SITE connected to sites/$s" bash -c "
      m domain add $SITE $s.$SITE --kind subdomain >/dev/null 2>&1 || true
      m git connect $s.$SITE --url file://$repo --subdir sites/$s --watch packages,pnpm-lock.yaml --keep 2 >/dev/null"
  done
  for s in a b c d; do
    check "build of $s: pnpm, 2 GB" bash -c "
      m git build $s.$SITE --command '$build' --publish dist >/dev/null && m build memory $s.$SITE 2048 >/dev/null && m build show $s.$SITE --json | grep -o '\"effective_mb\":[0-9]*'"
  done
  check "build of hog: memory hog, 256 MB" bash -c "
    m git build hog.$SITE --command '$hog' --publish . >/dev/null && m build memory hog.$SITE 256 >/dev/null && m build show hog.$SITE"
  check "at most two builds at once on the server" m settings set build_concurrency 2
  check "out of range build memory is refused" bash -c "! m build memory a.$SITE 100 >/dev/null 2>&1 && m build memory a.$SITE 100 2>&1 | grep -o 'must be.*'"

  # One push without a file list: every site deploys at once.
  local hook out ids
  hook=$(json_get "$(m git show a.$SITE --json)" "d['webhook_path']")
  bq_poll_start
  out=$(hook_post "$hook" '{"ref":"refs/heads/main","after":"1111111111111111111111111111111111111111","forced":true,"commits":[]}')
  ids=$(json_get "$out" "' '.join(str(x['id']) for x in d['deployments'])")
  check "one push queues all five sites" bash -c "[ \$(echo $ids | wc -w) = 5 ] && echo $ids"
  check "a waiting deployment shows its place and reason" bash -c "
    for i in \$(seq 40); do
      t=\$(m deployment list --subscription $SUB_ID | grep -E 'queued #[0-9]+: ' | head -1)
      [ -n \"\$t\" ] && { echo \"\$t\" | tr -s ' ' | cut -c1-120; exit 0; }
      sleep 0.5
    done; exit 1"
  check "all five deployments finish" wait_for 300 all_done $ids
  bq_poll_stop
  check "never more than two builds ran at once" bq_stat "
m = max((sum(1 for b in s['builds'] if b['status'] == 'running') for s in snaps), default=0)
print('max running', m, 'snapshots', len(snaps)); assert 1 <= m <= 2"
  check "the first build of the repository ran alone (group), others waited with a position" bq_stat "
w = [b for s in snaps for b in s['builds'] if b['status'] == 'queued']
reasons = sorted({b['reason'] for b in w if b['reason']})
print(reasons, 'positions', sorted({b['position'] for b in w if b['position']}))
assert 'group' in reasons and all(b['position'] for b in w if b['reason'])"
  check "running builds report their memory and cap" bq_stat "
r = [b for s in snaps for b in s['builds'] if b['status'] == 'running' and (b['current_mb'] or 0) > 100]
print(len(r), r[0]['domain'], r[0]['current_mb'], r[0]['cap_mb']); assert r"
  local id
  for id in $ids; do
    s=$(json_get "$(m deployment show "$id" --json)" "d['domain'].split('.')[0]")
    if [ "$s" = hog ]; then
      check "hog's build is killed at its cap with a clear message" bash -c "
        m deployment show $id | grep -m1 -E 'build ran out of memory: peak [0-9.]+ (MB|GB), limit 256 MB'"
      check "hog's deployment records the out-of-memory kill" bash -c "
        out=\$(m deployment show $id --json); json_get \"\$out\" \"(d['status'], d['build_oom'], d['build_memory_mb'], d['build_peak_mb'])\" | tee /dev/stderr | grep -q \"'failed', True, 256\""
      check "hog has no live release (the failed build changed nothing)" bash -c "
        [ \"\$(json_get \"\$(m git show hog.$SITE --json)\" \"d['live_deployment_id']\")\" = None ] && echo none"
    else
      check "$s built in its own unit and went live" bash -c "
        [ \$(dep_status $id) = succeeded ] && m deployment show $id | grep -oE 'unit metrial-deploy-$s\\.[^ ,)]*|Build memory: peak [0-9]+ MB of 2048 MB' | tr '\n' ' '"
      check "$s serves $s-v1" bash -c "curl -sS -H 'Host: $s.$SITE' http://$BOX_IP/ | grep -qx $s-v1 && echo $s-v1"
    fi
  done
  check "the build unit is gone after the build" boxsh "! systemctl list-units --all 'metrial-deploy-*' --no-legend | grep -q . && echo none"
  check "the subscription's pnpm store is shared and private (0700, the user's)" boxsh "
    d=/var/lib/metrial/cache/$SUB_USER; stat -c '%U %a' \$d | grep -q '^$SUB_USER 700' && ls \$d/pnpm-store | tr '\n' ' '"
  check "later builds reuse the store instead of downloading" bash -c "
    for id in $ids; do m deployment show \$id; done | grep -m1 -E 'reused [1-9][0-9]*, downloaded 0'"
  check "the learned peak of a site is about its 600 MB" bash -c "
    json_get \"\$(m build show a.$SITE --json)\" \"(d['learned_peak_mb'], d['expected_mb'])\" | tee /dev/stderr | python3 -c 'import sys,ast; p,e=ast.literal_eval(sys.stdin.read()); assert 550 < p < 1100 and e > p'"
  check "workspace dependencies are recorded" bash -c "
    a=\$(json_get \"\$(m git show a.$SITE --json)\" \"d['workspace_deps']\")
    c=\$(json_get \"\$(m git show c.$SITE --json)\" \"d['workspace_deps']\")
    dd=\$(json_get \"\$(m git show d.$SITE --json)\" \"d['workspace_deps']\")
    echo \"a=\$a c=\$c d=\$dd\"; [ \"\$a\" = \"['packages/ui']\" ] && [ \"\$c\" = \"['packages/other']\" ] && [ \"\$dd\" = '[]' ]"

  # Memory: leave room for one build's expected peak and a half; with one running the next waits.
  local expected avail=20000
  expected=$(json_get "$(m build show a.$SITE --json)" "d['expected_mb']")
  check "free memory is a known number for the queue" bq_memory_start "$avail"
  check "reserve all but 1.5x one build's expected peak ($expected MB)" m settings set build_memory_reserve_mb $((avail - expected * 3 / 2))
  check "push v2 touching a root file (.npmrc)" as_user "$SUB_USER" "
    cd $work; echo '# v2' >> .npmrc; for s in a b c d; do echo \$s-v2 > sites/\$s/index.html; done
    git -c user.name=e2e -c user.email=e2e@e2e.test commit -qam v2; git push -q $repo HEAD:main; git rev-parse HEAD"
  bq_poll_start
  out=$(hook_post "$hook" '{"ref":"refs/heads/main","after":"2222222222222222222222222222222222222222","commits":[{"added":[],"modified":[".npmrc"],"removed":[]}]}')
  ids=$(json_get "$out" "' '.join(str(x['id']) for x in d['deployments'])")
  check "a root file redeploys every workspace site, not hog (watch paths)" bash -c "
    json_get '$out' \"sorted(x['domain'].split('.')[0] for x in d['deployments'])\" | grep -qx \"\\['a', 'b', 'c', 'd'\\]\" && echo $ids"
  check "v2 deployments finish" wait_for 300 all_done $ids
  bq_poll_stop
  bq_memory_stop
  m settings unset build_memory_reserve_mb >/dev/null
  check "a build waited for memory with need and free shown" bq_stat "
w = [b for s in snaps for b in s['builds'] if b['reason'] == 'memory']
print(len(w), w and (w[0]['domain'], w[0]['position'], w[0]['need_mb'], w[0]['free_mb'])); assert w and w[0]['need_mb'] > w[0]['free_mb']"
  check "while one waited for memory only one build ran" bq_stat "
x = [sum(1 for b in s['builds'] if b['status'] == 'running') for s in snaps if any(b['reason'] == 'memory' for b in s['builds'])]
print(set(x)); assert x and max(x) == 1"
  check "MCP build_queue answers" bash -c "
    tok=\$(json_get \"\$(m token create e2e-builds-\$RANDOM --json)\" \"d['token']\")
    out=\$(mcp_as \"\$tok\" build_queue '{}'); echo \"\$out\" | grep -q 'per_subscription' && echo \"\$out\" | head -c 120"
  check "hog's last push says why it was skipped" bash -c "
    json_get \"\$(m git show hog.$SITE --json)\" \"d['last_push']\" | grep -E \"'deployed': False.*none in the site folder or its watch paths\""

  # A push to packages/other: only c depends on it (the 'packages' watch path no longer counts).
  check "push v3 changing packages/other" as_user "$SUB_USER" "
    cd $work; echo 'module.exports = 3' > packages/other/index.js
    git -c user.name=e2e -c user.email=e2e@e2e.test commit -qam v3; git push -q $repo HEAD:main; git rev-parse HEAD"
  out=$(hook_post "$hook" '{"ref":"refs/heads/main","after":"3333333333333333333333333333333333333333","commits":[{"added":[],"modified":["packages/other/index.js"],"removed":[]}]}')
  ids=$(json_get "$out" "' '.join(str(x['id']) for x in d['deployments'])")
  local cid
  cid=$(json_get "$out" "' '.join(str(x['id']) for x in d['deployments'] if x['domain'].startswith('c.'))")
  check "packages/other deploys c of the workspace sites; hog (no graph) by its 'packages' watch path" bash -c "
    json_get '$out' \"sorted(x['domain'].split('.')[0] for x in d['deployments'])\" | grep -qx \"\\['c', 'hog'\\]\" && echo $ids"
  check "c's deployment says why" bash -c "
    m deployment show $cid | grep -E 'triggered by: packages/other/index.js changed \\(workspace package packages/other it depends on\\)'"
  check "c's v3 deployment finishes" bash -c "wait_for 120 all_done $ids >/dev/null && [ \$(dep_status $cid) = succeeded ] && echo ok"
  check "git show a: skipped, with the reason" bash -c "
    m git show a.$SITE | grep -E 'last push .*skipped: 1 changed file\\(s\\), e.g. packages/other/index.js, none in the site folder, its 1 workspace package\\(s\\) or the workspace root files'"
  check "git show c: deployed, with the reason" bash -c "m git show c.$SITE | grep -E 'last push .*deployed: packages/other/index.js changed'"
  check "git show a lists its workspace deps" bash -c "m git show a.$SITE | grep -E 'workspace deps +packages/ui'"
  m settings unset build_concurrency >/dev/null
}
