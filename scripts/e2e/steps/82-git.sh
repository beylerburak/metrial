# Step 8b: per-site git deploy from one local monorepo: two static sites in different
# subdirectories, a push webhook that changes one subdirectory deploys only that site, releases
# switch atomically (the docroot stays a plain directory) and roll back, and the subscription's
# shared environment reaches a node app deployed from the same repository.

# git_json DOMAIN EXPR: a field of `metrial git show DOMAIN --json`.
git_json() { json_get "$(m git show "$1" --json)" "$2"; }

# deploy_ok DOMAIN: `metrial git deploy` waits; succeeds when the deployment did.
deploy_ok() { m git deploy "$1" --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["id"], d["status"]); sys.exit(d["status"] != "succeeded")'; }

export -f git_json deploy_ok

step_git() {
  step "8b git deploy (monorepo, webhook, rollback, shared env)"
  [ -n "$SUB_ID" ] || { skip "git" "no subscription from step 1"; return; }
  local one=one.$SITE two=two.$SITE app=app.$SITE repo=/srv/e2e-mono.git work=/srv/e2e-mono

  # The panel refuses file:// repositories unless the server allows them (tests only).
  check "allow file:// repositories for the test" boxsh "
    grep -qx METRIAL_GIT_ALLOW_FILE=1 /etc/metrial/metrial.env || echo METRIAL_GIT_ALLOW_FILE=1 >> /etc/metrial/metrial.env
    systemctl restart metrial && sleep 1 && systemctl is-active metrial-helper metrial"
  wait_for 30 m subscription list >/dev/null

  # The monorepo belongs to the subscription user (git refuses repositories of other users).
  check "monorepo with sites/one, sites/two, sites/app" boxsh "
    set -e
    rm -rf $repo $work; mkdir -p $repo $work; chown $SUB_USER: $repo $work
    runuser -u $SUB_USER -- bash -ec '
      git init -q --bare -b main $repo
      cd $work; git init -q -b main .
      mkdir -p sites/one sites/two sites/app
      echo one-v1 > sites/one/index.html; echo two-v1 > sites/two/index.html
      printf \"%s\n\" \"require(\\\"http\\\").createServer((q, r) => r.end(\\\"app:\\\" + process.env.SHARED_GREETING + \\\":\\\" + process.env.OWN)).listen(process.env.PORT, process.env.HOST)\" > sites/app/server.js
      git add -A; git -c user.name=e2e -c user.email=e2e@e2e.test commit -qm v1
      git push -q $repo HEAD:main'
    echo pushed"

  local d
  check "plan e2e allows more domains" m plan update e2e --domains 10
  for d in "$one" "$two" "$app"; do
    check "subdomain $d added" m domain add "$SITE" "$d" --kind subdomain
  done
  check "git connect $one (subdir sites/one)" m git connect "$one" --url "file://$repo" --subdir sites/one --keep 2
  check "git connect $two (subdir sites/two)" m git connect "$two" --url "file://$repo" --subdir sites/two --keep 2
  check "both sites share one source (deploy key and webhook)" bash -c \
    "[ \"\$(git_json $one \"d['webhook_path']\")\" = \"\$(git_json $two \"d['webhook_path']\")\" ] && git_json $two \"d['shared_with']\""
  check "deploy $one" deploy_ok "$one"
  check "deploy $two" deploy_ok "$two"
  check "$one serves sites/one only" bash -c \
    "curl -sS -H 'Host: $one' http://$BOX_IP/ | grep -qx one-v1 && ! curl -sS -o /dev/null -w '%{http_code}' -H 'Host: $one' http://$BOX_IP/sites/one/index.html | grep -q 200 && echo one-v1"
  check "$two serves two-v1" bash -c "curl -sS -H 'Host: $two' http://$BOX_IP/ | grep -qx two-v1 && echo two-v1"
  local docroot
  docroot=$(json_get "$(m domain show "$two" --json)" "d['docroot']")
  check "docroot of $two is a plain directory owned by $SUB_USER (no symlink)" boxsh "
    p=/var/www/vhosts/$SITE/$docroot; [ -d \$p ] && [ ! -L \$p ] && stat -c '%U %a' \$p | grep -q '^$SUB_USER '; stat -c '%U %a' \$p"

  # A push that changes only sites/two: the webhook deploys two, not one.
  local before_one hook sha out ids
  before_one=$(json_get "$(m deployment list "$one" --json)" "len(d)")
  check "push v2 of sites/two" as_user "$SUB_USER" "
    cd $work; echo two-v2 > sites/two/index.html
    git -c user.name=e2e -c user.email=e2e@e2e.test commit -qam v2; git push -q $repo HEAD:main; git rev-parse HEAD"
  sha=$(as_user "$SUB_USER" "cd $work && git rev-parse HEAD")
  hook=$(git_json "$two" "d['webhook_path']")
  out=$(boxsh "curl -sS -X POST -H 'Content-Type: application/json' -H 'X-GitHub-Event: push' \
    --data '{\"ref\":\"refs/heads/main\",\"after\":\"$sha\",\"commits\":[{\"added\":[],\"modified\":[\"sites/two/index.html\"],\"removed\":[]}]}' \
    http://127.0.0.1:8080$hook")
  check "webhook queues only $two" bash -c \
    "json_get '$out' \"[x['domain'] for x in d['deployments']]\" | grep -qx \"\\['$two'\\]\" && echo '$out' | head -c 160"
  ids=$(json_get "$out" "' '.join(str(x['id']) for x in d['deployments'])")
  check "webhook deployment of $two succeeds" bash -c \
    "for i in \$(seq 60); do s=\$(json_get \"\$(m deployment show $ids --json)\" \"d['status']\"); [ \$s = succeeded ] && { echo \$s; exit 0; }; [ \$s = failed ] && { m deployment show $ids; exit 1; }; sleep 1; done; exit 1"
  check "$two serves two-v2" bash -c "curl -sS -H 'Host: $two' http://$BOX_IP/ | grep -qx two-v2 && echo two-v2"
  check "$one was not deployed again" bash -c \
    "[ \"\$(json_get \"\$(m deployment list $one --json)\" 'len(d)')\" = $before_one ] && echo unchanged"
  check "a push touching nothing of the sites deploys nothing" bash -c "
    out=\$(docker exec $BOX curl -sS -X POST -H 'Content-Type: application/json' \
      --data '{\"ref\":\"refs/heads/main\",\"after\":\"$sha\",\"commits\":[{\"added\":[\"README.md\"],\"modified\":[],\"removed\":[]}]}' \
      http://127.0.0.1:8080$hook); json_get \"\$out\" \"d['status']\" | grep -qx unchanged && echo unchanged"

  # Rollback restores the previous release.
  check "git rollback $two" bash -c "m git rollback $two --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d[\"kind\"], d[\"status\"], d[\"release_of\"]); sys.exit(d[\"status\"] != \"succeeded\")'"
  check "$two serves two-v1 again" bash -c "curl -sS -H 'Host: $two' http://$BOX_IP/ | grep -qx two-v1 && echo two-v1"
  check "releases of $two are kept on disk (2)" boxsh \
    "ls /var/www/vhosts/$SITE/.deploy/$two/releases | wc -l | grep -qx 2 && ls /var/www/vhosts/$SITE/.deploy/$two/releases | tr '\n' ' '"

  # Shared environment of the subscription reaches a node app (the app's own variable too).
  check "shared env SHARED_GREETING set" bash -c "printf 'SHARED_GREETING=hello-shared\nOWN=from-shared\n' | m git env $SITE --env-file - >/dev/null && m git env $SITE"
  check "git connect $app (subdir sites/app)" m git connect "$app" --url "file://$repo" --subdir sites/app
  check "deploy $app" deploy_ok "$app"
  docroot=$(json_get "$(m domain show "$app" --json)" "d['docroot']")
  check "app set node in the release docroot (own OWN=from-app)" bash -c \
    "printf 'OWN=from-app\n' | m app set $app --runtime node --command 'node server.js' --workdir $docroot --env-file -"
  check "app start" m app start "$app"
  check "node app sees the shared variable; its own one wins" bash -c \
    "wait_for 20 bash -c \"curl -fsS -H 'Host: $app' http://$BOX_IP/ | grep -qx app:hello-shared:from-app\"; curl -sS -H 'Host: $app' http://$BOX_IP/"
  m app stop "$app" >/dev/null 2>&1 || true
}
