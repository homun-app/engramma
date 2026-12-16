// SPDX-License-Identifier: Apache-2.0

/** Only parse rectangular pipe tables emitted by the PDF reader. */
export function invoiceRows(text: string): string[][] | null {
  const lines = text.trim().split('\n');
  if (lines.length < 3 || !lines.every((line) => line.startsWith('|') && line.endsWith('|'))) return null;
  const rows = lines.map((line) => {
    const cells = [''];
    let escaped = false;
    for (const c of line.slice(1, -1)) {
      if (escaped) {
        cells[cells.length - 1] += c;
        escaped = false;
      } else if (c === '\\') escaped = true;
      else if (c === '|') cells.push('');
      else cells[cells.length - 1] += c;
    }
    return cells.map((cell) => cell.trim());
  });
  if (rows[0]!.length < 2 || !rows.every((r) => r.length === rows[0]!.length) || !rows[1]!.every((s) => /^:?-{3,}:?$/.test(s))) return null;
  rows.splice(1, 1);
  return rows;
}

export function invoiceText(rows: string[][]): string {
  const lines = rows.map((row) => '| ' + row.map((cell) => cell.replaceAll('\\', '\\\\').replaceAll('|', '\\|')).join(' | ') + ' |');
  lines.splice(1, 0, '| ' + rows[0]!.map(() => '---').join(' | ') + ' |');
  return lines.join('\n');
}

// OCR stores the separator after the reviewed header rows (zero is valid).
export function gridText(rows: string[][], headers: number): string {
  const lines = invoiceText(rows).split('\n');
  const [separator] = lines.splice(1, 1);
  lines.splice(headers, 0, separator!);
  return lines.join('\n');
}

export function readGrid(text: string) {
  const lines = text.split('\n');
  const headers = lines.findIndex(line => /^\|(?: --- \|){2,}$/.test(line));
  if (headers < 0 || headers >= lines.length - 1) return null;
  const [separator] = lines.splice(headers, 1);
  lines.splice(1, 0, separator!);
  const rows = invoiceRows(lines.join('\n'));
  return rows && gridText(rows, headers) === text ? { rows, headers } : null;
}

// A grouped heading with a vertical label beside it needs a second header row.
export function suggestedHeaders(rows: string[][]) {
  return rows.length > 2 && rows[0]!.includes('←') && rows[1]!.includes('↑') ? 2 : 1;
}

// Only collapse straight runs. Keep ambiguous arrows and cross-section spans visible.
export function gridSpans(rows: string[][], headers: number) {
  const layout = rows.map(row => row.map(() => ({ rowspan: 1, colspan: 1 })));
  for (const [r, row] of rows.entries()) {
    for (const [c, value] of row.entries()) {
      if (value === '↑' || value === '←') continue;
      let end = c + 1;
      while (row[end] === '←') end++;
      let bottom = r + 1;
      while (bottom !== headers && rows[bottom]?.[c] === '↑') bottom++;
      if (bottom > r + 1 && end > c + 1) continue;
      const cell = layout[r]![c]!;
      cell.colspan = end - c;
      cell.rowspan = bottom - r;
      for (let x = c + 1; x < end; x++) layout[r]![x]!.colspan = 0;
      for (let y = r + 1; y < bottom; y++) layout[y]![c]!.rowspan = 0;
    }
  }
  return layout;
}

// A vertical span touching the first row makes its removal ambiguous.
export function emptyFirstRow(rows: string[][]) {
  return rows.length > 2 && rows[0]!.every(v => v === '' || v === '←') && !rows[1]!.includes('↑');
}

// A lowercase l among capitalized labels may be a misread uppercase I.
export function checkInitials(rows: string[][], headers: number) {
  const labels = rows.slice(headers).map(row => row[0] ?? '');
  if (labels.filter(label => /^\p{Lu}\p{Ll}/u.test(label)).length < 2) return [];
  return labels.filter(label => /^l\p{Ll}/u.test(label));
}

// Sparse OCR uses one newline to mark a possible continuation per cell.
// Keep both editable versions independent of the original text draft.
export function spacingDrafts(rows: string[][]) {
  const joined = rows.map(row => row.map(value => value.replaceAll('\n', ' ')));
  const separate = rows.flatMap(row => {
    const parts = row.map(value => value.split('\n'));
    const first = parts.map(values => values[0] ?? '');
    const next = parts.map(values => values[1] ?? '');
    return next.some(Boolean) ? [first, next] : [first];
  });
  return { joined, separate };
}
