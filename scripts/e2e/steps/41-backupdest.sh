# Step 4b: backup destinations (docs/backup-destinations.md). Google Drive against a fake Google
# (scripts/e2e/fakedrive.py: OAuth + Drive v3 in a container), S3 against MinIO, an admin local
# folder; incremental snapshots (only new data uploaded), prune, restore of files, databases and
# mail, the browser OAuth flow, revoked tokens, transient errors, the scheduler, offline recovery.
# Needs the site (step 1); databases (step 3) are used when present.

FAKEDRIVE=$PREFIX-fakedrive
FD=http://$FAKEDRIVE:8090
export FAKEDRIVE FD

# Fake Google's counters (box curl: the fake is only on the e2e network).
fd_stat() { box curl -fsS "$FD/__control/stats" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d[sys.argv[1]])" "$1"; }
fd_post() { box curl -fsS -X POST "$FD/__control/$1" >/dev/null; }
# bk_create ARGS...: `metrial backup create` as JSON.
bk_create() { m backup create "$SITE" --json "$@" 2>&1; }
# The panel's own address for a URL Google would redirect the browser to (public URL -> loopback).
to_panel() { printf 'http://127.0.0.1:8080/%s' "${1#*://*/}"; }
export -f fd_stat fd_post bk_create to_panel

start_fakedrive() {
  docker rm -f "$FAKEDRIVE" >/dev/null 2>&1 || true
  docker run -d --name "$FAKEDRIVE" --network "$NET" -v "$E2E/fakedrive.py:/fakedrive.py:ro" python:3-slim \
    python3 /fakedrive.py --host 0.0.0.0 --port 8090 --state-dir /data >/dev/null || return 1
  wait_for 30 box curl -fsS -o /dev/null "$FD/__control/stats" && echo "fake Google at $FD"
}

# Maildir messages for bk@SITE, written as vmail (what Dovecot would deliver). Every level is
# created as vmail: `install -d` alone makes the missing parents root-owned 0755, and a root-owned
# /var/vmail/<domain> keeps Dovecot from creating any other mailbox of the domain later.
put_mail() { # NAME SUBJECT
  boxsh "v=/var/vmail/$SITE; d=\$v/bk/Maildir; install -d -o vmail -g vmail -m 0700 \$v \$v/bk \$d \$d/cur \$d/new \$d/tmp; \
    printf 'From: a@example.test\nSubject: %s\n\nbody of %s\n' '$2' '$1' > \$d/cur/$1:2,S; chown vmail:vmail \$d/cur/$1:2,S; chmod 600 \$d/cur/$1:2,S"
}

