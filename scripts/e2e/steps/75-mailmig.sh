# Step 7b: moving mail from another server (docs/mail.md › Moving mail from another server).
# A second container plays the old server ($MAILSRC: Postfix + Dovecot 2.4 with mailboxes of
# old.test, a master user, relaying for the e2e network). The box serves old.test as `remote`
# under the alias mail.oldsrv.test (certificate uploaded, served by SNI): IMAP/POP3 logins are
# proxied to the source, SMTP AUTH is checked there, submissions leave through it, inbound mail
# for old.test is relayed there. Then the cutover copies the mailboxes (doveadm over IMAP with the
# master user) and serves old.test here; the rollback sends it back.

MIG_DOMAIN=old.test
MIG_ALIAS=mail.oldsrv.test
MIG_ALICE="Al-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
MIG_BOB="Bo-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
# Quotes, % and \ must survive the config file doveadm reads.
MIG_MASTER="Ma\"s%t\\er#$(head -c 4 /dev/urandom | od -An -tx1 | tr -d ' \n')"

mig_src() { docker exec -i "$MAILSRC" "$@"; }

mig_start_source() {
  local subnet
  subnet=$(docker network inspect -f '{{(index .IPAM.Config 0).Subnet}}' "$NET") || return 1
  docker rm -f "$MAILSRC" >/dev/null 2>&1
  docker run -d --name "$MAILSRC" --hostname source.test --network "$NET" debian:13 sleep infinity >/dev/null || return 1
  docker cp "$ROOT/tests/docker/mailsource/setup.sh" "$MAILSRC:/root/setup.sh" || return 1
  docker exec "$MAILSRC" bash /root/setup.sh "$subnet" "$MIG_ALICE" "$MIG_BOB" "$MIG_MASTER" 2>&1 | tail -n 3
  MAILSRC_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$MAILSRC")
  export MAILSRC_IP
  [ -n "$MAILSRC_IP" ] && mig_src doveadm mailbox status -u "alice@$MIG_DOMAIN" messages INBOX
}

# A private CA and a certificate for the alias, made in the box (stands in for the certificate the
# old server holds; DNS-01 is the same store path as wildcard certificates).
mig_alias_cert() {
  boxsh "set -e; d=/root/mailmig; rm -rf \$d; mkdir -p \$d; cd \$d
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj '/CN=Mailmig e2e CA' -keyout ca.key -out ca.crt \
  -addext 'basicConstraints=critical,CA:TRUE' -addext 'keyUsage=critical,keyCertSign,cRLSign' 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj '/CN=$MIG_ALIAS' -keyout alias.key -out alias.csr 2>/dev/null
printf 'subjectAltName=DNS:$MIG_ALIAS\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n' > ext
openssl x509 -req -in alias.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 20 -extfile ext -out alias.crt 2>/dev/null
cat alias.crt ca.crt > chain.pem
grep -q ' $MIG_ALIAS\$' /etc/hosts || echo '127.0.0.1 $MIG_ALIAS' >> /etc/hosts; echo ok"
}

# py SCRIPT ARGS...: python in the box with the passwords in the environment.
mig_py() {
  docker exec -i -e ALICE="$MIG_ALICE" -e BOB="$MIG_BOB" "$BOX" python3 - "$@"
}

