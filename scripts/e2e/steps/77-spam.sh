# Step 7c: spam filtering (rspamd from mail-setup.sh, docs/mail.md#spam-filtering): GTUBE is rejected
# or filed into Junk depending on the recipient's settings, clean mail reaches the inbox, an allowlisted
# sender gets through, a denied one goes to Junk, moving mail into/out of Junk trains rspamd, outgoing
# mail stays DKIM-signed (and verifies), the counters, doctor and Roundcube's Junk folder.
# Needs the site group (subscription for $SITE); turns mail on for it when the mail group did not run.

SPAM_PW="Sp-e2e-$(head -c 6 /dev/urandom | od -An -tx1 | tr -d ' \n')"
EICAR='X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*'
GTUBE='XJS*C4JDBQADN1.NSBN3*2IDNEN*GTUBE-STANDARD-ANTI-UBE-TEST-EMAIL*C.34X'
CLEAN_TEXT="Hello team, the quarterly report is attached to the shared drive. Please review the budget figures before our meeting on Thursday afternoon and send your comments to the finance group by Wednesday evening. Thanks a lot, Maria"

# spam_send FROM TO SUBJECT BODY: delivers on :25 from inside the box; prints "accepted" or "rejected <code>".
spam_send() {
  docker exec -i -e FROM="$1" -e TO="$2" -e SUBJ="$3" -e BODY="$4" "$BOX" python3 - <<'PY'
import os, smtplib, sys
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
m = EmailMessage()
m["From"] = os.environ["FROM"]; m["To"] = os.environ["TO"]; m["Subject"] = os.environ["SUBJ"]
m["Date"] = formatdate(); m["Message-ID"] = make_msgid(domain="sender.e2e.test")
m.set_content(os.environ["BODY"])
s = smtplib.SMTP("127.0.0.1", 25, timeout=60)
try:
    s.send_message(m, to_addrs=os.environ["TO"].split(","))
    print("accepted")
except smtplib.SMTPDataError as e:
    print("rejected %s %s" % (e.smtp_code, e.smtp_error.decode()[:60]))
except smtplib.SMTPRecipientsRefused as e:
    print("refused %r" % e.recipients)
s.quit()
PY
}

# spam_where USER SUBJECT: waits for the message and prints "<folder> X-Spam=<..> score=<..>".
spam_where() {
  docker exec -i -e U="$1" -e PW="$SPAM_PW" -e SUBJ="$2" "$BOX" python3 - <<'PY'
import email, imaplib, os, ssl, sys, time
ctx = ssl._create_unverified_context()
for _ in range(25):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login(os.environ["U"], os.environ["PW"])
    for folder in ("INBOX", "Junk"):
        i.select(folder)
        typ, data = i.search(None, "SUBJECT", '"%s"' % os.environ["SUBJ"])
        if data[0]:
            typ, msg = i.fetch(data[0].split()[-1], "(BODY.PEEK[HEADER])")
            h = email.message_from_bytes(msg[0][1])
            print("%s X-Spam=%s score=%s" % (folder, h.get("X-Spam", "-"), h.get("X-Spam-Score", "-")))
            sys.exit(0)
    i.logout()
sys.exit("message %r not found in INBOX or Junk" % os.environ["SUBJ"])
PY
}

expect_folder() { # USER SUBJECT FOLDER
  local out; out=$(spam_where "$1" "$2") || { echo "$out"; return 1; }
  echo "$out"; [ "${out%% *}" = "$3" ]
}

# spam_move USER SUBJECT FROM TO: IMAP MOVE of the message (what a mail client does).
spam_move() {
  docker exec -i -e U="$1" -e PW="$SPAM_PW" -e SUBJ="$2" -e SRC="$3" -e DST="$4" "$BOX" python3 - <<'PY'
import imaplib, os, ssl, sys
i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ssl._create_unverified_context())
i.login(os.environ["U"], os.environ["PW"]); i.select(os.environ["SRC"])
typ, data = i.uid("SEARCH", None, "SUBJECT", '"%s"' % os.environ["SUBJ"])
if not data[0]:
    sys.exit("not in %s" % os.environ["SRC"])