step_backupdest() {
  step "4b backup destinations"
  [ -n "$SUB_ID" ] || { skip "backup destinations" "no subscription from step 1"; return; }
  local out started url loc cb drive state id1 id2 id3 before after s3 local_dest
  if ! started=$(start_fakedrive 2>&1); then
    skip "backup destinations" "fake Google did not start: $started"
    return
  fi
  check "fake Google Drive container $FAKEDRIVE is up" echo "$started"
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

  # ---- content: a page, a 3 MB file, mail.
  m files put "$SITE" /root/e2e-files/index.html httpdocs/index.html >/dev/null
  box bash -c "head -c 3000000 /dev/urandom > /tmp/e2e-big.bin && chmod 644 /tmp/e2e-big.bin"
  m files put "$SITE" /tmp/e2e-big.bin httpdocs/big.bin >/dev/null
  m mail enable "$SITE" >/dev/null 2>&1
  printf '%s\n' 'Bk-mail-pass-42!' | docker exec -i "$BOX" metrial mailbox create "bk@$SITE" --password-stdin >/dev/null 2>&1
  for i in 1 2 3 4 5; do put_mail "100$i.e2e" "message $i"; done
  if [ -n "${MY_DB:-}" ]; then
    my_sql 'REPLACE INTO orders VALUES (1, "first order")' >/dev/null
    pg_sql 'INSERT INTO orders VALUES (1, $$first order$$) ON CONFLICT (id) DO UPDATE SET note = EXCLUDED.note' >/dev/null
    docker exec -i "$BOX" bash -c 'umask 077; cat > /tmp/e2e-pw.json' \
      <<<"{\"mysql:$MY_DB\": \"$MY_PASS\", \"postgres:$PG_DB\": \"$PG_PASS\"}"
  fi

  # ---- Google client and the shell's connect flow (Google redirects to the public URL).
  local had_url
  had_url=$(m settings get public_url 2>/dev/null)
  [ -n "$had_url" ] || m settings set public_url https://panel.e2e.test >/dev/null
  check "Drive is hidden until the OAuth client is configured" bash -c \
    "out=\$(m backup-destination connect-google --json 2>&1); echo \"\$out\" | grep -q 'not configured' && echo \"\$out\" | tail -n1"
  m settings set google_client_id fake-client.apps.googleusercontent.com >/dev/null
  printf 'fake-secret\n' | docker exec -i "$BOX" metrial settings set google_client_secret >/dev/null
  check "the client secret is stored encrypted, never shown" bash -c \
    "out=\$(m settings show --json); ! echo \"\$out\" | grep -q fake-secret && echo hidden"
  url=$(m backup-destination connect-google --name "E2E Drive" --json | python3 -c "import json,sys; print(json.load(sys.stdin)['url'])")
  check "consent URL asks only for drive.file, with PKCE and offline access" bash -c \
    "echo '$url' | grep -q 'scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file&' && echo '$url' | grep -q 'code_challenge_method=S256' && echo '$url' | grep -q 'access_type=offline' && echo ok"
  loc=$(box curl -sS -o /dev/null -w '%{redirect_url}' "$url")
  check "Google's redirect completes a shell-started connection" bash -c \
    "box curl -sS '$(to_panel "$loc")' | grep -q 'is connected as backup destination' && m backup-destination list | grep 'E2E Drive'"
  drive=$(m backup-destination list --json | python3 -c "import json,sys; print([d['id'] for d in json.load(sys.stdin) if d['name']=='E2E Drive'][0])")
  check "destination shows the Google account" bash -c \
    "m backup-destination show $drive --json | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['account']=='e2e@example.com' and d['status']=='ok', d; print(d['account'])\""

  # ---- the browser flow: the callback has no session; the page completes it with the session.
  api_login >/dev/null
  # The start also sets the browser's consent cookie: keep it in the jar, as a browser would.
  out=$(boxsh "curl -sS -b $JAR -c $JAR -H 'Content-Type: application/json' -X POST http://127.0.0.1:8080/api/backup-destinations/google/connect -d '{\"name\":\"Browser Drive\",\"return_to\":\"/settings/backups\"}'")
  url=$(json_get "$out" "d['url']")
  loc=$(box curl -sS -o /dev/null -w '%{redirect_url}' "$url")
  check "Google's redirect in another browser does not complete it" bash -c \
    "box curl -sS '$(to_panel "$loc")' | grep -q -i 'browser' && echo refused"
  cb=$(boxsh "curl -sS -b $JAR -o /dev/null -w '%{http_code} %{redirect_url}' '$(to_panel "$loc")'")
  state=${cb##*oauth=}
  check "callback sends the browser back to the panel page" bash -c "echo '$cb' | grep -q '^303 .*/settings/backups?oauth=' && echo '$cb' | cut -c1-80"
  check "another session cannot complete it" bash -c \
    "box curl -sS -H 'Content-Type: application/json' -X POST http://127.0.0.1:8080/api/backup-destinations/oauth/complete -d '{\"state\":\"$state\"}' | grep -q -i 'unauthorized\|invalid' && echo refused"
  check "the starting session completes it (single use)" bash -c \
    "out=\$(api POST /backup-destinations/oauth/complete '{\"state\":\"$state\"}'); echo \"\$out\" | grep -q 'Browser Drive' && api POST /backup-destinations/oauth/complete '{\"state\":\"$state\"}' | grep -q invalid && echo 'connected, replay refused'"

  # ---- incremental to Drive: first run, then only new data.
  fd_post reset-stats
  out=$(bk_create --destination "$drive" --mode incremental --content files,databases,mail)
  id1=$(json_get "$out" "d['id']" 2>/dev/null)
  check "incremental backup to Drive succeeded" json_get "$out" \
    "(d['status']=='succeeded' or (_ for _ in ()).throw(Exception(d.get('error')))) and '%s: %d files, %d bytes uploaded' % (d['status'], d['stats']['files'], d['stats']['bytes_added'])"
  before=$(fd_stat upload_bytes_received)
  check "first run uploaded the whole site (>= 3 MB, resumable chunks)" bash -c "[ $before -ge 3000000 ] && echo '$before bytes'"
  echo "changed page" | m files put "$SITE" - httpdocs/changed.txt >/dev/null
  put_mail 2001.e2e "a new message"
  fd_post reset-stats
  out=$(bk_create --destination "$drive" --mode incremental --content files,databases,mail)
  id2=$(json_get "$out" "d['id']" 2>/dev/null)
  after=$(fd_stat upload_bytes_received)
  check "second run uploads only new chunks (< 200 KB to Drive)" bash -c \
    "[ $after -lt 200000 ] && echo '$after bytes uploaded; run stats: $(json_get "$out" "d['stats']")'"
  check "the manifest lists the mailbox" json_get "$out" "d['manifest']['mailboxes']"
  fd_post reset-stats
  out=$(bk_create --destination "$drive" --mode incremental --content files,databases,mail)
  id3=$(json_get "$out" "d['id']" 2>/dev/null)
  check "an unchanged third run adds almost nothing" json_get "$out" \
    "d['stats']['bytes_added'] < 50000 and '%d bytes added, %d new blobs' % (d['stats']['bytes_added'], d['stats']['blobs_new'])"

  # ---- restore from the Drive snapshot.
  echo CORRUPT | m files put "$SITE" - httpdocs/index.html >/dev/null
  check "restore one file from the Drive snapshot" bash -c \
    "m backup restore $id2 $SITE --yes --mode files --path httpdocs/index.html >/dev/null && web / | grep -q 'hello e2e' && echo restored"
  check "restore the whole home from the Drive snapshot (big file intact)" bash -c \
    "m files rm $SITE httpdocs/big.bin --yes >/dev/null && m backup restore $id2 $SITE --yes --mode files >/dev/null && box bash -c 'cmp /tmp/e2e-big.bin \$(getent passwd $SUB_USER | cut -d: -f6)/httpdocs/big.bin' && echo identical"
  boxsh "rm -f /var/vmail/$SITE/bk/Maildir/cur/1003.e2e:2,S"
  check "restore a mailbox (deleted message back, owned by vmail)" bash -c \
    "m backup restore $id2 $SITE --yes --mode mail --mailbox bk@$SITE >/dev/null && box stat -c '%U %a' '/var/vmail/$SITE/bk/Maildir/cur/1003.e2e:2,S' | grep -q '^vmail' && echo back"
  if [ -n "${MY_DB:-}" ]; then
    my_sql 'DELETE FROM orders' >/dev/null
    pg_sql 'DELETE FROM orders' >/dev/null
    check "restore the MariaDB database from the Drive snapshot" bash -c \
      "m backup restore $id2 $SITE --yes --mode database --database mysql:$MY_DB --password-file /tmp/e2e-pw.json >/dev/null && my_sql 'SELECT note FROM orders WHERE id = 1'"
    check "restore the PostgreSQL database from the Drive snapshot" bash -c \
      "m backup restore $id2 $SITE --yes --mode database --database postgres:$PG_DB --password-file /tmp/e2e-pw.json >/dev/null && pg_sql 'SELECT note FROM orders WHERE id = 1'"
  fi
  check "download a snapshot as .tar.gz (files, mail, manifest)" bash -c \
    "m backup download $id2 --output /tmp/e2e-snap.tar.gz >/dev/null && box tar tzf /tmp/e2e-snap.tar.gz | grep -E '^(files/httpdocs/index.html|mail/bk@$SITE/cur/1001.e2e:2,S|manifest.json)$' | wc -l | grep -qx 3 && box rm -f /tmp/e2e-snap.tar.gz && echo listed"

  # ---- forget + prune; the remaining snapshots still restore.
  check "remove the first snapshot and prune unreferenced data" bash -c \
    "m backup remove $id1 --yes >/dev/null && m backup prune $SITE --destination $drive --json | python3 -c \"import json,sys; d=json.load(sys.stdin); print('snapshots %(snapshots)s, packs deleted %(packs_deleted)s, rewritten %(packs_rewritten)s' % d)\""
  check "a later snapshot restores after prune" bash -c \
    "m backup restore $id3 $SITE --yes --mode files --path httpdocs/changed.txt >/dev/null && echo ok"

  # ---- full archive to Drive.
  out=$(bk_create --destination "$drive" --mode archive --content files,databases)
  local arch
  arch=$(json_get "$out" "d['id']" 2>/dev/null)
  check "full archive uploaded to Drive as one file" bash -c \
    "box curl -fsS $FD/__control/tree | python3 -c \"import json,sys; t=[f['path'] for f in json.load(sys.stdin) if f['path'].endswith('-$arch.tar.zst')]; assert t, 'no archive'; print(t[0])\""
  check "restore from the Drive archive and remove it (file deleted on Drive)" bash -c \
    "m backup restore $arch $SITE --yes --mode files --path httpdocs/index.html >/dev/null && m backup remove $arch --yes >/dev/null && ! box curl -fsS $FD/__control/tree | grep -q -- '-$arch.tar.zst' && echo removed"

  # ---- failures: transient errors retried, revoked access, Drive full.
  fd_post "fail?count=3&status=503"
  check "three Drive 503s in a row are retried" bash -c \
    "out=\$(bk_create --destination $drive); echo \"\$out\" | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['status']=='succeeded'; print('succeeded')\""
  fd_post revoke
  check "a revoked token fails the run and marks the destination needs_reconnect" bash -c \
    "bk_create --destination $drive >/dev/null; m backup-destination show $drive --json | python3 -c \"import json,sys; d=json.load(sys.stdin); assert d['status']=='needs_reconnect', d; print(d['status_message'])\""
  check "the failure raised a backup.failed notification" bash -c \
    "m notification list --json | python3 -c \"import json,sys; n=[x for x in json.load(sys.stdin)['items'] if x['kind']=='backup.failed']; assert n; print(n[0]['detail'].get('error'))\""
  url=$(m backup-destination connect-google --reconnect "$drive" --json | python3 -c "import json,sys; print(json.load(sys.stdin)['url'])")
  loc=$(box curl -sS -o /dev/null -w '%{redirect_url}' "$url")
  check "reconnect restores the destination, old snapshots stay usable" bash -c \
    "box curl -sS '$(to_panel "$loc")' >/dev/null; m backup-destination test $drive --json | grep -q '\"ok\": *true' && m backup restore $id3 $SITE --yes --mode files --path httpdocs/index.html >/dev/null && echo ok"
  fd_post "quota?bytes=1000"
  check "a full Drive fails the run with a clear message" bash -c \
    "box bash -c 'head -c 500000 /dev/urandom > /tmp/e2e-more.bin && chmod 644 /tmp/e2e-more.bin'; m files put $SITE /tmp/e2e-more.bin httpdocs/more.bin >/dev/null; bk_create --destination $drive | grep -q 'Drive is full' && echo 'Drive is full'"
  fd_post "quota?bytes=10737418240"

  # ---- S3 (MinIO).
  if declare -F start_minio >/dev/null || . "$E2E/steps/40-backups.sh"; then :; fi
  if ! docker exec "$BOX" curl -fsS -o /dev/null "http://$MINIO:9000/minio/health/live" 2>/dev/null; then
    started=$(start_minio 2>&1) || { skip "S3 destination" "$started"; started=""; }
  fi
  if docker exec "$BOX" curl -fsS -o /dev/null "http://$MINIO:9000/minio/health/live" 2>/dev/null; then
    box bash -c "umask 077; printf '%s' '$S3_SECRET' > /root/e2e-s3-secret"
    out=$(m backup-destination add --kind s3 --name "E2E MinIO" --endpoint "http://$MINIO:9000" --bucket "$S3_BUCKET" \
      --prefix dest --access-key "$S3_ACCESS" --secret-key-file /root/e2e-s3-secret --json 2>&1)
    s3=$(json_get "$out" "d['id']" 2>/dev/null)
    check "S3 destination added (secret not returned)" bash -c "[ -n '$s3' ] && ! echo '$out' | grep -q '$S3_SECRET' && m backup-destination test $s3 --json | grep -q '\"ok\": *true' && echo 'id $s3'"
    bk_create --destination "$s3" --mode incremental >/dev/null
    out=$(bk_create --destination "$s3" --mode incremental)
    check "second incremental run to S3 adds little" json_get "$out" \
      "d['status']=='succeeded' and d['stats']['bytes_added'] < 100000 and '%d bytes added' % d['stats']['bytes_added']"
    check "repository objects are in the bucket" bash -c \
      "docker exec $MINIO find /data/$S3_BUCKET/dest -path '*repo/data/*' | head -n1 | grep ."
    check "restore one file from the S3 snapshot" bash -c \
      "echo CORRUPT | m files put $SITE - httpdocs/index.html >/dev/null; m backup restore $(json_get "$out" "d['id']") $SITE --yes --mode files --path httpdocs/index.html >/dev/null && web / | grep -q 'hello e2e' && echo restored"
    box rm -f /root/e2e-s3-secret
  fi

  # ---- an admin local folder, and the built-in storage with offline recovery.
  out=$(m backup-destination add --kind local --name "E2E folder" --path /srv/e2e-backups --json 2>&1)
  local_dest=$(json_get "$out" "d['id']" 2>/dev/null)
  check "a local folder destination refuses customer folders" bash -c \
    "m backup-destination add --kind local --name bad --path /home/x 2>&1 | grep -q 'outside' && echo refused"
  out=$(bk_create --destination "$local_dest" --mode archive)
  check "archive in the local folder: 0600, owned by the panel user" bash -c \
    "box find /srv/e2e-backups -name '*.tar.zst' -printf '%m %u %p\n' | grep -E '^600 metrial .*/$SITE/$SITE-' "
  out=$(bk_create --mode incremental)
  local lid
  lid=$(json_get "$out" "d['id']" 2>/dev/null)
  check "recovery key + offline extract with the metrial binary (no database)" bash -c \
    "m backup recovery-key $lid --json | python3 -c \"import json,sys; print(json.load(sys.stdin)['password'])\" | docker exec -i $BOX bash -c 'umask 077; cat > /root/e2e-key' && \
     box rm -rf /tmp/e2e-extract && box env -i PATH=/usr/local/bin:/usr/bin:/bin metrial backup-repo extract /var/lib/metrial/backups/repos/$SITE/repo --password-file /root/e2e-key --output /tmp/e2e-extract && \
     box test -s /tmp/e2e-extract/files/httpdocs/changed.txt && box test -d '/tmp/e2e-extract/mail/bk@$SITE/cur' && box rm -rf /tmp/e2e-extract /root/e2e-key"

  # ---- the scheduler: hourly at minute 0 is due now; keep_last 2 prunes older runs.
  check "subscription schedule: hourly to Drive, keep last 2" bash -c \
    "m backup schedule $SUB_ID --settings '{\"enabled\":true,\"frequency\":\"hourly\",\"minute\":0,\"destination_id\":$drive,\"mode\":\"incremental\",\"content\":{\"files\":true,\"databases\":true,\"mail\":true},\"keep_last\":2,\"excludes\":[\"logs\"]}' --json | grep -q hourly && echo saved"
  before=$(m backup list --subscription "$SITE" --json | python3 -c "import json,sys; print(max(b['id'] for b in json.load(sys.stdin)))")
  check "the scheduler runs it within two minutes and applies retention" wait_for 150 bash -c \
    "m backup list --subscription $SITE --json | python3 -c \"import json,sys; rows=[b for b in json.load(sys.stdin) if b['destination_id']==$drive and b['status']=='succeeded']; assert max(b['id'] for b in rows) > $before, 'no run yet'; assert len(rows) <= 2, len(rows); print('%d kept on Drive' % len(rows))\""
  m backup schedule "$SUB_ID" --settings '{"enabled":false,"frequency":"daily","hour":3,"minute":0,"keep_daily":7}' >/dev/null

  [ -n "$had_url" ] || m settings unset public_url >/dev/null
  # Leave mail as found: the TLS step renews webmail.<domain> of every mail domain, and the mail
  # step creates its own mailboxes on $SITE.
  m mailbox remove "bk@$SITE" --yes >/dev/null 2>&1
  m mail disable "$SITE" >/dev/null 2>&1
  box rm -f /tmp/e2e-pw.json /tmp/e2e-big.bin /tmp/e2e-more.bin
  docker rm -f "$FAKEDRIVE" >/dev/null 2>&1 || true
}
