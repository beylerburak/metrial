#!/usr/bin/env python3
"""A tiny Roundcube client for scripts/e2e/steps/70-mail.sh: logs in through the real login form
(session cookie + CSRF token), lists the inbox and sends a message. Standard library only; the
connection goes to the box's IP with the webmail host name as SNI and Host, verified against
Pebble's root (never an unverified connection).

  webmail.py BOX_IP CA_FILE HOST login USER PASSWORD            -> exit 0 when the inbox opens
  webmail.py BOX_IP CA_FILE HOST inbox USER PASSWORD SUBJECT    -> exit 0 when the inbox lists SUBJECT
  webmail.py BOX_IP CA_FILE HOST send USER PASSWORD TO SUBJECT  -> exit 0 when Roundcube reports it sent
  webmail.py BOX_IP CA_FILE HOST status [PATH]                  -> prints the HTTP status of PATH (default /)
  webmail.py BOX_IP CA_FILE HOST sso PATH ADDRESS inbox SUBJECT -> opens a one-click link (PATH = /?_metrial_sso=..),
                                                                   exit 0 when the session is ADDRESS's own and
                                                                   the inbox lists SUBJECT
  webmail.py BOX_IP CA_FILE HOST sso PATH ADDRESS send TO SUBJECT -> the same, then sends a message
  webmail.py BOX_IP CA_FILE HOST sso PATH ADDRESS refused       -> exit 0 when the link does NOT log in
  webmail.py BOX_IP - HOST count USER                           -> logs in (password on stdin), prints the INBOX
                                                                   message count Roundcube lists

CA_FILE "-" = no certificate verification and plain HTTP when HTTPS shows no login form: for a box
where the domain has no certificate yet (the import step, before the DNS moves). The password of
`count` is read from stdin so it never shows in a process list.
"""
import http.client
import re
import socket
import ssl
import sys
import urllib.parse
import uuid


class Client:
    def __init__(self, ip, ca, host):
        self.ip, self.host = ip, host
        self.ctx = ssl._create_unverified_context() if ca == "-" else ssl.create_default_context(cafile=ca)
        self.plain_ok = ca == "-"
        self.scheme = "https"
        self.cookies = {}

    def request(self, method, path, fields=None, headers=None, multipart=False):
        if self.scheme == "http":
            conn = http.client.HTTPConnection(self.ip, 80, timeout=30)
        else:
            conn = http.client.HTTPSConnection(self.host, 443, context=self.ctx, timeout=30)
            sock = socket.create_connection((self.ip, 443), timeout=30)
            conn.sock = self.ctx.wrap_socket(sock, server_hostname=self.host)
        h = {"Host": self.host, "Cookie": "; ".join(f"{k}={v}" for k, v in self.cookies.items())}
        h.update(headers or {})
        body = None
        if fields is not None and multipart:
            boundary = uuid.uuid4().hex
            body = b"".join(
                f'--{boundary}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode()
                for k, v in fields.items()
            ) + f"--{boundary}--\r\n".encode()
            h["Content-Type"] = f"multipart/form-data; boundary={boundary}"
        elif fields is not None:
            body = urllib.parse.urlencode(fields).encode()
            h["Content-Type"] = "application/x-www-form-urlencoded"
        conn.request(method, path, body=body, headers=h)
        resp = conn.getresponse()
        data = resp.read().decode("utf-8", "replace")
        for c in resp.headers.get_all("Set-Cookie") or []:
            k, _, rest = c.partition("=")
            v = rest.split(";")[0]
            if v and v != "-del-":
                self.cookies[k] = v
        conn.close()
        return resp.status, resp.headers, data

    def login(self, user, password):
        try:
            status, _, page = self.request("GET", "/")
        except OSError:
            status, page = 0, ""
        token = re.search(r'name="_token" value="([^"]+)"', page)
        if not token and self.plain_ok:
            self.scheme, self.cookies = "http", {}
            status, _, page = self.request("GET", "/")
            token = re.search(r'name="_token" value="([^"]+)"', page)
        if status != 200 or not token:
            sys.exit(f"login page: HTTP {status}, no CSRF token")
        status, headers, body = self.request(
            "POST", "/?_task=login",
            {"_token": token.group(1), "_task": "login", "_action": "login",
             "_timezone": "UTC", "_url": "", "_user": user, "_pass": password},
        )
        location = headers.get("Location", "")
        if status not in (302, 303) or "_task=mail" not in location:
            sys.exit(f"login refused: HTTP {status} {location!r}")
        return location

    def sso(self, path):
        """Opens a one-click link; returns True when Roundcube logged in (redirect into mail)."""
        status, headers, _ = self.request("GET", path)
        location = headers.get("Location", "")
        return status in (302, 303) and "_task=mail" in location

    def mail_page(self):
        status, _, page = self.request("GET", "/?_task=mail&_mbox=INBOX")
        token = re.search(r'"request_token":"([^"]+)"', page)
        if status != 200 or not token:
            sys.exit(f"mail page: HTTP {status}, no request token")
        self.page = page
        return token.group(1)


