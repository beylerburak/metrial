# Test image for the mail end-to-end test (docs/mail.md#testing):
#   docker build -t mt-mail-systemd tests/docker/mail
# Run privileged with --cgroupns=host and /sys/fs/cgroup mounted rw; systemd is PID 1.
# scripts/mail-setup.sh is run inside the running container (it restarts the daemons).
FROM debian:bookworm-slim
ENV container=docker DEBIAN_FRONTEND=noninteractive
RUN echo "postfix postfix/main_mailer_type select No configuration" | debconf-set-selections \
 && apt-get update \
 && apt-get install -y --no-install-recommends systemd systemd-sysv dbus python3 curl procps \
      postfix dovecot-imapd dovecot-pop3d dovecot-lmtpd dovecot-sieve opendkim openssl \
      ca-certificates swaks libnet-ssleay-perl \
 && rm -rf /var/lib/apt/lists/* \
 && systemctl mask getty.target systemd-logind.service systemd-udevd.service \
      systemd-udev-trigger.service apt-daily.timer apt-daily-upgrade.timer dpkg-db-backup.timer
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
