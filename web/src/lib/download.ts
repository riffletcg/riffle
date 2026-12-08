/**
 * Files made in the browser and handed to the person as downloads, among
 * them a plain PDF of text and boxes for a sheet to print.
 */

// The address of a file made here is let go of only after the browser has
// begun to save it; some browsers cancel a download whose address is revoked
// in the same task as the click. FileSaver.js waits as long.
const heldFor = 40_000;

/** Hands the person a file made in the browser, as a download. */
export function download(content: BlobPart, file: string, type: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([content], {type}));
  link.download = file;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), heldFor);
}

/** Text at a place on a page, in points from the page's bottom left. */
export interface Words {
  x: number;
  y: number;
  size: number;
  text: string;
  bold?: boolean;
}

/** A box drawn as a thin line, from its bottom left corner. */
export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** One page of a sheet: its words and its boxes. */
export interface Sheet {
  words: Words[];
  boxes?: Box[];
}

/** A US Letter page, in points; a reader's printer fits it to A4. */
export const letter = {width: 612, height: 792};

// The characters the Windows code page that PDF's standard fonts are encoded
// in places from 0x80 to 0x9f; from 0xa0 it is Latin-1.
const windows = '€\u0081‚ƒ„…†‡ˆ‰Š‹Œ\u008dŽ\u008f\u0090‘’“”•–—˜™š›œ\u009džŸ';

/** Writes a character as one byte of the fonts' encoding, or a question mark where it has none. */
function encoded(char: string): string {
  const code = char.codePointAt(0)!;
  if ((code >= 0x20 && code < 0x7f) || (code >= 0xa0 && code <= 0xff)) {
    return char;
  }
  const at = windows.indexOf(char);
  return at < 0 ? '?' : String.fromCharCode(0x80 + at);
}

/** Writes text as a PDF string, its brackets and backslashes escaped. */
const literal = (text: string) =>
  `(${[...text]
    .map(encoded)
    .join('')
    .replaceAll(/[\\()]/g, '\\$&')})`;

const point = (value: number) => String(Math.round(value * 100) / 100);

/**
 * Writes sheets as a PDF document in Helvetica and Helvetica Bold, which
 * every PDF reader has, so nothing is embedded. Text outside the fonts'
 * Latin characters is written as question marks.
 */
export function pdf(sheets: Sheet[], size = letter): Uint8Array<ArrayBuffer> {
  const font = (name: string) =>
    `<< /Type /Font /Subtype /Type1 /BaseFont /${name} /Encoding /WinAnsiEncoding >>`;
  // Objects 1 to 4 are the catalogue, the page tree, and the two fonts; each page then adds itself and its content.
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '',
    font('Helvetica'),
    font('Helvetica-Bold'),
  ];
  for (const sheet of sheets) {
    const page = objects.length + 1;
    const content = [
      '0.5 w',
      ...(sheet.boxes ?? []).map(
        box =>
          `${point(box.x)} ${point(box.y)} ${point(box.width)} ${point(box.height)} re S`,
      ),
      ...sheet.words.map(
        words =>
          `BT /${words.bold ? 'F2' : 'F1'} ${point(words.size)} Tf ${point(words.x)} ${point(words.y)} Td ${literal(words.text)} Tj ET`,
      ),
    ].join('\n');
    objects.push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${size.width} ${size.height}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${page + 1} 0 R >>`,
      `<< /Length ${content.length} >>\nstream\n${content}\nendstream`,
    );
  }
  const pages = sheets.map((_v, at) => `${5 + at * 2} 0 R`);
  objects[1] = `<< /Type /Pages /Kids [${pages.join(' ')}] /Count ${sheets.length} >>`;
  // Every character is one byte, so a position in the text is a position in the file.
  let written = '%PDF-1.4\n';
  const offsets = objects.map((object, at) => {
    const offset = written.length;
    written += `${at + 1} 0 obj\n${object}\nendobj\n`;
    return offset;
  });
  const table = written.length;
  written += [
    'xref',
    `0 ${objects.length + 1}`,
    '0000000000 65535 f ',
    ...offsets.map(offset => `${String(offset).padStart(10, '0')} 00000 n `),
    'trailer',
    `<< /Size ${objects.length + 1} /Root 1 0 R >>`,
    'startxref',
    String(table),
    '%%EOF\n',
  ].join('\n');
  return Uint8Array.from(written, char => char.charCodeAt(0));
}

/** Breaks text into lines of at most a number of characters, at spaces where it can. */
export function wrap(text: string, most: number): string[] {
  const lines: string[] = [];
  for (const paragraph of text.split('\n')) {
    let line = '';
    for (const word of paragraph.split(/\s+/).filter(Boolean)) {
      const joined = line ? `${line} ${word}` : word;
      if (joined.length <= most) {
        line = joined;
      } else {
        if (line) {
          lines.push(line);
        }
        line = word;
        while (line.length > most) {
          lines.push(line.slice(0, most));
          line = line.slice(most);
        }
      }
    }
    lines.push(line);
  }
  return lines;
}
