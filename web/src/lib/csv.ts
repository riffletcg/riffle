/**
 * Comma-separated values, as RFC 4180 writes them: a field in double quotes
 * may hold commas, line breaks, and a doubled quote for each quote.
 */

/**
 * Reads CSV text into its rows, each a record by the header's names. A
 * byte-order mark, which a spreadsheet may write first, is not part of the
 * header.
 */
export function readCsv(file: string): Record<string, string>[] {
  const text = file.replace(/^\uFEFF/, '');
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;
  for (let at = 0; at < text.length; at++) {
    const character = text[at];
    if (quoted) {
      if (character === '"' && text[at + 1] === '"') {
        field += '"';
        at++;
      } else if (character === '"') {
        quoted = false;
      } else {
        field += character;
      }
    } else if (character === '"') {
      quoted = true;
    } else if (character === ',') {
      row.push(field);
      field = '';
    } else if (character === '\n' || character === '\r') {
      if (character === '\r' && text[at + 1] === '\n') {
        at++;
      }
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else {
      field += character;
    }
  }
  if (field || row.length) {
    row.push(field);
    rows.push(row);
  }
  const [header = [], ...body] = rows;
  return body.map(cells =>
    Object.fromEntries(header.map((name, at) => [name, cells[at] ?? ''])),
  );
}

function quote(value: string): string {
  return /[",\r\n]/.test(value) ? `"${value.replaceAll('"', '""')}"` : value;
}

/** Writes rows as CSV text under the columns given, in their order. */
export function writeCsv(
  columns: readonly string[],
  rows: ReadonlyArray<Record<string, string | number | undefined>>,
): string {
  const lines = [columns, ...rows.map(row => columns.map(c => row[c] ?? ''))];
  return (
    lines
      .map(cells => cells.map(c => quote(String(c))).join(','))
      .join('\r\n') + '\r\n'
  );
}
