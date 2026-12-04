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
import {failed, readProblem, type Problem} from '../problems.ts';
import {site} from '../site.ts';

// Where the service listens on a developer's own computer. A deployed Worker
// is told the real origin, and without it reaches nothing.
const developmentOrigin = 'http://localhost:8790';

/** The service's areas the site calls, by where their routes are. */
export const areas = {
  accounts: '/v1/accounts',
  events: '/v1/events',
  overlays: '/v1/overlays',
  search: '/v1/search',
  social: '/v1/social',
  sync: '/v1/sync',
  trading: '/v1/trading',
};

// The service's own cookies: the session, and the one that ties an emailed
// link to the browser that asked for it. No other cookie is passed either way.
const ownCookie = /^__Host-riffle_/;

// What the browser sent that the service judges a request by.
const forwarded = ['cf-connecting-ip', 'origin', 'sec-fetch-site'];

const asWritten = (value: string) => value;

/** The account, as far as the site shows it. */
export interface Me {
  email: string;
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
}

/** Builds the request the service is sent for a browser's request. */
export function serviceRequest(
  from: Request,
  path: string,
  {method = 'GET', body, area = 'accounts'}: Call = {},
): Request {
  const headers = new Headers({
    Accept: 'application/json, application/problem+json',
    'User-Agent':
      from.headers.get('user-agent') ?? `riffle-web/${site.version}`,
  });
  for (const name of forwarded) {
    const value = from.headers.get(name);
    if (value !== null) {
      headers.set(name, value);
    }
  }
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
  const address = new URL(
    areas[area] + path,
    env.SERVICE_ORIGIN ?? developmentOrigin,
  );
  return new Request(address, {method, headers, body: body || undefined});
}

/**
 * Sends the service a request for the browser, and hands the browser the
 * cookies the service sets. A service that cannot be reached answers as a
 * failure.
 */
export async function callService(
  {request, cookies}: Caller,
  path: string,
  call?: Call,
): Promise<Response> {
  let response: Response;
  try {
    response = await fetch(serviceRequest(request, path, call));
  } catch {
    return Response.json(failed, {
      status: 502,
      headers: {'Content-Type': 'application/problem+json'},
    });
  }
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

/** What the service answered: what was asked for, or why not. */
export type Answer<T> = {data: T} | {status: number; problem: Problem};

/** Asks the service one thing in JSON, and reads its answer. */
export async function ask<T = undefined>(
  caller: Caller,
  path: string,
  {method, body, area}: Omit<Call, 'body'> & {body?: unknown} = {},
): Promise<Answer<T>> {
  const response = await callService(caller, path, {
    method,
    area,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    return {status: response.status, problem: await readProblem(response)};
  }
  return {data: response.status === 204 ? undefined : await response.json()};
}

/** Says whether the service answered that the browser is not signed in. */
export const signedOut = (answer: Answer<unknown>) =>
  'problem' in answer && answer.status === 401;

/** Returns what the service answered a signed-in browser, or fails the page. */
export function answered<T>(answer: Answer<T>): T {
  if ('problem' in answer) {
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
  call: Omit<Call, 'body'> & {body?: unknown},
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
  const answer = await callService(event, path, {method, body: sent, area});
  return new Response(answer.status === 204 ? null : answer.body, {
    status: answer.status,
    headers: {
      'Cache-Control': 'no-store',
      'Content-Type': answer.headers.get('content-type') ?? 'application/json',
    },
  });
}
