# Test image for the cron/runtime integration tests (src/hosting/{cron,runtime}/docker_tests.rs):
#   docker build -t mt-cronrt-systemd tests/docker/systemd
# Run privileged with --cgroupns=host and /sys/fs/cgroup mounted rw; systemd is PID 1.
FROM debian:bookworm-slim
ENV container=docker
RUN apt-get update \
 && apt-get install -y --no-install-recommends systemd systemd-sysv dbus python3 curl procps \
 && rm -rf /var/lib/apt/lists/* \
 && systemctl mask getty.target systemd-logind.service systemd-udevd.service \
      systemd-udev-trigger.service apt-daily.timer apt-daily-upgrade.timer dpkg-db-backup.timer
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
