# Step 4: backup (files + databases) to local storage and to an S3 target (MinIO), restore files
# and databases from both. Needs the site (step 1) and ideally the databases (step 3).

S3_BUCKET=metrial-e2e
S3_ACCESS=e2eaccesskey
S3_SECRET=e2esecretkey123

# start_minio: MinIO from a binary (MINIO_BINARY or $CACHE/minio/minio). MinIO publishes no
# binaries or Docker Hub images any more: build one with `go install github.com/minio/minio@latest`.
start_minio() {
  local bin=${MINIO_BINARY:-$CACHE/minio/minio}
  [ -x "$bin" ] || { echo "no MinIO binary at $bin (set MINIO_BINARY)"; return 1; }
  docker run -d --name $MINIO --network "$NET" -v "$(dirname "$bin"):/opt/minio-bin:ro" \
    -e MINIO_ROOT_USER=$S3_ACCESS -e MINIO_ROOT_PASSWORD=$S3_SECRET debian:bookworm-slim \
    sh -c "mkdir -p /data/$S3_BUCKET && exec /opt/minio-bin/$(basename "$bin") server /data --address :9000" >/dev/null || return 1
  wait_for 30 docker exec "$BOX" curl -fsS -o /dev/null http://$MINIO:9000/minio/health/live && echo "MinIO up"
}
export S3_BUCKET

# restore_db BACKUP_ID ENGINE:NAME: restore one database in place (the panel does not keep customer
# database passwords, so they are passed in a 0600 JSON file, see docs/backups.md).
restore_db() {
  m backup restore "$1" "$SITE" --yes --mode database --database "$2" --password-file /tmp/e2e-pw.json
}
restore_file() {
  m backup restore "$1" "$SITE" --yes --mode files --path httpdocs/index.html
}
export -f restore_db restore_file

BK_SITE=whole-$SITE
# bk_domains SITE: its domains as `name kind target`, sorted.
bk_domains() {
  json_get "$(m domain list "$1" --json)" \
    "'\n'.join(sorted('%s %s %s %s %s' % (x['name'], x['kind'], x['redirect_url'], x['redirect_code'], x['redirect_keep_path']) for x in d))"
}
export -f bk_domains

# break_state: overwrite the page and delete the rows, so a restore has something to repair.
break_state() {
  echo CORRUPT | m files put "$SITE" - httpdocs/index.html >/dev/null
  if [ -n "$MY_DB" ]; then
    my_sql 'DELETE FROM orders' >/dev/null
    pg_sql 'DELETE FROM orders' >/dev/null
  fi
}

