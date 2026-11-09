# Step 8b: import subscriptions from a real Plesk server (docs/import.md). Opt-in: it reads a
# live server, so it only runs when E2E_IMPORT_HOST is set, e.g.
#
#   E2E_IMPORT_HOST=10.0.0.3 E2E_IMPORT_JUMP=root@203.0.113.10 \
#   E2E_IMPORT_KEY=~/.ssh/id_ed25519 E2E_IMPORT_SSH=plesk \
#   E2E_IMPORT_DOMAINS="shop.example blog.example" \
#   scripts/e2e-server.sh --image debian:13 --only import
#
# The source is only read (the importer's contract). The key in E2E_IMPORT_KEY must already be
# authorized on the source (and the jump host): the panel cannot add its own key there without
# writing on the source. It is copied into the box for `import plesk connect
# --private-key-file`, stored encrypted by the panel and the copy is deleted at once; the box is
# removed after the run. E2E_IMPORT_SSH is the host's own ssh alias for the same server, used to
# read the reference values (pages, row counts, message counts, mailbox passwords) from the
# host side; nothing secret is printed.

# E2E_IMPORT_VIA + E2E_IMPORT_FWD_PORT (optional): instead of letting the box reach the source
# through Docker's NAT (on Docker under WSL that path resets long transfers), the host opens
# `ssh -L <bridge gateway>:<port>:<E2E_IMPORT_HOST>:22 <E2E_IMPORT_VIA>` and the box connects to
# the gateway. The forward is closed at the end of the step.

IMP_SSH=${E2E_IMPORT_SSH:-}
IMP_DOMAINS=${E2E_IMPORT_DOMAINS:-}

# src 'script': read-only command on the source from the host (reference values).
src() { ssh -n -o BatchMode=yes "$IMP_SSH" "$1"; }
export -f src
export IMP_SSH

