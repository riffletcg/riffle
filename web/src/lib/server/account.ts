/** The signed-in account, as the pages that save and the account's own pages need it. */
import type {Cookies} from '@sveltejs/kit';
import {sha256} from '../sha256.ts';
import type {Account} from '../saved.ts';
import english from '../../../messages/en/account.json';
import {release} from './release.ts';
import {answered, ask, signedOut, type Caller} from './service.ts';

/** One of the account's personal tokens, without its secret. */
export interface Token {
  token_id: string;
  name: string;
  scopes: string[];
  created_at: string;
  expires_at: string;
  last_used_at?: string | null;
  revoked_at?: string | null;
}

/** An outside app the account let act for it, in force or revoked. */
export interface Grant {
  grant_id: string;
  client_id: string;
  client_name?: string | null;
  client_uri?: string | null;
  /** Whether Riffle has checked the app. */
  client_verified: boolean;
  resource: string;
  scopes: string[];
  created_at: string;
  last_used_at?: string | null;
  revoked_at?: string | null;
}

/**
 * A handle the reader claimed as theirs in a source's public results. A
 * claim hides the handle's results at once, and once the service finds the
 * claim's code on the handle's profile at the source, it is verified and the
 * results are shown as the reader's.
 */
export interface HandleClaim {
  claim_id: string;
  source: string;
  handle: string;
  /** The code to put on the handle's profile at the source. */
  proof: string;
  state: 'hidden' | 'verified';
  claimed_at: string;
  verified_at?: string | null;
}

/**
 * A source whose handles a claim can be verified at, as the service lists
 * them from the players release it serves.
 */
export interface HandleSource {
  /** The source's id, as a claim names it, such as `melee`. */
  source: string;
  /** The source's own name, as it writes it. */
  title: string;
  /** The ids of the games its results are of. */
  games: string[];
  /** The address of a player's profile page at the source, with `{handle}` where the handle goes: the page the claim's code goes on. */
  profile_url: string;
}

/** One page of one of the account's two logs, newest first. */
export interface Logged<T> {
  items: T[];
  next_page_token?: string | null;
}

/** A time a token, an app, a member of staff, or an event's judge reached the account's data. */
export interface AccessEntry {
  entry_id: number;
  actor: string;
  actor_id: string;
  action: string;
  at: string;
}

/** Something that happened to how the account signs in. */
export interface SecurityEvent {
  event_id: number;
  kind: string;
  at: string;
  detail: Record<string, unknown>;
  ip_prefix?: string | null;
}

/** One scope an app asks for, in the parts the consent page words it from. */
export interface ScopeView {
  scope: string;
  area: string;
  right: string;
  /** The private sets agreeing makes readable by the service. */
  readable: string[];
}

/** An app's request to act for the account, as the consent page shows it. */
export interface Authorization {
  client: {
    client_id: string;
    name?: string | null;
    uri?: string | null;
    /** Whether Riffle has checked the app; the page marks one it has not. */
    verified: boolean;
  };
  redirect_uri: string;
  resource: string;
  scopes: ScopeView[];
  granted: boolean;
}

/**
 * Reads the account a browser is signed in to, or nothing when it is signed
 * out, with the search release a page that saves matches cards against.
 * Nothing here is kept by a cache.
 */
export async function savingPage(
  event: Caller & {setHeaders(headers: Record<string, string>): void},
) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const [me, search] = await Promise.all([
    ask<Account>(event, '/me'),
    release('search'),
  ]);
  const account =
    'data' in me
      ? {
          user_id: me.data.user_id,
          space_id: me.data.space_id,
          has_keys: me.data.has_keys,
        }
      : undefined;
  return {account, search: search?.version};
}

/**
 * Reads the account a browser is signed in to, or nothing when it is signed
 * out. Nothing here is kept by a cache.
 */
export async function signedInAs(
  event: Caller & {setHeaders(headers: Record<string, string>): void},
): Promise<Account | undefined> {
  event.setHeaders({'Cache-Control': 'no-store'});
  const me = await ask<Account>(event, '/me');
  return signedOut(me) ? undefined : answered(me);
}

/**
 * The version of the words a person agrees to: the start of the SHA-256 of
 * the English words, which every translation follows, so changed words are a
 * new version without anyone remembering to number them. What the words are
 * filled with, such as the company they name, is part of them.
 */
export async function wordsVersion(
  keys: ReadonlyArray<keyof typeof english>,
  filled: string[] = [],
): Promise<string> {
  const words = [...keys.map(key => english[key]), ...filled];
  return (await sha256(words.join('\n'))).slice(0, 16);
}

/** The cookie that keeps the page to go back to once a sign-in that began elsewhere is finished. */
export const returnCookie = 'riffle_return';

/** A path of the site's own, or nothing when the value is not one. */
export function ownPath(value: unknown): string | undefined {
  return typeof value === 'string' && /^\/(?![/\\])/.test(value)
    ? value
    : undefined;
}

/**
 * Keeps the page a sign-in by email began from, for the browser that opens
 * the link. The cookie is the site's own and never reaches the service.
 */
export function keepReturn(cookies: Pick<Cookies, 'set'>, path: string) {
  cookies.set(returnCookie, path, {
    path: '/sign-in',
    httpOnly: true,
    sameSite: 'lax',
    maxAge: 900,
  });
}

/** Takes the page a sign-in by email began from, once. */
export function takeReturn(
  cookies: Pick<Cookies, 'get' | 'delete'>,
): string | undefined {
  const path = ownPath(cookies.get(returnCookie));
  if (path) {
    cookies.delete(returnCookie, {path: '/sign-in'});
  }
  return path;
}