step_backups() {
  step "4 backups"
  [ -n "$SUB_ID" ] || { skip "backups" "no subscription from step 1"; return; }
  local out id local_id
  m files put "$SITE" /root/e2e-files/index.html httpdocs/index.html >/dev/null
  if [ -n "$MY_DB" ]; then
    my_sql 'REPLACE INTO orders VALUES (1, "first order")' >/dev/null
    pg_sql 'INSERT INTO orders VALUES (1, $$first order$$) ON CONFLICT (id) DO UPDATE SET note = EXCLUDED.note' >/dev/null
    docker exec -i "$BOX" bash -c 'umask 077; cat > /tmp/e2e-pw.json' \
      <<<"{\"mysql:$MY_DB\": \"$MY_PASS\", \"postgres:$PG_DB\": \"$PG_PASS\"}"
  fi

  out=$(m backup create "$SITE" --mode archive --json 2>&1)
  if ! local_id=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "local backup created" bash -c "printf '%s' '$out' | head -c 400; false"
    return
  fi
  check "local backup $local_id created (files + databases)" json_get "$out" \
    "'%s, %d databases in the manifest, %d bytes' % (d['status'], len(d['manifest']['databases']), d['size_bytes'])"
  check "archive is a 0600 file of the panel user (metrial) in /var/lib/metrial/backups" bash -c \
    "docker exec $BOX stat -c '%a %U %s bytes' /var/lib/metrial/backups/$local_id.tar.zst | tee /dev/stderr | grep -q '^600 metrial'"

  break_state
  check "restore httpdocs/index.html from the local backup" bash -c \
    "restore_file $local_id >/dev/null && web / | grep -q 'hello e2e' && web /"
  if [ -n "$MY_DB" ]; then
    check "restore the MariaDB database from the local backup" bash -c \
      "restore_db $local_id mysql:$MY_DB >/dev/null && my_sql 'SELECT note FROM orders WHERE id = 1'"
    check "restore the PostgreSQL database from the local backup" bash -c \
      "restore_db $local_id postgres:$PG_DB >/dev/null && pg_sql 'SELECT note FROM orders WHERE id = 1'"
  fi

  # A whole restore: extra domains removed since come back with their settings and cron jobs; a
  # clone next to the original takes what is free (the alias stays with the original).
  local whole
  m subscription create "$BK_SITE" --json >/dev/null 2>&1 || m subscription create "$BK_SITE" --plan e2e >/dev/null
  echo "whole restore" | m files put "$BK_SITE" - httpdocs/index.html >/dev/null
  m domain add "$BK_SITE" "shop.$BK_SITE" --kind subdomain >/dev/null
  m domain add "$BK_SITE" "alias-$BK_SITE" --kind alias >/dev/null
  m domain add "$BK_SITE" "go-$BK_SITE" --kind redirect --to https://example.com/ --code 302 --keep-path on >/dev/null
  m app set "$BK_SITE" --url-mode clean_urls >/dev/null
  m cron add "$BK_SITE" --schedule "7 3 * * *" --command "echo nightly" >/dev/null
  bk_domains "$BK_SITE" >"$E2E_TMP/bk-domains"
  whole=$(json_get "$(m backup create "$BK_SITE" --mode archive --json)" "d['id']")
  for name in shop alias go; do
    m domain remove "$name$([ $name = shop ] && echo . || echo -)$BK_SITE" --yes >/dev/null
  done
  m app set "$BK_SITE" --url-mode files >/dev/null
  check "restore a whole backup whose extra domains were removed" m backup restore "$whole" "$BK_SITE" --yes --mode full
  check "... the domains, the redirect, the URL mode and the cron job are back" bash -c "
    diff '$E2E_TMP/bk-domains' <(bk_domains $BK_SITE) && [ \$(wc -l < '$E2E_TMP/bk-domains') = 4 ] &&
    m app show $BK_SITE --json | grep -qE '\"url_mode\": ?\"clean_urls\"' && m cron list $BK_SITE | grep -q 'echo nightly' && echo same"
  check "clone it next to the original" m backup restore "$whole" "$BK_SITE" --yes --mode full --clone-domain "copy-$BK_SITE"
  check "... with the page and the subdomain; the alias stays with the original" bash -c "
    curl -fsS -H 'Host: copy-$BK_SITE' http://$BOX_IP/ | grep -q 'whole restore' &&
    bk_domains copy-$BK_SITE | grep -q '^shop.copy-$BK_SITE subdomain' && ! bk_domains copy-$BK_SITE | grep -q alias &&
    diff '$E2E_TMP/bk-domains' <(bk_domains $BK_SITE) && echo cloned"

  # S3 target.
  local started
  if ! started=$(start_minio 2>&1); then
    skip "S3 backup against MinIO" "$started"
    box rm -f /tmp/e2e-pw.json
    return
  fi
  check "MinIO container $MINIO is up" echo "$started"
  boxsh "cat >> /etc/metrial/metrial.env <<'ENVEOF'

# e2e: S3 backup target
METRIAL_BACKUP_S3_ENDPOINT=\"http://$MINIO:9000\"
METRIAL_BACKUP_S3_BUCKET=\"$S3_BUCKET\"
METRIAL_BACKUP_S3_PREFIX=\"e2e\"
METRIAL_BACKUP_S3_REGION=\"us-east-1\"
METRIAL_BACKUP_S3_ACCESS_KEY=\"$S3_ACCESS\"
METRIAL_BACKUP_S3_SECRET_KEY=\"$S3_SECRET\"
ENVEOF
systemctl restart metrial"
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health
  check "backup targets lists s3 as available" bash -c \
    "out=\$(m backup targets --json); json_get \"\$out\" \"[(t['name'], t['available']) for t in d]\" | grep -q \"'s3', True\" && json_get \"\$out\" \"[(t['name'], t['available']) for t in d]\""
  # The restarted panel tests the first backup by itself; the project is busy for that moment.
  local try
  for try in $(seq 30); do
    out=$(m backup create "$SITE" --target s3 --mode archive --json 2>&1)
    case "$out" in *'"backup_busy"'*) sleep 1 ;; *) break ;; esac
  done
  if ! id=$(json_get "$out" "d['id']" 2>/dev/null); then
    check "S3 backup created" bash -c "printf '%s' '$out' | head -c 400; false"
    box rm -f /tmp/e2e-pw.json
    return
  fi
  check "S3 backup $id created" json_get "$out" "'target %s, status %s, %d bytes' % (d['target'], d['status'], d['size_bytes'])"
  check "archive is an object in the MinIO bucket and the local copy is gone" bash -c \
    "docker exec $MINIO find /data/$S3_BUCKET -type d -name '*-$id.tar.zst' | grep . && ! docker exec $BOX test -e /var/lib/metrial/backups/$id.tar.zst"
  break_state
  check "restore httpdocs/index.html from the S3 backup" bash -c \
    "restore_file $id >/dev/null && web / | grep -q 'hello e2e' && web /"
  if [ -n "$MY_DB" ]; then
    check "restore the MariaDB database from the S3 backup" bash -c \
      "restore_db $id mysql:$MY_DB >/dev/null && my_sql 'SELECT note FROM orders WHERE id = 1'"
    check "restore the PostgreSQL database from the S3 backup" bash -c \
      "restore_db $id postgres:$PG_DB >/dev/null && pg_sql 'SELECT note FROM orders WHERE id = 1'"
  fi
  check "removing the S3 backup deletes the object" bash -c \
    "m backup remove $id --yes >/dev/null && ! docker exec $MINIO find /data/$S3_BUCKET -type d -name '*-$id.tar.zst' | grep -q . && echo removed"
  box rm -f /tmp/e2e-pw.json
}
