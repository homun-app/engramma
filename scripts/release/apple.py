# SPDX-License-Identifier: Apache-2.0
"""Sign and notarize the final CLI before binding its archive to a release."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import zipfile

from mac import ARCHIVE, CHECKSUM, digest, require

TEAM = "MQ5CGAH889"
IDENTIFIER = "app.homun.engramma"
ROOT = ARCHIVE.removesuffix(".tar.xz")
REQUIREMENT = (f'anchor apple generic and identifier "{IDENTIFIER}" and '
               f'certificate leaf[subject.OU] = "{TEAM}" and '
               'certificate leaf[field.1.2.840.113635.100.6.1.13] exists')


def check(binary, tag, sha):
    subprocess.run(["codesign", "--verify", "--strict", "-R=" + REQUIREMENT, binary], check=True)
    subprocess.run(["codesign", "--verify", "--check-notarization", binary], check=True)
    version = subprocess.check_output([binary, "--version"], text=True)
    require(version.startswith(f"engramma {tag[1:]} (commit {sha[:7]},"), "Wrong Mac version")


def check_receipt(receipt, binary):
    result = json.loads(receipt.read_text())
    require(result.get("status") == "Accepted" and result.get("id"),
            f"Notarization failed. Inspect {receipt}")
    require(result.get("binary_sha256") == digest(binary), "Notarized executable changed")


def check_archive(archive, tag, sha, receipt):
    with tempfile.TemporaryDirectory() as tmp, tarfile.open(archive, "r:xz") as tar:
        entries = [m for m in tar if Path(m.name).name == "engramma"]
        require(len(entries) == 1 and entries[0].isfile() and
                entries[0].name == ROOT + "/engramma", "Unexpected CLI archive layout")
        binary = Path(tmp) / "engramma"
        binary.write_bytes(tar.extractfile(entries[0]).read())
        binary.chmod(0o700)
        check_receipt(receipt, binary)
        check(binary, tag, sha)


def repack(source, directory):
    data = json.loads(source.read_text())
    artifact = data["artifacts"][ARCHIVE]
    require(artifact["checksums"] == {"sha256": digest(directory / ARCHIVE)},
            "Original cargo-dist archive mismatch")
    with tarfile.open(directory / ARCHIVE, "w:xz") as tar:
        tar.add(directory / ROOT, arcname=ROOT)
    checksum = digest(directory / ARCHIVE)
    (directory / CHECKSUM).write_text(f"{checksum} *{ARCHIVE}\n\n")
    artifact["checksums"]["sha256"] = checksum
    source.write_text(json.dumps(data, indent=2) + "\n")


def notarize(source, tag, sha):
    directory = source.parent / "distrib"
    binary = directory / ROOT / "engramma"
    profile = os.environ.get("ENGRAMMA_NOTARY_PROFILE", "engramma")
    identity = os.environ.get("ENGRAMMA_DEVELOPER_ID", "Developer ID Application: FABIO CANTONE (" + TEAM + ")")
    subprocess.run(["codesign", "--force", "--sign", identity, "--timestamp",
                    "--options", "runtime", "--identifier", IDENTIFIER, binary], check=True)
    subprocess.run(["codesign", "--verify", "--strict", "-R=" + REQUIREMENT, binary], check=True)
    signed_digest = digest(binary)
    with tempfile.TemporaryDirectory() as tmp:
        package = Path(tmp) / "engramma.zip"
        with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as submission:
            submission.write(binary, "engramma")
        require(digest(binary) == signed_digest, "Executable changed during packaging")
        result = subprocess.check_output(["xcrun", "notarytool", "submit", package,
                                          "--keychain-profile", profile, "--wait",
                                          "--output-format", "json"], text=True)
    receipt = source.parent / f"notary-{sha}.json"
    receipt.write_text(json.dumps(dict(json.loads(result), binary_sha256=signed_digest), indent=2))
    check_receipt(receipt, binary)
    check(binary, tag, sha)
    repack(source, directory)
    check_archive(directory / ARCHIVE, tag, sha, receipt)


if __name__ == "__main__":
    action, path, tag, sha = sys.argv[1:]
    if action == "notarize":
        notarize(Path(path), tag, sha)
    elif action == "verify":
        check_archive(Path(path), tag, sha, Path("target") / f"notary-{sha}.json")
    else:
        sys.exit("Expected notarize or verify")
