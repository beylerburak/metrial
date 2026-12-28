# Step 4c: server backup plans (docs/backup-plans.md): one plan backs up every subscription and
# the panel itself; per-subscription content, retention, run history, the "still running" skip,
# failure notifications, a Google Drive parent folder chosen with the Picker (fake Google), and
# the disaster recovery: a second, freshly installed box gets the panel and the site back from the
# plan's snapshots (`metrial restore-panel`, `metrial backup-plan recover`).
# Needs the site (step 1); databases (step 3) are used when present; mail is set up here.

PLANS_DIR=/srv/e2e-plans
BOX2=$PREFIX-box2
export PLANS_DIR BOX2

# box2 CMD... / m2 ARGS...: the second (recovery) server.
box2() { docker exec "$BOX2" "$@"; }
m2() { docker exec -i "$BOX2" metrial "$@"; }
# plan_run NAME: `metrial backup-plan run` as JSON (waits for the run).
plan_run() { m backup-plan run "$1" --json 2>&1; }
# item_of 'run json' LABEL 'python expression on i': one item of a run.
item_of() { printf '%s' "$1" | python3 -c "import json,sys; d=json.load(sys.stdin); i=[x for x in d['items'] if x['label']==sys.argv[1]][0]; print($3)" "$2"; }
export -f box2 m2 plan_run item_of

put_plan_mail() { # NAME SUBJECT: one delivered message for pl@SITE (as vmail)
  boxsh "v=/var/vmail/$SITE; d=\$v/pl/Maildir; install -d -o vmail -g vmail -m 0700 \$v \$v/pl \$d \$d/cur \$d/new \$d/tmp; \
    printf 'From: a@example.test\nSubject: %s\n\nbody of %s\n' '$2' '$1' > \$d/cur/$1:2,S; chown vmail:vmail \$d/cur/$1:2,S; chmod 600 \$d/cur/$1:2,S"
}

