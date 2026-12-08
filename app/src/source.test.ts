// SPDX-License-Identifier: Apache-2.0

// The one cell the server serves is read where the server says it — the
// `cell` of the capabilities — and never written by hand: this test reads
// every file under `src` and finds the address written by hand in none.
// This file is the one that may hold it: it is the only place the string
// is spelled, and it is not read.

import { expect, it } from 'vitest';

/** The address of the cell, spelled by hand — here, and nowhere else. */
const WRITTEN_BY_HAND = 'cells/default';

/** Every file under `src`, with the test itself: Vite reads them for us. */
const files = import.meta.glob('./**/*', {
  eager: true,
  query: '?raw',
  import: 'default',
}) as Record<string, string>;

it('the_app_never_writes_the_cell_by_hand', () => {
  const read = Object.keys(files).filter((path) => path !== './source.test.ts');
  expect(read.length).toBeGreaterThan(10);

  for (const path of read) {
    expect(files[path], path).not.toContain(WRITTEN_BY_HAND);
  }
});
