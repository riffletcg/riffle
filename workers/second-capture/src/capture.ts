/**
 * One tick of the second capture: read how the collector at home stands, and
 * ask only the feeds it has missed, once a slot each.
 *
 * Nothing is computed over a body. It goes into the bucket as it came, and the
 * exchange it came in is written beside it, last, so a body with no exchange
 * is a try that was cut short. Nothing in the bucket is written twice: each
 * try has objects of its own, named by the tick it was made on.
 */

import {
  type Feed,
  address,
  allowed,
  compact,
  folder,
  heartbeat,
  retryAt,
  slot,
  stamp,
  TICK,
  VERSION,
} from './plan.ts';
import {parted, sure} from './store.ts';

export interface Env {
  /** The bucket the collector at home writes its heartbeat into. Only read. */
  HEARTBEAT: R2Bucket;
  /** This Worker's own bucket. */
  CAPTURES: R2Bucket;
  /** The heartbeat's key in its bucket. */
  HEARTBEAT_KEY: string;
  /** How long a source is given to begin its answer. */
  ANSWER_SECONDS: number;
}

/** What every asking of a tick shares. */
interface Asking {
  bucket: R2Bucket;
  agent: string;
  /** How long a source is given to begin its answer, in milliseconds. */
  patience: number;
}

/** The most an index that names another feed's address may weigh. */
const INDEX_MOST = 1024 * 1024;

/** What one address is asked as: a feed of a source, for a slot. */
interface Asked {
  source: string;
  feed: string;
  url: string;
  accept: string;
  hosts: string[];
  slot: Date;
  every_seconds: number;
}

/** Why a try kept nothing. */
class Missed extends Error {
  constructor(
    message: string,
    readonly url: string,
    readonly status: number | null = null,
    readonly retryAfter: string | null = null,
  ) {
    super(message);
  }
}

