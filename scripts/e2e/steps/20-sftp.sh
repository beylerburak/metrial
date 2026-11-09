# Step 2: SFTP as the subscription user (key and password set through the panel), chroot check.

sftp_batch() { # AUTH(key|password) BATCH_TEXT: run sftp from the box to its own network address
  local auth=$1 batch=$2
  local opts="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/tmp/e2e-known -o ConnectTimeout=5"
  if [ "$auth" = key ]; then
    printf '%s\n' "$batch" | docker exec -i "$BOX" sftp $opts -o BatchMode=yes -i /root/e2e-key "$SUB_USER@$BOX_IP" 2>&1
  else
    printf '%s\n' "$batch" | docker exec -i -e SSHPASS="$SFTP_PASSWORD" "$BOX" sshpass -e sftp $opts \
      -o PreferredAuthentications=password -o PubkeyAuthentication=no "$SUB_USER@$BOX_IP" 2>&1
  fi
}
export -f sftp_batch

step_sftp() {
  step "2 sftp"
  [ -n "$SUB_USER" ] || { skip "sftp" "no subscription from step 1"; return; }
  SFTP_PASSWORD="E2e-$(head -c 9 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  export SFTP_PASSWORD SUB_USER
  boxsh 'rm -f /root/e2e-key /root/e2e-key.pub; ssh-keygen -q -t ed25519 -N "" -f /root/e2e-key; echo "sftp upload through key" > /root/e2e-sftp.txt; echo "sftp upload through password" > /root/e2e-sftp-pw.txt'
  check "public key added through the panel" m access key-add "$SITE" /root/e2e-key.pub
  check "password set through the panel" bash -c "printf '%s\n' '$SFTP_PASSWORD' | docker exec -i $BOX metrial access password $SITE --password-stdin"
  check "sshd is listening on port 22 of the container" box bash -c "ss -ltn | grep -q ':22 ' && echo listening"

  check "SFTP with the key: lists /home/httpdocs and uploads" bash -c \
    "out=\$(sftp_batch key 'ls /home/httpdocs
put /root/e2e-sftp.txt /home/httpdocs/sftp-key.txt'); echo \"\$out\" | grep -q index.html && echo \"\$out\" | tail -n2"
  check "SFTP with the password: uploads" bash -c \
    "out=\$(sftp_batch password 'put /root/e2e-sftp-pw.txt /home/httpdocs/sftp-pw.txt
ls /home/httpdocs'); echo \"\$out\" | grep -q sftp-pw.txt && echo ok"
  check "SFTP upload is owned by $SUB_USER and served by nginx" bash -c \
    "web /sftp-key.txt | grep -q 'sftp upload through key' && docker exec $BOX stat -c '%U' /var/www/vhosts/$SITE/httpdocs/sftp-key.txt | grep -qx $SUB_USER && echo served"
  check "chroot: /.. stays in the jail (only /home), /etc/passwd and the real vhost path do not exist" bash -c \
    "out=\$(sftp_batch key 'cd /home/../../..
pwd
ls /
get /etc/passwd /tmp/e2e-escape
get /var/www/vhosts/$SITE/httpdocs/index.html /tmp/e2e-escape2'); echo \"\$out\" | grep -q 'Remote working directory: /\$' \
      && echo \"\$out\" | grep -q 'File \"/etc/passwd\" not found' && echo \"\$out\" | grep -q 'httpdocs/index.html\" not found' \
      && ! docker exec $BOX test -e /tmp/e2e-escape && ! docker exec $BOX test -e /tmp/e2e-escape2 && echo 'jail holds: /etc/passwd not found, pwd is /'"
  check "ssh login is refused for a plan with shell_access=sftp" bash -c \
    "! docker exec $BOX ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/tmp/e2e-known -o BatchMode=yes -i /root/e2e-key $SUB_USER@$BOX_IP id 2>&1 | grep -q uid= && echo 'no shell'"
}
