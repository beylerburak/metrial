#!/usr/bin/env python3
"""Client-side views of a mail server for the "invisible move" e2e (scripts/e2e/steps/76-mailpar.sh).

  mailpar.py imap-dump HOST PORT USER       -> JSON: LIST (flags, names), LSUB, per folder
                                               UIDVALIDITY/UIDNEXT/MESSAGES and UID+FLAGS
  mailpar.py pop-uidl HOST PORT USER        -> JSON: the POP3 UIDL list (TLS on PORT)
  mailpar.py imap-login HOST PORT USER MODE MECH   MODE ssl|starttls|plain, MECH PLAIN|CRAM-MD5|DIGEST-MD5
  mailpar.py pop-login HOST PORT USER MODE
  mailpar.py smtp-login HOST PORT USER MODE [TO]   MODE ssl|starttls; sends a message to TO when given
  mailpar.py imap-plaintext HOST PORT USER  -> exits 0 when a login without TLS is refused

The password comes from $PASS. HOST is also the SNI name; $CAFILE (when set) verifies the certificate
for it, without it the certificate is not checked (the old server's self-signed one).
"""
import base64
import hashlib
import imaplib
import json
import os
import poplib
import re
import smtplib
import ssl
import sys
from email.message import EmailMessage


def context():
    cafile = os.environ.get("CAFILE")
    if cafile:
        return ssl.create_default_context(cafile=cafile)
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    return ctx


def digest_md5(user, password):
    def answer(challenge):
        fields = {k: (v or q) for k, v, q in re.findall(r'(\w+)=(?:"([^"]*)"|([^,]*))', challenge.decode())}
        if "rspauth" in fields:
            return b""
        realm = fields.get("realm", "")
        nonce = fields["nonce"]
        cnonce = base64.b64encode(os.urandom(12)).decode()
        nc, qop, uri = "00000001", "auth", "imap/localhost"
        a1 = hashlib.md5(f"{user}:{realm}:{password}".encode()).digest() + f":{nonce}:{cnonce}".encode()
        ha1 = hashlib.md5(a1).hexdigest()
        ha2 = hashlib.md5(f"AUTHENTICATE:{uri}".encode()).hexdigest()
        resp = hashlib.md5(f"{ha1}:{nonce}:{nc}:{cnonce}:{qop}:{ha2}".encode()).hexdigest()
        return (f'username="{user}",realm="{realm}",nonce="{nonce}",cnonce="{cnonce}",nc={nc},'
                f'qop={qop},digest-uri="{uri}",response={resp}').encode()
    return answer


def imap_connect(host, port, mode):
    """The host name is also the SNI name and the name the certificate is checked for."""
    if mode == "ssl":
        return imaplib.IMAP4_SSL(host, int(port), ssl_context=context(), timeout=20)
    i = imaplib.IMAP4(host, int(port), timeout=20)
    if mode == "starttls":
        i.starttls(ssl_context=context())
    return i


def imap_login(i, user, password, mech):
    if mech == "PLAIN":
        i.login(user, password)
    elif mech == "CRAM-MD5":
        if "AUTH=CRAM-MD5" not in i.capabilities:
            raise SystemExit("CRAM-MD5 not offered: %s" % (i.capabilities,))
        i.login_cram_md5(user, password)
    elif mech == "DIGEST-MD5":
        if "AUTH=DIGEST-MD5" not in i.capabilities:
            raise SystemExit("DIGEST-MD5 not offered")
        i.authenticate("DIGEST-MD5", digest_md5(user, password))
    else:
        raise SystemExit("unknown mechanism " + mech)


def parse_list(lines):
    out = []
    for raw in lines:
        if raw is None:
            continue
        line = raw.decode() if isinstance(raw, bytes) else raw
        m = re.match(r'\((?P<flags>[^)]*)\) (?P<sep>"[^"]*"|NIL) (?P<name>.*)', line)
        if not m:
            continue
        name = m.group("name").strip('"')
        flags = sorted(f for f in m.group("flags").split() if f.lower() not in ("\\marked", "\\unmarked"))
        out.append([name, flags])
    return sorted(out)


def quote(name):
    return '"' + name.replace("\\", "\\\\").replace('"', '\\"') + '"'


