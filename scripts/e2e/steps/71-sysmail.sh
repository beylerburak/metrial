# Step 7b: the server's own mail (docs/mail.md › Server mail), after the mail group: mail for the
# host name is delivered here (root/postmaster to the admin, no "loops back to myself"), PHP
# mail() leaves with the site's domain as envelope sender and a valid DKIM signature, mail
# without a domain key is signed with the host name's key, local users cannot send as foreign
# domains, and the outbound rate limit covers local mail.

SYS_HOST=panel.e2e.test

# sys_read SUBJECT: the newest message with SUBJECT in sales@site.test, its Return-Path and the
# DKIM verdict (dkimpy, keys from the panel instead of DNS: $SYS_KEYS is {"name": "TXT"}).
sys_read() {
  : "${SYS_KEYS:={\}}"
  docker exec -i -e MAILPW="$MAIL_PW" -e SUBJ="$1" -e KEYS="$SYS_KEYS" "$BOX" python3 - <<'PY'
import email, imaplib, json, os, ssl, sys, time
import dkim
keys = json.loads(os.environ["KEYS"])
def dns(name, timeout=5):
    n = name.decode().rstrip(".") if isinstance(name, bytes) else name.rstrip(".")
    return keys.get(n, "").encode()
ctx = ssl._create_unverified_context()
for _ in range(30):
    time.sleep(1)
    i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ctx)
    i.login("sales@site.test", os.environ["MAILPW"])
    found = None
    for folder in ("INBOX", "Junk"):
        if i.select(folder)[0] != "OK":
            continue
        typ, data = i.search(None, "SUBJECT", '"%s"' % os.environ["SUBJ"])
        if data[0]:
            found = folder
            break
    if found:
        if found != "INBOX":
            print("filed into %s" % found, file=sys.stderr)
        raw = i.fetch(data[0].split()[-1], "(RFC822)")[1][0][1]
        m = email.message_from_bytes(raw)
        sig = m.get("DKIM-Signature", "")
        d = dict(p.strip().split("=", 1) for p in " ".join(sig.split()).split(";") if "=" in p)
        ok = bool(sig) and dkim.verify(raw, dnsfunc=dns)
        print("return-path=%s d=%s dkim=%s spam-headers=%s" % (m.get("Return-Path", "").strip("<> "), d.get("d", "-"), "pass" if ok else "fail", "yes" if m.get("X-Spam-Score") else "no"))
        sys.exit(0)
    i.logout()
sys.exit("message %r not found in sales@site.test" % os.environ["SUBJ"])
PY
}

