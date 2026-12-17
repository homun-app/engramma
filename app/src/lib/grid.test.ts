// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { incompleteGroups, spacingGroups, selectedRows, toggleGroup } from './spacing';
import { checkInitials, emptyFirstRow, gridText, readGrid, gridSpans, suggestedHeaders } from './invoice';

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
  const groups = spacingGroups(original);
  const joined = selectedRows(groups);
  const { rows: separate } = toggleGroup(groups, 0, 0, {});
  expect(joined[0]).toEqual(['Porto Santo', 'Sala verde', '159']);
  expect(separate[1]).toEqual(['Santo', 'verde', '']);
  separate[0]![0] = 'Nord';
  expect(joined[0]![0]).toBe('Porto Santo');
  expect(original[0]![0]).toBe('Porto\nSanto');
});

test('keeps edits and header settings when a neighbouring group changes size', () => {
  const groups = spacingGroups([['Town', 'Count'], ['San\nPietro\nTerme', '438'], ['Bari\nLecce', '296']]);
  const depths = {};
  const initial = selectedRows(groups);
  initial[1]![0] = 'Corrected';
  const mixed = toggleGroup(groups, 2, 1, depths);
  mixed.rows[3]![0] = 'Lecce Sud';
  expect(mixed.rows.slice(1)).toEqual([['Corrected', '438'], ['Bari', '296'], ['Lecce Sud', '']]);
  const split = toggleGroup(groups, 1, 2, depths);
  expect(split.rows[3]).toEqual(['Terme', '']);
  expect(split.rows[5]).toEqual(['Lecce Sud', '']);
  split.rows[2]![0] = 'Peter';
  expect(toggleGroup(groups, 1, 5, depths)).toEqual({ rows: mixed.rows, headers: 2 });
  expect(toggleGroup(groups, 1, 2, depths).rows[2]).toEqual(['Peter', '']);
  expect(toggleGroup(groups, 2, 5, depths).headers).toBe(4);
});

test('aligns staggered continuation columns with the correct physical line', () => {
  const groups = spacingGroups([['South\n\nPoint', 'City\nof\nLight', '86']]);
  expect(selectedRows(groups)).toEqual([['South Point', 'City of Light', '86']]);
  expect(groups[0]!.separate).toEqual([['South', 'City', '86'], ['', 'of', ''], ['Point', 'Light', '']]);
});

test('keeps edits on the same physical interval across partial splits', () => {
  const groups = spacingGroups([['Pane\nnero\nRiso\nrosso', '964'], ['Sale', '682']]);
  const depths = {};
  const change = (gap: number, headers = 0) => toggleGroup(groups, 0, headers, depths, gap);
  const half = change(1);
  expect(half.rows).toEqual([['Pane nero', '964'], ['Riso rosso', ''], ['Sale', '682']]);
  half.rows[1]![0] = 'Riso corretto';
  expect(change(0, 2).rows[2]).toEqual(['Riso corretto', '']);
  expect(change(1).rows[1]).toEqual(['nero Riso rosso', '']);
  change(0);
  expect(change(1)).toEqual({ rows: half.rows, headers: 2 });
  expect(selectedRows(groups)[1]).toEqual(['Riso corretto', '']);
});

test('maps blanks by physical line even when joining only the last two lines', () => {
  const groups = spacingGroups([['A\n\nB', 'X\nY\nZ', '42']]);
  expect(toggleGroup(groups, 0, 0, {}, 0).rows).toEqual([['A', 'X', '42'], ['B', 'Y Z', '']]);
});

test('keeps regular blanks until joined and preserves edits in both readings', () => {
  const rows = [['A', 'B'], ['North', '12'], ['Bay', ''], ['East', 'Port'], ['', 'Road']];
  const groups = incompleteGroups(rows);
  const original = selectedRows(groups);
  expect(original).toEqual(rows);
  original[2]![0] = 'Hill';
  const depths = {};
  const joined = toggleGroup(groups, 1, 1, depths);
  expect(joined.rows[1]).toEqual(['North Bay', '12']);
  joined.rows[1]![0] = 'Lake';
  expect(toggleGroup(groups, 1, 0, depths)).toEqual({ rows: original, headers: 1 });
  expect(toggleGroup(groups, 1, 1, depths).rows[1]![0]).toBe('Lake');
  expect(toggleGroup(groups, 2, 0, depths).rows[2]).toEqual(['East', 'Port Road']);
  expect(incompleteGroups([...rows, ['↑', '53']])).toEqual([]);
  expect(incompleteGroups([['A', 'B'], ['Bay', '']])).toEqual([]);
});

test('reviews consecutive blanks by boundary, retaining each interval independently', () => {
  const rows = [['A', 'B'], ['Prato', '182'], ['Lucca', ''], ['', '463'], ['Siena', '735']];
  const groups = incompleteGroups(rows);
  expect(selectedRows(groups)).toEqual(rows);
  const depths = {};
  const pair = toggleGroup(groups, 1, 1, depths, 1);
  expect(pair.rows[2]).toEqual(['Lucca', '463']);
  pair.rows[2]![0] = 'Edited';
  expect(toggleGroup(groups, 1, 1, depths, 0).rows[1]).toEqual(['Prato Lucca', '182 463']);
  expect(toggleGroup(groups, 1, 1, depths).rows).toEqual(rows);
  expect(toggleGroup(groups, 1, 1, depths, 1).rows[2]).toEqual(['Edited', '463']);
  expect(rows[2]).toEqual(['Lucca', '']);
});

test('allows a leading run of fragments without absorbing the next complete pair', () => {
  const groups = incompleteGroups([['West', ''], ['Bay', ''], ['', '84'], ['East', '42']]);
  expect(toggleGroup(groups, 0, 0, {}).rows).toEqual([['West Bay', '84'], ['East', '42']]);
});

test('keeps an offset pair separate through edits and a header change', () => {
  const rows = [['', 'Value'], ['Deer', ''], ['', '256'], ['Hare', '693']];
  const groups = incompleteGroups(rows);
  const depths = {};
  const pair = toggleGroup(groups, 0, 1, depths, 1);
  expect(pair.rows[1]).toEqual(['Deer', '256']);
  pair.rows[1]![0] = 'Edited';
  expect(toggleGroup(groups, 0, 0, depths, 1)).toEqual({ rows, headers: 1 });
  expect(toggleGroup(groups, 0, 1, depths, 1)).toEqual({ rows: pair.rows, headers: 0 });
  expect(rows[1]).toEqual(['Deer', '']);
});
