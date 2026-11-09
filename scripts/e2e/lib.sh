# Helpers for scripts/e2e-server.sh and the step files in scripts/e2e/steps/ (sourced, not run).

BOX=${BOX:-mt-e2e-box}
PASS_COUNT=0
FAIL_COUNT=0
SKIP_COUNT=0
RESULT_LINES=()
CURRENT_STEP=""

c_green=$'\033[32m'; c_red=$'\033[31m'; c_yellow=$'\033[33m'; c_bold=$'\033[1m'; c_off=$'\033[0m'
if [ ! -t 1 ]; then c_green=""; c_red=""; c_yellow=""; c_bold=""; c_off=""; fi

say() { printf '%s==> %s%s\n' "$c_bold" "$*" "$c_off"; }

# box CMD...: run a command in the server container (as root).
box() { docker exec "$BOX" "$@"; }
# boxsh 'script': run a bash snippet in the container; stdin is passed through.
boxsh() { docker exec -i "$BOX" bash -c "$1"; }
# m ARGS...: the metrial CLI on the server (/usr/local/bin/metrial loads the env file).
m() { docker exec -i "$BOX" metrial "$@"; }
# as_user USER 'script': run a snippet as a subscription's Linux user.
as_user() { docker exec -i "$BOX" runuser -u "$1" -- bash -c "$2"; }

step() { CURRENT_STEP=$1; say "$1"; }

_record() { # status name evidence
  RESULT_LINES+=("$1|$CURRENT_STEP|$2|$3")
}

# check NAME CMD...: PASS when CMD exits 0. Evidence is the last line of its output.
check() {
  local name=$1 out rc ev
  shift
  out=$("$@" 2>&1); rc=$?
  ev=$(printf '%s\n' "$out" | grep -v '^[[:space:]]*$' | tail -n1 | cut -c1-140)
  if [ "$rc" = 0 ]; then
    PASS_COUNT=$((PASS_COUNT + 1))
    printf '  %sPASS%s %s%s\n' "$c_green" "$c_off" "$name" "${ev:+  ($ev)}"
    _record PASS "$name" "$ev"
  else
    FAIL_COUNT=$((FAIL_COUNT + 1))
    printf '  %sFAIL%s %s\n' "$c_red" "$c_off" "$name"
    printf '%s\n' "$out" | tail -n 25 | sed 's/^/        | /'
    _record FAIL "$name" "$ev"
  fi
  return 0
}

skip() { # name reason
  SKIP_COUNT=$((SKIP_COUNT + 1))
  printf '  %sSKIP%s %s  (%s)\n' "$c_yellow" "$c_off" "$1" "$2"
  _record SKIP "$1" "$2"
}

# expect_eq EXPECTED ACTUAL: for use inside check functions.
expect_eq() {
  if [ "$1" = "$2" ]; then echo "$2"; else echo "expected '$1', got '$2'"; return 1; fi
}

# wait_for SECONDS CMD...: retries CMD once a second until it succeeds.
wait_for() {
  local n=$1; shift
  while [ "$n" -gt 0 ]; do
    if "$@" >/dev/null 2>&1; then return 0; fi
    sleep 1; n=$((n - 1))
  done
  "$@"
}

# jq-less JSON access with the container's python (box python, so the host needs nothing).
json_get() { # 'json text' 'python expression on d'
  printf '%s' "$1" | python3 -c "import json,sys; d=json.load(sys.stdin); print($2)"
}

export BOX
export -f box boxsh m as_user json_get expect_eq wait_for

print_summary() {
  say "Summary"
  local line status step name ev
  for line in "${RESULT_LINES[@]}"; do
    IFS='|' read -r status step name ev <<<"$line"
    case $status in PASS) col=$c_green ;; FAIL) col=$c_red ;; *) col=$c_yellow ;; esac
    printf '  %s%-4s%s %-28s %s\n' "$col" "$status" "$c_off" "$step" "$name"
  done
  printf '\n%d passed, %d failed, %d skipped\n' "$PASS_COUNT" "$FAIL_COUNT" "$SKIP_COUNT"
}
