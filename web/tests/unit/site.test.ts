import {existsSync, readFileSync} from 'node:fs';
import {parquetWriteBuffer} from 'hyparquet-writer';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {isUnlisted, listedAsChosen} from '#lib/headers.ts';
import {forget} from '#lib/server/release.ts';
import {links, site} from '#lib/site.ts';
import {GET as index} from '../../src/routes/sitemap.xml/+server.ts';
import {GET as sitemap} from '../../src/routes/sitemaps/[game]/[kind]/[part].xml/+server.ts';
import {
  limits,
  split,
  urlset,
} from '../../src/routes/sitemaps/sitemaps.server.ts';

const objects = vi.hoisted(() => new Map<string, Uint8Array>());

/** A bucket as Cloudflare's runtime hands it to the Worker, reading parts of an object. */
vi.mock('cloudflare:workers', () => ({
  waitUntil: () => {},
  env: {
    DATA: {
      async head(key: string) {
        const bytes = objects.get(key);
        return bytes ? {size: bytes.length, httpEtag: '"e"'} : null;
      },
      async get(key: string, {range}: {range?: Headers} = {}) {
        const bytes = objects.get(key);
        if (!bytes) {
          return null;
        }
        const [first, last] = (
          range?.get('range') ?? `bytes=0-${bytes.length - 1}`
        )
          .slice('bytes='.length)
          .split('-')
          .map(Number);
        const part = bytes.slice(first, last + 1);
        return {
          size: bytes.length,
          httpEtag: '"e"',
          body: new Response(part).body,
          text: async () => new TextDecoder().decode(part),
        };
      },
    },
  },
}));

describe('the security contact file', () => {
  const fields = new Map(
    readFileSync('static/.well-known/security.txt', 'utf8')
      .trim()
      .split('\n')
      .map(line => {
        const separator = line.indexOf(': ');
        return [line.slice(0, separator), line.slice(separator + 2)];
      }),
  );

  it('says where to report a vulnerability', () => {
    expect(fields.get('Contact')).toBe(
      `${links.repository}/security/advisories/new`,
    );
  });

  it('expires in the future, and less than a year from now', () => {
    const expires = Date.parse(fields.get('Expires')!);
    const year = 365 * 24 * 60 * 60 * 1000;
    expect(expires).toBeGreaterThan(Date.now());
    expect(expires).toBeLessThan(Date.now() + year);
  });

  it('names its own address', () => {
    expect(fields.get('Canonical')).toBe(
      `${site.origin}/.well-known/security.txt`,
    );
  });
});

describe('the page template', () => {
  const template = readFileSync('src/app.html', 'utf8');
  const files = [...template.matchAll(/%sveltekit\.assets%\/([\w.-]+)/g)].map(
    match => match[1],
  );

  it.each([...files, 'link-preview.png'])('links to %s, which exists', file => {
    expect(existsSync(`static/${file}`)).toBe(true);
  });
});

describe('the robots file', () => {
  const lines = readFileSync('static/robots.txt', 'utf8').trim().split('\n');

  it('names the sitemap', () => {
    expect(lines).toContain(`Sitemap: ${site.origin}/sitemap.xml`);
  });

  it('keeps crawlers out of the API alone', () => {
    expect(lines.filter(line => line.startsWith('Disallow:'))).toEqual([
      'Disallow: /v1/',
    ]);
  });

  // A crawler must read a page to read its noindex.
  it.each(['/account', '/sign-in/link', '/overlays/live/x', '/lists/link/x'])(
    'lets crawlers read %s, which asks not to be listed',
    path => {
      expect(isUnlisted(path)).toBe(true);
    },
  );

  it('asks not to list a page whose owner said so, and lists one whose owner did not', () => {
    const locals = {locale: 'en'};
    expect(listedAsChosen(locals, true)).toBe(true);
    expect(locals).toEqual({locale: 'en'});
    expect(listedAsChosen(locals, false)).toBe(false);
    expect(locals).toEqual({locale: 'en', unlisted: true});
  });
});

describe('splitting a sitemap', () => {
  it('names at most 50,000 addresses in each part', () => {
    const addresses = Array.from(
      {length: limits.addresses + 1},
      (_v, at) => `${site.origin}/mtg/card/${at}`,
    );
    expect(split(addresses).map(part => part.length)).toEqual([
      limits.addresses,
      1,
    ]);
  });

  it('keeps each part within 50 MB', () => {
    const long = (at: number) =>
      `${site.origin}/mtg/deck/${String(at).padStart(2000, '0')}`;
    const parts = split(Array.from({length: 30_000}, (_v, at) => long(at)));
    expect(parts.length).toBe(2);
    for (const part of parts) {
      expect(urlset(part).length).toBeLessThanOrEqual(limits.bytes);
    }
  });
});