step_plans() {
  step "4c server backup plans"
  [ -n "$SUB_ID" ] || { skip "backup plans" "no subscription from step 1"; return; }
  local out dest plan run panel_backup site_backup key had_url

  # ---- content: a page, a mailbox with mail, database rows.
  echo "plans page $(date +%s)" | m files put "$SITE" - httpdocs/index.html >/dev/null
  m mail enable "$SITE" >/dev/null 2>&1
  printf '%s\n' 'Pl-mail-pass-42!' | docker exec -i "$BOX" metrial mailbox create "pl@$SITE" --password-stdin >/dev/null 2>&1
  for i in 1 2 3; do put_plan_mail "300$i.e2e" "plan message $i"; done
  if [ -n "${MY_DB:-}" ]; then
    my_sql 'CREATE TABLE IF NOT EXISTS orders (id INT PRIMARY KEY, note VARCHAR(40)); REPLACE INTO orders VALUES (7, "plan order")' >/dev/null
    pg_sql 'CREATE TABLE IF NOT EXISTS orders (id int PRIMARY KEY, note text); INSERT INTO orders VALUES (7, $$plan order$$) ON CONFLICT (id) DO UPDATE SET note = EXCLUDED.note' >/dev/null
  fi
  had_url=$(m settings get public_url 2>/dev/null)
  [ -n "$had_url" ] || m settings set public_url https://panel.e2e.test >/dev/null

  # ---- a plan: every subscription and the panel, to an admin folder.
  out=$(m backup-destination add --kind local --name "E2E plans" --path "$PLANS_DIR" --json 2>&1)
  dest=$(json_get "$out" "d['id']" 2>/dev/null)
  check "plan destination (local folder) added" bash -c "[ -n '$dest' ] && echo 'id $dest'"
  check "the destination folder is created for the panel's user" bash -c \
    "box stat -c '%U %a' $PLANS_DIR | grep -qx 'metrial 700' && echo 'metrial 700'"
  boxsh "mkdir -p /srv/e2e-foreign && echo x > /srv/e2e-foreign/f"
  check "a non-empty folder of another user is not handed to the panel" bash -c \
    "m backup-destination add --kind local --name foreign --path /srv/e2e-foreign 2>&1 | grep -q 'not empty' && echo refused"
  check "local destinations only below /srv, /mnt, ... (the panel can write only there)" bash -c \
    "m backup-destination add --kind local --name opt --path /opt/backups 2>&1 | grep -q 'below /srv' && echo refused"
  box rm -rf /srv/e2e-foreign
  check "a plan refuses an invalid schedule" bash -c \
    "m backup-plan add --name bad --schedule 5h 2>&1 | grep -q 'every_hours' && echo refused"
  out=$(m backup-plan add --name "E2E nightly" --destination "$dest" --schedule daily@03:00 --panel on \
    --subscriptions all --keep-last 3 --keep-daily 0 --keep-weekly 0 --json 2>&1)
  plan=$(json_get "$out" "d['id']" 2>/dev/null)
  check "plan created: all subscriptions + the panel, daily at 03:00 UTC, next run shown" json_get "$out" \
    "d['include_panel'] and d['subscriptions']=='all' and d['next_run'] and 'next run %s' % d['next_run']"

  out=$(plan_run "E2E nightly")
  run=$(json_get "$out" "d['id']" 2>/dev/null)
  check "manual run: the site and the panel succeeded" json_get "$out" \
    "(d['status']=='succeeded' or (_ for _ in ()).throw(Exception(d))) and '%d items, %d bytes uploaded' % (d['items_total'], d['uploaded_bytes'])"
  site_backup=$(item_of "$out" "$SITE" "i['backup_id']" 2>/dev/null)
  panel_backup=$(item_of "$out" panel "i['backup_id']" 2>/dev/null)
  check "the panel snapshot is in its own encrypted repository" bash -c \
    "box test -f $PLANS_DIR/panel.e2e.test/metrial-panel/repo/config && box find $PLANS_DIR/panel.e2e.test/metrial-panel/repo/data -type f | head -n1 | grep . && ! box grep -rl 'CREATE TABLE' $PLANS_DIR/panel.e2e.test/metrial-panel/repo >/dev/null"
  out=$(plan_run "E2E nightly")
  check "second run uploads only changes for the site (< 100 KB)" item_of "$out" "$SITE" \
    "(i['uploaded_bytes'] < 100000 or (_ for _ in ()).throw(Exception(i))) and '%d bytes uploaded' % i['uploaded_bytes']"
  check "the plan's backups are listed under the subscription with plan_id" bash -c \
    "m backup list --subscription $SITE --json | python3 -c \"import json,sys; r=[b for b in json.load(sys.stdin) if b.get('plan_id')==$plan]; assert len(r)>=2, r; print(len(r), 'plan backups')\""

  # ---- per-subscription content: no mail for the site.
  m backup-plan update "E2E nightly" --without-mail "$SITE" >/dev/null
  out=$(plan_run "E2E nightly")
  local nomail
  nomail=$(item_of "$out" "$SITE" "i['backup_id']" 2>/dev/null)
  check "\"all subscriptions, but no mail for $SITE\": the run leaves mail out" bash -c \
    "m backup list --subscription $SITE --json | python3 -c \"import json,sys; b=[x for x in json.load(sys.stdin) if x['id']==${nomail:-0}][0]; assert b['content']['mail'] is False and b['content']['files'], b['content']; print(b['content'])\""
  check "retention keeps the newest 3 runs of the plan" bash -c \
    "m backup list --subscription $SITE --json | python3 -c \"import json,sys; r=[b for b in json.load(sys.stdin) if b.get('plan_id')==$plan and b['status']=='succeeded']; assert len(r)==3, len(r); print('3 kept')\""
  check "\"all except $SITE\": the run backs up only the panel" bash -c \
    "m backup-plan update 'E2E nightly' --subscriptions except --list $SITE >/dev/null && \
     plan_run 'E2E nightly' | python3 -c \"import json,sys; d=json.load(sys.stdin); l=[i['label'] for i in d['items']]; assert '$SITE' not in l and 'panel' in l, l; print(l)\""
  m backup-plan update "E2E nightly" --subscriptions all --list '' --without-mail '' >/dev/null
  check "--without-mail '' gives the site its mail back" bash -c \
    "m backup-plan show 'E2E nightly' --json | python3 -c \"import json,sys; d=json.load(sys.stdin); s=[x for x in d.get('selected',[]) if x['content']['mail'] is False]; assert not s, s; print('mail included')\""

  # ---- a slot whose previous run still works is skipped (and logged). The site's backup lock is
  # held from the database, so the manual run waits.
  boxsh "nohup runuser -u postgres -- psql -d metrial -qtA -c 'SELECT pg_advisory_lock(1313, $SUB_ID); SELECT pg_sleep(150)' >/dev/null 2>&1 & echo \$! > /tmp/e2e-lock.pid"
  sleep 2
  api_login >/dev/null
  api POST "/backup-plans/$plan/run" >/dev/null
  m backup-plan update "E2E nightly" --schedule 1h >/dev/null
  check "the scheduler records the due slot as skipped while the run works" wait_for 100 bash -c \
    "m backup-plan runs 'E2E nightly' --json | python3 -c \"import json,sys; r=json.load(sys.stdin); s=[x for x in r if x['status']=='skipped']; assert s and r[0]['status'] in ('running','skipped'), r[:2]; print(s[0]['error'])\""
  check "a second manual run is refused while one works" bash -c \
    "m backup-plan run 'E2E nightly' 2>&1 | grep -q 'running already' && echo refused"
  check "the skip is in the action log" bash -c "m action list --action backup_plan.skip --json | grep -q backup_plan.skip && echo logged"
  m backup-plan update "E2E nightly" --schedule daily@03:00 >/dev/null
  boxsh "pkill -f 'pg_sleep(150)' || true"
  check "the waiting run finishes once the lock is free" wait_for 120 bash -c \
    "m backup-plan runs 'E2E nightly' --json | python3 -c \"import json,sys; r=[x for x in json.load(sys.stdin) if x['trigger']=='manual'][0]; assert r['status']=='succeeded', r; print('run', r['id'], r['status'])\""

  # ---- failures: one admin notification per run, naming the failed items.
  # A destination folder that is a file: nothing can be written there.
  boxsh "rm -rf /srv/e2e-plans-locked"
  out=$(m backup-destination add --kind local --name "E2E locked" --path /srv/e2e-plans-locked --json 2>&1)
  boxsh "rm -rf /srv/e2e-plans-locked; echo not-a-folder > /srv/e2e-plans-locked"
  local locked
  locked=$(json_get "$out" "d['id']" 2>/dev/null)
  m backup-plan add --name "E2E failing" --destination "$locked" --schedule daily@04:00 --panel off --enabled off >/dev/null
  out=$(plan_run "E2E failing")
  check "a run that cannot write fails per item" json_get "$out" \
    "d['status']=='failed' and d['items_failed']>=1 and d['items'][0]['error'][:80]"
  check "one backup_plan.failed notification names the failed items" bash -c \
    "m notification list --json | python3 -c \"import json,sys; n=[x for x in json.load(sys.stdin)['items'] if x['kind']=='backup_plan.failed']; assert n and '$SITE' in n[0]['detail']['error'], n[:1]; print(n[0]['detail']['error'])\""
  m backup-plan remove "E2E failing" --yes >/dev/null
  m backup-destination remove "$locked" --yes >/dev/null 2>&1
  box rm -f /srv/e2e-plans-locked

  plans_drive_folder
  # Retention (newest 3) removed the first runs' backups: recover from the newest panel snapshot.
  panel_backup=$(m backup list --json | python3 -c "import json,sys; r=[b['id'] for b in json.load(sys.stdin) if b['domain']=='metrial-panel' and b.get('plan_id')==$plan and b['status']=='succeeded']; print(max(r) if r else '')")
  plans_disaster_recovery "$panel_backup"

  m backup-plan update "E2E nightly" --enabled off >/dev/null
  # The suspend and TLS steps look for the site step's own page.
  m files put "$SITE" /root/e2e-files/index.html httpdocs/index.html >/dev/null
  # The plan allows 5 mailboxes; the mail and spam steps create their own five on $SITE.
  m mailbox remove "pl@$SITE" --yes >/dev/null 2>&1
  [ -n "$had_url" ] || m settings unset public_url >/dev/null
}

