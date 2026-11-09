#!/usr/bin/env bash
# A stand-in for the old mail server (Plesk) in the mail migration end-to-end test: Postfix + Dovecot
# 2.4 (Debian 13) with mailboxes of old.test (alice, bob; {PLAIN} passwords), a master user for the
# final sync, IMAP/POP3 (STARTTLS and implicit TLS, self-signed), SMTP on 25 for its domains and
# submission on 587 (SASL), relay allowed for the given network (the metrial box).
#
#   setup.sh <relay network, e.g. 172.18.0.0/16> <alice password> <bob password> <master password>
set -euo pipefail
NET=$1 ALICE=$2 BOB=$3 MASTER=$4
export DEBIAN_FRONTEND=noninteractive
if ! command -v dovecot >/dev/null; then
  echo "postfix postfix/main_mailer_type select No configuration" | debconf-set-selections
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends postfix dovecot-imapd dovecot-pop3d dovecot-lmtpd \
    openssl ca-certificates python3 >/dev/null
fi
[ -f /etc/postfix/main.cf ] || cp /usr/share/postfix/main.cf.debian /etc/postfix/main.cf
getent group vmail >/dev/null || groupadd --system vmail
id vmail >/dev/null 2>&1 || useradd --system -g vmail -d /var/vmail -M -s /usr/sbin/nologin vmail
install -d -o vmail -g vmail /var/vmail
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=source.test" \
  -keyout /etc/dovecot/src.key -out /etc/dovecot/src.crt 2>/dev/null
chmod 0644 /etc/dovecot/src.key
printf 'alice@old.test:{PLAIN}%s::::::\nbob@old.test:{PLAIN}%s::::::\n' "$ALICE" "$BOB" > /etc/dovecot/users
printf 'migrate:{PLAIN}%s\n' "$MASTER" > /etc/dovecot/master-users
cat > /etc/dovecot/dovecot.conf <<CONF
dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
protocols = imap pop3 lmtp
listen = *
log_path = /var/log/dovecot.log
mail_driver = maildir
mail_path = /var/vmail/%{user | domain}/%{user | username}/Maildir
mail_uid = vmail
mail_gid = vmail
ssl = yes
ssl_server_cert_file = /etc/dovecot/src.crt
ssl_server_key_file = /etc/dovecot/src.key
auth_mechanisms = plain login
auth_allow_cleartext = yes
auth_master_user_separator = *
namespace inbox {
  inbox = yes
  mailbox Sent {
    special_use = \Sent
    auto = subscribe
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
    uid = vmail
    gid = vmail
    home = /var/vmail/%{user | domain}/%{user | username}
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
postconf -e "myhostname = source.test" "mydestination = localhost" "inet_interfaces = all" \
  "inet_protocols = ipv4" "mynetworks = 127.0.0.0/8 $NET" "virtual_mailbox_domains = old.test" \
  "virtual_transport = lmtp:unix:private/dovecot-lmtp" "smtpd_sasl_type = dovecot" \
  "smtpd_sasl_path = private/auth" "smtpd_tls_cert_file = /etc/dovecot/src.crt" \
  "smtpd_tls_key_file = /etc/dovecot/src.key" "smtpd_tls_security_level = may" \
  "smtpd_relay_restrictions = permit_mynetworks, permit_sasl_authenticated, reject_unauth_destination" \
  "maillog_file = /var/log/postfix.log"
postconf -M "submission/inet=submission inet n - n - - smtpd -o smtpd_tls_security_level=encrypt -o smtpd_sasl_auth_enable=yes -o smtpd_relay_restrictions=permit_sasl_authenticated,reject"
postconf -F | sed -n 's|^\(.*\)/chroot = y$|\1/chroot = n|p' | while read -r e; do postconf -F "$e"; done
# Outbound mail from the source is kept here (the test reads the queue): nothing leaves.
postconf -e "defer_transports = smtp"
postfix start >/dev/null 2>&1 || postfix reload >/dev/null
for _ in 1 2 3 4 5; do [ -d /var/spool/postfix/private ] && break; sleep 1; done
doveadm stop >/dev/null 2>&1 || true
(dovecot -F >/var/log/dovecot.log 2>&1 &)
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S /run/dovecot/auth-userdb ] && break; sleep 1; done
for u in alice bob; do
  for n in 1 2 3; do
    printf 'From: someone@else.test\r\nTo: %s@old.test\r\nSubject: old mail %s %s\r\nMessage-ID: <old-%s-%s@source.test>\r\n\r\nbody %s\r\n' \
      "$u" "$u" "$n" "$u" "$n" "$n" | doveadm save -u "$u@old.test"
  done
done
doveadm mailbox create -u alice@old.test Archive
printf 'From: a@else.test\r\nTo: alice@old.test\r\nSubject: archived\r\nMessage-ID: <old-arch@source.test>\r\n\r\nx\r\n' | doveadm save -u alice@old.test -m Archive
echo "source ready"
