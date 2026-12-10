/**
 * The one place the site's server calls the service.
 *
 * Every call is made for the browser whose request is being answered, and
 * adds no authority of its own. The service is sent what it would have seen
 * had the browser asked it directly: the visitor's address, the browser's
 * name, its account cookies, and where the browser says its request came
 * from. The service's refusal of a request from another site therefore still
 * judges the browser, and not the site's server.
 */
import {env} from 'cloudflare:workers';
import {error, fail, type RequestEvent} from '@sveltejs/kit';
import {
  failed,
  problemResponse,
  readProblem,
  type Problem,
} from '../problems.ts';
import {site} from '../site.ts';

// Where the service listens on a developer's own computer.
const developmentOrigin = 'http://localhost:8790';

// The names a computer calls itself by. A Worker answering at one of them is
// a developer's or a test's, and reaches the service on the same computer,
// never the deployed one, whatever the Worker's configuration names.
const loopback = new Set(['localhost', '127.0.0.1', '[::1]']);

// The service gives every operation ten seconds (`x-riffle-budget` in its
// OpenAPI document). The site waits a little longer, so the service's own
// refusal arrives first when it has one.
const answerWithin = 12_000;

/** The service's areas, by where their routes are. */
export const areas = {
  accounts: '/v1/accounts',
  catalog: '/v1/catalog',
  collection: '/v1/collection',
  events: '/v1/events',
  lists: '/v1/lists',
  market: '/v1/market',
  metagame: '/v1/metagame',
  models: '/v1/models',
  moderation: '/v1/moderation',
  notifications: '/v1/notifications',
  overlays: '/v1/overlays',
  play: '/v1/play',
  search: '/v1/search',
  social: '/v1/social',
  store: '/v1/store',
  sync: '/v1/sync',
  trading: '/v1/trading',
  // The service's own routes, such as its health, beside its areas'.
  service: '/v1',
};

// The service's own cookies: the session, and the one that ties an emailed
// link to the browser that asked for it. No other cookie is passed either way.
const ownCookie = /^__Host-riffle_/;

// What the browser sent that the service judges a request by.
const forwarded = ['cf-connecting-ip', 'origin', 'sec-fetch-site'];

// What a page's script sends that the service acts on, which `relay` passes on.
const relayedAsked = ['idempotency-key', 'if-none-match', 'last-event-id'];

// What the service answers that a page's script reads, which `relay` passes back.
const relayedAnswered = [
  'content-type',
  'etag',
  'location',
  'ratelimit-limit',
  'ratelimit-remaining',
  'ratelimit-reset',
  'retry-after',
  'x-request-id',
  'x-riffle-release',
];

// The statuses an answer has no body with.
const bodiless = [101, 204, 205, 304];

const asWritten = (value: string) => value;

/** Copies the named headers that are present from one set to another. */
export function copyHeaders(from: Headers, to: Headers, names: string[]) {
  for (const name of names) {
    const value = from.get(name);
    if (value !== null) {
      to.set(name, value);
    }
  }
}

/** One page of a list the service gives a page at a time. */
export interface Page<T> {
  items: T[];
  /** Present when there are more: sent as `page_token` for the next page. */
  next_page_token?: string | null;
}

/** An account staff closed: why, and until when its owner may still export it. */
export interface Closure {
  closed_at: string;
  reason: string;
  export_until: string;
}

/** The account, as far as the site shows it. */
export interface Me {
  email: string;
  /** Set once staff closed the account. */
  closure?: Closure | null;
}

export interface Passkey {
  credential_id: string;
  name: string;
  created_at: string;
  last_used_at: string | null;
}

export interface Session {
  session_id: string;
  method: string;
  user_agent: string;
  ip_prefix: string | null;
  created_at: string;
  last_seen_at: string;
  current: boolean;
}

/** One agreement the account gave, in force or taken back. */
export interface Consent {
  purpose: string;
  text_version: string;
  granted_at: string;
  revoked_at: string | null;
}

/** A stream overlay, as its owner sees it. */
export interface Overlay {
  overlay_id: string;
  channel: string;
  kind: string;
  enabled: boolean;
  created_at: string;
}

