/**
 * Photo import: what the core decided about each card in a photo, and the
 * person's answer where the core asked.
 *
 * The core reads a photo for a game's index: it makes the picture's
 * fingerprint by the index's method, and takes the printed code, number, and
 * language from the lines of text the browser read on the card. It then
 * decides from both, with the threshold, margin, and weights of the index. A
 * card is accepted, asked about with the alternatives and the reason, or
 * refused. A photo is read in this browser, in the core's worker, and never
 * sent anywhere.
 */
import type {
  CardPicture,
  PhotoReading,
  Scan,
  ScanReason,
  ScanSettings,
} from 'riffle-core';
import type {askCore} from './core.ts';
import type {MessageKey} from './i18n.ts';

/** Asks the core one of its functions: in its worker on a page, or directly in a test. */
export type Ask = typeof askCore;

/** What the site says about what a method of fingerprints can recognise, where it has a limit worth saying. */
export const methodLimits: Partial<Record<string, MessageKey>> = {
  'exact-bytes-1': 'photos.method.exactBytes',
  'card-dct256-1': 'photos.method.cardAlone',
};

/**
 * How the core reads a photo for an index made by a method: from the photo's
 * file, from its pixels, or not at all, when the core makes no fingerprint by
 * it. The core says which by what it answers for an empty file.
 */
export async function pictureKind(
  ask: Ask,
  method: string,
): Promise<'file' | 'pixels' | undefined> {
  const [problem] =
    (await ask('fingerprint_picture', method, new Uint8Array())).problems ?? [];
  if (!problem) {
    return 'file';
  }
  return problem.code === 'recognition.picture_kind' &&
    problem.params?.needs === 'pixels'
    ? 'pixels'
    : undefined;
}

/**
 * A picture of a card alone, by its pixels, red, green, blue, and alpha a row
 * at a time from the top: the card fills it, so its corners are the
 * picture's own.
 */
export const cardPicture = (
  width: number,
  height: number,
  pixels: Uint8Array | Uint8ClampedArray,
): CardPicture => ({
  width,
  height,
  // The core reads any list of bytes; a typed array is sent as it is.
  pixels: pixels as unknown as number[],
  corners: [
    {x: 0, y: 0},
    {x: width, y: 0},
    {x: width, y: height},
    {x: 0, y: height},
  ],
});

/**
 * The longest side a photo is read at, in pixels. A larger photo is drawn
 * smaller first: the core reads a card as 64 by 64 cells, so more pixels add
 * nothing but time.
 */
const longestSide = 1024;

/** Draws a photo on a canvas and reads its pixels, as a picture of a card alone. */
export async function photoPicture(photo: Blob): Promise<CardPicture> {
  const image = await createImageBitmap(photo);
  const scale = Math.min(1, longestSide / Math.max(image.width, image.height));
  const width = Math.max(1, Math.round(image.width * scale));
  const height = Math.max(1, Math.round(image.height * scale));
  const context = new OffscreenCanvas(width, height).getContext('2d')!;
  context.drawImage(image, 0, 0, width, height);
  image.close();
  return cardPicture(
    width,
    height,
    context.getImageData(0, 0, width, height).data,
  );
}

/** The browser's reader of text in a picture, where it has one. */
interface TextReader {
  detect(image: ImageBitmap): Promise<Array<{rawValue: string}>>;
}

const textReader = () =>
  (globalThis as {TextDetector?: new () => TextReader}).TextDetector;

/** Says whether this browser can read the printed text on a card. */
export const readsText = () => textReader() !== undefined;

/** Returns the lines of text this browser reads in a photo, or none where it cannot read text. */
export async function printedLines(photo: Blob): Promise<string[]> {
  const Reader = textReader();
  if (!Reader) {
    return [];
  }
  try {
    const found = await new Reader().detect(await createImageBitmap(photo));
    return found.map(line => line.rawValue);
  } catch {
    return [];
  }
}

/**
 * Reads a photo for the index kept under a name, as its file or as its
 * pixels, whichever the index's method reads, with the lines of text read
 * from it, and decides which card it shows. A photo the core cannot read
 * gives the reading's problems and no decision.
 */
export async function scanPhoto(
  ask: Ask,
  index: string,
  photo: Uint8Array | CardPicture,
  lines: string[],
  settings: ScanSettings,
): Promise<{reading: PhotoReading; scan?: Scan}> {
  const reading = await (photo instanceof Uint8Array
    ? ask('read_photo', index, photo, lines)
    : ask('read_card', index, photo, lines));
  return {
    reading,
    scan:
      reading.fingerprint === undefined
        ? undefined
        : await ask(
            'recognize',
            index,
            reading.fingerprint,
            reading.signals,
            settings,
          ),
  };
}

/** One card of the session, as decided, answered, and set by the person. */
export interface Card {
  /** The lot the card is saved in, if it is downloaded. */
  lot: string;
  name: string;
  scan: Scan;
  reader: string;
  /** The printing the card is: the core's, or the person's answer. */
  product_id?: string;
  decided_by: 'auto' | 'user';
  foil: boolean;
  condition: string;
}

/** Why the core asked or refused, in the site's words. */
export const reasons: Record<ScanReason, MessageKey> = {
  thin_margin: 'photos.reason.thin_margin',
  code_veto: 'photos.reason.code_veto',
  lock: 'photos.reason.lock',
  no_match: 'photos.reason.no_match',
};

/** Starts a card from the core's decision, with the session's defaults and the lot it is saved in. */
export function decided(
  name: string,
  scan: Scan,
  reader: string,
  defaults: {foil: boolean; condition: string},
  lot: string,
): Card {
  return {
    lot,
    name,
    scan,
    reader,
    product_id: scan.outcome === 'accept' ? scan.product_id : undefined,
    decided_by: 'auto',
    ...defaults,
  };
}

/** Records the person's answer to a card the core asked about. */
export function answer(card: Card, product: string | undefined): Card {
  return {...card, product_id: product, decided_by: 'user'};
}

/** The candidates offered when the core asks: those it did not set aside. */
export const offered = (scan: Scan) =>
  (scan.candidates ?? []).filter(candidate => !candidate.excluded);