# A Google Drive destination whose parent folder is a folder the user picked (Google Picker):
# invisible to the app until picked; backups go below it; changing the folder keeps older
# snapshots restorable.
plans_drive_folder() {
  local started url loc drive folder out first pid
  # The fake Google and the shell's connect flow (helpers from step 4b).
  declare -F start_fakedrive >/dev/null || . "$E2E/steps/41-backupdest.sh"
  if ! started=$(start_fakedrive 2>&1); then
    skip "Drive parent folder" "fake Google did not start: $started"
    return
  fi
  boxsh "sed -i '/^# e2e: fake Google/,/^METRIAL_GDRIVE_BACKOFF_MS/d' /etc/metrial/metrial.env; cat >> /etc/metrial/metrial.env <<ENVEOF
# e2e: fake Google
METRIAL_GOOGLE_AUTH_URL=$FD/o/oauth2/v2/auth
METRIAL_GOOGLE_TOKEN_URL=$FD/token
METRIAL_GDRIVE_API=$FD/drive/v3
METRIAL_GDRIVE_UPLOAD_API=$FD/upload/drive/v3
METRIAL_GDRIVE_BACKOFF_MS=100
ENVEOF
systemctl restart metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health >/dev/null
  m settings set google_client_id fake-client.apps.googleusercontent.com >/dev/null
  printf 'fake-secret\n' | docker exec -i "$BOX" metrial settings set google_client_secret >/dev/null
  check "the Picker's settings are validated (browser API key, project number)" bash -c \
    "m settings set google_app_id abc 2>&1 | grep -q 'project number' && m settings set google_app_id 123456789012 >/dev/null && \
     m settings set google_picker_api_key AIzaSyE2E-fake-browser-key_0123456 >/dev/null && \
     api_login >/dev/null && api GET /backup-destinations/google | grep -q '\"picker\":true' && echo configured"
  url=$(m backup-destination connect-google --name "Plans Drive" --json | python3 -c "import json,sys; print(json.load(sys.stdin)['url'])")
  loc=$(box curl -sS -o /dev/null -w '%{redirect_url}' "$url")
  box curl -sS "$(to_panel "$loc")" >/dev/null
  drive=$(m backup-destination list --json | python3 -c "import json,sys; print([d['id'] for d in json.load(sys.stdin) if d['name']=='Plans Drive'][0])")
  check "the Picker token endpoint gives a short-lived access token, key and app id" bash -c \
    "api POST /backup-destinations/$drive/picker | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['access_token'] and d['app_id']=='123456789012' and d['api_key'].startswith('AIza'), d.keys(); print('token for the Picker')\""

  folder=$(box curl -fsS -X POST "$FD/__control/user-folder?name=System" | python3 -c "import json,sys; print(json.load(sys.stdin)['id'])")
  check "a folder the user did not pick cannot be used (drive.file)" bash -c \
    "m backup-destination update $drive --folder-id $folder 2>&1 | grep -q 'folder picker' && echo refused"
  box curl -fsS -X POST "$FD/__control/grant?id=$folder" >/dev/null
  check "a picked folder becomes the parent folder" bash -c \
    "m backup-destination update $drive --folder-id $folder --json | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['folder_id']=='$folder' and d['folder_name']=='System', d; print(d['folder_name'] + '/' + d['folder'])\""
  m backup-plan add --name "E2E Drive" --destination "$drive" --schedule daily@05:00 --panel on --subscriptions only --list "$SITE" --keep-last 5 --enabled off >/dev/null
  out=$(plan_run "E2E Drive")
  export PLAN_OUT=$out
  first=$(item_of "$out" "$SITE" "i['backup_id']" 2>/dev/null)
  check "backups go below the picked folder (System/metrial-backups/<server>/...)" bash -c \
    "[ \"\$(printf '%s' \"\$PLAN_OUT\" | python3 -c 'import json,sys; print(json.load(sys.stdin)[\"status\"])')\" = succeeded ] && \
     box curl -fsS $FD/__control/tree | python3 -c \"import json,sys; p=[f['path'] for f in json.load(sys.stdin)]; a=[x for x in p if x.startswith('System/metrial-backups/panel.e2e.test/$SITE/repo/')]; b=[x for x in p if x.startswith('System/metrial-backups/panel.e2e.test/metrial-panel/repo/')]; assert a and b, p[:20]; print(len(a), 'site objects,', len(b), 'panel objects')\""
  check "the recovery key names the picked folder" bash -c \
    "m backup recovery-key $first --json | python3 -c \"import json,sys; d=json.load(sys.stdin); assert 'System/metrial-backups/panel.e2e.test/$SITE/repo' in d['location'], d['location']; print(d['location'])\""
  m backup-destination update "$drive" --folder-id root >/dev/null
  out=$(plan_run "E2E Drive")
  check "after the folder change new runs go to the new place" bash -c \
    "box curl -fsS $FD/__control/tree | python3 -c \"import json,sys; p=[f['path'] for f in json.load(sys.stdin)]; assert [x for x in p if x.startswith('metrial-backups/panel.e2e.test/$SITE/repo/snapshots/')], p[:20]; print('metrial-backups/panel.e2e.test/$SITE/repo')\""
  echo CORRUPT | m files put "$SITE" - httpdocs/index.html >/dev/null
  check "a snapshot from the old folder still restores" bash -c \
    "m backup restore $first $SITE --yes --mode files --path httpdocs/index.html >/dev/null && web / | grep -q 'plans page' && echo restored"
  m backup-plan remove "E2E Drive" --yes >/dev/null
  docker rm -f "$FAKEDRIVE" >/dev/null 2>&1 || true
}