/** One line of a shared list's version, with the item its name matched. */
export interface SharedEntry {
  line: number;
  count: number;
  name: string;
  section: string;
  item_id?: string | null;
}

/** A list as others see it, with its latest version when one was asked for. */
export interface SharedList {
  space_id: string;
  list_id: string;
  name: string;
  game: string;
  visibility: string;
  group_id?: string | null;
  updated_at: string;
  version?: {
    version_id: string;
    text: string;
    entries: SharedEntry[];
    saved_at?: string | null;
  } | null;
}

/** A draft as it stands for one seat: the pack waiting for its pick, and what it took. */
export interface DraftView {
  seat: number;
  round?: number | null;
  pick?: number | null;
  pack?: string[];
  pool: string[];
  done: boolean;
}

/** What an overlay that is on shows now. */
export type Live =
  {kind: 'list'; list: SharedList} | {kind: 'draft'; draft: DraftView};

/** A group the reader is in, with its members when one group is read. */
export interface GroupView {
  group_id: string;
  owner_id: string;
  name: string;
  kind: string;
  created_at: string;
  members?: Array<{user_id: string; role: string}>;
}

/** The request being answered, and the cookies of its answer. */
export type Caller = Pick<RequestEvent, 'request' | 'cookies'>;

export interface Call {
  method?: string;
  /** The body, already written as JSON. */
  body?: string;
  /** The area whose routes the path is under; the accounts area unless named. */
  area?: keyof typeof areas;
  /** Headers the browser sent that are passed on as they are. */
  passed?: string[];
}

/**
 * The origin the service is reached at for a browser's request, or nothing
 * when the deployed Worker was told none.
 */
function serviceOrigin(from: Request): string | undefined {
  if (loopback.has(new URL(from.url).hostname)) {
    return developmentOrigin;
  }
  return (
    env.SERVICE_ORIGIN || (import.meta.env.DEV ? developmentOrigin : undefined)
  );
}

/**
 * Builds the request the service is sent for a browser's request, or nothing
 * when the Worker does not know where the service is.
 */
export function serviceRequest(
  from: Request,
  path: string,
  {method = 'GET', body, area = 'accounts', passed = []}: Call = {},
): Request | undefined {
  const origin = serviceOrigin(from);
  if (!origin) {
    return undefined;
  }
  const headers = new Headers({
    Accept: 'application/json, application/problem+json',
    'User-Agent':
      from.headers.get('user-agent') ?? `riffle-web/${site.version}`,
  });
  copyHeaders(from.headers, headers, [...forwarded, ...passed]);
  const cookies = (from.headers.get('cookie') ?? '')
    .split(';')
    .map(cookie => cookie.trim())
    .filter(cookie => ownCookie.test(cookie));
  if (cookies.length) {
    headers.set('Cookie', cookies.join('; '));
  }
  if (body) {
    headers.set('Content-Type', 'application/json');
  }
  const address = new URL(areas[area] + path, origin);
  return new Request(address, {method, headers, body: body || undefined});
}

/**
 * Sends the request, waiting only so long for the service to start
 * answering. A body that streams, such as a stream of events, may then take
 * as long as it takes.
 */
