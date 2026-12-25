# SFTP, SSH and terminal

Plans have `shell_access: none | sftp | ssh` (default `sftp`). A plan change applies to
existing subscriptions; suspension disables authentication and kills user processes. Resume
restores the plan policy. No credentials are enabled by default: add a public key or set a
password. Passwords go only to `chpasswd` stdin, never PostgreSQL or the action log. Disabling
a password sets an unusable hash (`*`) without locking key authentication.

## Layout and ownership

The existing `<vhosts>/<domain>` remains `m<ID>:www-data 0750`, with `httpdocs` and `logs`
`2750`. Git and file-manager paths do not change. OpenSSH requires **every chroot ancestor**
to be root-owned and not writable by the customer, so the jail is instead
`/var/lib/metrial/sftp/m<ID>` (`root:www-data 0755`). Its `/home` is a bind mount of the
subscription home, backed by an enabled systemd `.mount` unit so it survives reboot.
`internal-sftp -d /home` starts there. `/..` stays inside the jail, containing no sibling
subscriptions or host binaries. nginx and PHP continue using the original path.

Public login keys are panel-owned `/etc/metrial/ssh/keys/m<ID>` (0644; sshd reads them as
the login user); these are public material, not private keys. The directory is root-owned.
They are separate from `.ssh/id_ed25519` used for outgoing git deploy. Options such as
`command=` and multi-line keys are rejected; `ssh-keygen` verifies the actual key blob.

`/etc/ssh/sshd_config.d/metrial.conf` contains Match blocks for `metrial-sftp`,
`metrial-ssh` and `metrial-disabled`. Forwarding is disabled for all three. Disabled accounts
have nologin and both password and public-key authentication disabled (including SSH -N).
Configuration is checked with `sshd -t` before reload; an invalid file is restored. The file
is shared infrastructure and stays after the last subscription; per-user keys, bind mounts,
mount units and Linux account are removed with the subscription.

## Server prerequisites

Debian 12: OpenSSH server (sshd_config must Include sshd_config.d), `UsePAM yes`,
`libpam-systemd`, running `systemd-logind`, and `pam_systemd.so` in the session stack.
The installer installs openssh-server and libpam-systemd. SSH logins enter `user-<UID>.slice`
via PAM; the panel writes its plan CPU/memory/task limits. Web/CLI terminals run through
`systemd-run --scope --slice=metrial-m<ID>.slice -- runuser -u m<ID> -- /bin/bash`.
Existing cron/app slice limits remain in effect. SSH and panel scopes each have the plan
ceiling; these are separate cgroups, not one aggregate limit across both trees.

Configure `/proc` with `hidepid=2` (for example `proc /proc proc defaults,hidepid=2 0 0` in
fstab after checking monitoring requirements). SSH is an ordinary unprivileged shell, not
a container: it can read world-readable host files. Never add subscription users to sudo,
docker or privileged groups. PasswordAuthentication is enabled only in the managed groups.
Set `METRIAL_SSH_HOST` and `METRIAL_SSH_PORT` for the connection card (defaults localhost,22).
The ed25519 host-key fingerprint is read from the host; dev mode reports unavailable.

## Surfaces

- `GET /api/subscriptions/:id/access`: host, port, user, fingerprint, policy, public keys and
  terminal transport limits.
- `POST /api/subscriptions/:id/access`: tagged JSON `operation`: `add_key` + `public_key`,
  `remove_key` + `key_id`, or `password` + `password` (null disables).
- `metrial access info|keys <subscription>`; `key-add <subscription> <public-key-file>`;
  `key-remove <subscription> <key-id> --yes`; `password <subscription> --password-stdin`;
  `password-disable <subscription>`.
- `metrial plan create|update ... --shell-access none|sftp|ssh`.
- `metrial terminal open <subscription>`: interactive local CLI PTY.
- MCP `access_info`, `access_change` (same tagged change), `terminal_info`. MCP advertises
  connection metadata; interactive bytes use the authenticated WebSocket transport, never
  JSON-RPC tool output.
- Subscription **Terminal** tab: connection card, keys, optional password and lazy xterm.js,
  English/Turkish and both themes.

`GET /api/subscriptions/:id/terminal` requires the panel session and an exact Origin match
(the request Host, so the panel's aliases work, or `METRIAL_PUBLIC_URL`). Missing/cross-site Origin is rejected,
including CSRF upgrades. Only active `ssh` plans may connect. Binary frames are terminal
input/output; JSON text `{cols,rows}` resizes the PTY. Maximum two PTYs per subscription across
panel and CLI processes, 16 KiB incoming frames, 15 minutes idle without input. Suspension/policy, the
session (not ended or expired, its login enabled, same role) and the access to the subscription are
rechecked every two seconds, and the terminal closes when one no longer holds. Each session logs `terminal.start` and `terminal.end`, never
keystrokes or output. Disconnect kills the process group and reaps the shell. In dev mode
it runs as the current user under the guarded `var/vhosts/<domain>` home; no system changes.

PTY admission uses PostgreSQL advisory locks on dedicated connections; disconnect releases
the slot, including on process exit. Each live terminal uses one database connection outside
the HTTP connection pool.

## Testing

`tests/docker/sftp/Dockerfile` supplies Debian 12 systemd/OpenSSH/PAM/nginx. Start it with
`--name mt-sftp-system --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw
--tmpfs /run --tmpfs /run/lock`. Install the Bookworm-built binary, join the shared
PostgreSQL network and supply a private database whose name starts with `metrial_sftp`.
Set `METRIAL_SYSTEM=1`, `METRIAL_SYSTEMD_DIR=/etc/systemd/system`, hosting paths, and
`METRIAL_TEST_SFTP=1`, then run `tests/docker/sftp/verify.sh` inside the container.
The script tests actual logins, uploads served by nginx, chroot traversal, PAM cgroups,
suspension, password disable, key revocation and cleanup. It deletes its fixture records.
Remove the container and private database after testing. Never run it on a real host.

The host's `/proc` `hidepid` setting is an operator prerequisite; the terminal feature does not change it.
