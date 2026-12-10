import {createHash} from 'node:crypto';
import {gzipSync} from 'node:zlib';

import {type Miniflare, Response} from 'miniflare';
import {afterEach, beforeEach, expect, test} from 'vitest';

import {type Outside, start} from '../../testing/runtime.ts';
import {type Feed} from '../src/plan.ts';

const NOON = new Date('2026-12-02T12:00:00Z');
const MINUTE = 60_000;
const MIB = 1024 * 1024;
const LIST = 'https://api.example.com/pricelist';
const SLOT = 'captures/cardkingdom/pricelist/20261202T110000Z/';

let worker: Miniflare;
/** Every address the Worker asked, in order. */
let asked: string[];
/** The headers of the last request it sent. */
let sent: Record<string, string>;
/** What the source answers. */
let source: Outside;

beforeEach(async () => {
  asked = [];
  source = () => new Response('{"prices": []}');
  const outside: Outside = request => {
    asked.push(request.url);
    sent = Object.fromEntries(request.headers);
    return source(request);
  };
  worker = await start('second-capture', outside, {ANSWER_SECONDS: 0.2});
});

afterEach(async () => {
  await worker.dispose();
});

function feed(more: Partial<Feed> = {}): Feed {
  return {
    source: 'cardkingdom',
    feed: 'pricelist',
    url: LIST,
    accept: 'application/json',
    hosts: ['api.example.com'],
    checked: '2026-12-01T23:00:00Z',
    not_before: null,
    due_by: '2026-12-02T11:00:00Z',
    every_seconds: 12 * 3600,
    via: null,
    ...more,
  };
}

/** Write the heartbeat the collector at home would. */
async function beat(...feeds: Feed[]): Promise<void> {
  const held = {
    version: 1,
    written: '2026-12-01T23:00:00Z',
    user_agent: 'riffle/1.2 (+https://example.com/riffle)',
    feeds,
  };
  const bucket = await worker.getR2Bucket('HEARTBEAT');
  await bucket.put('heartbeat.json', JSON.stringify(held));
}

/** Start the Worker as its timer does, so many minutes after noon. */
async function tick(minutes = 0): Promise<string> {
  const at = new Date(NOON.getTime() + minutes * MINUTE);
  const run = await (await worker.getWorker()).scheduled({scheduledTime: at});
  return run.outcome;
}

/** Return the keys in the Worker's own bucket. */
async function keys(): Promise<string[]> {
  const bucket = await worker.getR2Bucket('CAPTURES');
  return (await bucket.list()).objects.map(one => one.key);
}

async function read(key: string): Promise<Buffer> {
  const held = await (await worker.getR2Bucket('CAPTURES')).get(key);
  return Buffer.from(await held!.arrayBuffer());
}

async function json(key: string) {
  return JSON.parse((await read(key)).toString());
}

/** A body of a size, made a mebibyte at a time, and its SHA-256 once read. */
function large(bytes: number) {
  const hash = createHash('sha256');
  let made = 0;
  const body = new ReadableStream<Uint8Array>({
    pull(controller) {
      const chunk = new Uint8Array(Math.min(MIB, bytes - made)).fill(
        made % 251,
      );
      made += chunk.byteLength;
      hash.update(chunk);
      controller.enqueue(chunk);
      if (made === bytes) {
        controller.close();
      }
    },
  });
  return {body, digest: () => hash.digest('hex')};
}

test('while the heartbeat says the collector is not late, nothing is asked', async () => {
  await beat(feed({due_by: '2026-12-02T12:00:01Z'}));
  expect(await tick()).toBe('ok');
  expect([asked, await keys()]).toEqual([[], []]);
});

test('with no heartbeat written yet, nothing is asked', async () => {
  expect(await tick()).toBe('ok');
  expect([asked, await keys()]).toEqual([[], []]);
});

