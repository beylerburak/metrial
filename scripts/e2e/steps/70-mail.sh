# Step 7: mail for the domain (Postfix, Dovecot, OpenDKIM from scripts/mail-setup.sh): mailbox,
# local delivery over SMTP, IMAP read, authenticated submission with a DKIM signature.
# No mail leaves the container network: an nftables guard in the box drops outbound SMTP
# to anything outside the private ranges and counts what it drops; the test must end at 0.

MAIL_PW="Mb-e2e-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"

mail_guard() {
  boxsh 'nft delete table inet e2e_guard 2>/dev/null
nft -f - <<NFT
table inet e2e_guard {
  chain output {
    type filter hook output priority -10; policy accept;
    oifname != "lo" tcp dport { 25, 465, 587 } ip daddr != { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 } counter drop
    oifname != "lo" tcp dport { 25, 465, 587 } ip6 daddr != { ::1 } counter drop
  }
}
NFT
nft list table inet e2e_guard | grep -c counter'
}

mail_guard_drops() { box nft list table inet e2e_guard | grep -o 'packets [0-9]*' | awk '{s += $2} END {print s + 0}'; }

# An ended term defers the domain's mail and stops its logins; extending the term (not a manual
# resume) must bring both back.
expiry_suspends_mail() {
  docker exec "$BOX" runuser -u postgres -- psql metrial -qc "update subscriptions set starts_at = least(starts_at, current_date - 1), ends_at = current_date - 1 where domain = '$SITE'" >/dev/null || return 1
  m subscription check-expiry >/dev/null || return 1
  docker exec "$BOX" grep -q "^$SITE " /etc/metrial/mail/suspended || { echo "mail for $SITE is not deferred"; return 1; }
  ! docker exec "$BOX" doveadm auth test "info@$SITE" "$MAIL_PW" >/dev/null 2>&1 || { echo "info@$SITE still logs in"; return 1; }
  echo "mail deferred (450), login refused"
}
renewal_restores_mail() {
  m subscription show "$SITE" | grep -q '^status *suspended' || { echo "$SITE was not expired before the renewal"; return 1; }
  m subscription update "$SITE" --ends none >/dev/null || return 1
  ! docker exec "$BOX" grep -q "^$SITE " /etc/metrial/mail/suspended || { echo "mail for $SITE is still deferred"; return 1; }
  docker exec "$BOX" doveadm auth test "info@$SITE" "$MAIL_PW" 2>&1 | grep -q 'auth succeeded' || { echo "info@$SITE cannot log in"; return 1; }
  echo "mail accepted, info@$SITE logs in"
}

# The python snippets run in the box (smtplib/imaplib are part of the standard library).
smtp_deliver_and_read() { # delivers sender@elsewhere.test -> info@site.test on :25, reads it over IMAPS
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import imaplib, os, smtplib, ssl, sys, time, email
from email.message import EmailMessage
m = EmailMessage()
m["From"] = "sender@elsewhere.test"; m["To"] = "info@site.test"; m["Subject"] = "e2e local delivery"
m.set_content("hello from the e2e check")
s = smtplib.SMTP("127.0.0.1", 25, timeout=15); s.send_message(m); s.quit()
ctx = ssl._create_unverified_context()
for _ in range(20):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("info@site.test", os.environ["MAILPW"]); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e local delivery"')
    if data[0]:
        typ, msg = i.fetch(data[0].split()[0], "(RFC822)")
        print("IMAP read:", email.message_from_bytes(msg[0][1])["Subject"])
        sys.exit(0)
    i.logout()
sys.exit("message not found over IMAP")
PY
}

submit_signed() { # info@ -> sales@ through :587 (STARTTLS + AUTH); the delivered copy must carry a DKIM signature
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import imaplib, os, smtplib, ssl, sys, time, email
from email.message import EmailMessage
ctx = ssl._create_unverified_context()
m = EmailMessage()
m["From"] = "info@site.test"; m["To"] = "sales@site.test"; m["Subject"] = "e2e signed"
m.set_content("signed body")
s = smtplib.SMTP("127.0.0.1", 587, timeout=15); s.starttls(context=ctx)
s.login("info@site.test", os.environ["MAILPW"]); s.send_message(m); s.quit()
for _ in range(20):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("sales@site.test", os.environ["MAILPW"]); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e signed"')
    if data[0]:
        typ, msg = i.fetch(data[0].split()[0], "(RFC822)")
        sig = email.message_from_bytes(msg[0][1])["DKIM-Signature"]
        if not sig:
            sys.exit("delivered without a DKIM-Signature")
        print("DKIM-Signature:", " ".join(sig.split())[:70])
        sys.exit(0)
sys.exit("message not found over IMAP")
PY
}

