#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Exercise the small debug profile, including the final Mach-O load.
# Leave the generated release package untouched.
set -euo pipefail
cd "$(dirname "$0")/.."
triple=aarch64-apple-darwin
target=${CARGO_TARGET_DIR:-"$PWD/target"}
export CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked -p engramma-node --target "$triple" --target-dir "$target"
stage=$(mktemp -d "${TMPDIR:-/tmp}/engramma-dev.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
cp "$target/$triple/debug/libengramma_node.dylib" "$stage/dev.node"
node - "$stage/dev.node" <<'JS'
const assert = require('node:assert/strict');
const addon = require(require('node:path').resolve(process.argv[2]));
const info = addon.buildInfo();
console.log(info);
assert.equal(info.version, require('./crates/engramma-node/package.json').version);
assert.equal(typeof addon.Engine.open, 'function');
JS
