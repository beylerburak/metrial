# Step 7c: taking a Plesk server's mail over without its users noticing (docs/mail.md › Client
# compatibility, Outbound relays, Pre-flight). A Plesk-like old server ($MAILSRC,
# tests/docker/mailsource/plesk-like.sh: folders under INBOX., Spam, UTF-8 folder names, POP3 UIDLs
# `UID<uid>-<uidvalidity>`, CRAM-MD5/DIGEST-MD5, UID gaps and flags) is moved here through the remote
# domain + cutover path; afterwards a mail client sees exactly what it saw on the old server: the same
# folder names and special-use flags, subscriptions, UIDVALIDITY, UIDs and flags, POP3 UIDLs, and
# its old password works on every port and mechanism Plesk offered, with the alias certificate by SNI.
# The same container is the smarthost of an outbound relay rule (hotmail.com through it, SASL login).

PAR_DOMAIN=plesk.test
PAR_ALIAS=mail.example.test
PAR_ALICE="Al-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
PAR_POP="Po-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
PAR_RELAY="Re-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
PAR_MASTER="Ma-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
PAR_TMP=$E2E_TMP/mailpar

par_start_source() {
  local subnet
  subnet=$(docker network inspect -f '{{(index .IPAM.Config 0).Subnet}}' "$NET") || return 1
  docker rm -f "$MAILSRC" >/dev/null 2>&1
  docker run -d --name "$MAILSRC" --hostname mail.example.test --network "$NET" debian:13 sleep infinity >/dev/null || return 1
  docker cp "$ROOT/tests/docker/mailsource/plesk-like.sh" "$MAILSRC:/root/plesk-like.sh" || return 1
  docker exec "$MAILSRC" bash /root/plesk-like.sh "$subnet" "$PAR_ALICE" "$PAR_POP" "$PAR_RELAY" "$PAR_MASTER" 2>&1 | tail -n 2
}

# mailpar.py in the box: PASS=<password> CAFILE=<ca> mailpar.py ARGS...
par_py() { # PASSWORD-VAR ARGS...
  local pw=$1; shift
  docker exec -i -e PASS="${!pw}" -e CAFILE="${PAR_CA:-}" -e SUBJECT="${PAR_SUBJECT:-mailpar}" "$BOX" python3 /root/mailpar.py "$@"
}

par_cert() { # a private CA and a certificate for the alias (stands in for the one Plesk holds)
  boxsh "set -e; d=/root/mailpar; rm -rf \$d; mkdir -p \$d; cd \$d
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj '/CN=Mailpar e2e CA' -keyout ca.key -out ca.crt \
  -addext 'basicConstraints=critical,CA:TRUE' -addext 'keyUsage=critical,keyCertSign,cRLSign' 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj '/CN=$PAR_ALIAS' -keyout alias.key -out alias.csr 2>/dev/null
printf 'subjectAltName=DNS:$PAR_ALIAS\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n' > ext
openssl x509 -req -in alias.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 20 -extfile ext -out alias.crt 2>/dev/null
cat alias.crt ca.crt > chain.pem
grep -q ' $PAR_ALIAS\$' /etc/hosts || echo '127.0.0.1 $PAR_ALIAS' >> /etc/hosts; echo ok"
}

par_sni() { # PORT [starttls proto]: the alias certificate verifies with the e2e CA on PORT
  local port=$1 st=${2:-}
  boxsh "echo | openssl s_client -connect 127.0.0.1:$port ${st:+-starttls $st} -servername $PAR_ALIAS -CAfile /root/mailpar/ca.crt -verify_hostname $PAR_ALIAS 2>&1 | grep -q 'Verify return code: 0' && echo '$PAR_ALIAS verified on $port${st:+ (STARTTLS)}'"
}

