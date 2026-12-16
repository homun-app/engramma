// SPDX-License-Identifier: Apache-2.0

// Physical OCR lines stay immutable. Edits belong to the exact interval
// [start, end) within a group, independent of its position in the editor.
function combine(lines: string[][]) {
  return lines[0]!.map((_, c) => lines.map(line => line[c]).filter(Boolean).join(' '));
}

export function spacingGroups(rows: string[][]) {
  return rows.map(row => {
    const parts = row.map(value => value.split('\n'));
    const height = Math.max(...parts.map(column => column.length));
    const separate = Array.from({ length: height }, (_, i) =>
      parts.map(column => column[i] ?? ''));
    const key = '0-' + height;
    const edits: Record<string, string[]> = { [key]: combine(separate) };
    return { separate, cuts: Array<boolean>(height - 1).fill(false), edits, keys: [key] };
  });
}

export type SpacingGroups = ReturnType<typeof spacingGroups>;

export function groupRows(group: SpacingGroups[number]) {
  return group.keys.map(key => group.edits[key]!);
}

export function selectedRows(groups: SpacingGroups) {
  return groups.flatMap(groupRows);
}

export function toggleGroup(groups: SpacingGroups, index: number, headers: number,
                            depths: Record<string, number>, gap?: number) {
  const layout = () => groups.flatMap(group => group.cuts).map(Number).join('');
  depths[layout()] = headers;
  const group = groups[index]!;
  if (gap === undefined) group.cuts.fill(!group.cuts.every(Boolean));
  else group.cuts[gap] = !group.cuts[gap];

  let start = 0;
  const keys = [];
  for (let end = 1; end <= group.separate.length; end++) {
    if (end < group.separate.length && !group.cuts[end - 1]) continue;
    const key = start + '-' + end;
    group.edits[key] ??= combine(group.separate.slice(start, end));
    keys.push(key);
    start = end;
  }
  group.keys = keys;
  const rows = selectedRows(groups);
  return { rows, headers: depths[layout()] ?? Math.min(headers, rows.length - 1) };
}

// A blank next to a label may be deliberate. Offer the two interpretations
// separately, keeping the physical rows selected until the user joins them.
export function incompleteGroups(rows: string[][]): SpacingGroups {
  if (rows.some(row => row.length !== 2 || row.some(v => /[\n↑←]/.test(v)))) return [];
  const groups = spacingGroups(rows);
  for (let i = rows.length - 1; i >= 2; i--) {
    const row = rows[i]!;
    if (row.filter(Boolean).length !== 1 || !rows[i - 1]!.every(Boolean)) continue;
    const separate = [rows[i - 1]!, row];
    groups.splice(i - 1, 2, {
      separate, cuts: [true], keys: ['0-1', '1-2'],
      edits: { '0-1': [...separate[0]!], '1-2': [...row] },
    });
  }
  return groups.length < rows.length ? groups : [];
}
