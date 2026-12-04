import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  forget,
  readIndex,
  release,
  releaseFile,
  releaseHeader,
} from '#lib/server/release.ts';

const objects = vi.hoisted(() => new Map<string, string>());
vi.mock('cloudflare:workers', () => ({
  env: {
    DATA: {
      async get(key: string) {
        const text = objects.get(key);
        return text === undefined
          ? null
          : {body: undefined, httpEtag: '"e"', text: async () => text};
      },
      async list({prefix}: {prefix: string}) {
        return {
          objects: [...objects.keys()]
            .filter(key => key.startsWith(prefix))
            .map(key => ({key})),
        };
      },
    },
  },
}));

const entry = (version: string, extra: object = {}) => ({
  version,
  channel: 'latest',
  manifest_url: `latest/catalog/${version}/manifest.json`,
  ...extra,
});

/** Puts an index and the manifests named in the bucket. */
function publish(
  serial: number,
  current: string,
  entries: object[],
  manifests: string[],
) {
  objects.clear();
  objects.set(
    'index.json',
    JSON.stringify({
      serial,
      expires: '2026-12-09T00:00:00Z',
      current: {catalog: {latest: current}},
      datasets: {catalog: entries},
    }),
  );
  for (const version of manifests) {
    objects.set(`latest/catalog/${version}/manifest.json`, '{}');
  }
}

afterEach(forget);

describe('the release a page is built from', () => {
  it('is the current one the index names', async () => {
    publish(1, '0.2', [entry('0.1'), entry('0.2')], ['0.1', '0.2']);
    expect(await release('catalog')).toEqual({
      dataset: 'catalog',
      version: '0.2',
      folder: 'latest/catalog/0.2/',
    });
  });

  it('is the one before when the current one cannot be read', async () => {
    publish(
      1,
      '0.3',
      [entry('0.1'), entry('0.2'), entry('0.3')],
      ['0.1', '0.2'],
    );
    expect((await release('catalog'))?.version).toBe('0.2');
  });

  it('is never a withdrawn one', async () => {
    publish(
      1,
      '0.2',
      [entry('0.1'), entry('0.2', {withdrawn: '2026-12-01'})],
      ['0.1', '0.2'],
    );
    expect((await release('catalog'))?.version).toBe('0.1');
  });

  it('is nothing when the bucket holds no index', async () => {
    objects.clear();
    expect(await release('catalog')).toBeUndefined();
  });
});

describe('the index', () => {
  it('is kept when an older copy is served again', async () => {
    publish(5, '0.2', [entry('0.2')], ['0.2']);
    await readIndex(0);
    publish(4, '0.1', [entry('0.1')], ['0.1']);
    expect((await readIndex(120_000))?.serial).toBe(5);
  });

  it('is read again once a minute has passed', async () => {
    publish(5, '0.2', [entry('0.2')], ['0.2']);
    await readIndex(0);
    publish(6, '0.3', [entry('0.3')], ['0.3']);
    expect((await readIndex(30_000))?.serial).toBe(5);
    expect((await readIndex(120_000))?.serial).toBe(6);
  });
});

describe('a file asked for by its version', () => {
  it('is found in that version’s folder', async () => {
    publish(1, '0.2', [entry('0.2')], ['0.2']);
    objects.set('latest/catalog/0.2/sets.csv', 'set_id\n');
    const found = await releaseFile('catalog', '0.2', 'sets.csv');
    expect('object' in found && (await found.object.text())).toBe('set_id\n');
  });

  it('says what replaced a withdrawn version', async () => {
    publish(
      1,
      '0.2',
      [entry('0.1', {withdrawn: '2026-12-01', successor: '0.2'}), entry('0.2')],
      ['0.1', '0.2'],
    );
    expect(await releaseFile('catalog', '0.1', 'manifest.json')).toEqual({
      withdrawn: expect.objectContaining({successor: '0.2'}),
    });
  });

  it('is missing for a version the index does not name', async () => {
    publish(1, '0.2', [entry('0.2')], ['0.2']);
    expect(await releaseFile('catalog', '0.9', 'manifest.json')).toEqual({
      missing: true,
    });
  });
});

it('names every release an answer was built from', () => {
  expect(
    releaseHeader({dataset: 'catalog', version: '0.2', folder: ''}, undefined, {
      dataset: 'metagame',
      version: '0.4',
      folder: '',
    }),
  ).toEqual({'X-Riffle-Release': 'catalog/0.2, metagame/0.4'});
});
