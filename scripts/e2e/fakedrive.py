#!/usr/bin/env python3
"""Fake Google OAuth + Google Drive v3 server for metrial backup e2e tests.

Usage:
    python3 fakedrive.py --port 8090 [--host 0.0.0.0] [--state-dir DIR]
                         [--client-id ID] [--client-secret SECRET] [--quota-bytes N]
    python3 fakedrive.py --self-test [--port 42040]

Python 3 standard library only. File contents live on disk under the state dir
(blobs/, tmp/); metadata is in memory and dumped to state.json on each change.
Request bodies are streamed to disk. One log line per request on stderr.

Test controls (no auth) live under /__control/: revoke, fail, quota, stats,
reset-stats, tree. See the handler for details.
"""
import argparse
import base64
import hashlib
import http.client
import json
import os
import re
import secrets
import shutil
import sys
import tempfile
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FOLDER = "application/vnd.google-apps.folder"
SCOPE = "https://www.googleapis.com/auth/drive.file"
ROOT_ID = "0AFakeRootFolderId"
CHUNK_UNIT = 262144
IO = 64 * 1024


class ApiError(Exception):
    def __init__(self, code, message, reason, oauth=None):
        self.code, self.message, self.reason, self.oauth = code, message, reason, oauth


class State:
    def __init__(self, args):
        self.lock = threading.RLock()
        self.client_id = args.client_id
        self.client_secret = args.client_secret
        self.quota = args.quota_bytes
        self.dir = args.state_dir
        os.makedirs(os.path.join(self.dir, "blobs"), exist_ok=True)
        os.makedirs(os.path.join(self.dir, "tmp"), exist_ok=True)
        self.codes = {}      # code -> (client_id, redirect_uri, challenge, scope)
        self.access = {}     # token -> expiry
        self.refresh = {}    # token -> scope
        self.files = {}      # id -> metadata dict
        self.uploads = {}    # upload id -> session dict
        self.fail_count = 0
        self.fail_status = 503
        self.reset_stats()

    def reset_stats(self):
        with self.lock:
            self.uploads_completed = 0
            self.upload_bytes = 0
            self.requests = {}

    def blob(self, fid):
        return os.path.join(self.dir, "blobs", fid)

    def used(self):
        return sum(f.get("size", 0) for f in self.files.values())

    def dump(self):
        tmp = os.path.join(self.dir, "state.json.tmp")
        with open(tmp, "w") as fh:
            json.dump({"files": list(self.files.values())}, fh)
        os.replace(tmp, os.path.join(self.dir, "state.json"))

    def resolve(self, fid):
        return ROOT_ID if fid == "root" else fid

    def file_json(self, f):
        out = {"kind": "drive#file", "id": f["id"], "name": f["name"], "mimeType": f["mimeType"],
               "parents": f["parents"], "createdTime": f["createdTime"],
               "modifiedTime": f["createdTime"], "trashed": False}
        if f["mimeType"] != FOLDER:
            out["size"] = str(f["size"])
        return out

    def new_file(self, name, mime, parents):
        parents = [self.resolve(p) for p in (parents or ["root"])]
        for p in parents:
            if p != ROOT_ID and (p not in self.files or self.files[p]["mimeType"] != FOLDER
                                 or self.files[p].get("hidden")):
                raise ApiError(404, "File not found: %s." % p, "notFound")
        fid = secrets.token_urlsafe(24)
        now = time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime()) + ".%03dZ" % (time.time() % 1 * 1000)
        f = {"id": fid, "name": name or "Untitled", "mimeType": mime or "application/octet-stream",
             "parents": parents, "createdTime": now, "size": 0, "seq": len(self.files) + int(time.time() * 1e6)}
        self.files[fid] = f
        return f

    def delete(self, fid):
        for cid in [c for c, f in self.files.items() if fid in f["parents"]]:
            self.delete(cid)
        if self.files.pop(fid, None) is not None:
            try:
                os.remove(self.blob(fid))
            except OSError:
                pass

    def path_of(self, f):
        parts = [f["name"]]
        while f["parents"] and f["parents"][0] in self.files:
            f = self.files[f["parents"][0]]
            parts.append(f["name"])
        return "/".join(reversed(parts))


def unq(s):
    return re.sub(r"\\(.)", r"\1", s)


