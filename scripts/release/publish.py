#!/usr/bin/env python3
"""Move a verified Mac build through a draft. Never overwrite an uploaded file."""
import json
import os
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
from mac import FILES, REPO, digest, require, verify


def gh(*args, **kwargs):
    return subprocess.check_output(["gh", *args], **kwargs)


def draft(tag, sha):
    matches = json.loads(gh("api", "--paginate", "--slurp", f"repos/{REPO}/releases?per_page=100"))
    drafts = [r for page in matches for r in page if r["tag_name"] == tag]
    require(len(drafts) == 1, "Expected exactly one staged release")
    release = drafts[0]
    require(release["draft"] and release["target_commitish"] == sha, "Wrong draft or commit")
    return release


def remote_files(release):
    files = {a["name"]: a["digest"] for a in release["assets"] if a["state"] == "uploaded"}
    require(len(files) == len(release["assets"]), "Incomplete or duplicate upload")
    return files


def download(folder, tag, sha):
    release = draft(tag, sha)
    folder.mkdir(parents=True, exist_ok=False)
    for name in FILES:
        asset = next(a for a in release["assets"] if a["name"] == name)
        with (folder / name).open("xb") as f:
            subprocess.run(["gh", "api", "-H", "Accept: application/octet-stream",
                            f"repos/{REPO}/releases/assets/{int(asset['id'])}"], stdout=f, check=True)
    verify(folder, tag, sha)


def complete(folder, tag, sha, manifest):
    verify(folder, tag, sha)
    require(manifest["announcement_tag"] == tag, "Unexpected announcement")
    expected = set(manifest["artifacts"]) | set(FILES) | {"dist-manifest.json"}
    require("engramma-cli-installer.sh" in expected and "sha256.sum" in expected, "Missing installer or checksums")
    require(all(Path(name).name == name and name not in ("", ".", "..") for name in expected),
            "Invalid asset name")
    for triple in ("aarch64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"):
        archive = f"engramma-cli-{triple}.tar.xz"
        require(manifest["artifacts"][archive]["checksums"]["sha256"] == digest(folder / archive),
                f"Bad distribution checksum for {archive}")
    local = {name: "sha256:" + digest(folder / name) for name in expected}
    release = draft(tag, sha)
    existing = remote_files(release)
    require(set(FILES) <= existing.keys() and existing.items() <= local.items(), "Unexpected or replaced draft assets")
    missing = sorted(local.keys() - existing.keys())
    if missing:
        gh("release", "upload", tag, "-R", REPO, *(folder / name for name in missing))
    final = draft(tag, sha)
    require(final["id"] == release["id"] and remote_files(final) == local, "Final asset check failed")
    body = manifest["announcement_github_body"].split("## Verifying GitHub Artifact Attestations")[0].rstrip()
    body += ("\n\n## Verification\n\nLinux archives carry GitHub artifact attestations. "
             "The Apple Silicon archive was built locally and signed by the release maintainer. "
             f"[Verify the Mac signature](https://github.com/{REPO}/blob/{sha}/docs/macos-release.md).\n")
    require("\nsync-rules: " in "\n" + body, "Missing sync protocol in release notes")
    payload = dict(name=manifest["announcement_title"], body=body, draft=False,
                   prerelease=manifest["announcement_is_prerelease"])
    gh("api", "--method", "PATCH", f"repos/{REPO}/releases/{int(final['id'])}",
       "--input", "-", input=json.dumps(payload).encode())


if __name__ == "__main__":
    mode, location, tag, sha = sys.argv[1:]
    folder = Path(location)
    if mode == "stage":
        verify(folder, tag, sha)
        gh("release", "create", tag, "--draft", "--target", sha, "--title", tag,
           "--notes", "Awaiting verified distribution artifacts.", "-R", REPO,
           *(folder / name for name in FILES))
        require(remote_files(draft(tag, sha)) == {n: "sha256:" + digest(folder / n) for n in FILES},
                "Staged assets differ")
    else:
        require(os.environ.get("GITHUB_REPOSITORY") == REPO and os.environ.get("GITHUB_REF") == "refs/tags/" + tag
                and os.environ.get("GITHUB_SHA") == sha, "Only the tagged release workflow can publish")
        if mode == "download":
            download(folder, tag, sha)
        elif mode == "publish":
            complete(folder, tag, sha, json.loads((folder / "dist-manifest.json").read_text()))
        else:
            sys.exit("Expected stage, download or publish")