function why(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/**
 * Keep an answer's body under a key, never holding the whole of it.
 *
 * @param length The length the answer says the body has, where it is the
 *   length of the bytes that arrive.
 */
async function store(
  bucket: R2Bucket,
  key: string,
  body: ReadableStream<Uint8Array>,
  length: string | null,
): Promise<number> {
  if (length === null || !/^\d+$/.test(length)) {
    return (await parted(bucket, key, body)).size;
  }
  // A body of a known length is piped straight through, and one that ends
  // short of what it said is not kept.
  const whole = new FixedLengthStream(Number(length));
  const [kept] = await Promise.all([
    bucket.put(key, whole.readable),
    body.pipeTo(whole.writable),
  ]);
  return sure(kept).size;
}

/**
 * Ask one address and keep the answer under a try's prefix: the body, then the
 * exchange. Returns the body's key and how many bytes it holds.
 */
async function keep(
  {bucket, agent, patience}: Asking,
  asked: Asked,
  began: string,
): Promise<{key: string; bytes: number}> {
  if (!allowed(asked.url, asked.hosts)) {
    throw new Missed(
      `${asked.feed} is not at an https address on a host its source names`,
      asked.url,
    );
  }
  // The same three headers the collector at home sends.
  const headers = {
    Accept: asked.accept,
    'Accept-Encoding': 'gzip',
    'User-Agent': agent,
  };
  const started = new Date();
  // Only the wait for the answer to begin is limited. A long body may take
  // as long as the run is allowed.
  const waiting = new AbortController();
  const timer = setTimeout(() => waiting.abort(), patience);
  let response: Response;
  try {
    // A source that sends the asker elsewhere is not followed, as at home.
    response = await fetch(asked.url, {
      headers,
      redirect: 'manual',
      signal: waiting.signal,
    });
  } catch (e) {
    throw new Missed(`${asked.feed} gave no answer (${why(e)})`, asked.url);
  } finally {
    clearTimeout(timer);
  }
  const body = response.body;
  if (!response.ok || body === null) {
    await body?.cancel();
    throw new Missed(
      `${asked.feed} answered HTTP ${response.status}`,
      asked.url,
      response.status,
      response.headers.get('Retry-After'),
    );
  }
  // The runtime may take an encoding off a body before it is read here, so
  // the length an encoded answer names is not relied on. Whether it did is
  // for the reader of the bucket to see, which has the bytes and the headers.
  const encoding = response.headers.get('Content-Encoding') ?? 'identity';
  const plain = encoding.trim().toLowerCase() === 'identity';
  const to = `${folder('captures', asked.source, asked.feed, asked.slot)}${began}/`;
  let bytes: number;
  try {
    const length = plain ? response.headers.get('Content-Length') : null;
    bytes = await store(bucket, `${to}body`, body, length);
  } catch (e) {
    throw new Missed(
      `the answer of ${asked.feed} could not be kept whole (${why(e)})`,
      asked.url,
      response.status,
    );
  }
  const exchange = {
    version: VERSION,
    source: asked.source,
    feed: asked.feed,
    slot: stamp(asked.slot),
    every_seconds: asked.every_seconds,
    started: stamp(started),
    finished: stamp(new Date()),
    request: {method: 'GET', url: asked.url, headers: Object.entries(headers)},
    status: response.status,
    status_text: response.statusText,
    headers: [...response.headers],
    bytes,
  };
  await bucket.put(`${to}exchange.json`, JSON.stringify(exchange));
  return {key: `${to}body`, bytes};
}

/** Find where a feed is now, keeping the index that says so on the way. */
async function found(
  asking: Asking,
  asked: Asked,
  via: NonNullable<Feed['via']>,
  began: string,
): Promise<string> {
  const index = {...asked, feed: via.feed, url: via.url, accept: via.accept};
  const kept = await keep(asking, index, began);
  if (kept.bytes > INDEX_MOST) {
    throw new Missed(`${via.feed} is too large to be an index`, via.url);
  }
  let named: string | null = null;
  try {
    named = address(via, await (await asking.bucket.get(kept.key))?.json());
  } catch {
    // An index that is not JSON names nothing.
  }
  if (named === null) {
    throw new Missed(`${via.feed} does not name ${asked.feed}`, via.url);
  }
  return named;
}

/** Try one missed feed, unless its slot is kept already or it is too soon. */
async function attempt(
  asking: Asking,
  feed: Feed,
  at: Date,
  now: Date,
): Promise<void> {
  const {bucket} = asking;
  const kept = await bucket.list({
    prefix: folder('captures', feed.source, feed.feed, at),
  });
  if (kept.objects.some(one => one.key.endsWith('/exchange.json'))) {
    return;
  }
  const misses = folder('misses', feed.source, feed.feed, at);
  const tried = (await bucket.list({prefix: misses})).objects;
  const last = tried.at(-1);
  if (last !== undefined) {
    const miss = await (await bucket.get(last.key))?.json<{retry_at: string}>();
    if (miss !== undefined && now.getTime() < Date.parse(miss.retry_at)) {
      return;
    }
  }
  const began = compact(now);
  const asked = {...feed, slot: at};
  const said = {source: feed.source, feed: feed.feed, slot: stamp(at)};
  try {
    const url = feed.via
      ? await found(asking, asked, feed.via, began)
      : feed.url;
    const {bytes} = await keep(asking, {...asked, url}, began);
    console.log(JSON.stringify({...said, kept: bytes}));
  } catch (e) {
    const missed = e instanceof Missed ? e : new Missed(why(e), feed.url);
    const miss = {
      version: VERSION,
      ...said,
      every_seconds: feed.every_seconds,
      started: stamp(now),
      status: missed.status,
      error: missed.message,
      url: missed.url,
      retry_at: stamp(retryAt(now, tried.length + 1, feed, missed.retryAfter)),
    };
    await bucket.put(`${misses}${began}.json`, JSON.stringify(miss));
    console.log(JSON.stringify({...said, missed: missed.message}));
  }
}

/** Run one tick: ask each feed the collector at home has missed. */
export async function tick(env: Env, now: Date): Promise<void> {
  const held = await env.HEARTBEAT.get(env.HEARTBEAT_KEY);
  if (held === null) {
    console.log('no heartbeat has been written yet, so nothing is asked');
    return;
  }
  const beat = heartbeat(await held.text());
  const due = beat.feeds.flatMap(feed => {
    const at = slot(feed, now);
    return at === null ? [] : [{feed, at}];
  });
  // A different feed goes first on each tick, so a feed whose size ends the
  // run cannot keep the others from their turn.
  const first = Math.floor(now.getTime() / TICK) % (due.length || 1);
  const asking = {
    bucket: env.CAPTURES,
    agent: beat.user_agent,
    patience: env.ANSWER_SECONDS * 1000,
  };
  for (const {feed, at} of [...due.slice(first), ...due.slice(0, first)]) {
    await attempt(asking, feed, at, now);
  }
}
