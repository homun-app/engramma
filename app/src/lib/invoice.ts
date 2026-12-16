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
