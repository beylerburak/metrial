#!/usr/bin/env bash
# A Plesk-like old mail server for the "invisible move" end-to-end test (scripts/e2e/steps/76-mailpar.sh):
# Dovecot 2.4 configured the way Plesk ships it (folders under `INBOX.` with `.` as separator, `Spam` as
# the junk folder, UTF-8 folder names on disk, POP3 UIDLs `UID<uid>-<uidvalidity>`, PLAIN/LOGIN/CRAM-MD5/
# DIGEST-MD5, plaintext auth allowed), a master user for the copy, and Postfix as a smarthost: submission
# on 587 (STARTTLS + SASL) for the relay login, outbound mail kept in its queue (the test reads it).
# Mail with UID gaps, flags, a keyword, a UTF-8 folder, Sent/Spam/Drafts/Trash and subscriptions.
#
#   plesk-like.sh <relay network> <alice password> <pop password> <relay password> <master password>
# Also runs sshd (root by key; add the import source's key to /root/.ssh/authorized_keys) with rsync and
# a stand-in `plesk` command for the import's probe.
set -euo pipefail
NET=$1 ALICE=$2 POP=$3 RELAY=$4 MASTER=$5
export DEBIAN_FRONTEND=noninteractive
if ! command -v dovecot >/dev/null; then
  echo "postfix postfix/main_mailer_type select No configuration" | debconf-set-selections
  # A mirror hiccup during `apt-get update` leaves packages unknown: try a few times.
  for attempt in 1 2 3 4; do
    apt-get update -qq && apt-get install -y -qq --no-install-recommends postfix dovecot-imapd \
      dovecot-pop3d dovecot-lmtpd openssl ca-certificates python3 openssh-server rsync >/dev/null && break
    [ "$attempt" = 4 ] && exit 1
    sleep 10
  done
fi
[ -f /etc/postfix/main.cf ] || cp /usr/share/postfix/main.cf.debian /etc/postfix/main.cf
getent group popuser >/dev/null || groupadd --system popuser
id popuser >/dev/null 2>&1 || useradd --system -g popuser -d /var/qmail -M -s /usr/sbin/nologin popuser
install -d -o popuser -g popuser /var/qmail/mailnames
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=mail.example.test" \
  -keyout /etc/dovecot/src.key -out /etc/dovecot/src.crt 2>/dev/null
chmod 0644 /etc/dovecot/src.key
printf 'alice@plesk.test:{PLAIN}%s::::::\npop@plesk.test:{PLAIN}%s::::::\nrelay@smarthost.test:{PLAIN}%s::::::\n' \
  "$ALICE" "$POP" "$RELAY" > /etc/dovecot/users
printf 'migrate:{PLAIN}%s\n' "$MASTER" > /etc/dovecot/master-users
cat > /etc/dovecot/dovecot.conf <<'CONF'
dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
protocols = imap pop3 lmtp
listen = *
log_path = /var/log/dovecot.log
mail_driver = maildir
mail_home = /var/qmail/mailnames/%{user | domain | lower}/%{user | username | lower}
mail_path = /var/qmail/mailnames/%{user | domain | lower}/%{user | username | lower}/Maildir
mailbox_list_utf8 = yes
mail_uid = popuser
mail_gid = popuser
ssl = yes
ssl_server_cert_file = /etc/dovecot/src.crt
ssl_server_key_file = /etc/dovecot/src.key
auth_mechanisms = plain login digest-md5 cram-md5 apop
auth_allow_cleartext = yes
auth_allow_weak_schemes = yes
auth_master_user_separator = *
protocol pop3 {
  pop3_uidl_format = UID%{uid}-%{uidvalidity}
}
namespace inbox {
  inbox = yes
  prefix = INBOX.
  separator = .
  mailbox Sent {
    auto = subscribe
    special_use = "\\Sent"
  }
  mailbox Spam {
    auto = create
    special_use = "\\Junk"
  }
  mailbox Drafts {
    auto = create
    special_use = "\\Drafts"
  }
  mailbox Trash {
    auto = create
    special_use = "\\Trash"
  }
}
passdb master {
  driver = passwd-file
  master = yes
  passwd_file_path = /etc/dovecot/master-users
}
passdb users {
  driver = passwd-file
  passwd_file_path = /etc/dovecot/users
}
userdb users {
  driver = passwd-file
  passwd_file_path = /etc/dovecot/users
  fields {
    uid = popuser
    gid = popuser
  }
}
service lmtp {
  unix_listener /var/spool/postfix/private/dovecot-lmtp {
    mode = 0600
    user = postfix
    group = postfix
  }
}
service auth {
  unix_listener /var/spool/postfix/private/auth {
    mode = 0660
    user = postfix
    group = postfix
  }
}
CONF
postconf -e "myhostname = mail.example.test" "mydestination = localhost" "inet_interfaces = all" \
  "inet_protocols = ipv4" "mynetworks = 127.0.0.0/8" "virtual_mailbox_domains = plesk.test" \
  "virtual_transport = lmtp:unix:private/dovecot-lmtp" "smtpd_sasl_type = dovecot" \
  "smtpd_sasl_path = private/auth" "smtpd_tls_cert_file = /etc/dovecot/src.crt" \
  "smtpd_tls_key_file = /etc/dovecot/src.key" "smtpd_tls_security_level = may" \
  "smtpd_relay_restrictions = permit_mynetworks, permit_sasl_authenticated, reject_unauth_destination" \
  "maillog_file = /var/log/postfix.log"
