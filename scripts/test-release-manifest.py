#!/usr/bin/env python3
"""Tests of scripts/release-manifest.py (python3 -I scripts/test-release-manifest.py)."""

import base64
import hashlib
import importlib.util
import json
import pathlib
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("release_manifest", HERE / "release-manifest.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

CHANGELOG = """# Changelog

## [Unreleased]

- not yet

## [0.10.0] - 2027-03-01

### Added

- ten

## [0.2.0] - 2027-01-10

- two

## [0.1.0] - 2026-12-26

First.

[0.1.0]: https://example.test
"""


class ReleaseManifest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = pathlib.Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)

    def binaries(self, version):
        for arch in tool.ARCHES:
            (self.dir / f"metrial-{version}-{arch}-linux").write_bytes(arch.encode())

    def test_lists_dated_releases_up_to_the_version_newest_first(self):
        self.binaries("0.2.0")
        data = json.loads(tool.manifest("0.2.0", CHANGELOG, self.dir, "https://x.test/v0.2.0/"))
        self.assertEqual(data["schema"], 1)
        self.assertEqual([r["version"] for r in data["releases"]], ["0.2.0", "0.1.0"])
        self.assertEqual(data["releases"][0]["notes"], "- two")
        self.assertEqual(data["releases"][1]["notes"], "First.")
        self.assertNotIn("assets", data["releases"][1])
        self.assertEqual(
            data["releases"][0]["assets"]["aarch64"],
            {
                "url": "https://x.test/v0.2.0/metrial-0.2.0-aarch64-linux",
                "sha256": hashlib.sha256(b"aarch64").hexdigest(),
            },
        )

    def test_keeps_at_most_thirty(self):
        changelog = "".join(f"## [0.{i}.0] - 2027-01-01\n\n- {i}\n\n" for i in range(40))
        self.binaries("0.39.0")
        data = json.loads(tool.manifest("0.39.0", changelog, self.dir, "https://x.test"))
        self.assertEqual(len(data["releases"]), 30)
        self.assertEqual(data["releases"][0]["version"], "0.39.0")

    def test_fails_without_a_dated_section(self):
        self.binaries("0.3.0")
        for version, changelog in [
            ("0.3.0", CHANGELOG),
            ("0.3.0", "## [0.3.0] - Unreleased\n\n- x\n"),
            ("0.3.0", "## [0.3.0] - 2027-13-01\n\n- x\n"),
            ("0.3.0", "## [0.3.0] - 2027-01-01\n\n## [0.2.0] - 2026-01-01\n\n- x\n"),
            ("0.3.0-rc.1", CHANGELOG),
        ]:
            with self.assertRaises(tool.Fail, msg=changelog[:40]):
                tool.manifest(version, changelog, self.dir, "https://x.test")

    def test_fails_without_both_binaries(self):
        (self.dir / "metrial-0.2.0-x86_64-linux").write_bytes(b"x")
        with self.assertRaises(tool.Fail):
            tool.manifest("0.2.0", CHANGELOG, self.dir, "https://x.test")

    def test_the_repository_changelog_has_the_version_of_cargo_toml(self):
        cargo = (tool.ROOT / "Cargo.toml").read_text()
        version = cargo.split('\nversion = "', 1)[1].split('"', 1)[0]
        if "-" not in version:
            tool.releases_up_to(version, (tool.ROOT / "CHANGELOG.md").read_text())

    def test_reads_the_two_keys_from_the_source(self):
        self.assertEqual(len(tool.public_keys(tool.KEYS_SOURCE.read_text())), 2)

    def test_verifies_an_openssl_signature_with_either_key(self):
        def openssl(*args):
            return subprocess.run(["openssl", *args], check=True, capture_output=True).stdout

        keys = []
        for name in ("one", "two", "stranger"):
            openssl("genpkey", "-algorithm", "ed25519", "-out", str(self.dir / name))
            der = openssl("pkey", "-in", str(self.dir / name), "-pubout", "-outform", "DER")
            keys.append(base64.b64encode(der[-32:]).decode())
        manifest = self.dir / "releases.json"
        manifest.write_text('{"schema":1}\n')
        signature = self.dir / "releases.json.sig"

        def sign(name):
            raw = openssl("pkeyutl", "-sign", "-rawin", "-inkey", str(self.dir / name),
                          "-in", str(manifest))
            signature.write_text(base64.b64encode(raw).decode() + "\n")

        for name in ("one", "two"):
            sign(name)
            tool.verify(manifest, signature, keys[:2])
        sign("stranger")
        with self.assertRaises(tool.Fail):
            tool.verify(manifest, signature, keys[:2])
        sign("one")
        manifest.write_text('{"schema":2}\n')
        with self.assertRaises(tool.Fail):
            tool.verify(manifest, signature, keys[:2])


if __name__ == "__main__":
    unittest.main()
