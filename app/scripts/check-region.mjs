// SPDX-License-Identifier: Apache-2.0
// From app/ with Node 24: node scripts/check-region.mjs
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';

const file = new URL('../../crates/engramma-docs/tests/ocr/regioni.pdf', import.meta.url);
const task = getDocument({ data: new Uint8Array(await readFile(file)) });
try {
  const doc = await task.promise;
  assert.equal(doc.numPages, 4);
  for (let n = 1; n <= 4; n++) {
    const page = await doc.getPage(n);
    assert.equal(page.rotate, (n - 1) * 90);
    for (const scale of [.5, .75, 1, 1.25, 1.5, 1.75, 2]) {
      const view = page.getViewport({ scale });
      assert.equal(view.width, 400 * scale);
      assert.equal(view.height, 560 * scale);
      for (const [x, y] of [[.045, .22], [.925, .46], [0, 0], [1, 1]]) {
        const pdf = view.convertToPdfPoint(x * view.width, y * view.height);
        const [u, v] = view.convertToViewportPoint(...pdf);
        assert.ok(Math.abs(u - x * view.width) < 1e-9);
        assert.ok(Math.abs(v - y * view.height) < 1e-9);
      }
    }
  }
} finally {
  await task.destroy();
}