# A one-record DNS server in the box (127.0.0.2:53): MX of $1 -> $2 (pref 10), everything else
# answers empty. `mail dns` talks to it through METRIAL_DNS_SERVER, so the MX check sees a
# domain whose MX is a configured mail-host alias (not mail.<domain>).
mig_mx_dns() {
  docker exec -i "$BOX" bash -c 'cat > /root/mxdns.py' <<'PY'
import socket, struct, sys
domain, target = sys.argv[1].lower(), sys.argv[2].lower()
wire = lambda n: b"".join(bytes([len(l)]) + l.encode() for l in n.split(".")) + b"\0"
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(("127.0.0.2", 53))
while True:
    q, a = s.recvfrom(4096)
    i = 12
    labels = []
    while q[i]:
        labels.append(q[i + 1:i + 1 + q[i]].decode().lower())
        i += q[i] + 1
    qtype = struct.unpack(">H", q[i + 1:i + 3])[0]
    question = q[12:i + 5]
    rdata = struct.pack(">H", 10) + wire(target)
    hit = qtype == 15 and ".".join(labels) == domain
    head = q[:2] + struct.pack(">HHHHH", 0x8180, 1, 1 if hit else 0, 0, 0)
    ans = b"\xc0\x0c" + struct.pack(">HHIH", 15, 1, 60, len(rdata)) + rdata if hit else b""
    s.sendto(head + question + ans, a)
PY
  boxsh "nohup python3 /root/mxdns.py $SITE $MIG_ALIAS >/dev/null 2>&1 & echo \$! > /root/mxdns.pid; sleep 1"
  local out rc=0
  out=$(docker exec -i -e METRIAL_DNS_SERVER=127.0.0.2 "$BOX" metrial mail dns "$SITE" --json) || rc=1
  boxsh "kill \$(cat /root/mxdns.pid) 2>/dev/null; rm -f /root/mxdns.pid /root/mxdns.py"
  [ $rc -eq 0 ] || return 1
  printf '%s' "$out" | python3 -c '
import json, sys
d = json.load(sys.stdin)
mx = next(r for r in d["records"] if r["purpose"] == "mx")
assert mx["status"] == "ok", mx
assert "detail" in mx, mx
print("MX ->", mx["found"], mx["detail"])'
}

mig_sni() { # PORT [starttls proto]: the certificate served for the alias verifies with the e2e CA
  local port=$1 st=${2:-}
  boxsh "echo | openssl s_client -connect 127.0.0.1:$port ${st:+-starttls $st} -servername $MIG_ALIAS -CAfile /root/mailmig/ca.crt -verify_hostname $MIG_ALIAS 2>&1 | grep -E 'Verify return code: 0|subject=' | tr '\n' ' ' | grep -q 'Verify return code: 0' && echo '$MIG_ALIAS verified on $port'"
}

mig_imap_count() { # USER PASS-ENV: INBOX count over IMAPS through the alias (certificate verified)
  mig_py "$1" "$2" <<'PY'
import imaplib, os, ssl, sys
ctx = ssl.create_default_context(cafile="/root/mailmig/ca.crt")
i = imaplib.IMAP4_SSL("mail.oldsrv.test", 993, ssl_context=ctx)
i.login(sys.argv[1], os.environ[sys.argv[2]])
typ, data = i.select("INBOX")
print(int(data[0]))
i.logout()
PY
}

mig_proxied_login() { # alice through the alias sees the source's INBOX (3 seeded messages)
  local n
  n=$(mig_imap_count "alice@$MIG_DOMAIN" ALICE) || return 1
  [ "$n" -ge 3 ] && mig_py <<'PY'
import imaplib, os, ssl, sys
ctx = ssl.create_default_context(cafile="/root/mailmig/ca.crt")
i = imaplib.IMAP4_SSL("mail.oldsrv.test", 993, ssl_context=ctx)
i.login("alice@old.test", os.environ["ALICE"]); i.select("INBOX")
typ, data = i.search(None, "SUBJECT", '"old mail alice 1"')
if not data[0]:
    sys.exit("seeded message not found")
try:
    j = imaplib.IMAP4_SSL("mail.oldsrv.test", 993, ssl_context=ctx)
    j.login("alice@old.test", "wrong-password")
    sys.exit("wrong password accepted")
except imaplib.IMAP4.error:
    pass
print("IMAPS via mail.oldsrv.test: source INBOX, seeded mail found, wrong password refused")
PY
}

