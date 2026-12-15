#!/usr/bin/env python3
"""Bind a local cargo-dist archive to a repository, version and Git commit."""
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = "homun-app/engramma"
TRIPLE = "aarch64-apple-darwin"
ARCHIVE = f"engramma-cli-{TRIPLE}.tar.xz"
CHECKSUM = ARCHIVE + ".sha256"
MANIFEST = TRIPLE + "-dist-manifest.json"
STATEMENT = "macos-release.txt"
SIGNATURE = STATEMENT + ".sig"
FILES = (ARCHIVE, CHECKSUM, MANIFEST, STATEMENT, SIGNATURE)


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def statement(folder, tag, sha):
    require(re.fullmatch(r"v\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?", tag), "Invalid release tag")
    require(re.fullmatch("[0-9a-f]{40}", sha), "Invalid commit")
    lines = ["engramma-macos-v1", REPO, tag, sha]
    for name in (ARCHIVE, CHECKSUM, MANIFEST):
        lines.append(f"{digest(folder / name)}  {name}")
    return ("\n".join(lines) + "\n").encode()


def verify(folder, tag, sha, public_key=HERE / "macos.pem"):
    for name in FILES:
        path = folder / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size, f"Missing or invalid {name}")
    require((folder / STATEMENT).read_bytes() == statement(folder, tag, sha), "Wrong tag, commit or digest")
    subprocess.run(["openssl", "dgst", "-sha256", "-verify", public_key,
                    "-signature", folder / SIGNATURE, folder / STATEMENT], check=True)
    checksum = digest(folder / ARCHIVE)
    require((folder / CHECKSUM).read_text().strip() == f"{checksum} *{ARCHIVE}", "Wrong archive checksum")
    data = json.loads((folder / MANIFEST).read_text())
    require(data["announcement_tag"] == tag and data["releases"][0]["app_version"] == tag[1:],
            "Manifest version mismatch")
    require(set(data["artifacts"]) == {ARCHIVE, CHECKSUM}, "Unexpected Mac artifact")
    item = data["artifacts"][ARCHIVE]
    require(item["target_triples"] == [TRIPLE] and item["checksums"]["sha256"] == checksum,
            "Wrong architecture or manifest digest")


def prepare(source, folder, tag, sha):
    data = json.loads(source.read_text())
    require(data["dist_version"] == "0.34.0", "Review the dist upgrade first")
    folder.mkdir(parents=True, exist_ok=False)
    for name in (ARCHIVE, CHECKSUM):
        shutil.copyfile(source.parent / "distrib" / name, folder / name)
        data["artifacts"][name].pop("path", None)
    data["upload_files"] = []
    manifest = json.dumps(data, sort_keys=True, indent=2)
    require("/Users/" not in manifest and str(Path.home()) not in manifest, "Private build path in manifest")
    (folder / MANIFEST).write_text(manifest + "\n")
    message = statement(folder, tag, sha)
    (folder / STATEMENT).write_bytes(message)
    signature = subprocess.check_output(["swift", HERE / "sign-macos.swift", "sign"], input=message)
    (folder / SIGNATURE).write_bytes(signature)
    verify(folder, tag, sha)


if __name__ == "__main__":
    if len(sys.argv) == 6 and sys.argv[1] == "prepare":
        prepare(Path(sys.argv[2]), Path(sys.argv[3]), *sys.argv[4:])
    elif len(sys.argv) == 5 and sys.argv[1] == "verify":
        verify(Path(sys.argv[2]), *sys.argv[3:])
    else:
        sys.exit("mac.py prepare MANIFEST DIR TAG SHA | verify DIR TAG SHA")
