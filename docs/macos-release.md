# Apple Silicon releases

The Mac builds the archive. Linux runners verify its signed statement, build
both Linux archives and generate the installers; a Windows runner builds the
Windows one. No GitHub runner is installed
on the maintainer's computer. The public key lives in
`scripts/release/macos.pem`. The P-256 signature covers the repository, tag,
40-character commit and SHA-256 digests of the Mac archive, checksum file and
cargo-dist manifest. This is a maintainer signature, separate from Apple
Developer ID, notarization and the Linux GitHub build attestations.

Starting with 0.8.0-beta.2, the signing Mac also signs the executable with
Developer ID Application and the hardened runtime, submits it to Apple in a
ZIP and waits for acceptance. The CLI remains a tar.xz download. Gatekeeper
may fetch the ticket online at first launch. Keep the local notarization
receipt with the signed release evidence.

## Verify a download

Use a trusted copy of this repository with the pinned public key. From the
repository root, set TAG to the published version and fetch its Git tag.
For releases using this format, run the following from the checkout.

```bash
SHA=$(git rev-parse "$TAG^{commit}")
DIR=$(mktemp -d)
gh release download "$TAG" -R homun-app/engramma -D "$DIR" \
  -p 'engramma-cli-aarch64-apple-darwin.tar.xz*' \
  -p 'aarch64-apple-darwin-dist-manifest.json' -p 'macos-release.txt*'
python3 scripts/release/mac.py verify "$DIR" "$TAG" "$SHA"
```

The installer still checks the archive checksum. The signature can be
checked independently with the command above.

## Maintainer procedure

Use the trusted, clean main commit on the signing Mac. Review the release
scripts, build inputs, changelog and sync protocol before signing. Select
the Node version from `app/.nvmrc`. Use cargo-dist 0.34.0, GitHub CLI,
Python 3, OpenSSL and Xcode command line tools. Set TAG to the new version
including the leading v. Do not push a tag manually.

```bash
# Once per signing Mac, interactively, using an app-specific password
# xcrun notarytool store-credentials engramma --team-id MQ5CGAH889
# For an existing profile set ENGRAMMA_NOTARY_PROFILE.
scripts/check-macos.sh
scripts/release-macos.sh "$TAG"
# Only after approval, with the same commit and successful main CI
scripts/release-macos.sh "$TAG" --publish
```

The first release command builds, signs, submits to Apple and verifies. The second reuses the
signed bundle in `target/mac-releases/<tag>/<commit>/`, checks the remote
and CI, uploads five files to a draft, checks their digests and pushes one
annotated tag. Linux and Windows jobs run in parallel with verification.
The two Windows programs are then signed in a job apart, by the Certum
certificate: its login is in the `windows-signing` environment, which main
and `v*` tags alone reach. If that login fails nothing is published: run the
failed jobs again. Before a release try it with the `windows signature check`
workflow, from main, on the last published tag. The certificate expires on
2027-07-09. Publication requires all four targets. The final job adds missing assets, compares
all uploaded digests and publishes that same draft.

If a run fails, inspect the tag and draft first. Retry the failed jobs for
the same tag. A mismatch or unexpected asset stops publication. Never move
a published tag. If staging stopped before pushing, verify the draft files
against the signed bundle and the commit before resuming the tag step.
Keep partial or conflicting drafts private for manual review.

## Key rotation and workflow maintenance

The private key is non-exportable in the signing Mac's login keychain.
`swift scripts/release/sign-macos.swift public` prints only its public key.
On a replacement Mac, use `swift scripts/release/sign-macos.swift init`
to create or find a dedicated key. Review the public key change separately
before tagging. Keep historical public keys available through their tags.
Never run signing commands on untrusted checkouts.

When upgrading cargo-dist preserve the allowlist of runners, verification job,
dependencies and draft publication in the customized release workflow.
Run `python3 scripts/release/test_release.py` and check that the plan still
lists all four targets. Keep the global checksum file and the Mac checksum
in the installer aligned with the signed archive.