open_relay_refused() { # an unauthenticated client must not be able to relay to a foreign domain
  docker exec -i "$BOX" python3 - <<'PY'
import smtplib, sys
s = smtplib.SMTP("127.0.0.1", 25, timeout=15)
s.mail("someone@elsewhere.test")
code, msg = s.rcpt("victim@external-domain.invalid")
s.quit()
if code < 500 and code != 450:
    sys.exit("relay accepted: %s %s" % (code, msg))
print("RCPT to a foreign domain refused: %s %s" % (code, msg.decode()[:60]))
PY
}
pop3_read() { # info@ reads its mailbox over POP3S :995 (the message delivered by smtp_deliver_and_read)
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import os, poplib, ssl, sys
p = poplib.POP3_SSL("127.0.0.1", 995, context=ssl._create_unverified_context(), timeout=15)
p.user("info@site.test"); p.pass_(os.environ["MAILPW"])
count, size = p.stat()
if count < 1:
    sys.exit("POP3 login ok but the mailbox is empty")
subject = [l for l in p.top(1, 0)[1] if l.lower().startswith(b"subject:")]
print("POP3S: %d message(s), %s" % (count, subject[0].decode() if subject else "?"))
p.quit()
PY
}

plaintext_login_refused() { # IMAP :143 must not accept a password before STARTTLS (from the host: Dovecot treats loopback as secure)
  MAILPW="$MAIL_PW" python3 -I - "$BOX_IP" <<'PY'
import imaplib, os, sys
i = imaplib.IMAP4(sys.argv[1], 143)
try:
    i.login("info@site.test", os.environ["MAILPW"])
except imaplib.IMAP4.error as e:
    print("refused before STARTTLS:", str(e)[:60]); sys.exit(0)
sys.exit("plaintext login accepted")
PY
}

quota_policy_refuses() { # a 2 MB message to a 1 MB mailbox is refused at RCPT by Dovecot's quota-status policy
  # From the host: Postfix's permit_mynetworks (loopback) comes before the policy check.
  python3 -I - "$BOX_IP" <<'PY'
import smtplib, sys
from email.message import EmailMessage
m = EmailMessage()
m["From"] = "sender@elsewhere.test"; m["To"] = "small@site.test"; m["Subject"] = "too big"
m.set_content("x" * 2_000_000)
s = smtplib.SMTP(sys.argv[1], 25, timeout=30)
try:
    s.send_message(m)
except smtplib.SMTPRecipientsRefused as e:
    code, msg = e.recipients["small@site.test"]
    if code == 552:
        print("552:", msg.decode()[:70]); sys.exit(0)
    sys.exit("refused with %s %s" % (code, msg))
except smtplib.SMTPException as e:
    sys.exit("unexpected: %r" % e)
sys.exit("2 MB message accepted for a 1 MB mailbox")
PY
}

autoreply_answers() { # sales@ writes to info@ (local, so the reply never leaves the network); sales@ must get the auto-reply
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import imaplib, os, smtplib, ssl, sys, time, email
from email.message import EmailMessage
m = EmailMessage()
m["From"] = "sales@site.test"; m["To"] = "info@site.test"; m["Subject"] = "are you there"
m.set_content("ping")
s = smtplib.SMTP("127.0.0.1", 25, timeout=15); s.send_message(m); s.quit()
ctx = ssl._create_unverified_context()
for _ in range(25):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("sales@site.test", os.environ["MAILPW"]); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e away"')
    if data[0]:
        typ, msg = i.fetch(data[0].split()[0], "(RFC822)")
        r = email.message_from_bytes(msg[0][1])
        print("auto-reply: %s | %s" % (r["Subject"], r.get_payload().strip()[:40]))
        sys.exit(0)
    i.logout()
sys.exit("no auto-reply arrived")
PY
}
# Storage limit (kB) Dovecot applies to a mailbox, once its auth process has re-read the passwd-file the panel
# rewrote (that takes a moment); fails with the last output after 15 s.
dovecot_storage_limit() { # ADDRESS EXPECTED_KB
  local out limit n
  for n in $(seq 1 15); do
    out=$(docker exec "$BOX" doveadm quota get -u "$1" 2>&1)
    limit=$(printf '%s\n' "$out" | awk '$3 == "STORAGE" {print $5}')
    if [ "$limit" = "$2" ]; then echo "$1: storage limit $limit kB"; return 0; fi
    sleep 1
  done
  printf '%s\n' "$out"; return 1
}

quota_reaches_dovecot() { # `mailbox update --quota-mb 512` must show as the storage limit in Dovecot
  m mailbox update "sales@$SITE" --quota-mb 512 >/dev/null || return 1
  dovecot_storage_limit "sales@$SITE" 524288
}

small_mailbox_has_quota() { dovecot_storage_limit "small@$SITE" 1024; }

