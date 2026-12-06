import {readFileSync} from 'node:fs';
import type {Scan, ScanSettings, Signals} from 'riffle-core';
import {beforeAll, describe, expect, it} from 'vitest';
import {
  answer,
  decided,
  offered,
  printedLines,
  readsBy,
  scanPhoto,
} from '#lib/photos.ts';
import {contract, core} from './core.ts';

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
      const card = decided('photo.jpg', scan(), 'test', defaults);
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
  );
  const [first] = offered(card.scan);
  expect(answer(card, first.product_id)).toMatchObject({
    product_id: first.product_id,
    decided_by: 'user',
  });
});

describe('reading a photo', () => {
  it('is refused for an index made by a method the core cannot make', () => {
    expect(readsBy(core, 'bits-1')).toBe(false);
    const {reading, scan} = scanPhoto(core, 'fixture', photo, [], settings);
    expect(reading.problems?.map(problem => problem.code)).toEqual([
      'recognition.method_unknown',
    ]);
    expect(scan).toBeUndefined();
  });

  it('takes the printed code, number, and language from the lines read', () => {
    const {reading} = scanPhoto(
      core,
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

  it('recognises a picture an exact-bytes index was made from', () => {
    expect(readsBy(core, 'exact-bytes-1')).toBe(true);
    const {fingerprint} = core.fingerprint_picture('exact-bytes-1', photo);
    const built = core.build_index(
      {
        game: 'mtg',
        model_version: 'exact-bytes-1',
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
      [
        {
          product_id: 'bolt',
          finish: 'nonfoil',
          lang: 'en',
          fingerprint: fingerprint!,
        },
      ],
    );
    core.load_index('exact', new Uint8Array(built.bytes));
    const {scan} = scanPhoto(core, 'exact', photo, [], settings);
    expect(scan).toMatchObject({outcome: 'accept', product_id: 'bolt'});
  });

  it('passes no lines where the browser has no text reader', async () => {
    expect(await printedLines(new Blob([photo]))).toEqual([]);
  });
});