def parse_q(q):
    """Split on ' and ' outside quotes; return list of predicates."""
    clauses, cur, inq, i = [], "", False, 0
    while i < len(q):
        c = q[i]
        if c == "\\" and inq and i + 1 < len(q):
            cur += q[i:i + 2]
            i += 2
            continue
        if c == "'":
            inq = not inq
        if not inq and q[i:i + 5].lower() == " and ":
            clauses.append(cur.strip())
            cur = ""
            i += 5
            continue
        cur += c
        i += 1
    if cur.strip():
        clauses.append(cur.strip())
    preds = []
    S = r"'((?:\\.|[^'\\])*)'"
    for cl in clauses:
        m = re.fullmatch(S + r"\s+in\s+parents", cl)
        if m:
            pid = unq(m.group(1))
            preds.append(("parent", pid))
            continue
        m = re.fullmatch(r"name\s*=\s*" + S, cl)
        if m:
            preds.append(("name", unq(m.group(1))))
            continue
        m = re.fullmatch(r"mimeType\s*(=|!=)\s*" + S, cl)
        if m:
            preds.append(("mime" + ("eq" if m.group(1) == "=" else "ne"), unq(m.group(2))))
            continue
        m = re.fullmatch(r"trashed\s*=\s*(true|false)", cl)
        if m:
            preds.append(("trashed", m.group(1) == "true"))
            continue
        raise ApiError(400, "Invalid Value", "invalidQuery")
    return preds


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "FakeDrive/1.0"
    st = None  # State, set on the class

    def log_message(self, fmt, *a):
        pass

    # ---- body helpers -------------------------------------------------
    def _init_body(self):
        te = (self.headers.get("Transfer-Encoding") or "").lower()
        self._chunked = "chunked" in te
        self._remaining = 0 if self._chunked else int(self.headers.get("Content-Length") or 0)
        self._chunk_left = 0
        self._eof = False

    def iter_body(self, limit=None):
        """Yield body pieces; at most `limit` bytes if given (non-chunked)."""
        if self._chunked:
            while not self._eof:
                if self._chunk_left == 0:
                    line = self.rfile.readline(1024).strip()
                    size = int(line.split(b";")[0] or b"0", 16)
                    if size == 0:
                        while self.rfile.readline(1024).strip():
                            pass
                        self._eof = True
                        return
                    self._chunk_left = size
                data = self.rfile.read(min(IO, self._chunk_left))
                if not data:
                    self._eof = True
                    return
                self._chunk_left -= len(data)
                if self._chunk_left == 0:
                    self.rfile.readline(8)
                yield data
            return
        left = self._remaining if limit is None else min(limit, self._remaining)
        while left > 0:
            data = self.rfile.read(min(IO, left))
            if not data:
                self._remaining = 0
                return
            left -= len(data)
            self._remaining -= len(data)
            yield data

    def read_small(self):
        buf = b""
        for piece in self.iter_body():
            buf += piece
            if len(buf) > 5 * 1024 * 1024:
                raise ApiError(400, "Body too large", "badRequest")
        return buf

    def drain(self):
        try:
            for _ in self.iter_body():
                pass
        except Exception:
            self.close_connection = True

    def read_json(self):
        raw = self.read_small()
        if not raw.strip():
            return {}
        try:
            v = json.loads(raw)
            if not isinstance(v, dict):
                raise ValueError
            return v
        except ValueError:
            raise ApiError(400, "Invalid JSON payload received.", "parseError")

    # ---- response helpers --------------------------------------------
    def send(self, status, body=b"", ctype="application/json; charset=UTF-8", headers=None):
        self._status = status
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if body and self.command != "HEAD":
            self.wfile.write(body)

    def send_json(self, status, obj, headers=None):
        self.send(status, json.dumps(obj).encode(), headers=headers)

    def send_error_json(self, e):
        if e.oauth:
            self.send_json(e.code, {"error": e.oauth, "error_description": e.message})
        else:
            self.send_json(e.code, {"error": {"code": e.code, "message": e.message,
                                              "errors": [{"message": e.message, "domain": "global", "reason": e.reason}]}})

    # ---- dispatch -----------------------------------------------------
    def do_GET(self): self.dispatch()
    def do_POST(self): self.dispatch()
    def do_PUT(self): self.dispatch()
    def do_DELETE(self): self.dispatch()
    def do_PATCH(self): self.dispatch()
    def do_HEAD(self): self.dispatch()

    def dispatch(self):
        self._status = 0
        self._init_body()
        u = urllib.parse.urlsplit(self.path)
        self.path_only = u.path
        self.q = {k: v[0] for k, v in urllib.parse.parse_qs(u.query, keep_blank_values=True).items()}
        endpoint = re.sub(r"/files/[^/]+", "/files/{id}", u.path)
        t0 = time.time()
        try:
            if not u.path.startswith("/__control/"):
                with self.st.lock:
                    k = "%s %s" % (self.command, endpoint)
                    self.st.requests[k] = self.st.requests.get(k, 0) + 1
            self.route(u.path)
        except ApiError as e:
            self.drain()
            self.send_error_json(e)
        except (BrokenPipeError, ConnectionError):
            self.close_connection = True
        except Exception as e:  # noqa
            import traceback
            traceback.print_exc()
            try:
                self.drain()
                self.send_json(500, {"error": {"code": 500, "message": str(e), "errors": [{"reason": "backendError"}]}})
            except Exception:
                self.close_connection = True
        finally:
            if self._status and not self.close_connection:
                self.drain()
            sys.stderr.write("%s %s %s -> %s (%.0fms)\n" % (
                time.strftime("%H:%M:%S"), self.command, self.path.split("access_token")[0][:200], self._status,
                (time.time() - t0) * 1000))

    def route(self, p):
        m = self.command
        if p.startswith("/__control/"):
            return self.control(p[len("/__control/"):])
        if p == "/o/oauth2/v2/auth" and m == "GET":
            return self.oauth_auth()
        if p == "/token" and m == "POST":
            return self.oauth_token()
        if p == "/revoke" and m == "POST":
            self.drain()
            return self.send_json(200, {})
        if p.startswith("/drive/") or p.startswith("/upload/"):
            return self.drive(p)
        raise ApiError(404, "Not Found", "notFound")

    # ---- OAuth --------------------------------------------------------
    def oauth_auth(self):
        q, st = self.q, self.st
        ru = q.get("redirect_uri")
        if q.get("client_id") != st.client_id:
            raise ApiError(401, "The OAuth client was not found.", "invalid_client", oauth="invalid_client")
        if not ru:
            raise ApiError(400, "Missing required parameter: redirect_uri", "invalid_request", oauth="invalid_request")

        def redir(**kw):
            if q.get("state") is not None:
                kw["state"] = q["state"]
            sep = "&" if "?" in ru else "?"
            self.send(302, b"", headers={"Location": ru + sep + urllib.parse.urlencode(kw)})
        if q.get("response_type") != "code":
            return redir(error="unsupported_response_type")
        if q.get("scope") != SCOPE:
            return redir(error="invalid_scope")
        if q.get("code_challenge_method") != "S256" or not q.get("code_challenge"):
            return redir(error="invalid_request")
        code = "4/" + secrets.token_urlsafe(32)
        with st.lock:
            st.codes[code] = (q["client_id"], ru, q["code_challenge"], q["scope"])
        redir(code=code)

    def oauth_token(self):
        st = self.st
        form = {k: v[0] for k, v in urllib.parse.parse_qs(self.read_small().decode(), keep_blank_values=True).items()}
        cid, sec = form.get("client_id"), form.get("client_secret")
        auth = self.headers.get("Authorization", "")
        if auth.lower().startswith("basic "):
            try:
                cid, sec = base64.b64decode(auth[6:]).decode().split(":", 1)
            except Exception:
                pass
        if cid != st.client_id or sec != st.client_secret:
            raise ApiError(401, "Unauthorized", "invalid_client", oauth="invalid_client")
        gt = form.get("grant_type")
        with st.lock:
            if gt == "authorization_code":
                rec = st.codes.pop(form.get("code", ""), None)  # single use
                if not rec:
                    raise ApiError(400, "Bad Request", "invalid_grant", oauth="invalid_grant")
                _cid, ru, chal, scope = rec
                if cid != _cid or form.get("redirect_uri") != ru:
                    raise ApiError(400, "Bad Request", "invalid_grant", oauth="invalid_grant")
                ver = form.get("code_verifier")
                if not ver:
                    raise ApiError(400, "Missing code verifier.", "invalid_grant", oauth="invalid_grant")
                dig = base64.urlsafe_b64encode(hashlib.sha256(ver.encode()).digest()).rstrip(b"=").decode()
                if dig != chal:
                    raise ApiError(400, "Invalid code verifier.", "invalid_grant", oauth="invalid_grant")
                rt = "1//" + secrets.token_urlsafe(40)
                st.refresh[rt] = scope
                at = "ya29." + secrets.token_urlsafe(48)
                st.access[at] = time.time() + 3599
                return self.send_json(200, {"access_token": at, "expires_in": 3599, "refresh_token": rt,
                                            "scope": scope, "token_type": "Bearer"},
                                      headers={"Cache-Control": "no-store"})
            if gt == "refresh_token":
                scope = st.refresh.get(form.get("refresh_token", ""))
                if scope is None:
                    raise ApiError(400, "Token has been expired or revoked.", "invalid_grant", oauth="invalid_grant")
                at = "ya29." + secrets.token_urlsafe(48)
                st.access[at] = time.time() + 3599
                return self.send_json(200, {"access_token": at, "expires_in": 3599, "scope": scope,
                                            "token_type": "Bearer"}, headers={"Cache-Control": "no-store"})
        raise ApiError(400, "Unsupported grant_type", "unsupported_grant_type", oauth="unsupported_grant_type")

    # ---- control ------------------------------------------------------
    def control(self, name):
        st = self.st
        self.drain()
        with st.lock:
            if name == "revoke":
                st.access.clear()
                st.refresh.clear()
                return self.send_json(200, {"ok": True})
            if name == "fail":
                st.fail_count = int(self.q.get("count", 1))
                st.fail_status = int(self.q.get("status", 503))
                return self.send_json(200, {"ok": True, "count": st.fail_count, "status": st.fail_status})
            if name == "quota":
                st.quota = int(self.q["bytes"])
                return self.send_json(200, {"ok": True, "quota": st.quota})
            if name == "reset-stats":
                st.reset_stats()
                return self.send_json(200, {"ok": True})
            if name == "stats":
                fs = list(st.files.values())
                return self.send_json(200, {
                    "files": sum(1 for f in fs if f["mimeType"] != FOLDER),
                    "folders": sum(1 for f in fs if f["mimeType"] == FOLDER),
                    "bytes": st.used(), "uploads_completed": st.uploads_completed,
                    "upload_bytes_received": st.upload_bytes, "requests": dict(st.requests)})
            # drive.file: a folder the user made is invisible to the app until the user picks it
            # in the Google Picker (`grant`).
            if name == "user-folder":
                f = st.new_file(self.q.get("name", "System"), FOLDER, ["root"])
                f["hidden"] = True
                st.dump()
                return self.send_json(200, {"id": f["id"], "name": f["name"]})
            if name == "grant":
                f = st.files.get(self.q.get("id", ""))
                if f is None:
                    raise ApiError(404, "File not found", "notFound")
                f.pop("hidden", None)
                st.dump()
                return self.send_json(200, {"ok": True})
            if name == "tree":
                out = [{"path": st.path_of(f), "id": f["id"], "size": f.get("size", 0),
                        "folder": f["mimeType"] == FOLDER} for f in st.files.values()]
                out.sort(key=lambda x: x["path"])
                return self.send_json(200, out)
        raise ApiError(404, "Unknown control", "notFound")

    # ---- Drive --------------------------------------------------------
    def check_auth(self):
        a = self.headers.get("Authorization", "")
        tok = a[7:] if a.lower().startswith("bearer ") else None
        with self.st.lock:
            exp = self.st.access.get(tok) if tok else None
            if exp is None or exp < time.time():
                raise ApiError(401, "Request had invalid authentication credentials. Expected OAuth 2 access token, "
                                    "login cookie or other valid authentication credential.", "authError")

    def drive(self, p):
        st = self.st
        with st.lock:
            if st.fail_count > 0:
                st.fail_count -= 1
                status = st.fail_status
                self.drain()
                return self.send_json(status, {"error": {"code": status, "message": "Injected failure",
                                                         "errors": [{"reason": "backendError"}]}})
        self.check_auth()
        m = self.command
        if p == "/drive/v3/about" and m == "GET":
            with st.lock:
                return self.send_json(200, {"kind": "drive#about",
                                            "user": {"emailAddress": "e2e@example.com", "displayName": "E2E"},
                                            "storageQuota": {"limit": str(st.quota), "usage": str(st.used())}})
        if p == "/drive/v3/files":
            if m == "GET":
                return self.list_files()
            if m == "POST":
                body = self.read_json()
                with st.lock:
                    f = st.new_file(body.get("name"), body.get("mimeType"), body.get("parents"))
                    if f["mimeType"] != FOLDER:
                        open(st.blob(f["id"]), "wb").close()
                    st.dump()
                    return self.send_json(200, st.file_json(f))
        mm = re.fullmatch(r"/drive/v3/files/([^/]+)", p)
        if mm:
            fid = urllib.parse.unquote(mm.group(1))
            if m in ("GET", "HEAD"):
                return self.get_file(fid)
            if m == "DELETE":
                with st.lock:
                    if fid not in st.files or st.files[fid].get("hidden"):
                        raise ApiError(404, "File not found: %s." % fid, "notFound")
                    st.delete(fid)
                    st.dump()
                return self.send(204, b"", ctype="text/plain")
        if p == "/upload/drive/v3/files":
            if m == "POST" and self.q.get("uploadType") == "resumable":
                return self.upload_start()
            if m == "PUT" and self.q.get("upload_id"):
                return self.upload_put(self.q["upload_id"])
        raise ApiError(404, "Not Found", "notFound")

    def list_files(self):
        st, q = self.st, self.q
        preds = parse_q(q.get("q", ""))
        try:
            size = int(q.get("pageSize") or 100)
        except ValueError:
            raise ApiError(400, "Invalid pageSize", "invalid")
        size = max(1, min(size, 1000))
        start = 0
        if q.get("pageToken"):
            try:
                start = int(q["pageToken"].replace("tok", ""))
            except ValueError:
                raise ApiError(400, "Invalid Value", "invalid")
        with st.lock:
            for k, v in preds:
                if k == "parent" and st.resolve(v) != ROOT_ID and (st.resolve(v) not in st.files
                                                                 or st.files[st.resolve(v)].get("hidden")):
                    raise ApiError(404, "File not found: %s." % v, "notFound")
            res = []
            for f in sorted(st.files.values(), key=lambda f: (f["seq"], f["id"])):
                ok = not f.get("hidden")
                for k, v in preds:
                    if k == "parent" and st.resolve(v) not in f["parents"]:
                        ok = False
                    elif k == "name" and f["name"] != v:
                        ok = False
                    elif k == "mimeeq" and f["mimeType"] != v:
                        ok = False
                    elif k == "mimene" and f["mimeType"] == v:
                        ok = False
                    elif k == "trashed" and v:
                        ok = False
                if ok:
                    res.append(f)
            page = res[start:start + size]
            out = {"kind": "drive#fileList", "incompleteSearch": False,
                   "files": [st.file_json(f) for f in page]}
            if start + size < len(res):
                out["nextPageToken"] = "tok%d" % (start + size)
        self.send_json(200, out)

    def get_file(self, fid):
        st = self.st
        with st.lock:
            f = st.files.get(fid)
            if f is None or f.get("hidden"):
                raise ApiError(404, "File not found: %s." % fid, "notFound")
            f = dict(f)
        if self.q.get("alt") != "media":
            return self.send_json(200, st.file_json(f))
        if f["mimeType"] == FOLDER:
            raise ApiError(403, "Only files with binary content can be downloaded.", "fileNotDownloadable")
        total = f["size"]
        a, b, status, hdrs = 0, total - 1, 200, {}
        rg = self.headers.get("Range")
        if rg:
            mr = re.fullmatch(r"bytes=(\d*)-(\d*)", rg.strip())
            if mr and (mr.group(1) or mr.group(2)):
                if mr.group(1):
                    a = int(mr.group(1))
                    b = min(int(mr.group(2)), total - 1) if mr.group(2) else total - 1
                else:
                    a = max(0, total - int(mr.group(2)))
                if a >= total or a > b:
                    return self.send(416, b"", headers={"Content-Range": "bytes */%d" % total})
                status = 206
                hdrs["Content-Range"] = "bytes %d-%d/%d" % (a, b, total)
        n = max(0, b - a + 1) if total else 0
        self._status = status
        self.send_response(status)
        self.send_header("Content-Type", f["mimeType"])
        self.send_header("Content-Length", str(n))
        self.send_header("Accept-Ranges", "bytes")
        for k, v in hdrs.items():
            self.send_header(k, v)
        self.end_headers()
        if self.command == "HEAD" or n == 0:
            return
        with open(st.blob(fid), "rb") as fh:
            fh.seek(a)
            left = n
            while left > 0:
                data = fh.read(min(IO, left))
                if not data:
                    break
                self.wfile.write(data)
                left -= len(data)

    # ---- resumable upload --------------------------------------------
    def upload_start(self):
        st = self.st
        body = self.read_json()
        with st.lock:
            for p in [st.resolve(x) for x in (body.get("parents") or ["root"])]:
                if p != ROOT_ID and (p not in st.files or st.files[p]["mimeType"] != FOLDER):
                    raise ApiError(404, "File not found: %s." % p, "notFound")
            uid = "AEnB2U" + secrets.token_urlsafe(32)
            tmp = os.path.join(st.dir, "tmp", uid.replace("/", "_"))
            open(tmp, "wb").close()
            st.uploads[uid] = {"id": uid, "name": body.get("name"), "parents": body.get("parents"),
                               "mime": body.get("mimeType") or self.headers.get("X-Upload-Content-Type"),
                               "tmp": tmp, "offset": 0, "lock": threading.Lock(), "done": None}
        host = self.headers.get("Host") or "%s:%s" % self.server.server_address[:2]
        loc = "http://%s/upload/drive/v3/files?uploadType=resumable&upload_id=%s" % (host, urllib.parse.quote(uid))
        self.send(200, b"", headers={"Location": loc, "X-GUploader-UploadID": uid})

    def upload_put(self, uid):
        st = self.st
        with st.lock:
            s = st.uploads.get(uid)
        if s is None:
            raise ApiError(404, "Upload session not found.", "notFound")
        with s["lock"]:
            return self._upload_put_locked(s)

    def _incomplete(self, s):
        h = {}
        if s["offset"] > 0:
            h["Range"] = "bytes=0-%d" % (s["offset"] - 1)
        self.send(308, b"", ctype="text/plain", headers=h)

    def _upload_put_locked(self, s):
        st = self.st
        if s["done"]:
            self.drain()
            with st.lock:
                return self.send_json(200, st.file_json(st.files[s["done"]])) if s["done"] in st.files \
                    else self.send_json(404, {"error": {"code": 404, "message": "gone",
                                                        "errors": [{"reason": "notFound"}]}})
        clen = self._remaining if not self._chunked else None
        cr = self.headers.get("Content-Range")
        total = None
        if cr is None:
            # simple upload: full body is the whole file
            a, simple = 0, True
            total = clen
            s["offset"] = 0
            open(s["tmp"], "wb").close()
        else:
            simple = False
            m1 = re.fullmatch(r"bytes\s+\*/(\d+|\*)", cr.strip())
            m2 = re.fullmatch(r"bytes\s+(\d+)-(\d+)/(\d+|\*)", cr.strip())
            if m1:
                self.drain()
                return self._incomplete(s)
            if not m2:
                raise ApiError(400, "Invalid Content-Range header.", "badRequest")
            a, b = int(m2.group(1)), int(m2.group(2))
            total = None if m2.group(3) == "*" else int(m2.group(3))
            if clen is not None and clen != b - a + 1:
                raise ApiError(400, "Content-Length does not match Content-Range.", "badRequest")
            if b < a or (total is not None and b + 1 > total):
                raise ApiError(400, "Invalid Content-Range header.", "badRequest")
            if a != s["offset"]:
                self.drain()
                return self._incomplete(s)
            final = total is not None and b + 1 == total
            if not final and (b - a + 1) % CHUNK_UNIT != 0:
                raise ApiError(400, "Chunk size must be a multiple of 262144 bytes.", "badRequest")
        n_expected = clen if clen is not None else 0
        with st.lock:
            if st.used() + a + n_expected > st.quota or (total is not None and st.used() + total > st.quota):
                self.drain()
                try:
                    os.remove(s["tmp"])
                except OSError:
                    pass
                st.uploads.pop(s["id"], None)
                raise ApiError(403, "The user's Drive storage quota has been exceeded.", "storageQuotaExceeded")
        got = 0
        with open(s["tmp"], "ab") as fh:
            for piece in self.iter_body():
                fh.write(piece)
                got += len(piece)
                with st.lock:
                    st.upload_bytes += len(piece)
        s["offset"] = a + got
        if total is None and simple:
            total = s["offset"]
        if total is not None and s["offset"] == total:
            with st.lock:
                f = st.new_file(s["name"], s["mime"], s["parents"])
                shutil.move(s["tmp"], st.blob(f["id"]))
                f["size"] = total
                s["done"] = f["id"]
                st.uploads_completed += 1
                st.dump()
                return self.send_json(200, st.file_json(f))
        self._incomplete(s)


