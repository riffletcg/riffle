/**
 * What the pages built from releases share: how an answer is cached, the sets
 * a game's printings are named by, and the names of its formats.
 */
import {waitUntil} from 'cloudflare:workers';
import {error, type RequestEvent} from '@sveltejs/kit';
import {
  listFiles,
  readJson,
  readTable,
  release,
  releaseHeader,
  servedReleases,
  type Release,
} from './release.ts';
import {copyHeaders} from './service.ts';

/** Rows of one table, as a release's JSON file for an item, a set, an event, or a list holds them. */
export type Grouped = Record<
  string,
  Array<Record<string, unknown>> | undefined
>;

/**
 * Reads the JSON file of one thing in a dataset's served release, or answers
 * 404 when the release has none for that game. The page marks its answer with
 * the release, as `served` or `servedToReader` does.
 */
export async function readGrouped(
  dataset: string,
  path: string,
  game: string,
  table: string,
): Promise<{data: Grouped; release: Release; row: Record<string, unknown>}> {
  const found = await readJson<Grouped>(dataset, path);
  const row = found?.data[table]?.[0];
  if (!found || !row || row.game_id !== game) {
    error(404);
  }
  return {data: found.data, release: found.release, row};
}

/**
 * Marks an answer with the releases it was built from, and lets a cache keep
 * it for a short while: a new release reaches readers within minutes.
 */
export function served(
  {setHeaders}: Pick<RequestEvent, 'setHeaders'>,
  ...releases: Array<Release | undefined>
) {
  setHeaders({
    ...releaseHeader(...releases),
    'Cache-Control': 'public, max-age=300',
  });
}

/**
 * Marks an answer with the releases it was built from, for a page that also
 * shows what the service decides for each reader, such as a player's handle
 * and the profile it links to, which a claim or staff change at once: no
 * cache may give it without asking again, and a signed-in reader's is never
 * stored.
 */
export function servedToReader(
  {setHeaders, request}: Pick<RequestEvent, 'setHeaders' | 'request'>,
  ...releases: Array<Release | undefined>
) {
  setHeaders({
    ...releaseHeader(...releases),
    'Cache-Control': signedIn(request) ? 'private, no-store' : 'no-cache',
  });
}

// The header a page sets on itself when part of it could not be read.
const degradedHeader = 'X-Riffle-Degraded';

/**
 * Marks an answer as built without a part that could not be read in time,
 * such as a card's price history when the service was slow. Such a page is
 * never kept by a cache, so the next reader is given the whole page.
 */
export function degraded({setHeaders}: Pick<RequestEvent, 'setHeaders'>) {
  setHeaders({[degradedHeader]: '1'});
}

/** Takes a degraded page's mark off, and tells every cache to ask again for it. */
function settled(answer: Response): Response {
  if (answer.headers.has(degradedHeader)) {
    answer.headers.delete(degradedHeader);
    answer.headers.set('Cache-Control', 'no-cache');
  }
  return answer;
}

// The cache at the edge that pages are kept in, by the name `Cache-Status` gives it.
const pageCache = 'riffle-pages';

// The service's cookies, which only a signed-in browser carries.
const accountCookie = /(^|;\s*)__Host-riffle_/;

/** Says whether a request comes from a browser signed in, by the service's cookies it carries. */
const signedIn = (request: Request) =>
  accountCookie.test(request.headers.get('cookie') ?? '');

/** What a page's words and markup depend on besides its address and its releases. */
export interface Variant {
  /** The language the page is answered in. */
  locale: string;
  /** The build of the site that renders it. */
  build: string;
}

/**
 * Says whether an answer may be kept and given to anyone who asks: one whose
 * own headers say so, and that sets no cookie. A policy with a nonce is never
 * kept, since a cached copy would give every reader the same nonce.
 */
function shareable(response: Response): boolean {
  const {headers} = response;
  return (
    response.status === 200 &&
    /(^|,)\s*public\s*(,|$)/.test(headers.get('cache-control') ?? '') &&
    !headers.has('set-cookie') &&
    !headers.get('content-security-policy')?.includes("'nonce-")
  );
}