def imap_dump(host, port, user, password):
    i = imap_connect(host, port, "ssl")
    i.login(user, password)
    typ, lst = i.list()
    typ, lsub = i.lsub()
    folders = parse_list(lst)
    dump = {"list": folders, "lsub": [n for n, _ in parse_list(lsub)], "folders": {}}
    for name, flags in folders:
        if "\\Noselect" in flags or "\\NonExistent" in flags:
            continue
        typ, st = i.status(quote(name), "(MESSAGES UIDNEXT UIDVALIDITY)")
        text = " ".join(
            (b"".join(x) if isinstance(x, tuple) else (x or b"")).decode("utf-8", "replace") for x in st
        )
        nums = dict(re.findall(r"(MESSAGES|UIDNEXT|UIDVALIDITY) (\d+)", text))
        if typ != "OK" or len(nums) < 3:
            print("STATUS %s: %s %s" % (name, typ, text), file=sys.stderr)
            dump["folders"][name] = {"status": typ}
            continue
        i.select(quote(name), readonly=True)
        typ, data = i.uid("FETCH", "1:*", "(FLAGS)") if int(nums["MESSAGES"]) else ("OK", [])
        msgs = []
        for d in data:
            if not d:
                continue
            s = d.decode() if isinstance(d, bytes) else str(d)
            m = re.search(r"UID (\d+).*FLAGS \(([^)]*)\)", s) or re.search(r"FLAGS \(([^)]*)\).*UID (\d+)", s)
            if not m:
                continue
            uid, flags = (m.group(1), m.group(2)) if m.re.pattern.startswith("UID") else (m.group(2), m.group(1))
            msgs.append([int(uid), sorted(f for f in flags.split() if f != "\\Recent")])
        dump["folders"][name] = {"uidvalidity": int(nums["UIDVALIDITY"]), "uidnext": int(nums["UIDNEXT"]),
                                 "messages": int(nums["MESSAGES"]), "uids": sorted(msgs)}
    i.logout()
    return dump


def pop_connect(host, port, mode):
    if mode == "ssl":
        return poplib.POP3_SSL(host, int(port), context=context(), timeout=20)
    p = poplib.POP3(host, int(port), timeout=20)
    if mode == "starttls":
        p.stls(context=context())
    return p


def main():
    cmd, host, port, user = sys.argv[1:5]
    rest = sys.argv[5:]
    password = os.environ["PASS"]
    if cmd == "imap-dump":
        print(json.dumps(imap_dump(host, port, user, password), sort_keys=True, ensure_ascii=False))
    elif cmd == "pop-uidl":
        p = pop_connect(host, port, "ssl")
        p.user(user)
        p.pass_(password)
        print(json.dumps([l.decode().split(" ", 1)[1] for l in p.uidl()[1]]))
        p.quit()
    elif cmd == "imap-login":
        mode, mech = rest
        i = imap_connect(host, port, mode)
        imap_login(i, user, password, mech)
        typ, data = i.select("INBOX", readonly=True)
        print("%s %s %s: INBOX %s" % (port, mode, mech, int(data[0])))
        i.logout()
    elif cmd == "pop-login":
        (mode,) = rest
        p = pop_connect(host, port, mode)
        p.user(user)
        p.pass_(password)
        print("%s %s: %d messages" % (port, mode, p.stat()[0]))
        p.quit()
    elif cmd == "smtp-login":
        mode = rest[0]
        if mode == "ssl":
            s = smtplib.SMTP_SSL(host, int(port), timeout=30, context=context(), local_hostname="client.test")
        else:
            s = smtplib.SMTP(host, int(port), timeout=30, local_hostname="client.test")
            s.starttls(context=context())
        s.ehlo("client.test")
        mechs = s.esmtp_features.get("auth", "")
        s.login(user, password)
        if len(rest) > 1:
            m = EmailMessage()
            m["From"] = user
            m["To"] = rest[1]
            m["Subject"] = os.environ.get("SUBJECT", "mailpar")
            m.set_content("sent through the box")
            s.send_message(m)
        s.quit()
        print("%s %s: login ok (offered: %s)" % (port, mode, mechs))
    elif cmd == "imap-plaintext":
        i = imaplib.IMAP4(host, int(port), timeout=20)
        try:
            i.login(user, password)
        except imaplib.IMAP4.error as e:
            print("refused: %s" % e)
            return
        raise SystemExit("plaintext login without TLS was accepted")
    else:
        raise SystemExit("unknown command " + cmd)


if __name__ == "__main__":
    main()
