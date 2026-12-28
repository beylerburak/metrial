# Step 8a2: an own project opened by name, without a plan or a domain (docs/hosting-model.md#names-and-domains).
# Its container runs before there is a domain; the first domain becomes the address of the same
# site and removing it takes the address away: same unit, same container, no restart in between.

NM_NAME="Bungoo Test"
NM_KEY=bungoo-test.metrial.internal
NM_ADDR=bungoo-test.test
NM_UNIT=metrial-app-$NM_KEY.service

nm_serves() { # HOST: the app answers for HOST
  curl -sS --max-time 10 -H "Host: $1" "http://$BOX_IP/" | grep -q 'Welcome to nginx'
}
nm_silent() { ! nm_serves "$1"; } # after nginx's graceful reload
nm_run() { # what changes when the container is started again
  box systemctl show -p InvocationID -p MainPID "$NM_UNIT" | sort | tr '\n' ' '
}
nm_site_files() { box bash -c "ls /etc/nginx/metrial.d /etc/systemd/system | grep bungoo-test | sort | tr '\n' ' '"; }
nm_same_run() { expect_eq "$NM_RUN" "$(nm_run)"; }
nm_same_files() { expect_eq "$NM_FILES" "$(nm_site_files)"; }
nm_memory() { # the project's own limit, without a plan, on its slice
  local user
  user=$(json_get "$(m project show "$NM_NAME" --json)" "d['sys_user']") || return 1
  m project limits "$NM_NAME" --memory 512 >/dev/null || return 1
  expect_eq 536870912 "$(box systemctl show -p MemoryMax --value "metrial-$user.slice")"
}
nm_gone() {
  box bash -c "! test -e /var/www/vhosts/$NM_KEY || { echo home left; exit 1; }
    ! ls /etc/nginx/metrial.d /etc/systemd/system | grep bungoo-test || exit 1
    echo 'home, vhost and units gone'"
}
export -f nm_serves nm_silent nm_run nm_site_files

step_names() {
  step "8a2 a project by name, its domain optional"
  check "project create --name (no plan, no domain)" m project create --name "$NM_NAME" --no-php
  check "a second one with that name refused" bash -c "! m project create --name 'bungoo test' --no-php"
  check "container runs without a domain" bash -c \
    "m app set '$NM_NAME' --runtime container --source image --image nginx:alpine --container-port 80 | grep source \
     && wait_for 60 nm_serves $NM_KEY && echo served"
  check "certificate refused while there is no domain" bash -c "! m ssl issue $NM_KEY 2>&1"
  check "the project's name works where a domain is asked for" bash -c \
    "m app show '$NM_NAME' | grep -i container && m git show 'bungoo  TEST' 2>&1 | grep -vq 'domain not found'"
  check "domain remove needs the domain itself" bash -c "! m domain remove '$NM_NAME' --yes 2>&1"
  check "own memory limit on the project's slice" nm_memory
  wait_for 30 nm_serves "$NM_KEY"
  NM_RUN=$(nm_run)
  NM_FILES=$(nm_site_files)
  check "domain add: the first domain is the address of the same site" bash -c \
    "m domain add '$NM_NAME' $NM_ADDR >/dev/null && wait_for 10 nm_serves $NM_ADDR && echo '$NM_ADDR serves the app'"
  check "the container was not restarted" nm_same_run
  check "same unit and vhost files" nm_same_files
  check "nginx -t passes" box nginx -t
  check "suspend and resume by name" bash -c \
    "m project suspend '$NM_NAME' >/dev/null && ! nm_serves $NM_ADDR && m project resume '$NM_NAME' >/dev/null && wait_for 60 nm_serves $NM_ADDR && echo 'served again'"
  NM_RUN=$(nm_run)
  check "domain remove: the address goes, the app stays" bash -c \
    "m domain remove $NM_ADDR --yes >/dev/null && wait_for 10 nm_silent $NM_ADDR && nm_serves $NM_KEY && echo 'no address, still running'"
  check "the container was not restarted" nm_same_run
  check "project remove by name" m project remove "$NM_NAME" --yes
  check "nothing of it is left" nm_gone
}