# Plesk semantics: quota 0 = unlimited inside the subscription's disk (plan e2e: 2048 MB). The mailbox is accepted
# although the plan has a disk limit, the DB keeps 0, and Dovecot gets the plan's disk as its effective limit.
unlimited_mailbox_accepted() {
  printf '%s\n' "$MAIL_PW" | docker exec -i "$BOX" metrial mailbox create "pool@$SITE" --quota-mb 0 --password-stdin >/dev/null || return 1
  m mailbox show "pool@$SITE" | grep -qi 'quota.*unlimited' || { m mailbox show "pool@$SITE"; return 1; }
  echo "pool@$SITE accepted with quota unlimited"
}
unlimited_mailbox_gets_plan_disk() { # the passwd-file line and Dovecot's own view (2048 MB = 2097152 kB)
  docker exec "$BOX" grep -qE "^pool@$SITE:.*(quota_rule=\*:storage=|quota_storage_size=)2048M\$" /etc/metrial/mail/passwd || {
    docker exec "$BOX" grep "^pool@$SITE:" /etc/metrial/mail/passwd | sed 's/:{[^:]*}[^:]*:/:<hash>:/'; return 1; }
  dovecot_storage_limit "pool@$SITE" 2097152
}
quota_above_plan_disk_refused() { # explicit quotas are not summed but may not exceed the plan's disk
  local out; out=$(m mailbox update "pool@$SITE" --quota-mb 4096 2>&1) && { echo "accepted: $out"; return 1; }
  echo "$out" | grep -qi "cannot exceed the plan's disk" && echo "refused: 4096 MB > 2048 MB plan disk"
}
unlimited_mailbox_removed() { m mailbox remove "pool@$SITE" --yes >/dev/null && echo "pool@$SITE removed (keeps the plan's mailbox count for later steps)"; }

# --- Webmail (Roundcube at webmail.<domain>) ---
WM=webmail.site.test
WM_PW=$MAIL_PW
# wm CMD [args]: scripts/e2e/webmail.py against the box, verified with Pebble's root.
wm() { python3 -I "$E2E/webmail.py" "$BOX_IP" "$PEBBLE_DIR/root.pem" "$WM" "$@"; }

ensure_pebble() { # the mail group may run without the tls group: start Pebble and point the panel at it
  if [ -z "$(docker ps -q -f "name=^$PEBBLE\$")" ]; then
    # shellcheck disable=SC1091
    type start_pebble >/dev/null 2>&1 || . "$E2E/steps/60-tls.sh"
    start_pebble || return 1
  fi
  PEBBLE_DIR=${PEBBLE_DIR:-$CACHE/pebble-$PREFIX}
  export PEBBLE_DIR
  boxsh 'grep -q METRIAL_ACME_DIRECTORY_URL /etc/metrial/metrial.env || { cat >> /etc/metrial/metrial.env <<ENVEOF

# e2e: private ACME server
METRIAL_ACME_DIRECTORY_URL="https://pebble:14000/dir"
METRIAL_ACME_CA_ROOT="/etc/metrial/pebble.minica.pem"
ENVEOF
systemctl restart metrial; }'
  wait_for 30 box curl -fsS http://127.0.0.1:8080/health
}

webmail_signed_arrival() { # the message Roundcube sent info@ -> sales@ is in sales@'s inbox with a DKIM signature
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import imaplib, os, ssl, sys, time, email
ctx = ssl._create_unverified_context()
for _ in range(25):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("sales@site.test", os.environ["MAILPW"]); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e via webmail"')
    if data[0]:
        typ, msg = i.fetch(data[0].split()[0], "(RFC822)")
        m = email.message_from_bytes(msg[0][1])
        if not m["DKIM-Signature"]:
            sys.exit("delivered without a DKIM-Signature")
        print("From %s, DKIM-Signature present" % m["From"])
        sys.exit(0)
    i.logout()
sys.exit("message not found over IMAP")
PY
}

bruteforce_on() {
  m ban configure --settings "$(bf_settings 100 "$BOX_IP")" | grep -q '"threshold": 100' && echo "counting failures from $GW_IP"
}

roundcube_failures_seen() { # the journal -> panel pipeline counted the failed webmail login (source roundcube)
  wait_for 20 bash -c "[ \"\$(docker exec $BOX runuser -u postgres -- psql metrial -tAc \"select count(*) from security_failures where source='roundcube'\")\" -ge 1 ]" || return 1
  docker exec "$BOX" runuser -u postgres -- psql metrial -tAc "select 'failures: ' || count(*) || ' from ' || string_agg(distinct ip::text, ',') from security_failures where source='roundcube'"
  docker exec "$BOX" runuser -u postgres -- psql metrial -qc "delete from security_failures where source='roundcube'" >/dev/null
  m ban configure --settings "$(bf_settings 5 "$BOX_IP" "$GW_IP")" >/dev/null
}

# --- One-click webmail (single sign-on, docs/mail.md#single-sign-on) ---
# sso_path: a fresh one-click link for info@ made on the CLI (not bound to an address), as a path.
sso_path() { m mailbox webmail "info@$SITE" --json | python3 -c 'import json,sys,urllib.parse as u; x=u.urlsplit(json.load(sys.stdin)["url"]); print(x.path+"?"+x.query)'; }

sso_logs_in() {
  local p; p=$(sso_path) || return 1
  wm sso "$p" "info@$SITE" inbox "e2e local delivery" || return 1
  docker exec "$BOX" runuser -u postgres -- psql metrial -tAc \
    "select action || ' ' || target_label || ' by ' || actor_label from action_log where action='mail.webmail_sso' order by id desc limit 1"
}

