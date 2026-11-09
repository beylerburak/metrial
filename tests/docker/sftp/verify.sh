#!/usr/bin/env bash
# Run INSIDE a disposable Debian 12 systemd container, with the built binary installed.
# Caller supplies its private DATABASE_URL and METRIAL_* paths. Never use the main DB.
set -euo pipefail
[[ "${DATABASE_URL:-}" == *metrial_sftp* && "${METRIAL_SYSTEM:-}" == 1 ]]
[[ "${METRIAL_TEST_SFTP:-}" == 1 ]]
work=$(mktemp -d)
chmod 700 "$work"
password=$(python3 -c 'import secrets; print(secrets.token_urlsafe(24))')
export SSHPASS="$password"
cleanup() {
  metrial subscription remove sftp-e2e.test --yes >/dev/null 2>&1 || true
  metrial subscription remove sibling-e2e.test --yes >/dev/null 2>&1 || true
  metrial customer remove sftp-e2e@example.test --yes >/dev/null 2>&1 || true
  metrial plan remove SFTP-E2E --yes >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT
metrial plan create SFTP-E2E --shell-access sftp >/dev/null
metrial customer create SFTP-E2E --email sftp-e2e@example.test >/dev/null
metrial subscription create sftp-e2e.test --customer sftp-e2e@example.test --plan SFTP-E2E --no-php --json > "$work/sub.json"
user=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sys_user"])' "$work/sub.json")
metrial subscription create sibling-e2e.test --customer sftp-e2e@example.test --plan SFTP-E2E --no-php >/dev/null
ssh-keygen -q -t ed25519 -N '' -f "$work/key"
metrial access key-add sftp-e2e.test "$work/key.pub" >/dev/null
printf '%s\n' "$password" | metrial access password sftp-e2e.test --password-stdin >/dev/null
opts=(-o StrictHostKeyChecking=no -o UserKnownHostsFile="$work/known" -o ConnectTimeout=4)
keyopts=("${opts[@]}" -o BatchMode=yes -i "$work/key")
printf 'ls /home/httpdocs\nput %s /home/httpdocs/sftp-test.txt\n' "$work/key.pub" | sftp "${keyopts[@]}" "$user@localhost" > "$work/key-login" 2>&1
grep -q index.html "$work/key-login"
printf 'ls /home/httpdocs\n' | sshpass -e sftp "${opts[@]}" -o PreferredAuthentications=password -o PubkeyAuthentication=no "$user@localhost" > "$work/password-login" 2>&1
grep -q sftp-test.txt "$work/password-login"
printf 'cd /home/../../..\npwd\nget /etc/passwd %s\nget /var/www/vhosts/sibling-e2e.test/httpdocs/index.html %s\n' "$work/escaped" "$work/sibling" | sftp "${keyopts[@]}" "$user@localhost" > "$work/confinement" 2>&1
[[ ! -e "$work/escaped" && ! -e "$work/sibling" ]]
grep -q 'Remote working directory: /$' "$work/confinement"
printf 'include %s/*.conf;\n' "$METRIAL_NGINX_SITES" > /etc/nginx/conf.d/metrial.conf
nginx -t
systemctl reload nginx
for _ in {1..20}; do if curl -fsS -H 'Host: sftp-e2e.test' http://localhost/sftp-test.txt > "$work/served"; then break; fi; sleep 0.1; done
cmp "$work/key.pub" "$work/served"
metrial plan update SFTP-E2E --shell-access ssh >/dev/null
ssh "${keyopts[@]}" "$user@localhost" 'id -un; cat /proc/self/cgroup' > "$work/shell"
grep -qx "$user" "$work/shell"
grep -q '/user.slice/user-' "$work/shell"
uid=$(id -u "$user")
systemctl show "user-$uid.slice" -p MemoryMax | grep -q '=1073741824'
metrial subscription suspend sftp-e2e.test >/dev/null
if ssh "${keyopts[@]}" "$user@localhost" id >/dev/null 2>&1; then exit 1; fi
if printf 'ls /home\n' | sshpass -e sftp "${opts[@]}" -o PreferredAuthentications=password -o PubkeyAuthentication=no "$user@localhost" >/dev/null 2>&1; then exit 1; fi
metrial subscription resume sftp-e2e.test >/dev/null
metrial access password-disable sftp-e2e.test >/dev/null
ssh "${keyopts[@]}" "$user@localhost" true
if sshpass -e ssh "${opts[@]}" -o PreferredAuthentications=password -o PubkeyAuthentication=no "$user@localhost" true >/dev/null 2>&1; then exit 1; fi
key_id=$(metrial access keys sftp-e2e.test --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["keys"][0]["id"])')
metrial access key-remove sftp-e2e.test "$key_id" --yes >/dev/null
if ssh "${keyopts[@]}" "$user@localhost" true >/dev/null 2>&1; then exit 1; fi
metrial subscription remove sftp-e2e.test --yes >/dev/null
[[ ! -e "/etc/metrial/ssh/keys/$user" && ! -d "/var/lib/metrial/sftp/$user" && ! -e "/etc/systemd/system/var-lib-metrial-sftp-$user-home.mount" && ! -e "/etc/systemd/system/user-$uid.slice.d/metrial.conf" ]]
echo 'PASS: key/password SFTP, confinement, nginx, SSH/PAM limits, suspend, credential revocation, teardown'