typ, res = i.uid("MOVE", data[0].split()[-1], os.environ["DST"])
if typ != "OK":
    sys.exit("MOVE failed: %r" % res)
print("moved %s -> %s" % (os.environ["SRC"], os.environ["DST"]))
PY
}

learned() { # spam|ham: rspamd's Bayes count through the panel
  local out; out=$(m mail-spam show --json) || return 1
  json_get "$out" "d['status']['learned_$1'] or 0"
}

learns_after() { # KIND BEFORE: waits until the count grew
  local n
  for n in $(seq 1 20); do
    [ "$(learned "$1")" -gt "$2" ] && { echo "learned $1: $2 -> $(learned "$1")"; return 0; }
    sleep 1
  done
  echo "learned $1 still $(learned "$1") (rspamd log:)"; box grep -i learn /var/log/rspamd/rspamd.log | tail -n 3; return 1
}

outbound_signed_and_verifies() { # junkbox@ -> keepbox@ over :587; the copy carries a DKIM signature that verifies
  docker exec -i -e PW="$SPAM_PW" -e SITE="$SITE" "$BOX" python3 - <<'PY'
import email, imaplib, os, smtplib, ssl, subprocess, sys, time, glob, base64
import dkim
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
site, pw = os.environ["SITE"], os.environ["PW"]
ctx = ssl._create_unverified_context()
m = EmailMessage()
m["From"] = "junkbox@" + site; m["To"] = "keepbox@" + site; m["Subject"] = "e2e spam outbound"
m["Date"] = formatdate(); m["Message-ID"] = make_msgid(domain=site)
m.set_content("outgoing mail stays signed")
s = smtplib.SMTP("127.0.0.1", 587, timeout=30); s.starttls(context=ctx)
s.login("junkbox@" + site, pw); s.send_message(m); s.quit()
raw = None
for _ in range(25):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("keepbox@" + site, pw); i.select("INBOX")
    typ, data = i.search(None, "SUBJECT", '"e2e spam outbound"')
    if data[0]:
        raw = i.fetch(data[0].split()[-1], "(RFC822)")[1][0][1]
        break
if raw is None:
    sys.exit("outbound message not delivered")
h = email.message_from_bytes(raw)
if h.get("X-Spam-Score") or h.get("X-Metrial-Spam-Level"):
    sys.exit("spam headers were added to an authenticated submission")
# The public key from the private one, served to the verifier as the DNS record would be.
key = glob.glob("/etc/metrial/mail/dkim/%s.*.private" % site)[0]
der = subprocess.run(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"], capture_output=True, check=True).stdout
record = b"v=DKIM1; k=rsa; p=" + base64.b64encode(der)
if not dkim.verify(raw, dnsfunc=lambda name, timeout=5: record):
    sys.exit("DKIM signature does not verify")
print("DKIM-Signature verifies (%s)" % " ".join(h["DKIM-Signature"].split())[:50])
PY
}

# spam_attach FROM TO SUBJECT FILENAME CONTENT: a message with one attachment on :25.
spam_attach() {
  docker exec -i -e FROM="$1" -e TO="$2" -e SUBJ="$3" -e FN="$4" -e CONTENT="$5" "$BOX" python3 - <<'PY'
import os, smtplib
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
m = EmailMessage()
m["From"] = os.environ["FROM"]; m["To"] = os.environ["TO"]; m["Subject"] = os.environ["SUBJ"]
m["Date"] = formatdate(); m["Message-ID"] = make_msgid(domain="sender.e2e.test")
m.set_content("please see the attached file")
m.add_attachment(os.environ["CONTENT"].encode(), maintype="application", subtype="octet-stream", filename=os.environ["FN"])
s = smtplib.SMTP("127.0.0.1", 25, timeout=60)
try:
    s.send_message(m); print("accepted")
except smtplib.SMTPDataError as e:
    print("rejected %s %s" % (e.smtp_code, e.smtp_error.decode()[:70]))
s.quit()
PY
}

outbound_rate_limited() { # a logged-in mailbox sending a burst is held back with 4xx (a stolen password)
  docker exec -i -e PW="$SPAM_PW" -e SITE="$SITE" "$BOX" python3 - <<'PY'
import os, smtplib, ssl
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
site, pw = os.environ["SITE"], os.environ["PW"]
s = smtplib.SMTP("127.0.0.1", 587, timeout=30); s.starttls(context=ssl._create_unverified_context())
s.login("junkbox@" + site, pw)
for n in range(1, 131):
    m = EmailMessage()
    m["From"] = "junkbox@" + site; m["To"] = "keepbox@" + site; m["Subject"] = "e2e burst %d" % n
    m["Date"] = formatdate(); m["Message-ID"] = make_msgid(domain=site)
    m.set_content("burst message %d" % n)
    try:
        s.send_message(m)
    except smtplib.SMTPDataError as e:
        if 400 <= e.smtp_code < 500:
            print("message %d held back: %s %s" % (n, e.smtp_code, e.smtp_error.decode()[:50])); raise SystemExit(0)
        raise SystemExit("message %d refused: %s" % (n, e))
raise SystemExit("130 messages went out without a limit")
PY
}

dnsbl_answers() { # Spamhaus ZEN's test point through the local unbound (public resolvers get no answer)
  docker exec -i "$BOX" python3 - <<'PY'
import random, socket, struct, sys
name = "2.0.0.127.zen.spamhaus.org"
pkt = struct.pack(">HHHHHH", random.randint(0, 65535), 0x0100, 1, 0, 0, 0)
pkt += b"".join(bytes([len(p)]) + p.encode() for p in name.split(".")) + b"\0" + struct.pack(">HH", 1, 1)
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(10)
s.sendto(pkt, ("127.0.0.1", 5335)); d = s.recv(512)
if d[3] & 15 or not struct.unpack(">H", d[6:8])[0]:
    sys.exit("no answer for %s (rcode %d)" % (name, d[3] & 15))
print("%s -> 127.0.0.%d (listed)" % (name, d[-1]))
PY
}

counters_seen() { # the rule's counters (written every 10 s) reach the panel
  local out n
  for n in $(seq 1 25); do
    out=$(m mail-spam show --json) || return 1
    if json_get "$out" "1 if d['status']['day']['inbound']['reject'] >= 1 and d['status']['day']['inbound']['junk'] >= 1 and d['status']['day']['domains'].get('$SITE', {}).get('scanned', 0) >= 4 else exit(1)" >/dev/null 2>&1; then
      json_get "$out" "'24 h: %(scanned)s scanned, %(junk)s junked, %(reject)s rejected' % d['status']['day']['inbound']"
      return 0
    fi
    sleep 1
  done
  json_get "$out" "d['status']"; return 1
}

rspamd_memory() { # informational: memory of rspamd's processes (PSS, shared pages split) and unbound
  box bash -c 'sum() { local t=0 p; for p in $(pgrep -f "$1"); do t=$((t + $(awk "/^Pss:/ {print \$2}" /proc/$p/smaps_rollup 2>/dev/null || echo 0))); done; echo $((t / 1024)); }
    echo "rspamd $(pgrep -c -f "^rspamd:") processes, PSS $(sum "^rspamd:") MB; unbound PSS $(sum "^/usr/sbin/unbound") MB"'
}

sieve_learn_clean() { # SINCE: the learning scripts compiled into Dovecot's cache, nothing logged
  local bin=/var/lib/dovecot/metrial-sieve-bin errs
  box stat -c '%U %a' "$bin" | grep -qx 'vmail 700' || { echo "$bin is not vmail 0700"; return 1; }
  box test -s "$bin/learn-spam.svbin" && box test -s "$bin/learn-ham.svbin" || { echo "no compiled scripts in $bin"; box ls -la "$bin"; return 1; }
  if box ls /usr/local/lib/metrial/spam/sieve/ | grep -q svbin; then echo "stale binaries next to the scripts"; return 1; fi
  errs=$(box journalctl -u dovecot --since "@$1" --no-pager | grep -iE 'error|fatal|panic' | grep -iE 'sieve|svbin')
  [ -z "$errs" ] || { echo "$errs"; return 1; }
  echo "compiled into $bin, no sieve errors"
}
export -f dnsbl_answers sieve_learn_clean spam_attach outbound_rate_limited spam_send spam_where expect_folder spam_move learned learns_after outbound_signed_and_verifies counters_seen rspamd_memory
export SPAM_PW GTUBE CLEAN_TEXT EICAR

step_spam() {
  step "7c spam filtering"
  [ -n "$SUB_ID" ] || { skip "spam" "no subscription from step 1"; return; }
  check "rspamd, its Redis, unbound and ClamAV are running" bash -c \
    "[ \"\$(docker exec $BOX systemctl is-active rspamd redis-server@rspamd unbound clamav-daemon | sort -u | tr '\n' ' ')\" = 'active ' ] && echo 'rspamd redis unbound clamd active ($(box rspamd --version 2>/dev/null | head -n1 | awk '{print $NF}'))'"
  check "the package's default Redis stays off, rspamd's Redis has no TCP port" bash -c \
    "! box systemctl is-active --quiet redis-server && ! box ss -ltn | grep -q ':6379 ' && echo 'socket only'"
  check "modules on: neural, phishing feeds, MX check, rate limits, attachment policy, antivirus" bash -c \
    "for f in neural phishing mx_check ratelimit force_actions antivirus redis; do box test -f /etc/rspamd/local.d/\$f.conf || { echo \"no \$f.conf\"; exit 1; }; done; box rspamadm configdump neural 2>/dev/null | grep -q NEURAL_SPAM && echo 'configs present, neural loaded'"
  check "rspamd memory (informational)" rspamd_memory
  check "Postfix scans through rspamd's milter before OpenDKIM" bash -c \
    "box postconf -h smtpd_milters | grep -q '^unix:/var/spool/postfix/rspamd/milter.sock, unix:/var/spool/postfix/opendkim' && echo milters ok"
  check "rspamd listens on no TCP port (milter and controller are sockets)" bash -c \
    "! box ss -ltnp | grep -q rspamd && echo 'no TCP listener'"
  check "DNS blocklists answer through the local unbound (Spamhaus test point)" dnsbl_answers
  check "metrial doctor: mail.spam checks pass" bash -c \
    "out=\$(m doctor --json); json_get \"\$out\" \"' '.join(c['id']+'='+c['status'] for c in d['checks'] if c['id'].startswith('mail.spam'))\" | tee /dev/stderr | grep -q 'mail.spam.rspamd=pass' && ! json_get \"\$out\" \"[c for c in d['checks'] if c['id'].startswith('mail.spam') and c['status']=='fail']\" | grep -q id"
  m mail enable "$SITE" >/dev/null 2>&1 || true
  check "mailboxes junkbox@ (server defaults) and keepbox@ (reject off) created" bash -c \
    "for b in junkbox keepbox; do printf '%s\n' '$SPAM_PW' | docker exec -i $BOX metrial mailbox create \$b@$SITE --quota-mb 100 --password-stdin >/dev/null || exit 1; done; m mail-spam mailbox keepbox@$SITE --reject off | grep -q 'never reject' && echo 'keepbox: never reject'"
  check "the panel rendered rspamd's policy (root:_rspamd 0640) and a Sieve filter per mailbox" bash -c \
    "box stat -c '%U:%G %a' /etc/metrial/mail/spam/policy.json | grep -qx 'root:_rspamd 640' && box grep -q '\"keepbox@$SITE\"' /etc/metrial/mail/spam/policy.json && box grep -q 'fileinto :create \"Junk\"' /etc/metrial/mail/sieve/$SITE/junkbox.sieve && echo 'policy.json and junkbox.sieve'"
  check "GTUBE to junkbox@ (reject from 15) is rejected at SMTP" bash -c \
    "out=\$(spam_send x@spammer.e2e.test junkbox@$SITE 'e2e gtube reject' \"\$GTUBE\"); echo \"\$out\"; [[ \"\$out\" == 'rejected 554'* ]]"
  check "GTUBE to keepbox@ (reject off) is accepted and filed into Junk with X-Spam: Yes" bash -c \
    "spam_send x@spammer.e2e.test keepbox@$SITE 'e2e gtube junk' \"\$GTUBE\" | grep -qx accepted && expect_folder keepbox@$SITE 'e2e gtube junk' Junk | grep 'X-Spam=Yes'"
  check "GTUBE to both: accepted (not every recipient rejects), Junk for keepbox@" bash -c \
    "spam_send x@spammer.e2e.test junkbox@$SITE,keepbox@$SITE 'e2e gtube both' \"\$GTUBE\" | grep -qx accepted && expect_folder keepbox@$SITE 'e2e gtube both' Junk"
  check "server setting reject off: GTUBE to junkbox@ goes to Junk instead" bash -c \
    "m mail-spam set --reject off >/dev/null && spam_send x@spammer.e2e.test junkbox@$SITE 'e2e gtube server' \"\$GTUBE\" | grep -qx accepted && expect_folder junkbox@$SITE 'e2e gtube server' Junk; rc=\$?; m mail-spam set --reject on >/dev/null; exit \$rc"
  check "clean mail reaches junkbox@'s INBOX unmarked" bash -c \
    "spam_send maria@partner.e2e.test junkbox@$SITE 'e2e clean mail' \"\$CLEAN_TEXT\" | grep -qx accepted && expect_folder junkbox@$SITE 'e2e clean mail' INBOX | grep 'X-Spam=-'"
  check "domain allowlist (friend.e2e.test): GTUBE from it reaches junkbox@'s INBOX" bash -c \
    "m mail-spam domain $SITE --allow friend.e2e.test >/dev/null && spam_send bob@friend.e2e.test junkbox@$SITE 'e2e allowed sender' \"\$GTUBE\" | grep -qx accepted && expect_folder junkbox@$SITE 'e2e allowed sender' INBOX"
  check "mailbox denylist: clean mail from bad@evil.e2e.test goes to keepbox@'s Junk" bash -c \
    "m mail-spam mailbox keepbox@$SITE --deny bad@evil.e2e.test >/dev/null && spam_send bad@evil.e2e.test keepbox@$SITE 'e2e denied sender' \"\$CLEAN_TEXT\" | grep -qx accepted && expect_folder keepbox@$SITE 'e2e denied sender' Junk"
  check "a denied sender is rejected where spam is rejected (junkbox@)" bash -c \
    "m mail-spam mailbox junkbox@$SITE --deny bad@evil.e2e.test >/dev/null && out=\$(spam_send bad@evil.e2e.test junkbox@$SITE 'e2e denied reject' \"\$CLEAN_TEXT\"); echo \"\$out\"; [[ \"\$out\" == 'rejected 554'* ]]"
  local before
  local sieve_since
  sieve_since=$(box date +%s)
  before=$(learned spam 2>/dev/null || echo 0)
  check "moving the clean mail into Junk trains rspamd as spam (IMAPSieve -> rspamc)" bash -c \
    "spam_move junkbox@$SITE 'e2e clean mail' INBOX Junk && learns_after spam $before"
  before=$(learned ham 2>/dev/null || echo 0)
  check "moving it back out of Junk trains it as ham" bash -c \
    "spam_move junkbox@$SITE 'e2e clean mail' Junk INBOX && learns_after ham $before"
  check "learning scripts compiled by Dovecot into its vmail-only cache, no sieve errors logged" sieve_learn_clean "$sieve_since"
  check "python3-dkim for the signature check" bash -c "box bash -c 'python3 -c \"import dkim\" 2>/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -qq python3-dkim >/dev/null' && echo dkimpy"
  check "outgoing mail (submission) is still DKIM-signed, verifies, and gets no spam headers" outbound_signed_and_verifies
  check "greylisting is on by default (rendered for rspamd)" bash -c \
    "m mail-spam show | grep -q 'greylisting *on' && box grep -q 'enabled = true;' /etc/metrial/mail/spam/greylist.conf && echo on"
  check "an executable attachment (.exe) is rejected" bash -c \
    "out=\$(spam_attach x@sender.e2e.test keepbox@$SITE 'e2e exe' invoice.exe 'MZ fake'); echo \"\$out\"; [[ \"\$out\" == 'rejected 554'* ]]"
  check "a script inside a zip is rejected too" bash -c \
    "zip=\$(docker exec $BOX python3 -c 'import io,zipfile,base64;b=io.BytesIO();z=zipfile.ZipFile(b,\"w\");z.writestr(\"run.js\",\"x\");z.close();print(base64.b64encode(b.getvalue()).decode())'); out=\$(docker exec -i -e Z=\"\$zip\" $BOX python3 -c '
import os,base64,smtplib
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
m=EmailMessage(); m[\"From\"]=\"x@sender.e2e.test\"; m[\"To\"]=\"keepbox@$SITE\"; m[\"Subject\"]=\"e2e zip\"; m[\"Date\"]=formatdate(); m[\"Message-ID\"]=make_msgid()
m.set_content(\"see attached\"); m.add_attachment(base64.b64decode(os.environ[\"Z\"]),maintype=\"application\",subtype=\"zip\",filename=\"docs.zip\")
s=smtplib.SMTP(\"127.0.0.1\",25)
try: s.send_message(m); print(\"accepted\")
except smtplib.SMTPDataError as e: print(\"rejected\",e.smtp_code)
'); echo \"\$out\"; [[ \"\$out\" == 'rejected 554'* ]]"
  if box test -f /etc/rspamd/local.d/antivirus.conf; then
    check "ClamAV: the EICAR test file is rejected (even for a mailbox that never rejects spam)" bash -c \
      "wait_for 120 box test -S /run/clamav/clamd.ctl; out=\$(spam_attach x@sender.e2e.test keepbox@$SITE 'e2e eicar' eicar.txt \"\$EICAR\"); echo \"\$out\"; [[ \"\$out\" == 'rejected 554'* ]]"
  else
    skip "ClamAV rejects EICAR" "antivirus not installed (less than 4 GB available)"
  fi
  check "a logged-in mailbox sending a burst is held back (rate limit, 4xx)" outbound_rate_limited
  check "counters: scanned, junked and rejected in the last 24 h" counters_seen
  check "mail-spam list shows the domain's own settings and counters" bash -c \
    "m mail-spam list $SITE | grep -E '^$SITE .*allow=friend.e2e.test' && m mail-spam list $SITE | grep -q 'keepbox@$SITE'"
  check "the action log has mail_spam.server, .domain and .mailbox entries" bash -c \
    "out=\$(m action list --json); for a in mail_spam.server mail_spam.domain mail_spam.mailbox; do echo \"\$out\" | grep -q \"\\\"\$a\\\"\" || { echo \"missing \$a\"; exit 1; }; done; echo 'three actions logged'"
  if type wm >/dev/null 2>&1 && box test -S /run/php/metrial-webmail.sock && [ -n "${PEBBLE_DIR:-}" ]; then
    check "Roundcube shows keepbox@'s Junk folder with the junked message" bash -c "wm junk keepbox@$SITE '$SPAM_PW' 'e2e gtube junk'"
  else
    skip "Roundcube shows the Junk folder" "webmail not set up in this run (mail group)"
  fi
  check "cleanup: spam settings back to defaults, test mailboxes removed" bash -c \
    "m mail-spam domain $SITE --allow none >/dev/null && for b in junkbox keepbox; do m mailbox remove \$b@$SITE --yes >/dev/null || exit 1; done; echo cleaned"
}