# What a client sees, normalised: folder names with their special-use flags (\Noselect parents and
# \HasChildren are storage details), subscriptions, per folder UIDVALIDITY/UIDNEXT/UIDs+flags.
PAR_NORMALISE='import json,sys
d = json.load(sys.stdin)
use = {"\\Sent", "\\Junk", "\\Drafts", "\\Trash", "\\Archive", "\\All", "\\Flagged"}
# A parent that is only a parent on the source (\Noselect) is an empty folder after an IMAP copy
# (documented in docs/mail.md): both count as "no folder of its own".
def bare(n, fl):
    f = d["folders"].get(n, {})
    return "\\Noselect" in fl or f.get("status") == "NO" or ("\\HasChildren" in fl and n != "INBOX" and f.get("messages") == 0
                                    and f.get("uidnext") == 1 and not [x for x in fl if x in use])
gone = {n for n, fl in d["list"] if bare(n, fl)}
d["list"] = [[n, [f for f in fl if f in use]] for n, fl in d["list"] if n not in gone]
d["folders"] = {n: f for n, f in d["folders"].items() if n not in gone}
print(json.dumps(d, sort_keys=True, ensure_ascii=False))'

par_source_dump() { # before the move: the source as alice's client sees it, and pop's UIDLs
  mkdir -p "$PAR_TMP"
  PAR_CA="" par_py PAR_ALICE imap-dump "$MAILSRC_IP" 993 "alice@$PAR_DOMAIN" | python3 -c "$PAR_NORMALISE" > "$PAR_TMP/source.json" || return 1
  PAR_CA="" par_py PAR_POP pop-uidl "$MAILSRC_IP" 995 "pop@$PAR_DOMAIN" > "$PAR_TMP/source-uidl.json" || return 1
  python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); u=json.load(open(sys.argv[2])); print(len(d["folders"]), "folders,", sum(f["messages"] for f in d["folders"].values()), "messages; POP3 UIDLs", " ".join(u))' "$PAR_TMP/source.json" "$PAR_TMP/source-uidl.json"
}

par_same_view() { # after the cutover: the box (through the alias, certificate checked) shows the same
  # Served here, not proxied (a proxied view would trivially match).
  m mail-remote show "$PAR_DOMAIN" | grep -qE '^state.*local' || { echo "not local"; return 1; }
  PAR_CA=/root/mailpar/ca.crt par_py PAR_ALICE imap-dump "$PAR_ALIAS" 993 "alice@$PAR_DOMAIN" | python3 -c "$PAR_NORMALISE" > "$PAR_TMP/box.json" || return 1
  if ! cmp -s "$PAR_TMP/source.json" "$PAR_TMP/box.json"; then
    diff <(python3 -m json.tool "$PAR_TMP/source.json") <(python3 -m json.tool "$PAR_TMP/box.json") | head -n 20
    return 1
  fi
  python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print("identical:", ", ".join("%s uidvalidity=%d uids=%s" % (n, f["uidvalidity"], ",".join(str(u[0]) for u in f["uids"])) for n, f in sorted(d["folders"].items()) if f["uids"])[:200])' "$PAR_TMP/box.json"
}

par_same_uidl() {
  PAR_CA=/root/mailpar/ca.crt par_py PAR_POP pop-uidl "$PAR_ALIAS" 995 "pop@$PAR_DOMAIN" > "$PAR_TMP/box-uidl.json" || return 1
  cmp -s "$PAR_TMP/source-uidl.json" "$PAR_TMP/box-uidl.json" || { cat "$PAR_TMP/source-uidl.json" "$PAR_TMP/box-uidl.json"; return 1; }
  echo "POP3 UIDLs identical: $(cat "$PAR_TMP/box-uidl.json")"
}