postconf -M "submission/inet=submission inet n - n - - smtpd -o smtpd_tls_security_level=encrypt -o smtpd_sasl_auth_enable=yes -o smtpd_relay_restrictions=permit_sasl_authenticated,reject"
postconf -F | sed -n 's|^\(.*\)/chroot = y$|\1/chroot = n|p' | while read -r e; do postconf -F "$e"; done
# Relayed mail stays in the queue here (the test reads it): nothing leaves.
postconf -e "defer_transports = smtp"
postfix start >/dev/null 2>&1 || postfix reload >/dev/null
for _ in 1 2 3 4 5; do [ -d /var/spool/postfix/private ] && break; sleep 1; done
doveadm stop >/dev/null 2>&1 || true
(dovecot -F >/var/log/dovecot.log 2>&1 &)
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S /run/dovecot/auth-userdb ] && break; sleep 1; done
save() { # USER FOLDER SUBJECT
  printf 'From: someone@else.test\r\nTo: %s\r\nSubject: %s\r\nMessage-ID: <%s@source.test>\r\n\r\nbody of %s\r\n' \
    "$1" "$3" "$(echo "$1 $2 $3" | md5sum | cut -c1-16)" "$3" | doveadm save -u "$1" -m "$2"
}
A=alice@plesk.test
for n in 1 2 3 4 5 6; do save "$A" INBOX "inbox $n"; done
# UID gaps: clients cache by UID, a renumbered copy would make them download everything again.
doveadm expunge -u "$A" mailbox INBOX header Subject "inbox 2"
doveadm expunge -u "$A" mailbox INBOX header Subject "inbox 4"
doveadm flags add -u "$A" '\Seen $Label1' mailbox INBOX header Subject "inbox 3"
doveadm flags add -u "$A" '\Flagged \Answered' mailbox INBOX header Subject "inbox 5"
doveadm mailbox create -u "$A" "INBOX.Gönderilen" "INBOX.Archive.2024"
doveadm mailbox subscribe -u "$A" "INBOX.Gönderilen" "INBOX.Archive.2024"
save "$A" INBOX.Sent "sent 1"
save "$A" INBOX.Sent "sent 2"
doveadm flags add -u "$A" '\Seen' mailbox INBOX.Sent all
save "$A" INBOX.Spam "spam 1"
save "$A" INBOX.Drafts "draft 1"
doveadm flags add -u "$A" '\Draft' mailbox INBOX.Drafts all
save "$A" "INBOX.Gönderilen" "gönderilen 1"
save "$A" INBOX.Archive.2024 "archived 1"
P=pop@plesk.test
for n in 1 2 3 4; do save "$P" INBOX "pop $n"; done
doveadm expunge -u "$P" mailbox INBOX header Subject "pop 1"
# SSH for the import source (the staged cutover's rsync, pre-flight): root by key only, and a
# `plesk` command that answers the import's probe.
install -d -m 0700 /root/.ssh /run/sshd
printf '#!/bin/sh\necho "Product version: Plesk Obsidian 18.0.99 (e2e stand-in)"\n' > /usr/local/bin/plesk
chmod 0755 /usr/local/bin/plesk
/usr/sbin/sshd
echo "plesk-like source ready"