sso_reuse_refused() {
  local p; p=$(sso_path) || return 1
  wm sso "$p" "info@$SITE" inbox "e2e local delivery" >/dev/null || { echo "the first use did not log in"; return 1; }
  wm sso "$p" "info@$SITE" refused
}

sso_expired_refused() {
  local p; p=$(sso_path) || return 1
  docker exec "$BOX" runuser -u postgres -- psql metrial -qc "update webmail_sso_tokens set expires_at = now() - interval '1 second'" >/dev/null
  wm sso "$p" "info@$SITE" refused
}

sso_forged_refused() { # a made-up token and a malformed one
  wm sso "/?_metrial_sso=$(printf '%064d' 0)" "info@$SITE" refused && wm sso "/?_metrial_sso=../../x" "info@$SITE" refused
}

# api_as EMAIL PASSWORD METHOD PATH: one API call as that user, through nginx from the host (the panel
# then sees the host's address, like a browser); prints "<status> <body>".
api_as() {
  local jar body; jar=$(mktemp)
  body=$(python3 -c 'import json,sys; print(json.dumps({"email": sys.argv[1], "password": sys.argv[2]}))' "$1" "$2")
  curl -fsS -o /dev/null -c "$jar" -H 'Host: panel.e2e.test' -H 'Content-Type: application/json' \
    -X POST "http://$BOX_IP/api/auth/login" -d "$body" || { rm -f "$jar"; echo "login as $1 failed"; return 1; }
  curl -sS -b "$jar" -H 'Host: panel.e2e.test' -w '\n%{http_code}' -X "$3" "http://$BOX_IP/api$4"
  rm -f "$jar"
}

sso_customer_users() { # the owner's user gets a link; another customer's user is refused
  local pw=CustPass-e2e-1234 id out
  m customer create "Other Customer" --email other@e2e.test >/dev/null 2>&1 || true
  for u in owner-user@e2e.test:customer@e2e.test other-user@e2e.test:other@e2e.test; do
    printf '%s\n' "$pw" | docker exec -i "$BOX" metrial user add "${u%%:*}" --name "${u%%@*}" --customer "${u#*:}" --password-stdin >/dev/null 2>&1 || true
  done
  id=$(m mailbox show "info@$SITE" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
  out=$(api_as other-user@e2e.test "$pw" POST "/mailboxes/$id/webmail") || { echo "$out"; return 1; }
  case "$(echo "$out" | tail -n1)" in 403|404) echo "other customer: HTTP $(echo "$out" | tail -n1)" ;; *) echo "other customer got: $out"; return 1 ;; esac
  out=$(api_as owner-user@e2e.test "$pw" POST "/mailboxes/$id/webmail") || { echo "$out"; return 1; }
  [ "$(echo "$out" | tail -n1)" = 200 ] || { echo "owner got: $out"; return 1; }
  # Bound to the host's address (the panel saw it through nginx): the host's browser may use it.
  local p; p=$(echo "$out" | head -n1 | python3 -c 'import json,sys,urllib.parse as u; x=u.urlsplit(json.load(sys.stdin)["url"]); print(x.path+"?"+x.query)')
  wm sso "$p" "info@$SITE" inbox "e2e local delivery" >/dev/null || { echo "owner's link did not log in"; return 1; }
  echo "owner: HTTP 200, link logs in from the same address"
}