par_logins() { # the old password on every port Plesk offers (and 587), TLS and STARTTLS, alias certificate
  local out="" l
  export PAR_CA=/root/mailpar/ca.crt
  for l in "imap-login 993 ssl PLAIN" "imap-login 143 starttls PLAIN" "imap-login 993 ssl CRAM-MD5" "imap-login 143 starttls DIGEST-MD5"; do
    set -- $l
    out=$(par_py PAR_ALICE "$1" "$PAR_ALIAS" "$2" "alice@$PAR_DOMAIN" "$3" "$4") || { echo "$l: $out"; return 1; }
  done
  par_py PAR_POP pop-login "$PAR_ALIAS" 995 "pop@$PAR_DOMAIN" ssl >/dev/null || return 1
  par_py PAR_POP pop-login "$PAR_ALIAS" 110 "pop@$PAR_DOMAIN" starttls >/dev/null || return 1
  par_py PAR_ALICE smtp-login "$PAR_ALIAS" 465 "alice@$PAR_DOMAIN" ssl >/dev/null || return 1
  out=$(par_py PAR_ALICE smtp-login "$PAR_ALIAS" 587 "alice@$PAR_DOMAIN" starttls) || return 1
  unset PAR_CA
  echo "IMAP 993/143 (PLAIN, CRAM-MD5, DIGEST-MD5), POP3 995/110, SMTP 465/587 with the old password; $out"
}

par_relay_send() { # alice submits to a hotmail.com address: it leaves through the smarthost with its login
  PAR_CA=/root/mailpar/ca.crt PAR_SUBJECT="relay check" par_py PAR_ALICE smtp-login "$PAR_ALIAS" 587 "alice@$PAR_DOMAIN" starttls someone@hotmail.com >/dev/null || return 1
  PAR_CA=/root/mailpar/ca.crt PAR_SUBJECT="direct check" par_py PAR_ALICE smtp-login "$PAR_ALIAS" 587 "alice@$PAR_DOMAIN" starttls friend@other.test >/dev/null || return 1
  wait_for 40 bash -c "docker exec $MAILSRC postqueue -p | grep -q someone@hotmail.com" || { docker exec "$BOX" postqueue -p | tail -n 5; return 1; }
  docker exec "$MAILSRC" grep -q "sasl_username=relay@smarthost.test" /var/log/postfix.log || return 1
  docker exec "$MAILSRC" postqueue -p | grep -q friend@other.test && { echo "other.test went through the relay too"; return 1; }
  # other.test went out directly (it does not resolve here: bounced or deferred, never via the relay).
  wait_for 20 bash -c "docker exec $BOX journalctl -t postfix/smtp --no-pager | grep 'to=<friend@other.test>' | grep -q 'relay=none'" ||
    { docker exec "$BOX" journalctl -t postfix/smtp --no-pager | grep 'friend@other.test' | tail -n 2; return 1; }
  echo "hotmail.com mail queued on the smarthost (SASL login relay@smarthost.test); other.test went direct"
}

par_import_source() { # the panel's key on the source, host key pinned by the import's test
  local key
  key=$(m import plesk connect --host "$MAILSRC_IP" --user root --name plesklike-ssh --json |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["public_key"])') || return 1
  printf '%s\n' "$key" | docker exec -i "$MAILSRC" bash -c 'cat >> /root/.ssh/authorized_keys; chmod 600 /root/.ssh/authorized_keys'
  m import plesk test --source plesklike-ssh --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["reachable"], d; print("import source reachable, host key pinned")'
}

par_stage() { # the bulk copy before the move (what `rsync -aHAX` of /var/qmail/mailnames does), then
  # changes on the source the final rsync must bring: a new message, an expunge, a POP3 message
  boxsh "install -d -m 0700 /var/lib/metrial/mail-staging/plesk" &&
  docker exec "$MAILSRC" tar -C /var/qmail/mailnames -cf - "$PAR_DOMAIN" |
    docker exec -i "$BOX" tar -C /var/lib/metrial/mail-staging/plesk -xf - || return 1
  docker exec -i "$MAILSRC" bash -c "printf 'Subject: delta 1\r\n\r\nafter the bulk copy\r\n' | doveadm save -u alice@$PAR_DOMAIN &&
    doveadm expunge -u alice@$PAR_DOMAIN mailbox INBOX header Subject 'inbox 6' &&
    printf 'Subject: pop 5\r\n\r\nx\r\n' | doveadm save -u pop@$PAR_DOMAIN" || return 1
  par_source_dump
}