test('a feed the collector has missed is asked once, and kept as it came with its exchange', async () => {
  await beat(feed(), feed({feed: 'sealed', due_by: '2026-12-03T00:00:00Z'}));
  source = () =>
    new Response('{"prices": [1]}', {
      headers: {'Content-Type': 'application/json', ETag: '"a"'},
    });
  expect(await tick()).toBe('ok');
  expect(asked).toEqual([LIST]);
  expect(sent).toMatchObject({
    accept: 'application/json',
    'accept-encoding': 'gzip',
    'user-agent': 'riffle/1.2 (+https://example.com/riffle)',
  });
  const to = `${SLOT}20261202T120000Z/`;
  expect(await keys()).toEqual([`${to}body`, `${to}exchange.json`]);
  expect((await read(`${to}body`)).toString()).toBe('{"prices": [1]}');
  const exchange = await json(`${to}exchange.json`);
  expect(exchange).toMatchObject({
    version: 1,
    source: 'cardkingdom',
    feed: 'pricelist',
    slot: '2026-12-02T11:00:00Z',
    every_seconds: 43200,
    request: {
      method: 'GET',
      url: LIST,
      headers: [
        ['Accept', 'application/json'],
        ['Accept-Encoding', 'gzip'],
        ['User-Agent', 'riffle/1.2 (+https://example.com/riffle)'],
      ],
    },
    status: 200,
    bytes: 15,
  });
  expect(exchange.headers).toContainEqual(['etag', '"a"']);
  expect(Date.parse(exchange.finished)).toBeGreaterThanOrEqual(
    Date.parse(exchange.started),
  );
});

test('a second tick in the same slot asks nothing, and the next slot is asked once more', async () => {
  await beat(feed());
  await tick();
  await tick(5);
  await tick(10 * 60);
  expect(asked).toEqual([LIST]);
  await tick(11 * 60);
  await tick(11 * 60 + 5);
  expect(asked).toEqual([LIST, LIST]);
  expect(await keys()).toContain(
    'captures/cardkingdom/pricelist/20261202T230000Z/20261202T230000Z/body',
  );
});

test('a feed its source asked to be left alone is not asked before then', async () => {
  await beat(feed({not_before: '2026-12-02T12:30:00Z'}));
  await tick(25);
  expect(asked).toEqual([]);
  await tick(30);
  expect(asked).toEqual([LIST]);
});

test('a failed try is written down, waits as the source asked, and a later try makes the slot good', async () => {
  await beat(feed());
  source = () =>
    new Response('busy', {status: 503, headers: {'Retry-After': '1200'}});
  expect(await tick()).toBe('ok');
  const miss =
    'misses/cardkingdom/pricelist/20261202T110000Z/20261202T120000Z.json';
  expect(await keys()).toEqual([miss]);
  expect(await json(miss)).toEqual({
    version: 1,
    source: 'cardkingdom',
    feed: 'pricelist',
    slot: '2026-12-02T11:00:00Z',
    every_seconds: 43200,
    started: '2026-12-02T12:00:00Z',
    status: 503,
    error: 'pricelist answered HTTP 503',
    url: LIST,
    retry_at: '2026-12-02T12:20:00Z',
  });
  source = () => new Response('{"prices": []}');
  await tick(15);
  expect(asked).toEqual([LIST]);
  await tick(20);
  expect(asked).toEqual([LIST, LIST]);
  expect(await keys()).toEqual([
    `${SLOT}20261202T122000Z/body`,
    `${SLOT}20261202T122000Z/exchange.json`,
    miss,
  ]);
  await tick(25);
  expect(asked).toEqual([LIST, LIST]);
});

test('each failed try of a slot is an object of its own, and the wait doubles', async () => {
  await beat(feed());
  // A source that takes the request and never answers.
  source = () => new Promise<Response>(() => {});
  for (const minutes of [0, 5, 10, 15, 20, 25, 30]) {
    await tick(minutes);
  }
  // Tries at noon, five minutes on, and ten minutes after that; the next waits twenty.
  expect(asked.length).toBe(3);
  const misses = (await keys()).map(key => key.split('/').at(-1));
  expect(misses).toEqual([
    '20261202T120000Z.json',
    '20261202T120500Z.json',
    '20261202T121500Z.json',
  ]);
  const last = await json(
    'misses/cardkingdom/pricelist/20261202T110000Z/20261202T121500Z.json',
  );
  expect(last).toMatchObject({status: null, retry_at: '2026-12-02T12:35:00Z'});
  expect(last.error).toContain('pricelist gave no answer');
});

test('an address that is not https on a host the source names is never asked', async () => {
  await beat(
    feed({url: 'http://api.example.com/pricelist'}),
    feed({feed: 'sealed', url: 'https://elsewhere.example.com/sealed'}),
  );
  await tick();
  expect(asked).toEqual([]);
  expect((await keys()).every(key => key.startsWith('misses/'))).toBe(true);
});

