# SPDX-License-Identifier: Apache-2.0
"""Offline verification with a disposable signing key and a fake draft."""
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
import apple
import mac
import publish

TAG = "v1.2.3-beta.1"
SHA = "a" * 40


class ReleaseMetadataTest(unittest.TestCase):
    def test_latest_release_declares_sync_rules(self):
        root = Path(__file__).resolve().parents[2]
        source = (root / "crates/engramma-core/src/cell/material.rs").read_text()
        rules = re.search(r"^pub const DERIVED_RULES: u32 = ([0-9]+);", source, re.M)
        self.assertIsNotNone(rules)
        notes = (root / "CHANGELOG.md").read_text()
        latest = re.split(r"^## (?=\[[0-9])", notes, maxsplit=2, flags=re.M)[1]
        self.assertEqual(re.findall(r"^sync-rules:.*$", latest, re.M),
                         [f"sync-rules: {rules.group(1)}"])


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.private = self.root / "key"
        self.key = self.root / "public"
        subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout",
                        "-out", self.private], check=True)
        subprocess.run(["openssl", "pkey", "-in", self.private, "-pubout", "-out", self.key], check=True)
        (self.root / mac.ARCHIVE).write_bytes(b"test archive")
        h = mac.digest(self.root / mac.ARCHIVE)
        (self.root / mac.CHECKSUM).write_text(f"{h} *{mac.ARCHIVE}\n\n")
        self.data = {
            "announcement_tag": TAG, "releases": [{"app_version": TAG[1:]}],
            "artifacts": {mac.ARCHIVE: {"checksums": {"sha256": h}, "target_triples": [mac.TRIPLE]},
                          mac.CHECKSUM: {}},
        }
        self.sign()

    def sign(self):
        (self.root / mac.MANIFEST).write_text(json.dumps(self.data))
        msg = mac.statement(self.root, TAG, SHA)
        (self.root / mac.STATEMENT).write_bytes(msg)
        subprocess.run(["openssl", "dgst", "-sha256", "-sign", self.private, "-out",
                        self.root / mac.SIGNATURE], input=msg, check=True)

    def verify(self, tag=TAG, sha=SHA):
        mac.verify(self.root, tag, sha, self.key)

    def test_apple_receipt_requires_acceptance_and_same_binary(self):
        binary = self.root / mac.ARCHIVE
        receipt = self.root / "receipt.json"
        result = dict(id="test", status="Invalid", binary_sha256=mac.digest(binary))
        receipt.write_text(json.dumps(result))
        with self.assertRaises(SystemExit):
            apple.check_receipt(receipt, binary)
        result["status"] = "Accepted"
        receipt.write_text(json.dumps(result))
        apple.check_receipt(receipt, binary)
        binary.write_bytes(b"changed")
        with self.assertRaises(SystemExit):
            apple.check_receipt(receipt, binary)

    def test_repack_updates_archive_sidecar_and_manifest(self):
        directory = self.root / "distrib"
        package = directory / apple.ROOT
        package.mkdir(parents=True)
        (package / "engramma").write_bytes(b"signed")
        (directory / mac.ARCHIVE).write_bytes(b"test archive")
        source = self.root / "mac-dist.json"
        source.write_text(json.dumps(self.data))
        apple.repack(source, directory)
        checksum = mac.digest(directory / mac.ARCHIVE)
        self.assertEqual(json.loads(source.read_text())["artifacts"][mac.ARCHIVE]["checksums"],
                         {"sha256": checksum})
        self.assertEqual((directory / mac.CHECKSUM).read_text().strip(), f"{checksum} *{mac.ARCHIVE}")
        with apple.tarfile.open(directory / mac.ARCHIVE) as tar:
            self.assertEqual(tar.extractfile(apple.ROOT + "/engramma").read(), b"signed")

    def test_signature_and_replay(self):
        self.verify()
        with self.assertRaises(SystemExit):
            self.verify(sha="b" * 40)
        with self.assertRaises(SystemExit):
            self.verify(tag="v1.2.3")
        with self.assertRaises(subprocess.CalledProcessError):
            mac.verify(self.root, TAG, SHA)

    def test_tampering(self):
        for name in mac.FILES:
            with self.subTest(name=name):
                f = self.root / name
                original = f.read_bytes()
                f.write_bytes(bytes([original[0] ^ 1]) + original[1:])
                with self.assertRaises((SystemExit, subprocess.CalledProcessError)):
                    self.verify()
                f.write_bytes(original)

    def test_signed_but_inconsistent(self):
        self.data["artifacts"][mac.ARCHIVE]["checksums"]["sha256"] = "0" * 64
        self.sign()
        with self.assertRaises(SystemExit):
            self.verify()

    def test_resume_and_reject_unexpected_asset(self):
        manifest = dict(self.data, announcement_github_body="sync-rules: 14",
                        announcement_title="Test", announcement_is_prerelease=True)
        items = dict(self.data["artifacts"])
        for name in ["engramma-cli-installer.sh", "engramma-cli-installer.ps1", "sha256.sum",
                     *(name for name in publish.ARCHIVES if name != mac.ARCHIVE)]:
            (self.root / name).write_bytes(b"fixture")
            items[name] = {"checksums": {"sha256": mac.digest(self.root / name)}}
            if name in publish.ARCHIVES:
                (self.root / (name + ".sha256")).write_text(f"{mac.digest(self.root / name)} *{name}\n")
                items[name + ".sha256"] = {}
        manifest["artifacts"] = items
        (self.root / "dist-manifest.json").write_text(json.dumps(manifest))
        def asset(name):
            return dict(name=name, state="uploaded", digest="sha256:" + mac.digest(self.root / name))
        assets = [asset(name) for name in (*mac.FILES, "sha256.sum")]
        release = dict(id=1, assets=assets)
        calls = []
        def api(*args, **kwargs):
            calls.append(args)
            if args[0] == "release":
                self.assertEqual(args[1], "upload")
                self.assertNotIn(self.root / "sha256.sum", args)
                assets.extend(asset(path.name) for path in args[5:])
            else:
                self.assertEqual(args[2], "PATCH")
                self.assertFalse(json.loads(kwargs["input"])["draft"])
        with patch.object(publish, "gh", api), patch.object(publish, "draft", return_value=release), \
                patch.object(publish, "verify", lambda *a: self.verify()):
            assets.append(asset("public"))
            with self.assertRaises(SystemExit):
                publish.complete(self.root, TAG, SHA, manifest)
            self.assertFalse(calls)
            assets.pop()
            for name in ("engramma-cli-x86_64-pc-windows-msvc.zip", "engramma-cli-x86_64-pc-windows-msvc.zip.sha256"):
                with self.subTest(missing=name):
                    gone = items.pop(name)
                    with self.assertRaises((KeyError, SystemExit)):
                        publish.complete(self.root, TAG, SHA, manifest)
                    self.assertFalse(calls)
                    items[name] = gone
            publish.complete(self.root, TAG, SHA, manifest)
            self.assertEqual(len(calls), 2)


if __name__ == "__main__":
    unittest.main()