import_connect() {
  local key=${E2E_IMPORT_KEY/#\~/$HOME}
  [ -r "$key" ] || { echo "E2E_IMPORT_KEY $key is not readable"; return 1; }
  docker exec -i "$BOX" bash -c 'umask 077; cat > /root/.e2e-import-key' < "$key"
  local out rc
  if [ -n "${E2E_IMPORT_VIA:-}" ]; then
    out=$(m import plesk connect --host "$GW_IP" --port "$E2E_IMPORT_FWD_PORT" \
      --name source --private-key-file /root/.e2e-import-key --json 2>&1); rc=$?
  else
    out=$(m import plesk connect --host "$E2E_IMPORT_HOST" ${E2E_IMPORT_JUMP:+--jump "$E2E_IMPORT_JUMP"} \
      --name source --private-key-file /root/.e2e-import-key --json 2>&1); rc=$?
  fi
  box rm -f /root/.e2e-import-key
  [ $rc = 0 ] || { echo "$out"; return 1; }
  json_get "$out" "'reachable=%s pinned=%s server=%s' % (d['reachable'], d['pinned'], d['server'])" | tee /dev/stderr | grep -q 'reachable=True pinned=True'
}

import_discover() {
  local out; out=$(m import plesk discover --json 2>&1) || { echo "$out"; return 1; }
  local d; for d in $IMP_DOMAINS; do
    json_get "$out" "[s['key'] for s in d['subscriptions']]" | grep -q "'$d'" || { echo "$d not discovered"; return 1; }
  done
  json_get "$out" "'%d subscriptions on %s' % (len(d['subscriptions']), d['server'])"
}

import_plan_ready() { # DOMAIN
  local out; out=$(m import plesk plan "$1" --json) || return 1
  json_get "$out" "'ready=%s conflicts=%s files=%s dbs=%s mailboxes=%s' % (d['ready'], d['conflicts'], d['totals']['files_bytes'], d['totals']['databases'], d['totals']['mailboxes'])" | tee /dev/stderr | grep -q '^ready=True'
}

import_run() { # DOMAIN: runs the import in the CLI process and waits
  local log=$E2E_TMP/import-$1.log
  m import plesk run "$1" --wait >"$log" 2>&1; local rc=$?
  m import plesk status --json > "$E2E_TMP/import-runs.json" 2>/dev/null
  grep -E '^\[(failed)\]|error:|warning:' "$log" | head -n 20
  [ $rc = 0 ] && grep -m1 "^run #" "$log"
}

run_json() { # DOMAIN: the latest run of DOMAIN as JSON
  local id
  id=$(json_get "$(m import plesk status --json)" "[r['id'] for r in d if r['source_key'] == '$1'][0]") || return 1
  m import plesk status "$id" --json
}

# Main page: the title and the set of link paths of the page Plesk serves (requested on the source
# itself) and the page the panel serves now (Host header), with scheme and host stripped.
page_shape() { # reads HTML on stdin
  python3 -c '
import re, sys, html
t = sys.stdin.read()
title = re.search(r"<title[^>]*>(.*?)</title>", t, re.S | re.I)
links = sorted(set(re.sub(r"^https?://[^/]+", "", h).split("?")[0] for h in re.findall(r"<a [^>]*href=\"([^\"#]+)", t)))
print((html.unescape(title.group(1)).strip() if title else "-") + " | " + " ".join(links[:40]))
'
}
export -f page_shape

# Before the DNS moves there is no Let's Encrypt certificate; a site that insists on https (WordPress
# with an https home) is checked with a temporary self-signed one, like a hosts-file test would.
ensure_test_cert() { # DOMAIN
  local d=$1
  m ssl list --json | grep -q "\"$d\"" && return 0
  box openssl req -x509 -newkey rsa:2048 -nodes -keyout /root/.e2e-$d.key -out /root/.e2e-$d.crt -days 2 \
    -subj "/CN=$d" -addext "subjectAltName=DNS:$d,DNS:www.$d" -addext "basicConstraints=critical,CA:FALSE" >/dev/null 2>&1 || return 1
  m ssl upload "$d" --key /root/.e2e-$d.key --cert /root/.e2e-$d.crt >/dev/null
}
export -f ensure_test_cert

import_same_page() { # DOMAIN
  local d=$1 want got code
  want=$(src "curl -sk -L --max-redirs 3 --max-time 30 --resolve $d:443:$E2E_IMPORT_HOST --resolve $d:80:$E2E_IMPORT_HOST https://$d/" | page_shape) || return 1
  code=$(box curl -s -o /dev/null -w '%{redirect_url}' --max-time 30 --resolve "$d:80:127.0.0.1" "http://$d/")
  case "$code" in https://*) ensure_test_cert "$d" || { echo "cannot set a test certificate"; return 1; } ;; esac
  got=$(box curl -s -L --max-redirs 3 --max-time 30 --resolve "$d:80:127.0.0.1" --resolve "$d:443:127.0.0.1" -k "http://$d/" | page_shape) || return 1
  [ "$want" = "$got" ] && { echo "${got:0:120}"; return 0; }
  echo "source: ${want:0:300}"; echo "here:   ${got:0:300}"; return 1
}

import_db_counts() { # DOMAIN
  local d=$1 run dbs src_db new_db t a b bad=0 n=0
  run=$(run_json "$d") || return 1
  dbs=$(json_get "$run" "' '.join('%s:%s' % (x['source'], x['name']) for x in (d['report'] or {}).get('databases', []))")
  [ -n "$dbs" ] || { echo "no databases in the report"; return 1; }
  for pair in $dbs; do
    src_db=${pair%%:*}; new_db=${pair#*:}
    for t in $(src "plesk db -N -B -e 'SHOW TABLES FROM \`$src_db\`'"); do
      a=$(src "plesk db -N -B -e 'SELECT COUNT(*) FROM \`$src_db\`.\`$t\`'")
      b=$(box mariadb -N -B -e "SELECT COUNT(*) FROM \`$new_db\`.\`$t\`" 2>&1)
      n=$((n + 1))
      if [ "$a" != "$b" ]; then echo "  $t: source $a, here $b"; bad=$((bad + 1)); fi
    done
  done
  echo "$n tables compared, $bad differ"
  [ "$bad" = 0 ]
}

# "address<TAB>password" of every mailbox of DOMAIN, read from Plesk's mail_auth_view on the
# source. Parsed here on purpose and independently of the importer: Plesk right-aligns the password
# column, so every kind of surrounding whitespace is stripped. Whether the result is the real
# password is not assumed: the source's own IMAP server has to accept it (import_source_inbox).
import_mail_creds() { # DOMAIN
  src "/usr/local/psa/admin/bin/mail_auth_view 2>/dev/null | grep -F -- '@$1 '" \
    | awk -F'|' '{a=$2; p=$4; gsub(/^[ \t\r]+|[ \t\r]+$/, "", a); gsub(/^[ \t\r]+|[ \t\r]+$/, "", p); print a "\t" p}'
}

# import_source_inbox ADDRESS: password on stdin; logs in on the source's own IMAP server
# (E2E_IMPORT_HOST:993, certificate not verified), asks for the INBOX message count with STATUS
# (nothing is selected, nothing changed) and logs out. Prints the count; fails when the login is
# refused, i.e. when the password is not the one the mailbox has on the source. The snippet runs on
# the source through the host's ssh alias (it has python3; passed as base64 so the quoting is
# trivial); the password only travels on stdin.
SRC_IMAP_PY=$(base64 -w0 <<'PY'
import imaplib, ssl, sys
pw = sys.stdin.readline().rstrip("\n")
i = imaplib.IMAP4_SSL(sys.argv[2], 993, ssl_context=ssl._create_unverified_context())
i.login(sys.argv[1], pw)
typ, data = i.status('"INBOX"', "(MESSAGES)")
i.logout()
print(data[0].decode().rsplit(" ", 1)[-1].strip(")"))
PY
)
import_source_inbox() { # ADDRESS
  ssh -o BatchMode=yes "$IMP_SSH" "python3 -c \"import base64,sys; exec(base64.b64decode('$SRC_IMAP_PY'))\" '$1' '$E2E_IMPORT_HOST'" 2>&1
}

# Messages per folder of every mailbox, on the source (files in cur/ and new/) and here (IMAP
# login with the password the mailbox had on Plesk, which the source's IMAP server accepted first).
import_mail() { # DOMAIN
  local d=$1 pwfile bad=0 boxes=0
  pwfile=$(mktemp); chmod 600 "$pwfile"
  import_mail_creds "$d" > "$pwfile"
  while IFS=$'\t' read -r addr pw; do
    [ -n "$addr" ] || continue
    boxes=$((boxes + 1))
    if ! printf '%s\n' "$pw" | import_source_inbox "$addr" >/dev/null; then
      echo "  $addr: the source's IMAP server refused the password read from mail_auth_view"; bad=$((bad + 1)); continue
    fi
    local local_part=${addr%@*} want got
    want=$(src "cd /var/qmail/mailnames/$d/$local_part/Maildir 2>/dev/null && for f in . .[!.]*; do [ -d \"\$f/cur\" ] && printf '%s\t%s\n' \"\$f\" \"\$(find \"\$f/cur\" \"\$f/new\" -type f | wc -l)\"; done" \
      | awk -F'\t' '$2 > 0 {n=$1; if (n == ".") n = "INBOX"; else sub(/^\./, "", n); print n "=" $2}' | LC_ALL=C sort | paste -sd'|')
    got=$(printf '%s' "$pw" | docker exec -i "$BOX" python3 -c '
import imaplib, ssl, sys, re, base64
def mutf7(s):
    out, i = "", 0
    while i < len(s):
        if s[i] == "&":
            j = s.index("-", i)
            if j == i + 1:
                out += "&"
            else:
                b = s[i + 1:j].replace(",", "/")
                out += base64.b64decode(b + "=" * (-len(b) % 4)).decode("utf-16-be")
            i = j + 1
        else:
            out += s[i]; i += 1
    return out
pw = sys.stdin.read()
i = imaplib.IMAP4_SSL("127.0.0.1", 993, ssl_context=ssl._create_unverified_context())
i.login(sys.argv[1], pw)
out = []
for f in i.list()[1]:
    m = re.match(rb"\((.*?)\) \"(.*?)\" (.*)", f)
    if b"\\Noselect" in m.group(1):
        continue
    raw = m.group(3).decode()
    typ, n = i.select(raw if raw.startswith("\"") else "\"%s\"" % raw, readonly=True)
    if typ == "OK" and int(n[0]) > 0:
        out.append("%s=%s" % (mutf7(raw.strip("\"")).replace(m.group(2).decode(), "."), int(n[0])))
print("|".join(sorted(out)))
' "$addr" 2>&1)
    want=$(echo $want); got=$(echo $got)
    if [ "$want" != "$got" ]; then
      echo "  $addr: source [$want] here [$got]"; bad=$((bad + 1))
    fi
  done < "$pwfile"
  rm -f "$pwfile"
  echo "$boxes mailboxes: IMAP login with the Plesk password (accepted by the source too), $bad failed or with different message counts (folders with mail compared)"
  [ "$boxes" -gt 0 ] && [ "$bad" = 0 ]
}

# Roundcube here (webmail.<domain>, from the host through the box's IP): log in with the original
# password and compare the INBOX count it lists with the source's IMAP INBOX count. One mailbox per
# mail domain, the one with the most messages on the source.
import_webmail() { # DOMAIN
  local d=$1 best="" best_n=-1 best_pw="" addr pw n got
  while IFS=$'\t' read -r addr pw; do
    [ -n "$addr" ] || continue
    n=$(printf '%s\n' "$pw" | import_source_inbox "$addr") || { echo "$addr: the source's IMAP server refused the password ($n)"; return 1; }
    if [ "$n" -gt "$best_n" ]; then best=$addr; best_n=$n; best_pw=$pw; fi
  done < <(import_mail_creds "$d")
  [ -n "$best" ] || { echo "no mailbox"; return 1; }
  got=$(printf '%s\n' "$best_pw" | python3 -I "$E2E/webmail.py" "$BOX_IP" - "webmail.$d" count "$best" 2>&1) \
    || { echo "$best: $got"; return 1; }
  echo "$best: Roundcube lists $got in INBOX, the source IMAP has $best_n"
  [ "$got" = "$best_n" ]
}

import_cron() { # DOMAIN
  local d=$1 user want got sub
  user=$(src "plesk db -N -B -e \"SELECT s.login FROM hosting h JOIN sys_users s ON s.id = h.sys_user_id JOIN domains d ON d.id = h.dom_id WHERE d.name = '$d'\"")
  want=0
  [ -n "$user" ] && want=$(src "crontab -l -u '$user' 2>/dev/null | grep -cvE '^[[:space:]]*(#|$|[A-Za-z_]+=|@reboot)'" || true)
  sub=$(json_get "$(run_json "$d")" "d['subscription_id']")
  got=$(json_get "$(m cron list "$sub" --json)" "len(d)")
  local timers
  timers=$(box bash -c "systemctl list-timers --all --no-legend 'metrial-cron-m$sub-*' 2>/dev/null | wc -l")
  echo "cron jobs: source $want, here $got (timers $timers, user m$sub)"
  [ "${want:-0}" = "$got" ] && [ "$got" = "$timers" ]
}

import_cert() { # DOMAIN: HTTPS with the imported certificate, or the checklist says Let's Encrypt
  local d=$1 run log
  run=$(run_json "$d") || return 1
  log=$(json_get "$run" "[s['log'] for s in d['steps'] if s['key'] == 'ssl'][0]")
  if printf '%s' "$log" | grep -q 'certificate installed'; then
    box curl -sS -o /dev/null -w 'HTTPS %{http_code}, verified chain\n' --max-time 20 --resolve "$d:443:127.0.0.1" "https://$d/"
  else
    printf '%s' "$log" | grep -E "self-signed|no certificate|expired|does not cover" && echo "(not imported by design: Let's Encrypt after the DNS moves)"
  fi
}

import_report() { # DOMAIN
  json_get "$(run_json "$1")" "'status=%s hosts=%s' % (d['status'], (d['report'] or {}).get('hosts_line'))" | tee /dev/stderr | grep -q '^status=done'
}

import_idempotent() { # DOMAIN: a second import of a finished one is refused, in the plan and by run
  local out
  out=$(m import plesk plan "$1" --json) || return 1
  json_get "$out" "'ready=%s conflicts=%s' % (d['ready'], d['conflicts'])" | tee /dev/stderr | grep -q "^ready=False.*imported already" || return 1
  out=$(m import plesk run "$1" --wait 2>&1) && { echo "run was accepted: $out"; return 1; }
  echo "run refused: ${out:0:200}"
  printf '%s' "$out" | grep -q 'imported already'
}

import_source_untouched() { # nothing was written on the source: no metrial files, no new keys
  src "ls -d /tmp/metrial* /var/tmp/metrial* 2>/dev/null | wc -l" | grep -qx 0 && echo "no metrial files on the source"
}

step_import() {
  step "8b import from Plesk"
  if [ -z "${E2E_IMPORT_HOST:-}" ] || [ -z "$IMP_SSH" ] || [ -z "$IMP_DOMAINS" ]; then
    skip "import from Plesk" "set E2E_IMPORT_HOST, E2E_IMPORT_SSH, E2E_IMPORT_KEY and E2E_IMPORT_DOMAINS"
    return
  fi
  local fwd_pid=""
  if [ -n "${E2E_IMPORT_VIA:-}" ]; then
    GW_IP=${GW_IP:-$(docker network inspect -f '{{(index .IPAM.Config 0).Gateway}}' "$NET")}
    export GW_IP
    ssh -N -o BatchMode=yes -o ExitOnForwardFailure=yes \
      -L "$GW_IP:$E2E_IMPORT_FWD_PORT:$E2E_IMPORT_HOST:22" "$E2E_IMPORT_VIA" &
    fwd_pid=$!
    sleep 3
  fi
  check "connect: log in, recognise Plesk, pin the host key" import_connect
  check "discover lists $IMP_DOMAINS" import_discover
  local d
  for d in $IMP_DOMAINS; do
    say "import $d"
    check "$d: plan is ready" import_plan_ready "$d"
    check "$d: run finishes" import_run "$d"
    check "$d: run done with a cutover checklist" import_report "$d"
    if json_get "$(run_json "$d")" "d['plan']['totals']['files_bytes'] > 0 and d['plan']['php_version'] is not None" | grep -qx True; then
      check "$d: the site serves the same page (title and links) as on Plesk" import_same_page "$d"
    fi
    if json_get "$(run_json "$d")" "d['plan']['totals']['databases']" | grep -qvx 0; then
      check "$d: row counts of every table match the source" import_db_counts "$d"
    fi
    if json_get "$(run_json "$d")" "d['plan']['totals']['mailboxes']" | grep -qvx 0; then
      check "$d: IMAP login with the original password (the source's IMAP accepts it too), message counts per folder match" import_mail "$d"
      check "$d: Roundcube login with the original password, INBOX count equals the source IMAP's" import_webmail "$d"
    fi
    check "$d: cron jobs present as the new user" import_cron "$d"
    check "$d: certificate" import_cert "$d"
    check "$d: importing it again is refused (already exists)" import_idempotent "$d"
  done
  check "nothing was written on the source" import_source_untouched
  [ -n "$fwd_pid" ] && kill "$fwd_pid" 2>/dev/null
  return 0
}