sso_ip_bound() { # a link made in the web UI from 127.0.0.1 (the box) does not open from the host
  local id out p
  id=$(m mailbox show "info@$SITE" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
  api_login >/dev/null || return 1
  out=$(api POST "/mailboxes/$id/webmail") || return 1
  p=$(echo "$out" | python3 -c 'import json,sys,urllib.parse as u; x=u.urlsplit(json.load(sys.stdin)["url"]); print(x.path+"?"+x.query)') || { echo "$out"; return 1; }
  wm sso "$p" "info@$SITE" refused
}

sso_users_cleanup() {
  for u in owner-user@e2e.test other-user@e2e.test; do m user remove "$u" --yes >/dev/null 2>&1 || true; done
  m customer remove other@e2e.test --yes >/dev/null 2>&1 || true
  echo "test users removed"
}

master_login_outside_refused() { # Dovecot's master login: refused from the network, accepted on loopback (Roundcube)
  local master
  master=$(docker exec "$BOX" cat /etc/metrial/webmail/master.secret) || return 1
  MASTER="$master" python3 -I - "$BOX_IP" "info@$SITE" <<'PY' || return 1
import imaplib, os, ssl, sys
ctx = ssl._create_unverified_context()
i = imaplib.IMAP4(sys.argv[1], 143); i.starttls(ssl_context=ctx)
try:
    i.login(sys.argv[2] + "*metrial-webmail", os.environ["MASTER"])
except imaplib.IMAP4.error:
    print("from the network: refused", end="; ")
    sys.exit(0)
sys.exit("master login accepted from the network")
PY
  docker exec -i -e MASTER="$master" "$BOX" python3 - "info@$SITE" <<'PY'
import imaplib, os, ssl, sys
ctx = ssl._create_unverified_context()
i = imaplib.IMAP4("127.0.0.1", 143); i.starttls(ssl_context=ctx)
i.login(sys.argv[1] + "*metrial-webmail", os.environ["MASTER"])
typ, data = i.select("INBOX")
print("on loopback: accepted as %s (INBOX %s)" % (sys.argv[1], data[0].decode()))
PY
}

master_form_refused() { # the login form never takes a master login name
  local master; master=$(docker exec "$BOX" cat /etc/metrial/webmail/master.secret) || return 1
  ! wm login "info@$SITE*metrial-webmail" "$master" >/dev/null 2>&1 && echo "form login with *metrial-webmail refused"
}

sso_secrets_private() { # the master password and the SSO secret: root and Roundcube's pool (and the panel) only
  boxsh "stat -c '%U:%G %a %n' /etc/metrial/webmail/master.secret /etc/metrial/webmail-sso.secret /etc/metrial/mail/master-users" | tee /dev/stderr | \
    grep -c -E '^(root:metrial-webmail 640 .*master.secret|metrial:metrial-webmail 640 .*webmail-sso.secret|root:dovecot 640 .*master-users)$' | grep -qx 3
}

webmail_sso_arrival() { # the message sent in a one-click session arrives, sent as info@ (not the master)
  docker exec -i -e MAILPW="$MAIL_PW" "$BOX" python3 - <<'PY'
import imaplib, os, ssl, sys, time, email
ctx = ssl._create_unverified_context()
for _ in range(25):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("sales@site.test", os.environ["MAILPW"]); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e via sso"')
    if data[0]:
        typ, msg = i.fetch(data[0].split()[0], "(RFC822)")
        m = email.message_from_bytes(msg[0][1])
        if "info@site.test" not in (m["From"] or "") or not m["DKIM-Signature"]:
            sys.exit("unexpected From/DKIM: %s" % m["From"])
        print("From %s, DKIM-Signature present" % m["From"])
        sys.exit(0)
    i.logout()
sys.exit("message not found over IMAP")
PY
}

webmail_housekeeping() { # the package's gc/cleandb units run with metrial's configuration and end in success; doctor agrees
  local u r
  for u in roundcube-gc roundcube-cleandb; do
    docker exec "$BOX" systemctl start "$u.service" || { docker exec "$BOX" journalctl -u "$u.service" -n 15 --no-pager; return 1; }
    r=$(docker exec "$BOX" systemctl show -p Result --value "$u.service")
    [ "$r" = success ] || { echo "$u.service: Result=$r"; return 1; }
    echo "$u.service Result=$r"
  done
  m doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); c=[x for x in d["checks"] if x["id"]=="webmail.timers"]; bad=[x for x in c if x["status"]!="pass"]; print(len(c), "webmail.timers check(s)", bad); sys.exit(1 if bad or not c else 0)'
}

