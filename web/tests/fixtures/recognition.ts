/**
 * The made-up recognition release: the core's fixture index for Magic, made
 * by a method the core cannot make fingerprints by, and one built for Flesh
 * and Blood by the core's own method for photographs, `card-dct256-1`, from
 * made-up pictures of cards.
 */
import {readFileSync} from 'node:fs';
import {deflateSync} from 'node:zlib';
import {cardPicture} from '../../src/lib/photos.ts';
import {fabPrintings} from './catalog.ts';
import {core} from './core.ts';
import {contracts, json, manifest, text, type Files} from './dataset.ts';

/**
 * The made-up pictures of Flesh and Blood's cards, by file name, and the
 * printings each shows. Both printings of Bravo share one picture, so a
 * photo of it is asked about.
 */
export const pictures: Record<string, string[]> = {
  'anothos.png': ['wtr-040-alpha'],
  'bravo.png': ['wtr-001-alpha', 'wtr-001-unlimited'],
};

// A picture's size, in pixels: a card's shape, 63 by 88.
const width = 63;
const height = 88;

/**
 * A picture's pixels, red, green, blue, and alpha a row at a time: bands for
 * the first picture, a checkerboard for the second, the same each time.
 */
function pixels(file: string): Uint8Array {
  const banded = Object.keys(pictures).indexOf(file) === 0;
  const bytes = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const light = banded
        ? Math.floor(y / 11) % 2
        : (Math.floor(x / 8) + Math.floor(y / 8)) % 2;
      bytes.set(
        [light ? 230 : 40, light ? 200 : 60, light ? 90 : 120, 255],
        (y * width + x) * 4,
      );
    }
  }
  return bytes;
}

/** The CRC-32 of some bytes, as PNG and zlib work it out (ISO 3309). */
function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) {
      crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** One chunk of a PNG file: its length, its type, its data, and their CRC-32. */
function chunk(type: string, data: Uint8Array): Uint8Array {
  const typed = new Uint8Array([...text(type), ...data]);
  const out = new Uint8Array(typed.length + 8);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  out.set(typed, 4);
  view.setUint32(typed.length + 4, crc32(typed));
  return out;
}

/** A picture's file: a PNG of its pixels, eight bits a channel, which a browser decodes to the same pixels. */
export function picture(file: string): Uint8Array {
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  // Eight bits a channel, red, green, blue, and alpha, no interlace.
  header.set([8, 6, 0, 0, 0], 8);
  const rows = pixels(file);
  const filtered = new Uint8Array(height * (width * 4 + 1));
  for (let y = 0; y < height; y++) {
    filtered.set(
      rows.subarray(y * width * 4, (y + 1) * width * 4),
      y * (width * 4 + 1) + 1,
    );
  }
  return new Uint8Array([
    ...[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
    ...chunk('IHDR', header),
    ...chunk('IDAT', deflateSync(filtered)),
    ...chunk('IEND', new Uint8Array()),
  ]);
}

/**
 * Flesh and Blood's recognition index, by the core's method for photographs:
 * each card's picture as the browser hands it to the core, the card filling
 * it.
 */
function fabIndex(version: string): Uint8Array {
  const method = 'card-dct256-1';
  const entries = Object.entries(pictures).flatMap(([file, products]) => {
    const fingerprint = core.fingerprint_card(
      method,
      cardPicture(width, height, pixels(file)),
    ).fingerprint!;
    return products.map(product_id => {
      const {number} = fabPrintings.find(p => p.product_id === product_id)!;
      return {
        product_id,
        finish: 'nonfoil',
        printed_number: number,
        lang: 'en',
        fingerprint,
      };
    });
  });
  const built = core.build_index(
    {
      game: 'fab',
      release: version,
      model_version: method,
      metric: 'hamming',
      fingerprint_bytes: 32,
      threshold: 0.9,
      margin: 0.05,
      picture_weight: 1,
      code_weight: 0,
      number_weight: 0,
      language_weight: 0,
      code_vetoes: false,
    },
    entries,
  );
  return new Uint8Array(built.bytes);
}

/** Returns the recognition release's files, as the release step writes them. */
export function recognitionFiles(version: string): Files {
  return new Map([
    ['manifest.json', json(manifest('recognition', version))],
    [
      'mtg.index',
      new Uint8Array(
        readFileSync(new URL('recognition/fixture.index', contracts)),
      ),
    ],
    ['fab.index', fabIndex(version)],
  ]);
}
