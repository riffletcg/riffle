/**
 * What the second capture is told and what follows from it, with nothing asked
 * and nothing kept: which feeds the collector at home has missed, where each
 * thing goes in the bucket, and when a feed that failed may be tried again.
 */

export const VERSION = 1;

/** How far apart the timer starts the Worker, which wrangler.jsonc sets. */
export const TICK = 5 * 60_000;

/** How to find a feed's address in a document another feed of the source serves. */
export interface Via {
  feed: string;
  url: string;
  accept: string;
  list: string;
  where: Record<string, string>;
  keys: string[];
}

/** How one feed stands, as the collector at home wrote it. */
export interface Feed {
  source: string;
  feed: string;
  url: string;
  accept: string;
  hosts: string[];
  /** When the collector last asked the feed without the attempt failing. */
  checked: string;
  /** When the source asked not to be asked before, if that is still to come. */
  not_before: string | null;
  /** When, with no newer heartbeat, the collector has missed the feed. */
  due_by: string;
  /** How long one slot of a missed feed lasts. */
  every_seconds: number;
  via: Via | null;
}

export interface Heartbeat {
  version: number;
  written: string;
  user_agent: string;
  feeds: Feed[];
}

/** Read a heartbeat, and refuse one of a version this code does not know. */
export function heartbeat(text: string): Heartbeat {
  const held = JSON.parse(text) as Heartbeat;
  if (held.version !== VERSION || !Array.isArray(held.feeds)) {
    throw new Error(
      `the heartbeat is not one of version ${VERSION}, so nothing is asked`,
    );
  }
  return held;
}

/**
 * Return the slot a missed feed is in now, by its first moment; null while the
 * collector has not missed the feed, while the source has asked to be left
 * alone, or when the heartbeat gives a time that cannot be read.
 *
 * Slots follow one another from the moment the feed was missed, so a feed is
 * kept once in each for as long as the collector stays away.
 */
export function slot(feed: Feed, now: Date): Date | null {
  const due = Date.parse(feed.due_by);
  const waits = feed.not_before === null ? due : Date.parse(feed.not_before);
  // A time that cannot be read is NaN, which no comparison passes.
  if (!(now.getTime() >= Math.max(due, waits) && feed.every_seconds > 0)) {
    return null;
  }
  const every = feed.every_seconds * 1000;
  return new Date(due + Math.floor((now.getTime() - due) / every) * every);
}

/** Write a time as the collector does: ISO 8601 in UTC. */
export function stamp(at: Date): string {
  return at.toISOString().replace('.000Z', 'Z');
}

/** Write a time as a key holds it: 20261202T120000Z. */
export function compact(at: Date): string {
  return at
    .toISOString()
    .replace(/\.\d{3}Z$/, 'Z')
    .replace(/[-:]/g, '');
}

function name(text: string): string {
  // Everything but letters, digits, and "-_.~" is escaped, as the reader expects.
  return encodeURIComponent(text).replace(
    /[!'()*]/g,
    c => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
  );
}

/** Return the prefix of everything kept, or missed, for a feed in a slot. */
export function folder(
  part: 'captures' | 'misses',
  source: string,
  feed: string,
  at: Date,
): string {
  return `${part}/${name(source)}/${name(feed)}/${compact(at)}/`;
}

/** Say whether an address may be asked: https, on a host the source names. */
export function allowed(url: string, hosts: string[]): boolean {
  try {
    const parts = new URL(url);
    return parts.protocol === 'https:' && hosts.includes(parts.hostname);
  } catch {
    return false;
  }
}

/**
 * Find a feed's address in the document that names it: in the list, the first
 * entry whose fields equal `where` gives it, under the first key it has as text.
 */
export function address(via: Via, document: unknown): string | null {
  const listed = (document as Record<string, unknown> | null)?.[via.list];
  if (!Array.isArray(listed)) {
    return null;
  }
  const entry = listed.find(
    one =>
      one !== null &&
      typeof one === 'object' &&
      Object.entries(via.where).every(([key, value]) => one[key] === value),
  );
  const key = via.keys.find(key => typeof entry?.[key] === 'string');
  return key === undefined ? null : entry[key];
}

/**
 * Say when a feed that has failed may be tried again: twice as long after each
 * try, never more than half its slot, and no sooner than the source asked.
 *
 * @param tries How many tries of the slot have failed, this one counted.
 * @param retryAfter The answer's Retry-After header, in seconds or as a date.
 */
export function retryAt(
  now: Date,
  tries: number,
  feed: Feed,
  retryAfter: string | null,
): Date {
  const wait = Math.min(TICK * 2 ** (tries - 1), feed.every_seconds * 500);
  const asked = /^\s*\d+\s*$/.test(retryAfter ?? '')
    ? now.getTime() + Number(retryAfter) * 1000
    : Date.parse(retryAfter ?? '');
  return new Date(Math.max(now.getTime() + wait, asked || 0));
}
