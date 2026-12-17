#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Build by default. Only --publish stages the signed files and pushes a tag.
set -euo pipefail
cd "$(dirname "$0")/.."
fail() { echo "$*" >&2; exit 1; }
[[ $# == 1 || ( $# == 2 && $2 == --publish ) ]] || fail "Usage: $0 vX.Y.Z[-beta.N] [--publish]"
tag=$1
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ ]] || fail "Invalid tag"
sha=$(git rev-parse HEAD)
scripts/check-macos.sh --check
[[ $(node -v) == "v$(cat app/.nvmrc)" ]] || fail "Use Node from app/.nvmrc"
[[ $(dist --version) == "cargo-dist 0.34.0" ]] || fail "Expected cargo-dist 0.34.0"
[[ $(awk '/^## \[[0-9]/ {print $2; exit}' CHANGELOG.md) == "[${tag#v}]" ]] || fail "Check the changelog"
# Catch missing updater metadata before staging a draft or pushing a tag.
rules=$(awk '/^pub const DERIVED_RULES: u32 = / { sub(/;$/, "", $NF); print $NF }' crates/engramma-core/src/cell/material.rs)
[[ "$rules" =~ ^[0-9]+$ ]] || fail "Cannot determine sync rules"
declared=$(awk '/^## \[[0-9]/ { section++ } section == 1 && /^sync-rules:/ { print }' CHANGELOG.md)
[[ "$declared" == "sync-rules: $rules" ]] || fail "Expected sync-rules: $rules in the current release notes"
swift scripts/release/sign-macos.swift public | cmp - scripts/release/macos.pem
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
folder="$CARGO_TARGET_DIR/mac-releases/$tag/$sha"
if [[ ! -d "$folder" ]]; then
  xcrun notarytool history --keychain-profile "${ENGRAMMA_NOTARY_PROFILE:-engramma}" --output-format json >/dev/null
  (cd app && nice -n 19 npm ci --no-audit --no-fund && nice -n 19 npm run build)
  test -s app/dist/index.html
  # dist merges every existing *-dist-manifest.json in this directory.
  if [[ -d target/distrib ]]; then
    mv target/distrib "$(mktemp -d target/previous-dist.XXXXXX)/distrib"
  fi
  nice -n 19 dist build --tag="$tag" --artifacts=local --target=aarch64-apple-darwin \
    --print=linkage --output-format=json >target/mac-dist.json
  binary=target/distrib/engramma-cli-aarch64-apple-darwin/engramma
  codesign --verify "$binary"
  [[ $("$binary" --version) == "engramma ${tag#v} (commit ${sha:0:7},"* ]] || fail "Unexpected binary"
  python3 scripts/release/apple.py notarize target/mac-dist.json "$tag" "$sha"
  scripts/check-macos.sh --check
  [[ $(git rev-parse HEAD) == "$sha" ]] || fail "HEAD moved"
  python3 scripts/release/mac.py prepare target/mac-dist.json "$folder" "$tag" "$sha"
fi
python3 scripts/release/mac.py verify "$folder" "$tag" "$sha"
python3 scripts/release/apple.py verify "$folder/engramma-cli-aarch64-apple-darwin.tar.xz" "$tag" "$sha"
echo "Verified $folder"
[[ ${2:-} == --publish ]] || exit 0
repo=homun-app/engramma
[[ $(git remote get-url --push origin) =~ ^(https://github.com/|git@github.com:)homun-app/engramma(\.git)?$ ]] || fail "Unexpected push URL"
[[ $(gh repo view --json nameWithOwner -q .nameWithOwner) == "$repo" ]] || fail "Wrong repository"
[[ $(git ls-remote origin refs/heads/main | cut -f1) == "$sha" ]] || fail "Expected origin/main"
[[ $(gh run list -R "$repo" --workflow ci.yml --branch main --event push --commit "$sha" --limit 1 --json conclusion -q '.[0].conclusion') == success ]] || fail "CI on main must pass first"
remote=$(git ls-remote origin "refs/tags/$tag")
[[ -z "$remote" ]] || fail "Tag already pushed"
git show-ref --verify --quiet "refs/tags/$tag" && fail "Local tag exists"
scripts/check-macos.sh --check
[[ $(git rev-parse HEAD) == "$sha" ]] || fail "HEAD moved"
python3 scripts/release/publish.py stage "$folder" "$tag" "$sha"
git tag -a "$tag" "$sha" -m "Engramma ${tag#v}"
git push origin "refs/tags/$tag"
