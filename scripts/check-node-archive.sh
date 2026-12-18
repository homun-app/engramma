#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Two real CLI generations. Never use a user's archive as a fixture.
set -euo pipefail
cd "$(dirname "$0")/.."
old=${1:?expected absolute path to a v1 CLI}
new=${2:?expected absolute path to a v2 CLI}
[[ "$old" == /* && "$new" == /* && -x "$old" && -x "$new" ]]
base=$(mktemp -d "${TMPDIR:-/tmp}/engramma-node-archive.XXXXXXXX")
trap 'rm -rf -- "$base"' EXIT
export HOME="$base"
"$old" --root "$base/v1" init
echo HE01ZaFFiro87317 | "$old" --root "$base/v1" add --source user --confidence stated --no-embed -
"$old" --root "$base/v1" grants tool add first
"$old" --root "$base/v1" grants concede --tool first --on default --actions read
cp -R "$base/v1" "$base/retire"
"$new" --root "$base/v2" migrate-archive "$base/retire" --backup "$base/backup" --apply-and-retire
ENGRAMMA_SYNTHETIC_FIXTURES="$base" node --test crates/engramma-node/__test__/archive.test.js
