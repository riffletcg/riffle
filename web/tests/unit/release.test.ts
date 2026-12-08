import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {cachedPage} from '#lib/server/pages.ts';
import {
  forget,
  readIndex,
  release,
  releaseFile,
  releaseHeader,
  servedReleases,
} from '#lib/server/release.ts';
import {GET as served} from '../../src/routes/data/[dataset]/[version]/[...file]/+server.ts';
import {site} from './browser.ts';

const objects = vi.hoisted(() => new Map<string, string>());
const later = vi.hoisted(() => [] as Array<Promise<unknown>>);

/**
 * A bucket as Cloudflare's runtime hands it to the Worker: every object has
 * the version `"e"`, and a part past an object's end is refused.
 */
vi.mock('cloudflare:workers', () => ({
  waitUntil: (work: Promise<unknown>) => later.push(work),
  env: {
    DATA: {
      async head(key: string) {
        const text = objects.get(key);
        return text === undefined
          ? null
          : {size: new TextEncoder().encode(text).length, httpEtag: '"e"'};
      },
      async get(
        key: string,
        {range, onlyIf}: {range?: Headers; onlyIf?: Headers} = {},
      ) {
        const text = objects.get(key);
        if (text === undefined) {
          return null;
        }
        const bytes = new TextEncoder().encode(text);
        const object = {size: bytes.length, httpEtag: '"e"'};
        if (onlyIf?.get('if-none-match') === '"e"') {
          return object;
        }
        const [, first, last] =
          /^bytes=(\d+)-(\d*)$/.exec(range?.get('range') ?? '') ?? [];
        if (first === undefined) {
          return {
            ...object,
            body: new Response(bytes).body,
            text: async () => text,
          };
        }
        const offset = Number(first);
        if (offset >= bytes.length) {
          throw new Error('The range is not satisfiable.');
        }
        const end = last
          ? Math.min(Number(last) + 1, bytes.length)
          : bytes.length;
        const part = bytes.slice(offset, end);
        return {
          ...object,
          range: {offset, length: part.length},
          body: new Response(part).body,
          text: async () => new TextDecoder().decode(part),
        };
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

afterEach(() => {
  forget();
  vi.unstubAllGlobals();
});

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

describe('the releases a page depends on', () => {
  it('are each dataset’s served release', async () => {
    publish(1, '0.2', [entry('0.1'), entry('0.2')], ['0.1', '0.2']);
    const {releases} = await servedReleases(Date.parse('2026-12-08'));
    expect(releases.map(found => found.version)).toEqual(['0.2']);
  });

  it('are stale once the index has expired, and still served', async () => {
    publish(1, '0.2', [entry('0.2')], ['0.2']);
    expect(await servedReleases(Date.parse('2026-12-08'))).toMatchObject({
      stale: false,
    });
    forget();
    expect(await servedReleases(Date.parse('2026-12-10'))).toMatchObject({
      releases: [expect.objectContaining({version: '0.2'})],
      stale: true,
    });
  });
});

describe('a published file asked for by its version', () => {
  beforeEach(() => {
    publish(
      1,
      '0.2',
      [entry('0.1', {withdrawn: '2026-12-01', successor: '0.2'}), entry('0.2')],
      ['0.1', '0.2'],
    );
    objects.set('latest/catalog/0.2/sets.csv', 'set_id\nset-m3c\n');
  });

  /** Asks the site for a file, as a reader does. */
  const ask = (version: string, file: string, headers: HeadersInit = {}) =>
    served({
      params: {dataset: 'catalog', version, file},
      request: new Request(`${site}/data/catalog/${version}/${file}`, {
        headers,
      }),
    } as never);

  it('is served from that version’s folder, kept for a year, to any site', async () => {
    const answer = await ask('0.2', 'sets.csv');
    expect(answer.status).toBe(200);
    expect(await answer.text()).toBe('set_id\nset-m3c\n');
    expect(Object.fromEntries(answer.headers)).toMatchObject({
      'cache-control': 'public, max-age=31536000, immutable',
      'access-control-allow-origin': '*',
      'accept-ranges': 'bytes',
      etag: '"e"',
      'x-riffle-release': 'catalog/0.2',
    });
  });

  it('is served in part, as a Parquet reader asks for it', async () => {
    const answer = await ask('0.2', 'sets.csv', {Range: 'bytes=0-5'});
    expect(answer.status).toBe(206);
    expect(answer.headers.get('Content-Range')).toBe('bytes 0-5/15');
    expect(await answer.text()).toBe('set_id');
  });

  it('answers 416 for a part past its end, naming its size', async () => {
    const answer = await ask('0.2', 'sets.csv', {Range: 'bytes=99-'});
    expect(answer.status).toBe(416);
    expect(answer.headers.get('Content-Range')).toBe('bytes */15');
  });

  it('answers 304, with no body, to a reader that holds its version', async () => {
    const answer = await ask('0.2', 'sets.csv', {'If-None-Match': '"e"'});
    expect(answer.status).toBe(304);
    expect(answer.body).toBeNull();
  });

  it('answers a withdrawn version with 451 and what replaced it', async () => {
    const answer = await ask('0.1', 'manifest.json');
    expect(answer.status).toBe(451);
    expect(answer.headers.get('Content-Type')).toBe('application/problem+json');
    expect(await answer.json()).toMatchObject({
      code: 'release.withdrawn',
      params: {successor: '0.2'},
    });
  });

  it.each([
    ['a version the index does not name', '0.9', 'manifest.json'],
    ['a file the version does not have', '0.2', 'nothing.csv'],
  ])('answers %s with a problem document', async (_case, version, file) => {
    const answer = await ask(version, file);
    expect(answer.status).toBe(404);
    expect(answer.headers.get('Content-Type')).toBe('application/problem+json');
    expect(await answer.json()).toMatchObject({code: 'request.not_found'});
  });

  it('is found by the release reader with nothing asked but the file', async () => {
    const found = await releaseFile('catalog', '0.2', 'sets.csv');
    expect('object' in found && found.object.size).toBe(15);
  });
});

describe('a page at the edge', () => {
  const kept = new Map<string, Response>();
  const variant = {locale: 'en', build: '1'};

  beforeEach(() => {
    kept.clear();
    later.length = 0;
    publish(1, '0.2', [entry('0.2')], ['0.2']);
    vi.stubGlobal('caches', {
      open: async () => ({
        match: async (key: Request) => kept.get(key.url)?.clone(),
        put: async (key: Request, answer: Response) => {
          kept.set(key.url, answer);
        },
      }),
    });
  });

  const page = (headers: HeadersInit = {}) =>
    vi.fn(
      async () =>
        new Response('<h1>Sol Ring</h1>', {
          headers: {
            'Content-Type': 'text/html',
            'Cache-Control': 'public, max-age=300',
            ...headers,
          },
        }),
    );

  /** Asks for a page, and waits for whatever the Worker does after answering. */
  async function ask(
    render: () => Promise<Response>,
    headers: HeadersInit = {},
    asked = variant,
  ) {
    const url = new URL('/mtg/card/sol-ring', site);
    const answer = await cachedPage(
      {request: new Request(url, {headers}), url},
      asked,
      render,
    );
    await Promise.all(later);
    return answer;
  }

  it('is rendered once, and then served from the cache', async () => {
    const render = page();
    const first = await ask(render);
    const second = await ask(render);
    expect(render).toHaveBeenCalledOnce();
    expect(first.headers.get('Cache-Status')).toBe(
      'riffle-pages; fwd=uri-miss; stored',
    );
    expect(second.headers.get('Cache-Status')).toBe('riffle-pages; hit');
    expect(await second.text()).toBe('<h1>Sol Ring</h1>');
  });

  it('is rendered again for a new release, a new build, or another language', async () => {
    const render = page();
    await ask(render);
    await ask(render, {}, {...variant, locale: 'en-XA'});
    await ask(render, {}, {...variant, build: '2'});
    publish(2, '0.3', [entry('0.3')], ['0.3']);
    forget();
    await ask(render);
    expect(render).toHaveBeenCalledTimes(4);
  });

  it('answers 304, with no body, to a browser that holds the same version', async () => {
    const render = page();
    const etag = (await ask(render)).headers.get('ETag')!;
    expect(etag).toMatch(/^W\/"[0-9a-f]{32}"$/);
    const again = await ask(render, {'If-None-Match': etag});
    expect(again.status).toBe(304);
    expect(again.body).toBeNull();
    expect(again.headers.get('ETag')).toBe(etag);
    expect(again.headers.has('Content-Security-Policy')).toBe(false);
  });

  it('tells every cache to ask again when it was built without a part', async () => {
    const answer = await ask(page({'X-Riffle-Degraded': '1'}));
    expect(answer.headers.get('Cache-Control')).toBe('no-cache');
    expect(answer.headers.has('X-Riffle-Degraded')).toBe(false);
  });

  it('keeps the version the framework gave it', async () => {
    const render = page({ETag: '"bytes"'});
    await ask(render);
    const again = await ask(render, {'If-None-Match': '"bytes"'});
    expect(again.status).toBe(304);
    expect(render).toHaveBeenCalledOnce();
  });

  it('is never what a request for part of a file is answered with', async () => {
    const render = page();
    await ask(render);
    await ask(render, {Range: 'bytes=0-9'});
    expect(render).toHaveBeenCalledTimes(2);
  });

  it('is never served to, or kept from, a browser that is signed in', async () => {
    const render = page();
    await ask(render);
    const signedIn = await ask(render, {Cookie: '__Host-riffle_session=rfs_a'});
    expect(render).toHaveBeenCalledTimes(2);
    expect(signedIn.headers.has('Cache-Status')).toBe(false);
  });

  it.each([
    ['is private', {'Cache-Control': 'private, no-store'}],
    ['sets a cookie', {'Set-Cookie': 'a=b'}],
    ['was built without a part', {'X-Riffle-Degraded': '1'}],
    [
      'has a policy with a nonce',
      {'Content-Security-Policy': "script-src 'nonce-abc'"},
    ],
  ])('is not kept when its answer %s', async (_case, headers) => {
    const render = page(headers);
    await ask(render);
    await ask(render);
    expect(render).toHaveBeenCalledTimes(2);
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