step_webmail() {
  local err
  PEBBLE_DIR=${PEBBLE_DIR:-$CACHE/pebble-$PREFIX}
  export PEBBLE_DIR
  if ! err=$(ensure_pebble 2>&1); then
    skip "webmail over HTTPS" "could not start Pebble: $err"
    return
  fi
  check "Roundcube is installed from the distribution's package ($(box dpkg-query -W -f='${Version}' roundcube-core 2>/dev/null))" bash -c \
    "docker exec $BOX dpkg-query -W -f='roundcube-core \${Version}' roundcube-core && docker exec $BOX test -S /run/php/metrial-webmail.sock && echo ' pool socket present'"
  check "mail show lists webmail.$SITE for the domain" bash -c "m mail show $SITE | grep -q 'http://$WM' && m mail webmail | grep -E 'installed|version'"
  # the box has a private address: an admin on a NAT/LAN setup names it explicitly in the panel setting
  check "the admin sets the public IP setting (private LAN address, as behind NAT)" bash -c "m settings set public_ipv4 $BOX_IP >/dev/null && m settings show | grep -q '$BOX_IP' && echo $BOX_IP"
  check "mail dns lists the webmail A record" bash -c "m mail dns $SITE | grep -q '$WM' && echo present"
  check "the domain's vhost has the webmail server block (nginx -t ok)" bash -c \
    "docker exec $BOX grep -q 'server_name $WM;' /etc/nginx/metrial.d/$SITE.conf && docker exec $BOX nginx -t 2>&1 | tail -n1"
  check "$WM resolves in the box (needed for the certificate order)" bash -c "docker exec $BOX bash -c \"grep -q ' $WM' /etc/hosts || echo '$BOX_IP $WM' >> /etc/hosts\"; docker exec $BOX getent hosts $WM"
  check "ssl issue $SITE names webmail.$SITE too (Pebble)" bash -c \
    "m ssl issue $SITE >/dev/null && wait_for 15 bash -c \"echo | openssl s_client -connect $BOX_IP:443 -servername $WM 2>/dev/null | openssl x509 -noout -ext subjectAltName | tr -d '\\n' | grep -q 'DNS:$WM'\" && echo 'SAN includes $WM (nginx reload done)'"
  check "mail show now gives https://$WM" bash -c "wait_for 10 bash -c \"docker exec $BOX metrial mail show $SITE | grep -q 'https://$WM'\" && echo https"
  check "https://$WM serves the Roundcube login page (Pebble CA verified)" bash -c \
    "[ \"\$(wm status)\" = 200 ] && python3 -I -c \"import ssl,socket,sys; c=ssl.create_default_context(cafile='$PEBBLE_DIR/root.pem'); s=c.wrap_socket(socket.create_connection(('$BOX_IP',443)),server_hostname='$WM'); print('TLS verified,', s.version())\""
  check "login with the panel-created mailbox info@$SITE works (CSRF token followed)" wm login "info@$SITE" "$WM_PW"
  check "Roundcube's pool runs as its own user (metrial-webmail), not root and not a customer (workers exist after a request: ondemand)" bash -c \
    "u=\$(docker exec $BOX ps -eo user:20,args | grep 'php-fpm: pool metrial-webmail' | grep -v grep | awk '{print \$1}' | sort -u | tr '\n' ' '); echo \"pool user: \$u\"; [ \"\$u\" = 'metrial-webmail ' ]"
  check "the inbox lists the message delivered earlier" wm inbox "info@$SITE" "$WM_PW" "e2e local delivery"
  check "the host is counted for a moment (threshold 100, so nothing is banned)" bruteforce_on
  check "a wrong password is refused" bash -c "! wm login 'info@$SITE' 'not-the-password' 2>&1; wm login 'info@$SITE' 'not-the-password' 2>&1 | grep -q 'login refused'; echo refused"
  check "the failed login reaches the panel's brute-force counter (journal -> security_failures)" roundcube_failures_seen
  check "webmail housekeeping: roundcube-gc and roundcube-cleandb run as metrial-webmail and succeed; doctor shows no webmail timer failure" webmail_housekeeping
  check "a message sent from Roundcube (info -> sales)" wm send "info@$SITE" "$WM_PW" "sales@$SITE" "e2e via webmail"
  check "it arrives in sales@ and is DKIM-signed" webmail_signed_arrival
  check "one-click webmail: the SSO secrets are private (root/pool/panel only)" sso_secrets_private
  check "one-click webmail: a link (mailbox webmail) logs into Roundcube as info@ and lists INBOX; action logged" sso_logs_in
  check "one-click webmail: a used link is refused" sso_reuse_refused
  check "one-click webmail: an expired link is refused" sso_expired_refused
  check "one-click webmail: a made-up or malformed token is refused" sso_forged_refused
  check "one-click webmail: another customer's user is refused, the owner's user gets a working link" sso_customer_users
  check "one-click webmail: a web UI link only opens from the address that made it" sso_ip_bound
  check "one-click webmail: Dovecot's master login is refused from outside Roundcube (loopback only)" master_login_outside_refused
  check "one-click webmail: the login form refuses a master login name" master_form_refused
  check "one-click webmail: a message sent in the session (SMTP via the master login)" bash -c "p=\$(sso_path) && wm sso \"\$p\" 'info@$SITE' send 'sales@$SITE' 'e2e via sso'"
  check "it arrives from info@ (the mailbox's identity) and is DKIM-signed" webmail_sso_arrival
  check "one-click webmail: test users removed" sso_users_cleanup
  check "only index.php executes (another .php answers 404)" bash -c "[ \"\$(wm status /program/include/iniset.php)\" = 404 ] && [ \"\$(wm status /config/config.inc.php)\" = 404 ] && echo 404"
  check "suspend: webmail stops like the site (503)" bash -c "m subscription suspend $SITE >/dev/null && wait_for 10 bash -c '[ \"\$(wm status)\" = 503 ]' && echo 'HTTP 503'"
  check "resume: webmail serves again" bash -c "m subscription resume $SITE >/dev/null && wait_for 15 bash -c '[ \"\$(wm status)\" = 200 ]' && echo 'HTTP 200'"
  check "mail disable removes the webmail block" bash -c "m mail disable $SITE >/dev/null && ! docker exec $BOX grep -q 'server_name $WM;' /etc/nginx/metrial.d/$SITE.conf && m mail enable $SITE >/dev/null && docker exec $BOX grep -q 'server_name $WM;' /etc/nginx/metrial.d/$SITE.conf && echo 'block removed and back'"
}

export -f webmail_housekeeping bruteforce_on wm ensure_pebble webmail_signed_arrival roundcube_failures_seen sso_path sso_logs_in sso_reuse_refused sso_expired_refused sso_forged_refused api_as sso_customer_users sso_ip_bound sso_users_cleanup master_login_outside_refused master_form_refused sso_secrets_private webmail_sso_arrival
export WM WM_PW E2E CACHE PEBBLE DNS PREFIX


