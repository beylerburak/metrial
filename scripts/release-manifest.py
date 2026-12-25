#!/usr/bin/env python3
"""The release list the panel reads (releases.json), built from CHANGELOG.md.

  release-manifest.py notes  --version X.Y.Z
      prints that release's section of the changelog
  release-manifest.py build  --version X.Y.Z --binaries DIR --out FILE [--base-url URL]
      writes releases.json: the dated sections up to X.Y.Z, newest first, with the downloads of
      DIR/metrial-X.Y.Z-<arch>-linux for the newest
  release-manifest.py verify --manifest FILE --signature FILE
      checks the signature against the public keys built into the panel

All fail when X.Y.Z has no dated section. Standard library only; verify needs openssl.
Used by .github/workflows/release.yml (docs/development.md, "Cutting a release").
"""

import argparse
import base64
import datetime
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
KEYS_SOURCE = ROOT / "src/core/updates/manifest.rs"
ARCHES = ("x86_64", "aarch64")
DOWNLOADS = "https://github.com/beylerburak/metrial/releases/download"
# The limits of src/core/updates/manifest.rs.
MAX_RELEASES = 30
MAX_NOTES_BYTES = 64 * 1024
MAX_MANIFEST_BYTES = 1024 * 1024
STABLE = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
HEADING = re.compile(rf"^## \[({STABLE})\] - ([0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}})\s*$")


class Fail(Exception):
    pass


def number(version):
    if not re.fullmatch(STABLE, version):
        raise Fail(f"{version!r} is not a stable version (X.Y.Z)")
    return tuple(int(part) for part in version.split("."))


def sections(text):
    """(version, date, notes) of every dated release, newest first."""
    found = []
    current = None
    for line in text.splitlines():
        if line.startswith("## "):
            current = None
            match = HEADING.match(line)
            if match:
                date = match.group(5)
                try:
                    datetime.date.fromisoformat(date)
                except ValueError:
                    continue
                current = (match.group(1), date, [])
                found.append(current)
        elif current and not (line.startswith("[") and "]: http" in line):
            current[2].append(line)
    releases = [(v, d, "\n".join(lines).strip()) for v, d, lines in found]
    versions = [v for v, _, _ in releases]
    if len(versions) != len(set(versions)):
        raise Fail("a version has two sections in the changelog")
    return sorted(releases, key=lambda r: number(r[0]), reverse=True)


def releases_up_to(version, changelog):
    wanted = number(version)
    releases = [r for r in sections(changelog) if number(r[0]) <= wanted]
    if not releases or releases[0][0] != version:
        raise Fail(f"CHANGELOG.md has no dated section `## [{version}] - YYYY-MM-DD`")
    if not releases[0][2]:
        raise Fail(f"the section of {version} is empty")
    return releases[:MAX_RELEASES]


def manifest(version, changelog, binaries, base_url):
    """The bytes of releases.json."""
    releases = []
    for name, date, notes in releases_up_to(version, changelog):
        if len(notes.encode()) > MAX_NOTES_BYTES:
            raise Fail(f"the notes of {name} are longer than {MAX_NOTES_BYTES} bytes")
        releases.append({"version": name, "date": date, "notes": notes})
    assets = {}
    for arch in ARCHES:
        file = f"metrial-{version}-{arch}-linux"
        path = pathlib.Path(binaries) / file
        if not path.is_file():
            raise Fail(f"{path} is missing")
        assets[arch] = {
            "url": f"{base_url.rstrip('/')}/{file}",
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }
    releases[0]["assets"] = assets
    out = json.dumps({"schema": 1, "releases": releases}, ensure_ascii=False, indent=1)
    out = (out + "\n").encode()
    if len(out) > MAX_MANIFEST_BYTES:
        raise Fail("releases.json would be larger than the panel reads")
    return out


def public_keys(source):
    block = re.search(r"PUBLIC_KEYS: \[&str; [0-9]+\] = \[(.*?)\];", source, re.S)
    keys = re.findall(r'"([A-Za-z0-9+/]{43}=)"', block.group(1)) if block else []
    if not keys:
        raise Fail("no public keys found in the source")
    return keys


def verify(manifest_path, signature_path, keys):
    signature = base64.b64decode(pathlib.Path(signature_path).read_text().strip(), validate=True)
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "signature").write_bytes(signature)
        for key in keys:
            # SubjectPublicKeyInfo of a raw Ed25519 key.
            der = bytes.fromhex("302a300506032b6570032100") + base64.b64decode(key)
            pem = base64.encodebytes(der).decode()
            (tmp / "key.pem").write_text(
                f"-----BEGIN PUBLIC KEY-----\n{pem}-----END PUBLIC KEY-----\n"
            )
            result = subprocess.run(
                ["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", str(tmp / "key.pem"),
                 "-rawin", "-in", str(manifest_path), "-sigfile", str(tmp / "signature")],
                capture_output=True,
            )
            if result.returncode == 0:
                return
    raise Fail("the signature matches none of the public keys built into the panel")


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    notes = commands.add_parser("notes")
    build = commands.add_parser("build")
    check = commands.add_parser("verify")
    for command in (notes, build):
        command.add_argument("--version", required=True)
        command.add_argument("--changelog", default=ROOT / "CHANGELOG.md")
    build.add_argument("--binaries", required=True)
    build.add_argument("--out", required=True)
    build.add_argument("--base-url")
    check.add_argument("--manifest", required=True)
    check.add_argument("--signature", required=True)
    check.add_argument("--keys", default=KEYS_SOURCE)
    args = parser.parse_args(argv)
    try:
        if args.command == "verify":
            keys = public_keys(pathlib.Path(args.keys).read_text())
            verify(args.manifest, args.signature, keys)
            print("signature ok")
            return 0
        changelog = pathlib.Path(args.changelog).read_text()
        if args.command == "notes":
            print(releases_up_to(args.version, changelog)[0][2])
        else:
            base_url = args.base_url or f"{DOWNLOADS}/v{args.version}"
            data = manifest(args.version, changelog, args.binaries, base_url)
            pathlib.Path(args.out).write_bytes(data)
        return 0
    except (Fail, OSError, ValueError) as error:
        print(f"release-manifest: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
