#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# A second physical copy runs the native initializers again. Run in a
# child process so a native crash fails this check, not the test runner.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d "${TMPDIR:-/tmp}/engramma-pair.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
addon="$PWD/crates/engramma-node/engramma.darwin-arm64.node"
cp "$addon" "$stage/copy.node"
other=${1:-"$stage/copy.node"}
for order in first last; do
  node - "$stage/$order" "$addon" "$other" "$order" <<'JS'
const assert = require('node:assert/strict');
const [root, current, other, order] = process.argv.slice(2);
const paths = order === 'first' ? [current, other] : [other, current];
(async () => {
  const engines = [];
  try {
    for (const [i, path] of paths.entries()) {
      const addon = require(path);
      console.log(addon.buildInfo());
      engines.push(await addon.Engine.open({ root: root + i, actor: 'pair', embedder: 'none' }));
    }
    for (const engine of engines) {
      const cell = await engine.cell('docs');
      const note = await cell.put({ source: 'pair', confidence: 'stated', body: 'second load' });
      assert.equal((await cell.get(note.id)).body, 'second load');
    }
  } finally {
    for (const engine of engines.reverse()) await engine.close();
  }
})().catch(err => { console.error(err); process.exitCode = 1; });
JS
done