/** Says whether a request's `If-None-Match` names a version, by weak comparison. */
function holds(request: Request, etag: string | null): boolean {
  const weak = (tag: string) => tag.trim().replace(/^W\//, '');
  return (request.headers.get('if-none-match') ?? '')
    .split(',')
    .some(
      tag => tag.trim() === '*' || (etag !== null && weak(tag) === weak(etag)),
    );
}

/** Answers that the browser's copy is current, with only the headers that refresh it. */
function notModified(answer: Response): Response {
  const headers = new Headers();
  copyHeaders(answer.headers, headers, [
    'cache-control',
    'cache-status',
    'etag',
    'vary',
    'x-riffle-release',
  ]);
  return new Response(null, {status: 304, headers});
}

/** Names what a page depends on, as a short digest. */
async function digestOf(parts: string[]): Promise<string> {
  const bytes = new TextEncoder().encode(parts.join('\n'));
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  return Array.from(digest.subarray(0, 16), byte =>
    byte.toString(16).padStart(2, '0'),
  ).join('');
}

/**
 * Answers a request from the cache at the edge, which keeps a page by its
 * address, its language, the build that rendered it, and the release each
 * dataset is served from, so a new release or a new build is a new page.
 * A page not kept is rendered, and kept when its answer may be shared. A
 * browser that holds the kept version, by its `ETag`, is answered 304. A
 * browser signed in is never answered from the cache, and its pages are never
 * kept: what it is shown may be its reader's alone. A request for part of a
 * file is answered by the file's own route.
 */
export async function cachedPage(
  {request, url}: Pick<RequestEvent, 'request' | 'url'>,
  {locale, build}: Variant,
  render: () => Promise<Response>,
): Promise<Response> {
  const rendered = async () => settled(await render());
  if (
    request.method !== 'GET' ||
    typeof caches === 'undefined' ||
    request.headers.has('range') ||
    signedIn(request)
  ) {
    return rendered();
  }
  let served;
  try {
    served = await servedReleases();
  } catch (unread) {
    // A page that needs no release still answers when the bucket cannot be read.
    console.error('The pages were not cached: the index was not read.', unread);
    return rendered();
  }
  const {releases, stale} = served;
  const digest = await digestOf([
    build,
    locale,
    String(stale),
    ...releases.map(named),
  ]);
  // The address as asked, not as the framework reads it, so a page and its
  // data, `__data.json` with the parts a move asks for, are kept apart.
  const asked = new URL(request.url);
  const key = new Request(
    new URL(`/${digest}${asked.pathname}${asked.search}`, url),
  );
  const cache = await caches.open(pageCache);

  const kept = await cache.match(key);
  if (kept) {
    const hit = new Response(kept.body, kept);
    hit.headers.set('Cache-Status', `${pageCache}; hit`);
    return holds(request, hit.headers.get('etag')) ? notModified(hit) : hit;
  }
  const answer = await rendered();
  if (!shareable(answer)) {
    return answer;
  }
  // The framework names a page's version by a digest of its bytes; an answer
  // without one is named by what it was kept by.
  if (!answer.headers.has('etag')) {
    answer.headers.set('ETag', `W/"${digest}"`);
  }
  waitUntil(cache.put(key, answer.clone()));
  answer.headers.set('Cache-Status', `${pageCache}; fwd=uri-miss; stored`);
  return answer;
}

/** A row of a release's table, as its JSON file for one thing holds it. */
type Row = Record<string, unknown>;

/**
 * Keeps one row for each key, the one recorded last: a history's later row
 * with the same key corrects an earlier one.
 */
export function corrected(rows: Row[] | undefined, key: (row: Row) => string) {
  const kept = new Map<string, Row>();
  for (const row of rows ?? []) {
    const at = key(row);
    if (String(row.recorded_at) >= String(kept.get(at)?.recorded_at ?? '')) {
      kept.set(at, row);
    }
  }
  return [...kept.values()];
}

/** Names a release as `dataset/version`. */
export const named = (release: Release) =>
  `${release.dataset}/${release.version}`;

/** A game's sets, by their ids, newest first. */
export async function setsOf(game: string) {
  const found = await readTable('catalog', 'sets');
  const sets = (found?.rows ?? [])
    .filter(set => set.game_id === game)
    .sort((a, b) => b.released_at.localeCompare(a.released_at));
  return new Map(sets.map(set => [set.set_id, set]));
}

async function readFormatNames(game: string) {
  const {files} = await listFiles('catalog', `formats/${game}/`);
  const read = await Promise.all(
    files.map(file =>
      readJson<{format: string; name: string}>('catalog', file),
    ),
  );
  return new Map(
    read.flatMap(each => (each ? [[each.data.format, each.data.name]] : [])),
  );
}

const formatNames = new Map<string, Promise<Map<string, string>>>();

/**
 * The formats the catalog release defines for a game, each id with its name,
 * such as "Pauper Commander" for `paupercommander`, read once for each release.
 */
export async function formatsOf(game: string) {
  const key = `${(await release('catalog'))?.folder}${game}`;
  if (!formatNames.has(key)) {
    formatNames.set(key, readFormatNames(game));
  }
  return formatNames.get(key)!;
}

/** Names a game's formats; a format the release does not define is called by its id. */
export async function formatNamer(game: string) {
  const names = await formatsOf(game);
  return (format: string) => names.get(format) ?? format;
}