mig_pop3() { # bob over POP3S through the alias: the source's messages
  mig_py <<'PY'
import os, poplib, ssl, sys
ctx = ssl.create_default_context(cafile="/root/mailmig/ca.crt")
p = poplib.POP3_SSL("mail.oldsrv.test", 995, context=ctx, timeout=15)
p.user("bob@old.test"); p.pass_(os.environ["BOB"])
count, size = p.stat()
if count < 3:
    sys.exit("POP3: %d messages" % count)
print("POP3S via mail.oldsrv.test: %d messages on the source" % count)
p.quit()
PY
}

mig_submit() { # alice submits through the box (587, STARTTLS, AUTH checked at the source): the source relays it
  mig_py <<'PY' || return 1
import os, smtplib, ssl
from email.message import EmailMessage
ctx = ssl.create_default_context(cafile="/root/mailmig/ca.crt")
m = EmailMessage()
m["From"] = "alice@old.test"; m["To"] = "friend@external.test"; m["Subject"] = "mailmig submitted"
m.set_content("sent while old.test is remote")
s = smtplib.SMTP("mail.oldsrv.test", 587, timeout=30, local_hostname="client.test")
s.starttls(context=ctx)
s.login("alice@old.test", os.environ["ALICE"]); s.send_message(m); s.quit()
s = smtplib.SMTP("mail.oldsrv.test", 587, timeout=30); s.starttls(context=ctx)
try:
    s.login("alice@old.test", "wrong-password")
    raise SystemExit("wrong SMTP password accepted")
except smtplib.SMTPAuthenticationError:
    pass
PY
  wait_for 30 bash -c "docker exec $MAILSRC postqueue -p | grep -q friend@external.test" || return 1
  echo "submitted via the box, queued on the source for friend@external.test; wrong password refused"
}

mig_inbound() { # SUBJECT: mail for bob@old.test from outside arrives at the box on :25
  mig_py "$1" <<'PY'
import smtplib, sys
from email.message import EmailMessage
m = EmailMessage()
m["From"] = "sender@elsewhere.test"; m["To"] = "bob@old.test"; m["Subject"] = sys.argv[1]
m.set_content("inbound")
s = smtplib.SMTP("127.0.0.1", 25, timeout=30); s.send_message(m); s.quit()
PY
}

mig_on_source() { # SUBJECT: the message is in bob's INBOX on the source
  mig_inbound "$1" || return 1
  wait_for 30 bash -c "docker exec $MAILSRC doveadm search -u bob@$MIG_DOMAIN mailbox INBOX subject '$1' | grep -q ." || return 1
  echo "'$1' delivered to bob@$MIG_DOMAIN on the source"
}

mig_on_box() { # SUBJECT: the message is in bob's INBOX here (local)
  mig_inbound "$1" || return 1
  wait_for 30 bash -c "docker exec $BOX doveadm search -u bob@$MIG_DOMAIN mailbox INBOX subject '$1' | grep -q ." || return 1
  docker exec "$MAILSRC" doveadm search -u "bob@$MIG_DOMAIN" mailbox INBOX subject "$1" | grep -q . && { echo "also on the source"; return 1; }
  echo "'$1' delivered to bob@$MIG_DOMAIN here"
}

mig_local_copy() { # after the cutover: alice's mail (INBOX and Archive) is here, login is local
  boxsh "doveadm mailbox status -u alice@$MIG_DOMAIN messages INBOX Archive" | tr '\n' ' ' | grep -q 'INBOX messages=3' || {
    boxsh "doveadm mailbox status -u alice@$MIG_DOMAIN messages '*'"; return 1; }
  boxsh "doveadm mailbox status -u alice@$MIG_DOMAIN messages Archive" | grep -q 'messages=1' || return 1
  boxsh "doveadm search -u alice@$MIG_DOMAIN mailbox INBOX subject 'old mail alice 2' | grep -q ." || return 1
  # Not a proxy any more: the login is checked here (a source-only message is not visible).
  printf 'Subject: source only\r\n\r\nx\r\n' | docker exec -i "$MAILSRC" doveadm save -u "alice@$MIG_DOMAIN"
  local n
  n=$(mig_imap_count "alice@$MIG_DOMAIN" ALICE) || return 1
  [ "$n" = 3 ] || { echo "INBOX has $n messages over IMAP"; return 1; }
  echo "INBOX 3 + Archive 1 copied; IMAP login served here (source-only message not visible)"
}