export PAR_DOMAIN PAR_ALIAS
export -f par_cert

step_mailpar() {
  step "7c invisible move from Plesk"
  local out
  docker cp "$ROOT/scripts/e2e/mailpar.py" "$BOX:/root/mailpar.py" >/dev/null 2>&1
  if ! out=$(par_start_source 2>&1); then
    skip "invisible move" "the Plesk-like source did not start: $(printf '%s' "$out" | tail -n1)"
    return
  fi
  MAILSRC_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$MAILSRC")
  export MAILSRC_IP
  check "Plesk-like source $MAILSRC ($MAILSRC_IP): INBOX. folders, Spam, UTF-8 folder, CRAM/DIGEST" echo "$out"
  check "source as its clients see it (folders, UIDs, flags, POP3 UIDLs) recorded" par_source_dump
  check "subscription $PAR_DOMAIN with alice/pop in Plesk layout and the old passwords (as the import leaves it)" bash -c "
    m plan create mailpar --disk-mb 4096 --domains 2 --databases 0 --mailboxes 5 >/dev/null 2>&1
    m subscription create $PAR_DOMAIN --plan mailpar >/dev/null && m mail enable $PAR_DOMAIN >/dev/null &&
    printf '%s\n' '$PAR_ALICE' | docker exec -i $BOX metrial mailbox create alice@$PAR_DOMAIN --password-stdin --layout plesk >/dev/null &&
    printf '%s\n' '$PAR_POP' | docker exec -i $BOX metrial mailbox create pop@$PAR_DOMAIN --password-stdin --layout plesk >/dev/null &&
    m mailbox show alice@$PAR_DOMAIN | grep -E '^layout.*plesk'"
  check "mail_legacy_auth on: Dovecot offers CRAM-MD5 and DIGEST-MD5, hashes in their own 0640 files" bash -c "
    m settings set mail_legacy_auth on >/dev/null &&
    docker exec $BOX doveconf -h auth_mechanisms | grep -q 'cram-md5 digest-md5' &&
    [ \"\$(docker exec $BOX stat -c '%a %U:%G' /etc/metrial/mail/passwd-cram)\" = '640 root:dovecot' ] &&
    docker exec $BOX grep -c '^[a-z]*@$PAR_DOMAIN:{DIGEST-MD5}' /etc/metrial/mail/passwd-digest"
  check "mail-source + remote domain + alias $PAR_ALIAS (uploaded certificate)" bash -c "
    printf '%s\n' '$PAR_MASTER' | docker exec -i $BOX metrial mail-source add plesklike --host $MAILSRC_IP \
      --imap-port 993 --imap-tls tls --pop3-port 995 --pop3-tls tls --master-user migrate --master-password-stdin >/dev/null &&
    m mail-remote add $PAR_DOMAIN --source plesklike >/dev/null &&
    docker exec $BOX grep -q '^alice@$PAR_DOMAIN:::::::userdb_namespace/inbox/prefix=INBOX. ' /etc/metrial/mail/staging &&
    par_cert >/dev/null && m mail-host add $PAR_ALIAS >/dev/null &&
    m mail-host upload $PAR_ALIAS --key /root/mailpar/alias.key --cert /root/mailpar/chain.pem >/dev/null && echo ready"
  check "preflight: mailboxes, layout and a dry run of the copy (messages to copy, no error)" bash -c "
    m mail-remote preflight $PAR_DOMAIN --json | python3 -c '
import json,sys
p = json.load(sys.stdin)
m = p[\"mailboxes\"]
assert m[\"here\"] == 2 and m[\"plesk_layout\"] == 2 and m[\"legacy_ready\"] == 2, m
assert len(p[\"sync\"]) == 2 and all(s[\"ok\"] for s in p[\"sync\"]), p[\"sync\"]
alice = [s for s in p[\"sync\"] if s[\"address\"].startswith(\"alice@\")][0]
names = sorted(f[\"name\"] for f in alice[\"folders\"] if f[\"source\"])
assert \"INBOX.Sent\" in names and \"INBOX.Spam\" in names, names
assert alice[\"to_copy\"] >= 10, alice
print(\"dry run:\", alice[\"to_copy\"], \"messages to copy for alice;\", len(names), \"folders on the source;\", len(p[\"warnings\"]), \"warnings\")'"
  check "preflight text output lists the dry run" bash -c "m mail-remote preflight $PAR_DOMAIN | grep -A3 'Dry run of the copy' | grep -q alice@ && echo listed"
  check "cutover: copied with doveadm backup from imapc, local" bash -c "m mail-remote cutover $PAR_DOMAIN >/dev/null && m mail-remote show $PAR_DOMAIN | grep -E '^state.*local'"
  check "IMAP view identical: folders + special-use, subscriptions, UIDVALIDITY, UIDNEXT, UIDs, flags" par_same_view
  check "POP3 UIDLs identical (POP3 clients do not download again)" par_same_uidl
  check "IMAPS 993 serves the alias certificate by SNI" par_sni 993
  check "IMAP 143 STARTTLS serves it" par_sni 143 imap
  check "POP3 110 STARTTLS serves it" par_sni 110 pop3
  check "POP3S 995 serves it" par_sni 995
  check "SMTPS 465 serves it" par_sni 465
  check "SMTP 25 STARTTLS serves it" par_sni 25 smtp
  check "old passwords work on IMAP/POP3/SMTP, TLS and STARTTLS, PLAIN/CRAM-MD5/DIGEST-MD5" par_logins
  # From another host: Dovecot counts loopback and same-address connections as secured.
  check "a login without TLS on 143 is refused" bash -c "docker cp $ROOT/scripts/e2e/mailpar.py $MAILSRC:/root/mailpar.py >/dev/null &&
    docker exec -e PASS='$PAR_ALICE' $MAILSRC python3 /root/mailpar.py imap-plaintext $BOX_IP 143 alice@$PAR_DOMAIN"
  check "wrong password refused with CRAM-MD5" bash -c "! docker exec -i -e PASS=wrong-password -e CAFILE=/root/mailpar/ca.crt $BOX python3 /root/mailpar.py imap-login $PAR_ALIAS 993 alice@$PAR_DOMAIN ssl CRAM-MD5 >/dev/null 2>&1 && echo refused"
  check "import source over SSH to the old server (key added there, host key pinned)" par_import_source
  check "pre-flight reads the old server over SSH (mailbox count and size)" bash -c "
    m mail-remote preflight $PAR_DOMAIN --json | python3 -c '
import json,sys
p = json.load(sys.stdin)
assert p[\"mailboxes\"][\"source\"] is None, \"no import source on the mail source yet\"
print(\"without import source:\", p[\"mailboxes\"])'"
  check "staged tree pre-copied, then the source changes (new mail, expunge, new POP3 mail)" par_stage
  check "rollback, the source switches to the staged method (tree + rsync over the import source)" bash -c "
    m mail-remote rollback $PAR_DOMAIN --yes >/dev/null &&
    m mail-source update plesklike --sync staged --staging-dir /var/lib/metrial/mail-staging/plesk --import-source plesklike-ssh >/dev/null &&
    m mail-remote preflight $PAR_DOMAIN --json | python3 -c '
import json,sys
p = json.load(sys.stdin)
assert p[\"mailboxes\"][\"source\"] == 2, p[\"mailboxes\"]
print(\"preflight over SSH: source mailboxes\", p[\"mailboxes\"][\"source\"], \"bytes\", p[\"mailboxes\"][\"source_bytes\"])'"
  check "cutover from the staged tree: rsync, hold, final rsync, maildir copy, local" bash -c "
    m mail-remote cutover $PAR_DOMAIN >/dev/null && m mail-remote show $PAR_DOMAIN | grep -E '^state.*local' &&
    docker exec $BOX test -d /var/lib/metrial/mail-staging/plesk/$PAR_DOMAIN/alice/Maildir && echo staged"
  check "after the staged cutover the IMAP view is identical again (delta included)" par_same_view
  check "after the staged cutover the POP3 UIDLs are identical again" par_same_uidl
  check "staged mail is owned by vmail, indexes rebuilt here" bash -c "
    [ \"\$(docker exec $BOX stat -c %U /var/vmail/$PAR_DOMAIN/alice/Maildir/dovecot-uidlist)\" = vmail ] &&
    docker exec $BOX doveadm search -u alice@$PAR_DOMAIN mailbox INBOX subject 'delta 1' | grep -q . &&
    ! docker exec $BOX doveadm search -u alice@$PAR_DOMAIN mailbox INBOX subject 'inbox 6' | grep -q . && echo 'delta 1 here, inbox 6 gone'"
  check "mail-relay add: hotmail.com/outlook.com through the smarthost (587, STARTTLS, SASL login from stdin)" bash -c "
    printf '%s\n' '$PAR_RELAY' | docker exec -i $BOX metrial mail-relay add smarthost --host $MAILSRC_IP --port 587 --tls encrypt \
      --user relay@smarthost.test --password-stdin --recipients hotmail.com,outlook.com >/dev/null &&
    docker exec $BOX grep -q '^hotmail.com smtp:\[$MAILSRC_IP\]:587' /etc/metrial/mail/transport &&
    docker exec $BOX grep -q '^\[$MAILSRC_IP\]:587 encrypt' /etc/metrial/mail/relay_tls &&
    [ \"\$(docker exec $BOX stat -c '%a' /etc/metrial/mail/relay_passwd)\" = 600 ] &&
    ! m mail-relay list --json | grep -q '$PAR_RELAY' && m mail-relay list | grep smarthost"
  check "relayed: hotmail.com leaves through the smarthost with its login, other mail does not" par_relay_send
  check "mail-relay update --default on renders the catch-all, off removes it" bash -c "
    m mail-relay update smarthost --default on >/dev/null &&
    docker exec $BOX grep -q '^/\./ smtp:\[$MAILSRC_IP\]:587' /etc/metrial/mail/relay_default &&
    docker exec $BOX postconf -h sender_dependent_default_transport_maps | grep -q relay_default &&
    m mail-relay update smarthost --default off >/dev/null &&
    ! docker exec $BOX grep -q '^/' /etc/metrial/mail/relay_default && echo default on/off"
  check "action log has mail_relay.* and the setting" bash -c "m action list --action 'mail_relay.*' --json | grep -o '\"mail_relay\.[a-z_]*\"' | sort -u | tr '\n' ' ' | grep -q 'mail_relay.update' && echo logged"
  check "clean up: relay, remote domain, source, alias, subscription, setting" bash -c "
    m mail-relay remove smarthost --yes >/dev/null && ! docker exec $BOX grep -q hotmail.com /etc/metrial/mail/transport &&
    m mail-remote remove $PAR_DOMAIN --yes >/dev/null && m mail-source remove plesklike --yes >/dev/null &&
    m mail-host remove $PAR_ALIAS --yes >/dev/null && m subscription remove $PAR_DOMAIN --yes >/dev/null &&
    m settings unset mail_legacy_auth >/dev/null && m import plesk remove --yes --source plesklike-ssh >/dev/null &&
    docker exec $BOX rm -rf /var/lib/metrial/mail-staging/plesk && docker exec $BOX doveconf -h auth_mechanisms | grep -qx 'plain login' &&
    docker exec $BOX doveconf -n >/dev/null && echo cleaned"
  boxsh "grep -v ' $PAR_ALIAS\$' /etc/hosts > /tmp/hosts.mailpar; cat /tmp/hosts.mailpar > /etc/hosts; rm -f /tmp/hosts.mailpar"
  docker rm -f "$MAILSRC" >/dev/null 2>&1
}