def make_server(args):
    state = State(args)

    class H(Handler):
        st = state
    srv = ThreadingHTTPServer((args.host, args.port), H)
    srv.daemon_threads = True
    srv.state = state
    return srv


# ---------------------------------------------------------------------------
# self-test
# ---------------------------------------------------------------------------
def self_test(port):
    args = argparse.Namespace(host="127.0.0.1", port=port, state_dir=tempfile.mkdtemp(prefix="fakedrive-st-"),
                              client_id="fake-client.apps.googleusercontent.com", client_secret="fake-secret",
                              quota_bytes=10 * 1024 ** 3)
    srv = make_server(args)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    ok = [0]

    def req(method, path, body=None, headers=None):
        c = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
        c.request(method, path, body=body, headers=headers or {})
        r = c.getresponse()
        data = r.read()
        h = {k.lower(): v for k, v in r.getheaders()}
        c.close()
        return r.status, h, data

    def check(name, cond):
        if not cond:
            raise AssertionError("FAIL: " + name)
        ok[0] += 1
        print("ok  ", name)

    def js(data):
        return json.loads(data) if data else None

    try:
        ru = "http://127.0.0.1:9/cb"
        ver = secrets.token_urlsafe(48)
        chal = base64.urlsafe_b64encode(hashlib.sha256(ver.encode()).digest()).rstrip(b"=").decode()

        def auth(**over):
            p = dict(client_id=args.client_id, redirect_uri=ru, response_type="code", scope=SCOPE, state="st1",
                     code_challenge=chal, code_challenge_method="S256", access_type="offline", prompt="consent")
            p.update(over)
            s, h, _ = req("GET", "/o/oauth2/v2/auth?" + urllib.parse.urlencode(p))
            return s, urllib.parse.parse_qs(urllib.parse.urlsplit(h["location"]).query)
        s, qs = auth(scope="https://www.googleapis.com/auth/drive")
        check("auth bad scope -> invalid_scope", s == 302 and qs["error"] == ["invalid_scope"])
        s, qs = auth(code_challenge_method="plain")
        check("auth plain -> invalid_request", qs["error"] == ["invalid_request"])
        s, qs = auth()
        check("auth ok redirects with code+state", s == 302 and qs["state"] == ["st1"] and "code" in qs)
        code = qs["code"][0]

        def tok(**kw):
            f = dict(grant_type="authorization_code", code=code, client_id=args.client_id,
                     client_secret="fake-secret", redirect_uri=ru, code_verifier=ver)
            f.update(kw)
            return req("POST", "/token", urllib.parse.urlencode(f).encode(),
                       {"Content-Type": "application/x-www-form-urlencoded"})
        s, _, d = tok(client_secret="nope")
        check("token wrong secret -> 401 invalid_client", s == 401 and js(d)["error"] == "invalid_client")
        s, _, d = tok(code_verifier="wrong")
        check("token wrong verifier -> 400 invalid_grant", s == 400 and js(d)["error"] == "invalid_grant")
        s, qs = auth()
        code = qs["code"][0]
        s, _, d = tok(redirect_uri="http://evil/cb")
        check("token redirect mismatch -> 400", s == 400)
        s, qs = auth()
        code = qs["code"][0]
        s, _, d = tok()
        t = js(d)
        check("token exchange ok", s == 200 and t["token_type"] == "Bearer" and t["expires_in"] == 3599
              and t["refresh_token"])
        s, _, d = tok()
        check("code single-use", s == 400)
        H = {"Authorization": "Bearer " + t["access_token"]}
        JH = dict(H, **{"Content-Type": "application/json"})

        s, _, d = req("GET", "/drive/v3/about?fields=user,storageQuota")
        check("no bearer -> 401", s == 401 and js(d)["error"]["code"] == 401)
        s, _, d = req("GET", "/drive/v3/about", headers=H)
        check("about", s == 200 and js(d)["user"]["emailAddress"] == "e2e@example.com")

        def mk(name, parent="root", mime=FOLDER):
            s, _, d = req("POST", "/drive/v3/files", json.dumps({"name": name, "mimeType": mime, "parents": [parent]}).encode(), JH)
            assert s == 200, d
            return js(d)
        top = mk("backups")
        sub = mk("it's \\ here", top["id"])
        for i in range(4):
            mk("f%d" % i, top["id"])

        def ls(q, **kw):
            p = dict(q=q, spaces="drive", **kw)
            s, _, d = req("GET", "/drive/v3/files?" + urllib.parse.urlencode(p), headers=H)
            return s, js(d)
        s, r = ls("'root' in parents and trashed = false and mimeType = '%s' and name = 'backups'" % FOLDER)
        check("list root by name", s == 200 and [f["id"] for f in r["files"]] == [top["id"]])
        s, r = ls("name = 'it\\'s \\\\ here' and '%s' in parents" % top["id"])
        check("list with escaped name", [f["id"] for f in r["files"]] == [sub["id"]])
        seen, tokn = [], None
        pages = 0
        while True:
            s, r = ls("'%s' in parents and mimeType = '%s'" % (top["id"], FOLDER), pageSize=2,
                      **({"pageToken": tokn} if tokn else {}))
            seen += [f["id"] for f in r["files"]]
            pages += 1
            tokn = r.get("nextPageToken")
            if not tokn:
                break
        check("pagination (5 folders, pageSize 2 -> 3 pages)", len(seen) == 5 and pages == 3 and len(set(seen)) == 5)

        # resumable upload: 256K + 256K + 100000
        data = os.urandom(2 * CHUNK_UNIT + 100000)
        total = len(data)
        s, h, _ = req("POST", "/upload/drive/v3/files?uploadType=resumable",
                      json.dumps({"name": "dump.bin", "parents": [top["id"]]}).encode(),
                      dict(JH, **{"X-Upload-Content-Length": str(total)}))
        loc = h["location"]
        check("resumable start -> Location", s == 200 and "upload_id=" in loc)
        path = loc.split("127.0.0.1:%d" % port)[1]

        def put(a, b, tot=None, body=None):
            body = data[a:b + 1] if body is None else body
            return req("PUT", path, body, dict(H, **{"Content-Range": "bytes %d-%d/%s" % (a, b, tot if tot else total)}))
        s, h, _ = put(0, CHUNK_UNIT - 1)
        check("chunk1 -> 308 Range 0-262143", s == 308 and h["range"] == "bytes=0-%d" % (CHUNK_UNIT - 1))
        s, h, _ = put(0, CHUNK_UNIT - 1)
        check("wrong offset -> 308 with real range", s == 308 and h["range"] == "bytes=0-%d" % (CHUNK_UNIT - 1))
        s, h, _ = req("PUT", path, b"", dict(H, **{"Content-Range": "bytes */%d" % total}))
        check("status query -> 308", s == 308 and h["range"] == "bytes=0-%d" % (CHUNK_UNIT - 1))
        s, _, d = put(CHUNK_UNIT, CHUNK_UNIT + 1000 - 1)
        check("non-multiple non-final chunk -> 400", s == 400)
        s, h, _ = put(CHUNK_UNIT, 2 * CHUNK_UNIT - 1)
        check("chunk2 -> 308 Range 0-524287", s == 308 and h["range"] == "bytes=0-%d" % (2 * CHUNK_UNIT - 1))
        s, _, d = put(2 * CHUNK_UNIT, total - 1)
        up = js(d)
        check("final chunk -> 200 file json", s == 200 and up["name"] == "dump.bin" and up["size"] == str(total)
              and up["parents"] == [top["id"]])
        s, _, d = req("GET", "/drive/v3/files/%s?alt=media" % up["id"], headers=H)
        check("download matches", s == 200 and d == data)
        s, h, d = req("GET", "/drive/v3/files/%s?alt=media" % up["id"], headers=dict(H, Range="bytes=10-19"))
        check("range download", s == 206 and d == data[10:20] and h["content-range"] == "bytes 10-19/%d" % total)
        s, _, d = req("GET", "/drive/v3/files/%s" % up["id"], headers=H)
        check("metadata get", s == 200 and js(d)["id"] == up["id"])

        # simple PUT upload
        s, h, _ = req("POST", "/upload/drive/v3/files?uploadType=resumable", json.dumps({"name": "small.txt"}).encode(), JH)
        s, _, d = req("PUT", h["location"].split("127.0.0.1:%d" % port)[1], b"hello", H)
        check("simple PUT upload", s == 200 and js(d)["size"] == "5")

        s, _, d = req("GET", "/__control/stats")
        st = js(d)
        check("stats", st["files"] == 2 and st["folders"] == 6 and st["uploads_completed"] == 2
              and st["upload_bytes_received"] >= total + 5 and st["bytes"] == total + 5)
        s, _, d = req("GET", "/__control/tree")
        paths = [x["path"] for x in js(d)]
        check("tree paths", "backups/dump.bin" in paths and "backups/it's \\ here" in paths)
        req("POST", "/__control/reset-stats")
        check("reset-stats", js(req("GET", "/__control/stats")[2])["uploads_completed"] == 0)

        s, _, _ = req("DELETE", "/drive/v3/files/%s" % top["id"], headers=H)
        check("delete folder -> 204", s == 204)
        s, _, d = req("GET", "/drive/v3/files/%s" % up["id"], headers=H)
        check("child gone -> 404 notFound", s == 404 and js(d)["error"]["errors"][0]["reason"] == "notFound")
        st = js(req("GET", "/__control/stats")[2])
        check("only small.txt left", st["folders"] == 0 and st["files"] == 1)

        # fail injection
        req("POST", "/__control/fail?count=2&status=503")
        r1 = req("GET", "/drive/v3/about", headers=H)[0]
        r2 = req("POST", "/upload/drive/v3/files?uploadType=resumable", b"{}", JH)[0]
        r3 = req("GET", "/drive/v3/about", headers=H)[0]
        check("fail injection 503,503,200", (r1, r2, r3) == (503, 503, 200))

        # drive.file: a user's own folder is invisible until picked (Google Picker grant)
        uf = js(req("POST", "/__control/user-folder?name=System")[2])
        s, _, _ = req("GET", "/drive/v3/files/%s?fields=id,name,mimeType,trashed" % uf["id"], headers=H)
        check("user folder hidden before the Picker -> 404", s == 404)
        s, _, _ = req("POST", "/drive/v3/files", json.dumps({"name": "x", "mimeType": FOLDER, "parents": [uf["id"]]}).encode(), JH)
        check("cannot create inside a hidden folder -> 404", s == 404)
        req("POST", "/__control/grant?id=%s" % uf["id"])
        s, _, d = req("GET", "/drive/v3/files/%s?fields=id,name,mimeType,trashed" % uf["id"], headers=H)
        check("picked folder visible with its name", s == 200 and js(d)["name"] == "System" and js(d)["mimeType"] == FOLDER)
        s, _, d = req("POST", "/drive/v3/files", json.dumps({"name": "metrial-backups", "mimeType": FOLDER, "parents": [uf["id"]]}).encode(), JH)
        check("folder created inside the picked folder", s == 200)

        # quota
        req("POST", "/__control/quota?bytes=1000000")
        s, h, _ = req("POST", "/upload/drive/v3/files?uploadType=resumable", json.dumps({"name": "big"}).encode(), JH)
        s, _, d = req("PUT", h["location"].split("127.0.0.1:%d" % port)[1], os.urandom(2000000), H)
        check("quota exceeded -> 403 storageQuotaExceeded",
              s == 403 and js(d)["error"]["errors"][0]["reason"] == "storageQuotaExceeded")
        req("POST", "/__control/quota?bytes=%d" % (10 * 1024 ** 3))

        # revoke
        req("POST", "/__control/revoke")
        s, _, _ = req("GET", "/drive/v3/about", headers=H)
        check("after revoke access token -> 401", s == 401)
        s, _, d = req("POST", "/token", urllib.parse.urlencode(
            dict(grant_type="refresh_token", refresh_token=t["refresh_token"], client_id=args.client_id,
                 client_secret="fake-secret")).encode(), {"Content-Type": "application/x-www-form-urlencoded"})
        check("refresh after revoke -> invalid_grant", s == 400 and js(d)["error"] == "invalid_grant"
              and js(d)["error_description"] == "Token has been expired or revoked.")
        print("SELF-TEST PASSED (%d checks)" % ok[0])
        return 0
    except AssertionError as e:
        print(e)
        return 1
    finally:
        srv.shutdown()
        shutil.rmtree(args.state_dir, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser(description="Fake Google OAuth + Drive v3 server")
    ap.add_argument("--port", type=int, default=8090)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--state-dir", default=None)
    ap.add_argument("--client-id", default="fake-client.apps.googleusercontent.com")
    ap.add_argument("--client-secret", default="fake-secret")
    ap.add_argument("--quota-bytes", type=int, default=10 * 1024 ** 3)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        sys.exit(self_test(args.port))
    if not args.state_dir:
        args.state_dir = tempfile.mkdtemp(prefix="fakedrive-")
    srv = make_server(args)
    sys.stderr.write("fakedrive listening on %s:%d state-dir=%s\n" % (args.host, args.port, args.state_dir))
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