mig_rolled_back() { # back to remote: the login is proxied again (the source-only message is visible)
  local n
  n=$(mig_imap_count "alice@$MIG_DOMAIN" ALICE) || return 1
  [ "$n" = 4 ] || { echo "INBOX has $n messages, want 4 (proxied)"; return 1; }
  echo "IMAP proxied to the source again ($n messages)"
}

export MIG_DOMAIN MIG_ALIAS MIG_ALICE MIG_BOB
export -f mig_alias_cert

step_mailmig() {
  step "7b mail migration"
  local out
  if ! out=$(mig_start_source 2>&1); then
    skip "mail migration" "the source container did not start: $(printf '%s' "$out" | tail -n1)"
    return
  fi
  MAILSRC_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$MAILSRC")
  export MAILSRC_IP
  check "source mail server $MAILSRC ($MAILSRC_IP) with old.test mailboxes" echo "$out"
  check "plan, subscription $MIG_DOMAIN with mail and mailboxes alice/bob (as an import leaves it)" bash -c "
    m plan create mailmig --disk-mb 4096 --domains 2 --databases 0 --mailboxes 5 >/dev/null 2>&1
    m subscription create $MIG_DOMAIN --plan mailmig >/dev/null &&
    m mail enable $MIG_DOMAIN >/dev/null &&
    printf '%s\n' '$MIG_ALICE' | docker exec -i $BOX metrial mailbox create alice@$MIG_DOMAIN --password-stdin >/dev/null &&
    printf '%s\n' '$MIG_BOB' | docker exec -i $BOX metrial mailbox create bob@$MIG_DOMAIN --password-stdin >/dev/null && echo ready"
  check "mail-source add oldsrv (IMAPS/POP3S, relay through 25, master user; password from stdin)" bash -c "
    printf '%s\n' '$(printf '%s' "$MIG_MASTER" | sed "s/'/'\\\\''/g")' | docker exec -i $BOX metrial mail-source add oldsrv --host $MAILSRC_IP \
      --imap-port 993 --imap-tls tls --pop3-port 995 --pop3-tls tls --smtp-port 25 --relay-port 25 --relay-tls may \
      --master-user migrate --master-password-stdin >/dev/null && m mail-source list | grep oldsrv"
  check "mail-source test reaches IMAP, POP3, SMTP and relay ports" bash -c "m mail-source test oldsrv --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"ok\"], d; print(\" \".join(c[\"service\"] for c in d[\"checks\"]))'"
  check "mail-remote add $MIG_DOMAIN: proxied and relayed, left out of the local maps" bash -c "
    m mail-remote add $MIG_DOMAIN --source oldsrv >/dev/null &&
    docker exec $BOX grep -q '^$MIG_DOMAIN smtp:\[$MAILSRC_IP\]:25' /etc/metrial/mail/transport &&
    docker exec $BOX grep -q '^$MIG_DOMAIN:::::::proxy=y host=$MAILSRC_IP port=993' /etc/metrial/mail/proxy-imap &&
    ! docker exec $BOX grep -q '$MIG_DOMAIN' /etc/metrial/mail/domains &&
    ! docker exec $BOX grep -q 'alice@$MIG_DOMAIN' /etc/metrial/mail/passwd &&
    docker exec $BOX grep -q 'username_filter = \*@$MIG_DOMAIN' /etc/metrial/mail/dovecot-remote.conf &&
    docker exec $BOX doveconf -n >/dev/null && m mail-remote show $MIG_DOMAIN | grep -E '^state'"
  check "mail-host add $MIG_ALIAS with an uploaded certificate" bash -c "
    mig_alias_cert >/dev/null && m mail-host add $MIG_ALIAS >/dev/null &&
    m mail-host upload $MIG_ALIAS --key /root/mailmig/alias.key --cert /root/mailmig/chain.pem >/dev/null &&
    m mail-host list | grep $MIG_ALIAS"
  check "mail dns: MX of $SITE pointing at the mail-host alias $MIG_ALIAS is ok" mig_mx_dns
  check "IMAPS (993) serves the $MIG_ALIAS certificate by SNI" mig_sni 993
  check "POP3S (995) serves it too" mig_sni 995
  check "SMTP submission (587, STARTTLS) serves it too" mig_sni 587 smtp
  check "IMAP login through $MIG_ALIAS is proxied to the source" mig_proxied_login
  check "POP3 login through $MIG_ALIAS is proxied to the source" mig_pop3
  check "SMTP AUTH is checked at the source and the mail leaves through it" mig_submit
  check "inbound mail for the remote domain reaches the source" mig_on_source "mailmig inbound remote"
  check "cutover: copy, hold, final copy, local" bash -c "m mail-remote cutover $MIG_DOMAIN | grep -E '^state' && m mail-remote show $MIG_DOMAIN --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"state\"] == \"local\", d; print(\"local;\", len(d[\"last_sync_report\"]), \"mailboxes copied\")'"
  check "after the cutover the domain is in the local maps (relay and proxy entries gone)" bash -c "
    docker exec $BOX grep -q '^$MIG_DOMAIN OK' /etc/metrial/mail/domains &&
    docker exec $BOX grep -q 'alice@$MIG_DOMAIN:' /etc/metrial/mail/passwd &&
    ! docker exec $BOX grep -q '$MIG_DOMAIN' /etc/metrial/mail/proxy-imap &&
    ! docker exec $BOX grep -q '$MIG_DOMAIN' /etc/metrial/mail/relay_domains && echo local maps"
  check "mailboxes copied (folders included) and logins served here" mig_local_copy
  check "inbound mail for the domain is delivered here now" mig_on_box "mailmig inbound local"
  check "mail-remote show lists the DNS records to change" bash -c "m mail-remote show $MIG_DOMAIN | grep -E '^MX|MX ' | head -n1"
  check "rollback: the domain is remote again" bash -c "m mail-remote rollback $MIG_DOMAIN --yes >/dev/null && m mail-remote show $MIG_DOMAIN | grep -E '^state.*remote'"
  check "after the rollback logins are proxied again" mig_rolled_back
  check "after the rollback inbound mail reaches the source again" mig_on_source "mailmig inbound after rollback"
  check "action log has the mail migration steps" bash -c "m action list --action 'mail_remote.*' --json | grep -o '\"mail_remote\.[a-z_]*\"' | sort -u | tr '\n' ' ' | grep -q cutover_finish && echo logged"
  check "mail-remote remove, mail-source remove, mail-host remove" bash -c "
    m mail-remote remove $MIG_DOMAIN --yes >/dev/null && m mail-source remove oldsrv --yes >/dev/null &&
    m mail-host remove $MIG_ALIAS --yes >/dev/null && ! docker exec $BOX grep -q '$MIG_ALIAS' /etc/metrial/mail/sni &&
    docker exec $BOX doveconf -n >/dev/null && echo removed"
  check "subscription $MIG_DOMAIN removed" m subscription remove "$MIG_DOMAIN" --yes
  # /etc/hosts is bind-mounted in the container: rewrite it in place.
  boxsh "grep -v ' $MIG_ALIAS\$' /etc/hosts > /tmp/hosts.mailmig; cat /tmp/hosts.mailmig > /etc/hosts; rm -f /tmp/hosts.mailmig"
  docker rm -f "$MAILSRC" >/dev/null 2>&1
}
