import {readFileSync} from 'node:fs';
import type {Scan, ScanSettings, Signals} from 'riffle-core';
import {beforeAll, describe, expect, it} from 'vitest';
import {
  answer,
  cardPicture,
  decided,
  offered,
  pictureKind,
  printedLines,
  scanPhoto,
  type Ask,
} from '#lib/photos.ts';
import {contract, core} from './core.ts';

/** Asks the core directly, as the core's worker answers a page. */
const ask: Ask = (name, ...args) =>
  Promise.resolve(
    (core[name as keyof typeof core] as (...args: unknown[]) => unknown)(
      ...args,
    ),
  ) as never;

interface Vector {
  name: string;
  fingerprint: string;
  signals: Signals;
  settings: ScanSettings;
  expected: Scan;
}

const vectors: Vector[] = contract('recognition/vectors.jsonl')
  .split('\n')
  .filter(Boolean)
  .map(line => JSON.parse(line));
const defaults = {foil: false, condition: 'NM'};
const photo = new TextEncoder().encode('a picture of a bolt');
const settings: ScanSettings = {mode: 'ask', candidates: 3};

beforeAll(() => {
  const index = readFileSync(
    new URL(
      '../../../core/contracts/recognition/fixture.index',
      import.meta.url,
    ),
  );
  expect(core.load_index('fixture', index).problems ?? []).toEqual([]);
});

describe.each(vectors.map(vector => [vector.name, vector] as const))(
  'a photo where %s',
  (_name, vector) => {
    const scan = () =>
      core.recognize(
        'fixture',
        vector.fingerprint,
        vector.signals,
        vector.settings,
      );

    it('is decided as the core’s vector says', () => {
      const card = decided('photo.jpg', scan(), 'test', defaults, 'lot');
      expect(card.product_id).toBe(
        vector.expected.outcome === 'accept'
          ? vector.expected.product_id
          : undefined,
      );
      expect(card.decided_by).toBe('auto');
    });

    it('offers only the candidates the core did not set aside', () => {
      expect(offered(scan()).every(candidate => !candidate.excluded)).toBe(
        true,
      );
    });
  },
);

it('records the person’s answer as theirs', () => {
  const [asked] = vectors.filter(v => v.expected.outcome === 'ask');
  const card = decided(
    'photo.jpg',
    core.recognize('fixture', asked.fingerprint, asked.signals, asked.settings),
    'test',
    defaults,
    'lot',
  );
  const [first] = offered(card.scan);
  expect(answer(card, first.product_id)).toMatchObject({
    product_id: first.product_id,
    decided_by: 'user',
  });
});

describe('reading a photo', () => {
  it('is refused for an index made by a method the core cannot make', async () => {
    expect(await pictureKind(ask, 'bits-1')).toBeUndefined();
    const {reading, scan} = await scanPhoto(
      ask,
      'fixture',
      photo,
      [],
      settings,
    );
    expect(reading.problems?.map(problem => problem.code)).toEqual([
      'recognition.method_unknown',
    ]);
    expect(scan).toBeUndefined();
  });

  it('takes the printed code, number, and language from the lines read', async () => {
    const {reading} = await scanPhoto(
      ask,
      'fixture',
      photo,
      ['Lightning Bolt', '0123/0281 R', 'MH3 • EN'],
      settings,
    );
    expect(reading.signals).toEqual({
      code: 'MH3',
      number: '0123',
      language: 'en',
    });
  });

  /** Loads an index of one card, made by a method from one picture. */
  function indexOne(method: string, fingerprint: string) {
    const built = core.build_index(
      {
        game: 'mtg',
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
      [{product_id: 'bolt', finish: 'nonfoil', lang: 'en', fingerprint}],
    );
    core.load_index(method, new Uint8Array(built.bytes));
  }

  it('recognises a picture an exact-bytes index was made from, by its file', async () => {
    expect(await pictureKind(ask, 'exact-bytes-1')).toBe('file');
    indexOne(
      'exact-bytes-1',
      core.fingerprint_picture('exact-bytes-1', photo).fingerprint!,
    );
    const {scan} = await scanPhoto(ask, 'exact-bytes-1', photo, [], settings);
    expect(scan).toMatchObject({outcome: 'accept', product_id: 'bolt'});
  });

  it('recognises a card by its pixels for a perceptual index', async () => {
    expect(await pictureKind(ask, 'card-dct256-1')).toBe('pixels');
    const pixels = new Uint8ClampedArray(40 * 56 * 4).map((_v, at) =>
      at % 4 === 3 ? 255 : (at * 7) % 251,
    );
    const card = cardPicture(40, 56, pixels);
    indexOne(
      'card-dct256-1',
      core.fingerprint_card('card-dct256-1', card).fingerprint!,
    );
    const {scan} = await scanPhoto(ask, 'card-dct256-1', card, [], settings);
    expect(scan).toMatchObject({outcome: 'accept', product_id: 'bolt'});
  });

  it('passes no lines where the browser has no text reader', async () => {
    expect(await printedLines(new Blob([photo]))).toEqual([]);
  });
});