sys_keys() { # the DKIM TXT values of site.test and of the host name, as JSON for sys_read
  local dns server
  dns=$(m mail dns "$SITE" --json) && server=$(m mail server --json) || return 1
  SYS_KEYS=$(python3 -c '
import json, sys
recs = json.loads(sys.argv[1])["records"] + json.loads(sys.argv[2])["records"]
recs = [r.get("record", r) if "record" in r else r for r in recs]
print(json.dumps({r["name"]: r["value"] for r in recs if r["purpose"] == "dkim"}))' "$dns" "$server") || return 1
  export SYS_KEYS
  echo "$SYS_KEYS" | python3 -c 'import json,sys; print(", ".join(sorted(json.load(sys.stdin))))'
}

sys_server_view() { # metrial mail server: host name, the first admin as default, SPF and DKIM records
  local out; out=$(m mail server --json) || return 1
  json_get "$out" "'%s %s %s %s' % (d['hostname'], d['admin_email'], d['admin_email_source'], ','.join(r['purpose'] for r in d['records']))" \
    | grep -qx "$SYS_HOST admin@e2e.test first_admin spf,dkim" && echo "$SYS_HOST, root -> admin@e2e.test (first admin), SPF + DKIM listed"
}

sys_postfix_files() { # local delivery of the host name, the aliases, the host key last in the signing table
  boxsh "set -e
grep -qx '$SYS_HOST OK' /etc/metrial/mail/local_domains
grep -qx 'root: admin@e2e.test' /etc/metrial/mail/system-aliases
postconf -h mydestination | grep -q local_domains
tail -n1 /etc/metrial/mail/dkim-signing | grep -q '^\* h[0-9]*\._domainkey\.$SYS_HOST\$'
ls /etc/metrial/mail/dkim/$SYS_HOST.h*.private >/dev/null
grep -q '^$SUB_USER .*@$SITE' /etc/metrial/mail/local_senders
echo 'local_domains, system-aliases, host key last in dkim-signing, local_senders for $SUB_USER'"
}

sys_root_delivered() { # root@<host> (as cron writes it) reaches the admin address (sales@site.test here)
  boxsh "printf 'Subject: e2e root mail\n\ncron output\n' | /usr/sbin/sendmail -i root@$SYS_HOST" || return 1
  sys_read "e2e root mail" | tee /dev/stderr | grep -q "spam-headers=no"
}

sys_postmaster_smtp() { # postmaster@<host> over SMTP is accepted (RFC 5321) and delivered to the admin
  docker exec -i "$BOX" python3 - <<PY || return 1
import smtplib
s = smtplib.SMTP("127.0.0.1", 25, timeout=15)
from email.message import EmailMessage
from email.utils import formatdate, make_msgid
m = EmailMessage()
m["From"] = "someone@elsewhere.test"; m["To"] = "postmaster@$SYS_HOST"; m["Subject"] = "e2e postmaster"
m["Date"] = formatdate(); m["Message-ID"] = make_msgid(domain="elsewhere.test")
m.set_content("Hello postmaster, a question about a message from your server.")
s.send_message(m)
s.quit()
PY
  sys_read "e2e postmaster"
}

sys_unknown_refused() { # an unknown name at the host is refused at RCPT (no local spool, no backscatter)
  docker exec -i "$BOX" python3 - <<PY
import smtplib, sys
s = smtplib.SMTP("127.0.0.1", 25, timeout=15)
s.ehlo("e2e.test"); s.mail("someone@elsewhere.test")
code, msg = s.rcpt("nosuchuser@$SYS_HOST")
s.quit()
print(code, msg.decode()[:80])
sys.exit(0 if code >= 500 else 1)
PY
}

sys_no_loop() { # nothing in the mail log says the host name loops back
  ! box journalctl --since '-60 min' --no-pager 2>/dev/null | grep -q 'loops back to myself' \
    && echo "no 'loops back to myself'"
}

sys_php_mail() { # mail() from the site's PHP-FPM pool: Return-Path noreply@site.test, DKIM d=site.test valid
  boxsh "cat > /var/www/vhosts/$SITE/httpdocs/e2e-mail.php <<'PHP'
<?php echo mail('sales@site.test', 'e2e php mail', 'sent by mail()', 'From: WordPress <wordpress@site.test>') ? 'sent' : 'failed';
PHP
chown $SUB_USER: /var/www/vhosts/$SITE/httpdocs/e2e-mail.php" || return 1
  # -L: the tls step (when it ran before) makes the site HTTPS-only.
  local out; out=$(curl -sSkL --max-time 15 --resolve "$SITE:80:$BOX_IP" --resolve "$SITE:443:$BOX_IP" "http://$SITE/e2e-mail.php") || return 1
  [ "$out" = sent ] || { echo "mail() answered: $out"; return 1; }
  sys_read "e2e php mail" | tee /dev/stderr | grep -qx "return-path=noreply@$SITE d=$SITE dkim=pass spam-headers=no"
}

sys_pool_sender() { # the pool carries the sender; php show reports it
  boxsh "grep -h 'sendmail_path' /etc/php/*/fpm/pool.d/metrial-$SITE.conf" | grep -q -- "-f noreply@$SITE" || return 1
  m php show "$SITE" | grep -q "noreply@$SITE (auto)" && echo "sendmail_path -f noreply@$SITE, php show: noreply@$SITE (auto)"
}

sys_host_key_signs() { # a local user's mail without a domain key: Return-Path <user>@<host>, DKIM d=<host> valid
  as_user "$SUB_USER" "printf 'From: app@nokey.test\nTo: sales@site.test\nSubject: e2e host key\n\nbody\n' | /usr/sbin/sendmail -t -i" || return 1
  sys_read "e2e host key" | tee /dev/stderr | grep -qx "return-path=$SUB_USER@$SYS_HOST d=$SYS_HOST dkim=pass spam-headers=no"
}

sys_foreign_sender_refused() { # sendmail -f with another domain is refused for the customer's user
  local out
  out=$(as_user "$SUB_USER" "printf 'Subject: x\n\nx\n' | /usr/sbin/sendmail -i -f ceo@victim.test sales@site.test" 2>&1) && {
    echo "accepted: $out"; return 1; }
  echo "$out" | tail -n1
}

# SMTP from the site's Linux user on this machine (no login), with the given From header: the reply
# to DATA (the sender guard answers there).
sys_smtp_as_site() { # header-from
  as_user "$SUB_USER" "python3 - <<'PY'
import smtplib, sys
s = smtplib.SMTP('127.0.0.1', 25, timeout=60)
s.ehlo('site.local')
try:
    s.sendmail('noreply@$SITE', ['sales@$SITE'], 'From: $1\\r\\nTo: sales@$SITE\\r\\nSubject: e2e sender guard\\r\\n\\r\\nhello\\r\\n')
    print('250 accepted')
except smtplib.SMTPDataError as e:
    print(e.smtp_code, e.smtp_error.decode(errors='replace'))
s.quit()
PY"
}

sys_sender_guard() { # another account's domain is refused in From; the site's own is not
  local out
  m subscription create guard-other.test --plan e2e --json >/dev/null 2>&1 || { echo "cannot create guard-other.test"; return 1; }
  sleep 2
  out=$(sys_smtp_as_site "ceo@guard-other.test")
  echo "$out" | grep -q '^5.. .*another account' || { echo "not refused: $out"; m subscription remove guard-other.test --yes >/dev/null 2>&1; return 1; }
  echo "other account: $out"
  out=$(sys_smtp_as_site "wordpress@$SITE")
  m subscription remove guard-other.test --yes >/dev/null 2>&1
  echo "$out" | grep -q '^250' || { echo "own domain refused: $out"; return 1; }
  echo "own domain: $out"
}

sys_rate_limit() { # local mail has its own bucket: with burst 2 a later message from the site is held back
  local conf=/etc/rspamd/local.d/ratelimit.conf i rc=0 log
  boxsh "cp $conf /root/e2e-ratelimit.conf
sed -i '/local_sender = {/,/}/ s/burst = 100; rate = \"100 \/ 1h\"/burst = 2; rate = \"2 \/ 1h\"/' $conf
grep -q 'burst = 2' $conf && rspamadm configtest >/dev/null && systemctl reload rspamd && sleep 3" || rc=1
  if [ "$rc" = 0 ]; then
    for i in 1 2 3 4; do
      as_user "$SUB_USER" "printf 'From: wordpress@$SITE\nTo: sales@site.test\nSubject: e2e burst $i\n\nb\n' | /usr/sbin/sendmail -t -i -f noreply@$SITE" || rc=1
      sleep 1
    done
    sleep 5
    log=$(box journalctl --since '-2 min' --no-pager 2>/dev/null | grep -i 'ratelimit\|rate limit' | tail -n1)
  fi
  boxsh "cp /root/e2e-ratelimit.conf $conf && systemctl reload rspamd" || rc=1
  [ "$rc" = 0 ] || return 1
  [ -n "$log" ] || { echo "no rate-limit line in the log"; return 1; }
  echo "$log" | cut -c1-140
}

sys_rate_cleanup() { # the held messages go out once the limit is back to 100
  box postqueue -f >/dev/null 2>&1
  sleep 8
  box postsuper -d ALL >/dev/null 2>&1
  echo "queue flushed"
}

step_sysmail() {
  step "7b server mail"
  [ -n "$SUB_ID" ] && [ -n "${MAIL_PW:-}" ] || { skip "server mail" "needs the site and mail groups"; return; }
  check "dkimpy for signature checks (apt python3-dkim)" bash -c \
    "docker exec $BOX bash -c 'command -v python3 >/dev/null && (python3 -c \"import dkim\" 2>/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -qq python3-dkim >/dev/null)' && echo installed"
  check "metrial mail server: host name, admin (first admin by default), SPF and DKIM records" sys_server_view
  check "Postfix files: host name local, aliases to the admin, host DKIM key, local senders" sys_postfix_files
  sys_keys >/dev/null 2>&1 # sets SYS_KEYS here (check runs its command in a subshell)
  check "DKIM public keys of $SITE and $SYS_HOST from the panel" sys_keys
  check "admin address set to sales@$SITE (to read system mail here)" m settings set mail_admin_email "sales@$SITE"
  check "root@$SYS_HOST (cron-style sendmail) is delivered to the admin" sys_root_delivered
  check "postmaster@$SYS_HOST over SMTP is accepted and delivered to the admin" sys_postmaster_smtp
  check "an unknown user at $SYS_HOST is refused at RCPT" sys_unknown_refused
  check "no 'loops back to myself' in the Postfix log" sys_no_loop
  check "the site's pool sends with -f noreply@$SITE" sys_pool_sender
  check "PHP mail(): envelope noreply@$SITE, DKIM d=$SITE verifies, scanned as outgoing (no spam headers)" sys_php_mail
  check "mail without a domain key: envelope $SUB_USER@$SYS_HOST, DKIM d=$SYS_HOST verifies" sys_host_key_signs
  check "sendmail -f with a foreign domain is refused for $SUB_USER" sys_foreign_sender_refused
  if box test -f /etc/rspamd/local.d/ratelimit.conf; then
    check "From with another account's domain is refused, the site's own domain is not (sender guard)" sys_sender_guard
    check "outbound rate limit covers local mail (burst 2: a later message is held back)" sys_rate_limit
    check "rate limit restored, queue flushed" sys_rate_cleanup
  else
    skip "local mail rate limit" "no rspamd (--no-spam)"
  fi
  check "admin address back to the default" m settings unset mail_admin_email
  boxsh "rm -f /var/www/vhosts/$SITE/httpdocs/e2e-mail.php"
}
