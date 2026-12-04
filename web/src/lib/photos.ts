/**
 * Photo import: what the core decided about each card in a photo, and the
 * person's answer where the core asked.
 *
 * The core reads a photo for a game's index: it makes the picture's
 * fingerprint by the index's method, and takes the printed code, number, and
 * language from the lines of text the browser read on the card. It then
 * decides from both, with the threshold, margin, and weights of the index. A
 * card is accepted, asked about with the alternatives and the reason, or
 * refused. A photo is read in this browser and never sent anywhere.
 */
import type {PhotoReading, Scan, ScanReason, ScanSettings} from 'riffle-core';
import type {Core} from './core.ts';
import type {MessageKey} from './i18n.ts';

/** What the site says about what a method of fingerprints can recognise, where it has a limit worth saying. */
export const methodLimits: Partial<Record<string, MessageKey>> = {
  'exact-bytes-1': 'photos.method.exactBytes',
};

/** Says whether the core makes fingerprints by a method, and so can read photos for an index made by it. */
export function readsBy(core: Core, method: string): boolean {
  return !core.fingerprint_picture(method, new Uint8Array()).problems?.length;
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
 * Reads a photo for the index kept under a name, with the lines of text read
 * from it, and decides which card it shows. A photo the core cannot read
 * gives the reading's problems and no decision.
 */
export function scanPhoto(
  core: Core,
  index: string,
  photo: Uint8Array,
  lines: string[],
  settings: ScanSettings,
): {reading: PhotoReading; scan?: Scan} {
  const reading = core.read_photo(index, photo, lines);
  return {
    reading,
    scan:
      reading.fingerprint === undefined
        ? undefined
        : core.recognize(index, reading.fingerprint, reading.signals, settings),
  };
}

/** One card of the session, as decided, answered, and set by the person. */
export interface Card {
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

/** Starts a card from the core's decision, with the session's defaults. */
export function decided(
  name: string,
  scan: Scan,
  reader: string,
  defaults: {foil: boolean; condition: string},
): Card {
  return {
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