# A second box, installed fresh: the panel and the site come back from the plan's snapshots.
plans_disaster_recovery() {
  local panel_backup=$1 log=$E2E_TMP/install-box2.log
  [ -n "$panel_backup" ] || { skip "disaster recovery" "no panel snapshot"; return; }
  m backup recovery-key "$panel_backup" --json | python3 -c "import json,sys; print(json.load(sys.stdin)['password'])" > "$E2E_TMP/panel-key"
  check "the panel's recovery key is shown to the admin" bash -c "[ -s '$E2E_TMP/panel-key' ] && echo saved"
  # Each old key by name and hash (the new box's install adds its own host key next to them).
  box bash -c "cd /etc/metrial/mail/dkim && sha256sum *.private" > "$E2E_TMP/dkim-before"

  say "Second box: a fresh install (takes a few minutes)"
  docker rm -f "$BOX2" >/dev/null 2>&1 || true
  docker run -d --name "$BOX2" --hostname panel.e2e.test --network "$NET" --privileged --cgroupns=host \
    -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock \
    --sysctl net.ipv6.conf.all.disable_ipv6=0 "$IMAGE" >/dev/null || { skip "disaster recovery" "second box did not start"; return; }
  wait_for 60 bash -c "s=\$(docker exec $BOX2 systemctl is-system-running 2>/dev/null); [ \"\$s\" = running ] || [ \"\$s\" = degraded ]"
  local f
  for f in metrial install.sh mail-setup.sh webmail-setup.sh webmail phpmyadmin-setup.sh phpmyadmin pgweb-setup.sh; do
    docker cp "$BOX:/root/$f" "$E2E_TMP/box2-$f" >/dev/null && docker cp "$E2E_TMP/box2-$f" "$BOX2:/root/$f" >/dev/null
  done
  box cat /root/.e2e-admin-pass > "$E2E_TMP/box2-pass" && docker cp "$E2E_TMP/box2-pass" "$BOX2:/root/.e2e-admin-pass"
  if box2 /root/install.sh --yes --binary /root/metrial --hostname panel.e2e.test --email e2e@example.test \
      --mariadb --postgres-customers --with-pgvector --mail --no-spam --no-webmail --no-db-ui --admin-email fresh@e2e.test --admin-password-file /root/.e2e-admin-pass >"$log" 2>&1; then
    check "second box: install.sh exits 0" tail -n 1 "$log"
  else
    check "second box: install.sh exits 0" bash -c "tail -n 30 '$log'; false"
    docker rm -f "$BOX2" >/dev/null 2>&1
    return
  fi

  # The folder as it would be downloaded from the destination, and the recovery key.
  rm -rf "$E2E_TMP/plans-copy"
  docker cp "$BOX:$PLANS_DIR" "$E2E_TMP/plans-copy" >/dev/null
  box2 mkdir -p /srv
  docker cp "$E2E_TMP/plans-copy" "$BOX2:$PLANS_DIR" >/dev/null
  box2 chown -R metrial:metrial "$PLANS_DIR"
  docker cp "$E2E_TMP/panel-key" "$BOX2:/root/panel-key"
  box2 chmod 600 /root/panel-key
  rm -rf "$E2E_TMP/plans-copy" "$E2E_TMP/panel-key"

  check "restore-panel: database, key, DKIM keys and certificates back; the site is rebuilt" bash -c \
    "box2 metrial restore-panel $PLANS_DIR/panel.e2e.test/metrial-panel/repo --password-file /root/panel-key --yes 2>&1 | tail -n 4 | tee /dev/stderr | grep -q 'backup-plan recover'"
  check "second box: the panel answers with the restored data" wait_for 60 bash -c \
    "box2 curl -fsS http://127.0.0.1:8080/health >/dev/null && m2 subscription list --json | grep -q '\"$SITE\"' && echo '$SITE known'"
  check "second box: the site's Linux user, home and vhost exist" bash -c \
    "box2 getent passwd $SUB_USER >/dev/null && box2 ls /etc/nginx/metrial.d | grep -q '$SITE' && echo '$SUB_USER, vhost'"
  check "second box: DKIM keys are the old ones" bash -c \
    "[ -s '$E2E_TMP/dkim-before' ] && docker exec -i $BOX2 bash -c 'cd /etc/metrial/mail/dkim && sha256sum -c --quiet' < '$E2E_TMP/dkim-before' && echo \"\$(wc -l < '$E2E_TMP/dkim-before') keys identical\""
  box2 python3 -c 'import json; json.dump({"email": "admin@e2e.test", "password": open("/root/.e2e-admin-pass").read().strip()}, open("/root/login.json", "w"))'
  check "second box: the old admin logs in with the old password" bash -c \
    "box2 curl -fsS -H 'Content-Type: application/json' -X POST http://127.0.0.1:8080/api/auth/login -d @/root/login.json | head -c 80"
  check "backup-plan recover restores the site's files, databases and mail" bash -c \
    "m2 backup-plan recover 'E2E nightly' --yes 2>&1 | tee /dev/stderr | grep -qE '^ *$SITE .*restored'"
  check "second box: the site serves the restored page" bash -c \
    "box2 curl -fsS -H 'Host: $SITE' http://127.0.0.1/ | grep -q 'plans page' && echo served"
  check "second box: the mailbox has its messages (owned by vmail)" bash -c \
    "box2 stat -c '%U' '/var/vmail/$SITE/pl/Maildir/cur/3001.e2e:2,S' | grep -qx vmail && echo 3001.e2e"
  if [ -n "${MY_DB:-}" ]; then
    check "second box: MariaDB rows back, the site's old password works" bash -c \
      "docker exec -e MYSQL_PWD='$MY_PASS' $BOX2 mariadb -h 127.0.0.1 -u $MY_USER $MY_DB -N -e 'SELECT note FROM orders WHERE id = 7' | grep -qx 'plan order' && echo 'plan order'"
    check "second box: PostgreSQL rows back, the site's old password works" bash -c \
      "docker exec -e PGPASSWORD='$PG_PASS' $BOX2 psql -h 127.0.0.1 -U $PG_USER -d $PG_DB -tA -c 'SELECT note FROM orders WHERE id = 7' | grep -qx 'plan order' && echo 'plan order'"
  fi
  check "second box: metrial doctor has no failures" bash -c \
    "out=\$(m2 doctor --json) && printf '%s' \"\$out\" | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['fail']==0, [c for c in d.get('checks',[]) if c.get('status')=='fail']; print('pass=%s warn=%s' % (d['pass'], d['warn']))\""
  [ "${KEEP:-0}" = 1 ] || docker rm -f "$BOX2" >/dev/null 2>&1 || true
}