def main():
    ip, ca, host, cmd, *rest = sys.argv[1:]
    c = Client(ip, ca, host)
    if cmd == "status":
        print(c.request("GET", rest[0] if rest else "/")[0])
        return
    if cmd == "sso":
        path, address, what, *rest = rest
        ok = c.sso(path)
        if what == "refused":
            if ok:
                sys.exit("the link logged in")
            print("link refused (no session)")
            return
        if not ok:
            sys.exit("the link did not log in")
        token = c.mail_page()
        # The session is the mailbox's own: its address as the user, never the master login.
        if "*metrial-webmail" in c.page or address not in c.page:
            sys.exit("the session does not show the mailbox's own identity")
        cmd, user = what, address
        rest = [address, ""] + rest
    else:
        user = rest[0]
        password = sys.stdin.readline().rstrip("\n") if cmd == "count" else rest[1]
        c.login(user, password)
        token = c.mail_page()
    if cmd == "login":
        print("logged in, inbox opened")
    elif cmd == "count":
        _, _, data = c.request(
            "GET", "/?_task=mail&_action=list&_mbox=INBOX&_remote=1&_search=",
            headers={"X-Roundcube-Request": token},
        )
        found = re.search(r'messagecount\\?"\s*:\s*(\d+)', data)
        if not found:
            sys.exit(f"no message count in Roundcube's list response: {data[:200]!r}")
        print(found.group(1))
    elif cmd == "inbox":
        subject = rest[2]
        _, _, data = c.request(
            "GET", "/?_task=mail&_action=list&_mbox=INBOX&_remote=1&_search=",
            headers={"X-Roundcube-Request": token},
        )
        if subject not in data:
            sys.exit(f"inbox does not list {subject!r}: {data[:200]!r}")
        print(f"inbox lists {subject!r}")
    elif cmd == "junk":
        # The folder list shows Junk (Dovecot's special-use folder) and it holds the message.
        subject = rest[2]
        if not re.search(r'class="mailbox junk', c.page):
            sys.exit("the folder list has no Junk folder")
        _, _, data = c.request(
            "GET", "/?_task=mail&_action=list&_mbox=Junk&_remote=1&_search=",
            headers={"X-Roundcube-Request": token},
        )
        if subject not in data:
            sys.exit(f"Junk does not list {subject!r}: {data[:200]!r}")
        print(f"Junk folder shown, lists {subject!r}")
    elif cmd == "send":
        to, subject = rest[2], rest[3]
        status, headers, _ = c.request("GET", "/?_task=mail&_action=compose")
        compose = re.search(r"_id=([0-9A-Za-z]+)", headers.get("Location", ""))
        if not compose:
            sys.exit(f"no compose session: HTTP {status}")
        _, _, page = c.request("GET", f"/?_task=mail&_action=compose&_id={compose.group(1)}")
        identity = re.search(r'<select[^>]*name="_from".*?<option value="(\d+)"', page, re.S)
        ctoken = re.search(r'"request_token":"([^"]+)"', page)
        if not identity or not ctoken:
            sys.exit("compose page without identity or token")
        _, _, result = c.request(
            "POST", "/?_task=mail&_action=send",
            {"_token": ctoken.group(1), "_task": "mail", "_action": "send", "_id": compose.group(1),
             "_from": identity.group(1), "_to": to, "_subject": subject, "_message": "sent from the e2e check",
             "_is_html": "0", "_mdn": "0", "_dsn": "0", "_draft_saveid": "", "_store_target": "Sent"},
            multipart=True,
        )
        if "sent_successfully" not in result:
            sys.exit(f"Roundcube did not report success: {re.sub(r'<[^>]+>', ' ', result)[:300]!r}")
        print(f"sent {subject!r} to {to}")


main()
