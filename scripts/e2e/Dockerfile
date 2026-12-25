# Bare Debian/Ubuntu (BASE, default Debian 12) with systemd as PID 1 and nothing else: scripts/install.sh must set up the rest.
# Built and run by scripts/e2e-server.sh (privileged, --cgroupns=host, /sys/fs/cgroup rw).
# systemd-logind stays enabled (sshd's pam_systemd needs it); the test tools are the only extras.
ARG BASE=debian:bookworm
FROM ${BASE}
ENV container=docker DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
 && apt-get install -y --no-install-recommends systemd systemd-sysv dbus libpam-systemd \
      ca-certificates curl procps python3 sshpass \
 && rm -rf /var/lib/apt/lists/* \
 && systemctl mask getty.target systemd-udevd.service systemd-udev-trigger.service \
      apt-daily.timer apt-daily-upgrade.timer dpkg-db-backup.timer
# On a server systemd makes the root mount shared, so an unmount reaches the services' own mount
# namespaces; in a container it leaves Docker's private root alone.
RUN printf '[Unit]\nDefaultDependencies=no\nBefore=sysinit.target\n[Service]\nType=oneshot\nExecStart=/bin/mount --make-rshared /\n[Install]\nWantedBy=sysinit.target\n' \
      > /etc/systemd/system/e2e-shared-root.service \
 && systemctl enable e2e-shared-root.service
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