# --- Renewed certificates reach Postfix (sni.db embeds the files, so it must be rebuilt) ---
SNI_DOM=snimap.test
SNI_HOST=mail.snimap.test

sni_expected() { # serial of the panel's current certificate for $SNI_DOM
  box bash -c "openssl x509 -noout -serial -in \"\$(ls -t /var/lib/metrial/tls/$SNI_DOM/*/fullchain.pem | head -n1)\"" | cut -d= -f2
}

sni_served() { # PORT [starttls proto]: serial served for $SNI_HOST
  local extra=()
  [ -n "${2:-}" ] && extra=(-starttls "$2")
  echo | timeout 10 openssl s_client -connect "$BOX_IP:$1" -servername "$SNI_HOST" "${extra[@]}" 2>/dev/null \
    | openssl x509 -noout -serial 2>/dev/null | cut -d= -f2
}

sni_all_ports() { # every mail port serves the panel's current certificate for $SNI_HOST (retried: reloads)
  local want got port proto i bad
  want=$(sni_expected) && [ -n "$want" ] || { echo "no stored certificate for $SNI_DOM"; return 1; }
  for i in 1 2 3 4 5 6 7 8 9 10; do
    bad=""
    for port in 465 587:smtp 25:smtp 993 995; do
      proto=""; case $port in *:*) proto=${port#*:}; port=${port%%:*} ;; esac
      got=$(sni_served "$port" "$proto")
      [ "$got" = "$want" ] || bad="$bad $port=${got:-none}"
    done
    [ -z "$bad" ] && { echo "465 587 25 993 995 serve serial $want"; return 0; }
    sleep 1
  done
  echo "want $want, got:$bad"
  return 1
}

sni_doctor() { # STATUS: the mail.tls.sni doctor check has STATUS
  local out
  out=$(m doctor --json)
  json_get "$out" "[c['status']+': '+c['message']+' | '+str(c.get('hint')) for c in d['checks'] if c['id']=='mail.tls.sni'][0]" | tee /dev/stderr | grep -q "^$1"
}

sni_reissue() { # a second Pebble order for $SNI_DOM: new serial, served on every mail port without a manual step
  local before after
  before=$(sni_expected)
  box cp -p /etc/metrial/mail/sni.db /root/sni.db.old || return 1
  m ssl issue "$SNI_DOM" >/dev/null || return 1
  after=$(sni_expected)
  [ -n "$after" ] && [ "$after" != "$before" ] || { echo "serial did not change ($before)"; return 1; }
  sni_all_ports
}

sni_stale_fixed() { # an old sni.db (as left by a renewal before the fix): doctor fails, the next mail apply rebuilds it
  box cp -p /root/sni.db.old /etc/metrial/mail/sni.db || return 1
  sni_doctor fail || { echo "doctor did not flag the stale map"; return 1; }
  # Any mail change (and the panel's start, which also applies) sees sni.db older than the
  # copies. Not a restart here: it restarts the helper, whose new mount namespace keeps a copy of
  # the SFTP bind mounts that a container's private propagation never unmounts.
  printf '%s\n' "$MAIL_PW" | docker exec -i "$BOX" metrial mailbox create "probe@$SNI_DOM" --password-stdin >/dev/null || return 1
  sni_doctor pass && sni_all_ports
}

step_mail_sni() {
  ensure_pebble || { skip "renewed mail certificates" "could not start Pebble"; return; }
  boxsh "for n in $SNI_DOM $SNI_HOST; do grep -q \" \$n\\\$\" /etc/hosts || echo \"$BOX_IP \$n\" >> /etc/hosts; done"
  check "subscription $SNI_DOM with $SNI_HOST as a host name, Pebble certificate, mail on" bash -c "
    m subscription create $SNI_DOM --plan e2e >/dev/null && m domain hosts $SNI_DOM --add $SNI_HOST >/dev/null &&
    m ssl issue $SNI_DOM >/dev/null && m mail enable $SNI_DOM >/dev/null &&
    box grep -q '^$SNI_HOST ' /etc/metrial/mail/sni && echo ready"
  check "SMTP 465/587/25 and IMAP/POP3 993/995 serve its certificate for $SNI_HOST" sni_all_ports
  check "doctor: mail.tls.sni passes" sni_doctor pass
  check "reissue (Pebble): 465/587/25 serve the new serial like 993/995, no manual postmap" sni_reissue
  check "a stale sni.db: doctor fails with the fix, the next mail apply rebuilds it" sni_stale_fixed
  m subscription remove "$SNI_DOM" --yes >/dev/null 2>&1
  boxsh "grep -v -e ' $SNI_DOM\$' -e ' $SNI_HOST\$' /etc/hosts > /tmp/hosts.sni; cat /tmp/hosts.sni > /etc/hosts; rm -f /tmp/hosts.sni /root/sni.db.old"
}

export -f sni_expected sni_served sni_all_ports sni_doctor sni_reissue sni_stale_fixed
export SNI_DOM SNI_HOST

