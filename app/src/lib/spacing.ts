// SPDX-License-Identifier: Apache-2.0

// Each group owns its edits. Recompose by reference so toggling another
// group never resets these cells, even when the displayed row index shifts.
export function spacingGroups(rows: string[][]) {
  return rows.map(row => {
    const parts = row.map(value => value.split('\n'));
    const height = Math.max(...parts.map(column => column.length));
    const separate = Array.from({ length: height }, (_, i) =>
      parts.map(column => column[i] ?? ''));
    const joined = parts.map(column => column.filter(Boolean).join(' '));
    return { joined, separate, split: false };
  });
}

export type SpacingGroups = ReturnType<typeof spacingGroups>;

export function selectedRows(groups: SpacingGroups) {
  return groups.flatMap(group => group.split ? group.separate : [group.joined]);
}

export function toggleGroup(groups: SpacingGroups, index: number, headers: number,
                            depths: Record<string, number>) {
  // Remember only visited header settings, never copies of whole grids.
  const layout = () => groups.map(group => Number(group.split)).join('');
  depths[layout()] = headers;
  const group = groups[index]!;
  group.split = !group.split;
  const rows = selectedRows(groups);
  return { rows, headers: depths[layout()] ?? Math.min(headers, rows.length - 1) };
}