describe('the sitemaps', () => {
  const table = (columns: Record<string, Array<string | null>>) =>
    new Uint8Array(
      parquetWriteBuffer({
        columnData: Object.entries(columns).map(([name, data]) => ({
          name,
          data,
          type: 'STRING',
          nullable: true,
        })),
      }),
    );
  const folder = (dataset: string) => `latest/${dataset}/0.20261202.0/`;
  const event = {setHeaders: vi.fn()};
  const read = async (response: Response) => ({
    type: response.headers.get('content-type'),
    body: await response.text(),
  });
  const asked = (game: string, kind: string, part: string) =>
    sitemap({...event, params: {game, kind, part}} as never);

  beforeEach(() => {
    const entry = (dataset: string) => ({
      version: '0.20261202.0',
      channel: 'latest',
      manifest_url: `${folder(dataset)}manifest.json`,
    });
    objects.set(
      'index.json',
      new TextEncoder().encode(
        JSON.stringify({
          serial: 1,
          expires: '2099-01-01T00:00:00Z',
          current: {
            catalog: {latest: '0.20261202.0'},
            metagame: {latest: '0.20261202.0'},
          },
          datasets: {
            catalog: [entry('catalog')],
            metagame: [entry('metagame')],
          },
        }),
      ),
    );
    for (const dataset of ['catalog', 'metagame']) {
      objects.set(`${folder(dataset)}manifest.json`, new Uint8Array());
    }
    objects.set(
      `${folder('catalog')}items.parquet`,
      table({
        item_id: ['sol-ring', 'sol-ring-old', 'bravo', 'a token/two'],
        game_id: ['mtg', 'mtg', 'fab', 'mtg'],
        merged_into: [null, 'sol-ring', null, null],
      }),
    );
    objects.set(
      `${folder('catalog')}sets.parquet`,
      table({set_id: ['set-m3c', 'set-wtr'], game_id: ['mtg', 'fab']}),
    );
    objects.set(
      `${folder('metagame')}events.parquet`,
      table({event_id: ['event-open'], game_id: ['mtg']}),
    );
    objects.set(
      `${folder('metagame')}lists.parquet`,
      table({list_id: ['list-1', 'list-2'], game_id: ['mtg', 'mtg']}),
    );
  });

  afterEach(() => {
    objects.clear();
    forget();
  });

  it('are named by an index, one for each game and kind of page', async () => {
    const {type, body} = await read(await index(event as never));
    expect(type).toBe('application/xml; charset=utf-8');
    const named = [...body.matchAll(/<loc>(.+?)<\/loc>/g)].map(
      match => match[1],
    );
    expect(named).toEqual(
      [
        'mtg/cards',
        'mtg/sets',
        'mtg/events',
        'mtg/decks',
        'fab/cards',
        'fab/sets',
      ].map(each => `${site.origin}/sitemaps/${each}/1.xml`),
    );
    expect(event.setHeaders).toHaveBeenCalledWith({
      'X-Riffle-Release': 'catalog/0.20261202.0, metagame/0.20261202.0',
      'Cache-Control': 'public, max-age=300',
    });
  });

  it('name a game’s pages, but not an item folded into another', async () => {
    const {body} = await read(await asked('mtg', 'cards', '1'));
    expect(body).toBe(
      urlset([
        `${site.origin}/mtg/card/sol-ring`,
        `${site.origin}/mtg/card/a%20token%2Ftwo`,
      ]),
    );
  });

  it.each([
    ['a kind of page with no sitemap', 'mtg', 'players', '1'],
    ['a part past the last', 'mtg', 'decks', '2'],
    ['a part that is not a number', 'mtg', 'decks', '01'],
    ['a game with none of the kind', 'fab', 'decks', '1'],
  ])('answer 404 for %s', async (_v, game, kind, part) => {
    await expect(asked(game, kind, part)).rejects.toMatchObject({status: 404});
  });

  it('answer 503 when no release can be read', async () => {
    objects.clear();
    await expect(index(event as never)).rejects.toMatchObject({status: 503});
  });
});