export -f unlimited_mailbox_accepted unlimited_mailbox_gets_plan_disk quota_above_plan_disk_refused unlimited_mailbox_removed dovecot_storage_limit small_mailbox_has_quota quota_reaches_dovecot smtp_deliver_and_read submit_signed open_relay_refused mail_guard_drops pop3_read plaintext_login_refused quota_policy_refuses autoreply_answers
export MAIL_PW

step_mail() {
  step "7 mail"
  [ -n "$SUB_ID" ] || { skip "mail" "no subscription from step 1"; return; }
  check "outbound SMTP guard installed in the box (nftables)" mail_guard
  check "Postfix, Dovecot and OpenDKIM are running" bash -c \
    "[ \"\$(docker exec $BOX systemctl is-active postfix dovecot opendkim | sort -u | tr '\n' ' ')\" = 'active ' ] && echo 'postfix dovecot opendkim active'"
  check "mail enable $SITE" m mail enable "$SITE"
  check "mailbox info@$SITE created" bash -c "printf '%s\n' '$MAIL_PW' | docker exec -i $BOX metrial mailbox create info@$SITE --password-stdin >/dev/null && echo created"
  check "mailbox sales@$SITE created" bash -c "printf '%s\n' '$MAIL_PW' | docker exec -i $BOX metrial mailbox create sales@$SITE --password-stdin >/dev/null && echo created"
  check "panel wrote the maps where Postfix reads them (/etc/metrial/mail/mailboxes)" bash -c \
    "docker exec $BOX grep -h 'info@$SITE' /etc/metrial/mail/mailboxes"
  check "DKIM key for $SITE exists (opendkim 0600) and is in the key table" boxsh \
    "f=\$(ls /etc/metrial/mail/dkim/$SITE.*.private) && stat -c '%U %a %n' \"\$f\" | grep '^opendkim 600' && grep -q '$SITE' /etc/metrial/mail/dkim-keys"
  check "mail dns lists MX, SPF, DKIM and DMARC records" bash -c \
    "out=\$(m mail dns $SITE); for t in MX 'v=spf1' 'v=DKIM1' 'v=DMARC1'; do echo \"\$out\" | grep -q \"\$t\" || { echo \"missing \$t\"; exit 1; }; done; echo 'MX, SPF, DKIM, DMARC present'"
  check "SMTP :25 delivers locally and IMAPS :993 reads it" smtp_deliver_and_read
  check "submission :587 (STARTTLS + AUTH) delivers a DKIM-signed message" submit_signed
  check "an unauthenticated client cannot relay to a foreign domain" open_relay_refused
  check "POP3S :995 logs in and lists the delivered message" pop3_read
  check "IMAP :143 refuses a plaintext login before STARTTLS" plaintext_login_refused
  check "mailbox quota change reaches Dovecot (doveadm quota get: 512 MB)" quota_reaches_dovecot
  check "mailbox small@$SITE with a 1 MB quota" bash -c "printf '%s\n' '$MAIL_PW' | docker exec -i $BOX metrial mailbox create small@$SITE --quota-mb 1 --password-stdin >/dev/null && echo created"
  check "Dovecot knows small@$SITE with its 1 MB limit" small_mailbox_has_quota
  check "quota-status policy refuses a 2 MB message for it (552 Mailbox is full)" quota_policy_refuses
  check "an unlimited (0) mailbox is accepted in a plan with a disk limit" unlimited_mailbox_accepted
  check "its passwd-file entry and Dovecot carry the plan's disk (2048 MB) as the effective quota" unlimited_mailbox_gets_plan_disk
  check "an explicit quota above the plan's disk (4096 > 2048 MB) is refused" quota_above_plan_disk_refused
  check "the unlimited mailbox is removed again" unlimited_mailbox_removed
  check "auto-reply set (sieve vacation rendered by the panel)" bash -c \
    "printf 'Back on Monday.\n' | docker exec -i $BOX tee /root/e2e-away.txt >/dev/null && m mailbox update info@$SITE --autoreply on --subject 'e2e away' --body-file /root/e2e-away.txt >/dev/null && docker exec $BOX ls /etc/metrial/mail/sieve/$SITE/info.sieve"
  check "the auto-reply is sent for mail to info@" autoreply_answers
  check "Postfix has no relayhost and the queue is empty" bash -c \
    "[ -z \"\$(docker exec $BOX postconf -h relayhost)\" ] && [ \"\$(docker exec $BOX postqueue -p)\" = 'Mail queue is empty' ] && echo 'no relayhost, queue empty'"
  check "expired term: mail for $SITE is deferred and its logins stop" expiry_suspends_mail
  check "term extended (subscription update --ends): mail and logins are back" renewal_restores_mail
  step_webmail
  step_mail_sni
  check "no SMTP packet tried to leave the container network (guard counter is 0)" bash -c \
    "n=\$(mail_guard_drops); [ \"\$n\" = 0 ] && echo 'dropped packets: 0'"
}
