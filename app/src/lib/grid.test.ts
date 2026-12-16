// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { gridText, readGrid } from './invoice';

test('preserves empty slots, span directions, pipes and header depth', () => {
  const rows = [['A|B', '←'], ['C', ''], ['↑', '009']];
  for (const headers of [0, 1, 2]) {
    expect(readGrid(gridText(rows, headers))).toEqual({ rows, headers });
  }
  expect(readGrid('a | b')).toBeNull();
});