async function send(request: Request): Promise<Response> {
  const waiting = new AbortController();
  const timer = setTimeout(() => waiting.abort(), answerWithin);
  try {
    return await fetch(request, {signal: waiting.signal});
  } catch {
    return waiting.signal.aborted
      ? problemResponse(
          503,
          {code: 'request.too_slow', params: {}},
          'The service took too long to answer.',
        )
      : problemResponse(502, failed, 'The service could not be reached.');
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Sends the service a request for the browser, and hands the browser the
 * cookies the service sets. A service that cannot be reached, or is too slow
 * to answer, answers as a failure.
 */
export async function callService(
  {request, cookies}: Caller,
  path: string,
  call?: Call,
): Promise<Response> {
  const sent = serviceRequest(request, path, call);
  if (!sent) {
    console.error(
      'The Worker has no SERVICE_ORIGIN, so it reaches no service.',
    );
    return problemResponse(503, failed, 'The service is not configured.');
  }
  const response = await send(sent);
  for (const header of response.headers.getSetCookie()) {
    const {name, value, ...options} = cookies.parse(header, {
      decode: asWritten,
    });
    if (ownCookie.test(name)) {
      cookies.set(name, value ?? '', {...options, encode: asWritten});
    }
  }
  return response;
}

/**
 * What the service answered: what was asked for, with the data release that
 * answered when one did, or why not.
 */
export type Answer<T> =
  {data: T; release?: string} | {status: number; problem: Problem};

/** Asks the service one thing in JSON, and reads its answer. */
export async function ask<T = undefined>(
  caller: Caller,
  path: string,
  {method, body, area}: Omit<Call, 'body' | 'passed'> & {body?: unknown} = {},
): Promise<Answer<T>> {
  const response = await callService(caller, path, {
    method,
    area,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    return {status: response.status, problem: await readProblem(response)};
  }
  return {
    data: response.status === 204 ? undefined : await response.json(),
    release: response.headers.get('x-riffle-release') ?? undefined,
  };
}

// The most rows the service gives in one page.
const pageSize = 100;

/**
 * Asks the service for every page of one of its lists, from the first, or
 * until a page holds what is looked for, and answers them as one list, or
 * with the first refusal.
 */
export async function every<T>(
  caller: Caller,
  path: string,
  area: Call['area'],
  until: (item: T) => boolean = () => false,
): Promise<Answer<T[]>> {
  const items: T[] = [];
  let token: string | null | undefined;
  do {
    const query = new URLSearchParams({page_size: String(pageSize)});
    if (token) {
      query.set('page_token', token);
    }
    const page = await ask<Page<T>>(caller, `${path}?${query}`, {area});
    if ('problem' in page) {
      return page;
    }
    items.push(...page.data.items);
    token = page.data.items.some(until) ? undefined : page.data.next_page_token;
  } while (token);
  return {data: items};
}

/** Says whether the service answered that the browser is not signed in. */
export const signedOut = (answer: Answer<unknown>) =>
  'problem' in answer && answer.status === 401;

// The refusals a page answers with the service's own status. Any other is
// the service failing, which the page answers as a bad gateway.
const passedOn = [401, 403, 404, 409, 429, 503];

/**
 * Returns what the service answered a signed-in browser, or fails the page.
 * A refusal the page passes on carries the service's reason to the error
 * page, which says it.
 */
export function answered<T>(answer: Answer<T>): T {
  if ('problem' in answer) {
    if (passedOn.includes(answer.status)) {
      error(answer.status, {
        message: answer.problem.code,
        problem: answer.problem,
      });
    }
    error(502);
  }
  return answer.data;
}

/**
 * Asks the service to change something for a form, and hands the form the
 * reason when it refuses; what the service answered otherwise.
 */
export async function act<T = undefined>(
  caller: Caller,
  path: string,
  call: Omit<Call, 'body' | 'passed'> & {body?: unknown},
) {
  const answer = await ask<T>(caller, path, call);
  return 'problem' in answer
    ? {refused: fail(answer.status, {problem: answer.problem}), data: undefined}
    : {refused: undefined, data: answer.data};
}

/**
 * Passes a request a page's script made of the site on to the service, and
 * the service's answer back, unkept by any cache. A script can ask only the
 * site's own origin, and only the site's server holds the account's cookie.
 * The headers a script reads pass back with the answer: its version, the
 * release that made it, and how long to wait before asking again.
 */
export async function relay(
  event: Caller,
  path: string,
  area: Call['area'],
): Promise<Response> {
  const {method} = event.request;
  const sent = ['GET', 'HEAD'].includes(method)
    ? undefined
    : await event.request.text();
  const answer = await callService(event, path, {
    method,
    body: sent,
    area,
    passed: relayedAsked,
  });
  const headers = new Headers({
    'Cache-Control': 'no-store',
    'Content-Type': 'application/json',
  });
  copyHeaders(answer.headers, headers, relayedAnswered);
  return new Response(bodiless.includes(answer.status) ? null : answer.body, {
    status: answer.status,
    headers,
  });
}
