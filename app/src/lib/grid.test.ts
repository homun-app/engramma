// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { spacingDrafts, checkInitials, emptyFirstRow, gridText, readGrid, gridSpans, suggestedHeaders } from './invoice';

test('preserves empty slots, span directions, pipes and header depth', () => {
  const rows = [['A|B', '←'], ['C', ''], ['↑', '009']];
  for (const headers of [0, 1, 2]) {
    expect(readGrid(gridText(rows, headers))).toEqual({ rows, headers });
  }
  expect(readGrid('a | b')).toBeNull();
});

test('suggests grouped headers and respects the reviewed section boundary', () => {
  const rows = [['Area', 'Month', '←'], ['↑', 'May', 'June'], ['East', '11', '']];
  expect(suggestedHeaders(rows)).toBe(2);
  expect(suggestedHeaders(rows.slice(1))).toBe(1);
  const spans = gridSpans(rows, 2);
  expect(spans[0]).toEqual([{ rowspan: 2, colspan: 1 }, { rowspan: 1, colspan: 2 }, { rowspan: 1, colspan: 0 }]);
  expect(spans[1]![0]!.rowspan).toBe(0);
  expect(gridSpans(rows, 1)[1]![0]!.rowspan).toBe(1);
  expect(gridSpans([['A', '←'], ['↑', 'B']], 0).flat().every(s => s.rowspan === 1 && s.colspan === 1)).toBe(true);
});

test('only offers removal of a blank first row without downward spans', () => {
  const data = [['Port', 'Time'], ['Genoa', '12']];
  expect(emptyFirstRow([['', '←'], ...data])).toBe(true);
  expect(emptyFirstRow([['A', '←'], ...data])).toBe(false);
  expect(emptyFirstRow([['', ''], ['↑', 'Time'], ...data])).toBe(false);
  expect(emptyFirstRow([['', ''], data[0]!])).toBe(false);
});

test('flags ambiguous initials only among capitalized body labels', () => {
  const rows = [['Name'], ['Salt'], ['lodio'], ['Copper']];
  expect(checkInitials(rows, 1)).toEqual(['lodio']);
  expect(checkInitials(rows, 2)).toEqual([]);
  rows[2] = ['Iodio'];
  expect(checkInitials(rows, 1)).toEqual([]);
});

test('keeps independent interpretations of close lines and preserves blank columns', () => {
  const original = [['Porto\nSanto', 'Sala\nverde', '159'], ['Aceri', '', '']];
  const { joined, separate } = spacingDrafts(original);
  expect(joined[0]).toEqual(['Porto Santo', 'Sala verde', '159']);
  expect(separate[1]).toEqual(['Santo', 'verde', '']);
  separate[0]![0] = 'Nord';
  expect(joined[0]![0]).toBe('Porto Santo');
  expect(original[0]![0]).toBe('Porto\nSanto');
});