test('a source that sends the asker elsewhere is not followed', async () => {
  await beat(feed());
  source = () =>
    new Response(null, {
      status: 302,
      headers: {Location: 'https://elsewhere.example.com/pricelist'},
    });
  await tick();
  expect(asked).toEqual([LIST]);
  const [miss] = await keys();
  expect(await json(miss)).toMatchObject({status: 302});
});

test('a feed whose address an index names is found through it, and both are kept', async () => {
  const index = 'https://api.example.com/bulk-data';
  const file = 'https://data.example.com/default-cards.json';
  const via = {
    feed: 'bulk-data',
    url: index,
    accept: 'application/json',
    list: 'data',
    where: {type: 'default_cards'},
    keys: ['jsonl_download_uri', 'download_uri'],
  };
  const bulk = feed({
    source: 'scryfall',
    feed: 'bulk/default_cards',
    url: 'https://data.example.com/yesterday.json',
    accept: '*/*',
    hosts: ['api.example.com', 'data.example.com'],
    via,
  });
  await beat(bulk);
  let named = file;
  source = request =>
    request.url === index
      ? Response.json({data: [{type: 'default_cards', download_uri: named}]})
      : new Response('[{"id": 1}]');
  await tick();
  expect(asked).toEqual([index, file]);
  const at = '20261202T110000Z/20261202T120000Z';
  expect(await keys()).toEqual([
    `captures/scryfall/bulk%2Fdefault_cards/${at}/body`,
    `captures/scryfall/bulk%2Fdefault_cards/${at}/exchange.json`,
    `captures/scryfall/bulk-data/${at}/body`,
    `captures/scryfall/bulk-data/${at}/exchange.json`,
  ]);
  const kept = await json(
    `captures/scryfall/bulk%2Fdefault_cards/${at}/exchange.json`,
  );
  expect([kept.feed, kept.request.url]).toEqual(['bulk/default_cards', file]);

  // In the next slot the index names a host the source does not list.
  named = 'https://elsewhere.example.com/default-cards.json';
  await tick(11 * 60);
  expect(asked).toEqual([index, file, index]);
  const miss = (await keys()).find(key => key.startsWith('misses/'));
  expect(await json(miss!)).toMatchObject({
    feed: 'bulk/default_cards',
    url: named,
    error:
      'bulk/default_cards is not at an https address on a host its source names',
  });
});

test('a large body that names no length is kept in parts as it arrives, byte for byte', async () => {
  await beat(feed());
  const served = large(40 * MIB + 7);
  source = () => new Response(served.body);
  expect(await tick()).toBe('ok');
  const to = `${SLOT}20261202T120000Z/`;
  expect((await json(`${to}exchange.json`)).bytes).toBe(40 * MIB + 7);
  const kept = createHash('sha256').update(await read(`${to}body`));
  expect(kept.digest('hex')).toBe(served.digest());
});

test('a large body that names its length is piped through whole', async () => {
  await beat(feed());
  const served = large(24 * MIB);
  source = () =>
    new Response(served.body, {headers: {'Content-Length': `${24 * MIB}`}});
  expect(await tick()).toBe('ok');
  const to = `${SLOT}20261202T120000Z/`;
  expect((await json(`${to}exchange.json`)).bytes).toBe(24 * MIB);
  const kept = createHash('sha256').update(await read(`${to}body`));
  expect(kept.digest('hex')).toBe(served.digest());
});

test('an encoded body is kept as the runtime hands it over, with the headers it came with', async () => {
  await beat(feed());
  const packed = gzipSync('{"prices": [1, 2, 3]}');
  source = () => new Response(packed, {headers: {'Content-Encoding': 'gzip'}});
  await tick();
  const to = `${SLOT}20261202T120000Z/`;
  const exchange = await json(`${to}exchange.json`);
  expect(exchange.headers).toContainEqual(['content-encoding', 'gzip']);
  // This runtime leaves the encoding on. Whichever it does, the bytes kept
  // are the bytes counted, and the reader of the bucket tells the two apart.
  const body = await read(`${to}body`);
  expect(exchange.bytes).toBe(body.byteLength);
  expect([
    packed.toString('hex'),
    '7b22707269636573223a205b312c20322c20335d7d',
  ]).toContain(body.toString('hex'));
});

test('a heartbeat of an unknown version ends the run with an error and asks nothing', async () => {
  const bucket = await worker.getR2Bucket('HEARTBEAT');
  await bucket.put('heartbeat.json', JSON.stringify({version: 2, feeds: []}));
  expect(await tick()).toBe('exception');
  expect(asked).toEqual([]);
});
