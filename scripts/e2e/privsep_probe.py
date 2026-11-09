#!/usr/bin/env python3
"""Hand-crafted requests to the metrial helper socket (scripts/e2e/steps/97-privsep.sh).

  privsep_probe.py SOCKET 'REQUEST-JSON' [FILE]   -> prints the helper's answer (JSON) and exits 0
                                                    when it answered; FILE is attached as an fd

Exit codes: 0 answered, 2 could not connect (prints the error), 3 connected but the helper closed
the connection without answering (the SO_PEERCRED refusal). The request is wrapped in the
protocol envelope {"v":1,"req":...} and framed as a 4-byte big-endian length + JSON.
"""
import json
import os
import socket
import struct
import sys


def main() -> int:
    path, req = sys.argv[1], sys.argv[2]
    body = json.dumps({"v": 1, "req": json.loads(req)}).encode()
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(30)
    try:
        s.connect(path)
    except OSError as e:
        print(f"CONNECT_ERROR: {e}")
        return 2
    header = struct.pack(">I", len(body))
    fds = []
    if len(sys.argv) > 3:
        fds.append(os.open(sys.argv[3], os.O_RDONLY))
    try:
        if fds:
            s.sendmsg([header], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, struct.pack("i" * len(fds), *fds))])
        else:
            s.sendall(header)
        s.sendall(body)
    except OSError as e:
        print(f"NO_ANSWER: {e}")
        return 3
    data = b""
    while len(data) < 4:
        try:
            chunk = s.recv(4 - len(data))
        except OSError as e:
            print(f"NO_ANSWER: {e}")
            return 3
        if not chunk:
            print("NO_ANSWER: closed")
            return 3
        data += chunk
    (n,) = struct.unpack(">I", data)
    reply = b""
    while len(reply) < n:
        chunk = s.recv(n - len(reply))
        if not chunk:
            break
        reply += chunk
    print(reply.decode(errors="replace"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
