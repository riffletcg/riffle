/**
 * A stand-in for the service, for the browser tests: its accounts routes,
 * its search, sync, groups, events, and trades, with the steps a reader
 * takes to sign in.
 *
 * It listens where the site's server looks for the service when it is not
 * told where the service is. It sends no email: a test opens the link an
 * email would have carried, and the token in that link says what the link is
 * for. `rfl_known_<name>` signs in to an account that exists, `rfl_new_<name>`
 * makes one, `rfl_stale_<name>` signs in to a session too old for a change
 * that needs a recent sign-in, and any other token was never sent. A token
 * may end in `-<number>`, so a test can sign the same account in again with a
 * link not yet used.
 */
import {randomBytes, randomUUID} from 'node:crypto';
import {
  createServer,
  type IncomingMessage,
  type ServerResponse,
} from 'node:http';
import {expect, type Page} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {Refused, StandInGroups, type Profile} from './stand-in-groups.ts';
import {standInSearch} from './stand-in-search.ts';
import {Malformed, StandInSync} from './stand-in-sync.ts';

const listensAt = {host: '127.0.0.1', port: 8790};
const routes = '/v1/accounts';
const minimumAge = 13;

/** The binder every link is asked for with, which only the asking browser holds. */
const binder = 'rfb_browser';

/** A problem document's title, which no page may show. */
export const title = 'Words of the service that no page shows';

const cookieRules = 'Path=/; Secure; HttpOnly; SameSite=Lax';
const cookie = (name: string, value: string, seconds: number) =>
  `__Host-riffle_${name}=${value}; Max-Age=${seconds}; ${cookieRules}`;

interface Account {
  email: string;
  user_id: string;
  /** The wrapped keys a device stored, and the space's keys. */
  keys?: Record<string, unknown>;
  spaceKeys: Array<Record<string, unknown>>;
  passkeys: Array<{
    credential_id: string;
    name: string;
    created_at: string;
    last_used_at: null;
  }>;
  /** The sessions of the account's other browsers. */
  elsewhere: Set<string>;
  consents: Consent[];
  overlays: StandInOverlay[];
}

/** An overlay, with what it shows and the token a broadcast tool reads it with. */
interface StandInOverlay {
  overlay_id: string;
  channel: string;
  kind: string;
  sources: Record<string, unknown>;
  enabled: boolean;
  created_at: string;
  token: string;
  live: Record<string, unknown>;
  /** Whether moderation holds what it shows, which then reads as not found to all but its owner. */
  held: boolean;
}

/** An overlay as its owner sees it, without its token or what it shows. */
const ownerView = (overlay: StandInOverlay) => ({
  overlay_id: overlay.overlay_id,
  channel: overlay.channel,
  kind: overlay.kind,
  sources: overlay.sources,
  enabled: overlay.enabled,
  created_at: overlay.created_at,
});

/** The reads one address may make of overlays in a window, as the service advertises them. */
const overlayReads = {limit: 120, window: 60};

interface Consent {
  consent_id: string;
  purpose: string;
  text_version: string;
  granted_at: string;
  revoked_at: string | null;
}

/** The purposes a person may agree to here: sharing one kind of data at a time with Riffle. */
const purposes = ['lists', 'collection', 'match_results', 'opened_packs'].map(
  kind => `share_with_riffle:${kind}`,
);

interface Session {
  id: string;
  account: Account;
  userAgent: string;
  /** Whether the sign-in is recent enough to add a passkey. */
  fresh: boolean;
}

/** One request the stand-in received. */
export interface Seen {
  method: string;
  path: string;
  headers: IncomingMessage['headers'];
  body: Sent;
}

class Refusal {
  status: number;
  code: string;
  params: Record<string, unknown>;

  constructor(status: number, code: string, params = {}) {
    this.status = status;
    this.code = code;
    this.params = params;
  }
}

const cookies = (request: IncomingMessage) =>
  new Map(
    (request.headers.cookie ?? '')
      .split(';')
      .map(pair => pair.trim().split('=') as [string, string]),
  );

/** What a request's body may hold, across the routes the stand-in answers. */
interface Sent {
  enabled: boolean;
  email: string;
  purpose: string;
  text_version: string;
  token: string;
  age?: number;
  ceremony: string;
  name: string;
  credential: {
    id: string;
    rawId: string;
    type: string;
    response: {clientDataJSON: string};
  };
}

// Each request's body, read once, since a request's stream can be read only once.
const bodies = new WeakMap<IncomingMessage, Promise<Sent>>();

/** Reads a request's body as JSON, once however often it is asked for. */
function body(request: IncomingMessage): Promise<Sent> {
  if (!bodies.has(request)) {
    bodies.set(
      request,
      (async () => {
        const chunks: Buffer[] = [];
        for await (const chunk of request) {
          chunks.push(chunk);
        }
        return JSON.parse(Buffer.concat(chunks).toString() || '{}');
      })(),
    );
  }
  return bodies.get(request)!;
}

/** Starts the stand-in, and returns what it saw and how to stop it. */
export async function startService() {
  const seen: Seen[] = [];
  const usedLinks = new Set<string>();
  const sessions = new Map<string, Session>();
  const challenges = new Map<string, string>();
  const credentials = new Map<string, Account>();
  // An account is kept by its name, so a second sign-in finds what the first saved.
  const accounts = new Map<string, Account>();
  const spaces = new Map<string, StandInSync>();
  const groups = new StandInGroups();

  /** The account of a name, made the first time the name is used. */
  function accountOf(name: string): Account {
    if (!accounts.has(name)) {
      accounts.set(name, {
        email: `${name}@example.com`,
        user_id: randomUUID(),
        spaceKeys: [],
        passkeys: [],
        elsewhere: new Set([randomUUID()]),
        consents: [],
        overlays: [],
      });
    }
    return accounts.get(name)!;
  }

  function signIn(account: Account, request: IncomingMessage, fresh = true) {
    const secret = `rfs_${randomBytes(8).toString('hex')}`;
    const session = {
      id: randomUUID(),
      account,
      userAgent: request.headers['user-agent']!,
      fresh,
    };
    sessions.set(secret, session);
    return {
      cookies: [cookie('link', '', 0), cookie('session', secret, 3600)],
      json: {user_id: randomUUID(), session_id: session.id},
    };
  }

  function session(request: IncomingMessage): [string, Session] {
    const secret = cookies(request).get('__Host-riffle_session') ?? '';
    const found = sessions.get(secret);
    if (!found) {
      throw new Refusal(401, 'request.sign_in_required');
    }
    return [secret, found];
  }

  function startCeremony(publicKey: Record<string, unknown>) {
    const ceremony = `rfc_${randomBytes(8).toString('hex')}`;
    const challenge = randomBytes(32).toString('base64url');
    challenges.set(ceremony, challenge);
    return {
      json: {
        ceremony,
        options: {publicKey: {challenge, timeout: 60_000, ...publicKey}},
      },
    };
  }

  /** Checks that the browser answered this ceremony's challenge from the site. */
  function finishCeremony(sent: Sent, type: string) {
    const challenge = challenges.get(sent.ceremony);
    challenges.delete(sent.ceremony);
    const answered = JSON.parse(
      Buffer.from(
        sent.credential.response.clientDataJSON,
        'base64url',
      ).toString(),
    );
    const matches =
      sent.credential.type === 'public-key' &&
      sent.credential.id === sent.credential.rawId &&
      answered.type === type &&
      answered.challenge === challenge &&
      answered.origin === servers.released;
    if (!matches) {
      throw new Refusal(422, 'accounts.ceremony_invalid');
    }
    return sent.credential.id;
  }

  async function answer(request: IncomingMessage, path: string) {
    const sent = await body(request);
    const route = `${request.method} ${path}`;
    switch (route) {
      case 'POST /email-links': {
        if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(sent.email)) {
          throw new Refusal(422, 'accounts.email_invalid');
        }
        if (sent.email.startsWith('busy')) {
          throw new Refusal(429, 'request.rate_limited', {retry_after: 90});
        }
        return {status: 202, cookies: [cookie('link', binder, 900)], json: {}};
      }
      case 'POST /email-links/redeem': {
        const [, kind, name] =
          /^rfl_(known|new|stale)_(\w+)(?:-\d+)?$/.exec(sent.token) ?? [];
        if (!kind || usedLinks.has(sent.token)) {
          throw new Refusal(422, 'accounts.link_invalid');
        }
        if (cookies(request).get('__Host-riffle_link') !== binder) {
          throw new Refusal(403, 'accounts.link_elsewhere');
        }
        if (kind === 'new' && sent.age === undefined) {
          throw new Refusal(422, 'accounts.age_required');
        }
        usedLinks.add(sent.token);
        if (kind === 'new' && Number(sent.age) < minimumAge) {
          throw new Refusal(403, 'accounts.too_young', {
            minimum_age: minimumAge,
          });
        }
        return signIn(accountOf(name), request, kind !== 'stale');
      }
      case 'GET /me': {
        const {account} = session(request)[1];
        return {
          json: {
            email: account.email,
            user_id: account.user_id,
            space_id: account.user_id,
            has_keys: account.keys !== undefined,
          },
        };
      }
      case 'GET /keys': {
        const {keys} = session(request)[1].account;
        if (!keys) {
          throw new Refusal(404, 'accounts.keys_missing');
        }
        return {json: {...keys, passkey_wraps: {}}};
      }
      case 'PUT /keys': {
        session(request)[1].account.keys = sent as unknown as Record<
          string,
          unknown
        >;
        return {status: 204};
      }
      case 'GET /passkeys':
        return {json: session(request)[1].account.passkeys};
      case 'GET /consents':
        return {json: session(request)[1].account.consents};
      case 'POST /consents': {
        const {consents} = session(request)[1].account;
        if (!purposes.includes(sent.purpose)) {
          throw new Refusal(422, 'accounts.purpose_unknown');
        }
        if (!sent.text_version?.trim()) {
          throw new Refusal(422, 'request.field_malformed', {
            field: 'text_version',
          });
        }
        // Agreeing again to the same words changes nothing; to new words, it agrees anew.
        const kept = consents.find(
          consent => consent.purpose === sent.purpose && !consent.revoked_at,
        );
        if (kept && kept.text_version !== sent.text_version) {
          kept.text_version = sent.text_version;
          kept.granted_at = new Date().toISOString();
        }
        if (kept) {
          return {json: kept};
        }
        const given = {
          consent_id: randomUUID(),
          purpose: sent.purpose,
          text_version: sent.text_version,
          granted_at: new Date().toISOString(),
          revoked_at: null,
        };
        consents.push(given);
        return {json: given};
      }
      case 'GET /sessions': {
        const current = session(request)[1];
        const at = new Date().toISOString();
        const view = (id: string, userAgent: string) => ({
          session_id: id,
          kind: 'browser',
          method: 'email_link',
          user_agent: userAgent,
          ip_prefix: '203.0.113.0/24',
          created_at: at,
          authenticated_at: at,
          last_seen_at: at,
          expires_at: at,
          current: id === current.id,
        });
        return {
          json: [
            view(current.id, current.userAgent),
            ...[...current.account.elsewhere].map(id =>
              view(id, 'Another browser'),
            ),
          ],
        };
      }
      case 'DELETE /session': {
        sessions.delete(session(request)[0]);
        return {status: 204, cookies: [cookie('session', '', 0)]};
      }
      case 'POST /passkeys/registration/start': {
        const {account, fresh} = session(request)[1];
        if (!fresh) {
          throw new Refusal(403, 'request.reauthentication_required');
        }
        return startCeremony({
          rp: {name: 'Riffle', id: 'localhost'},
          user: {
            id: randomBytes(16).toString('base64url'),
            name: account.email,
            displayName: account.email,
          },
          pubKeyCredParams: [{type: 'public-key', alg: -7}],
          authenticatorSelection: {
            residentKey: 'required',
            requireResidentKey: true,
            userVerification: 'required',
          },
          attestation: 'none',
          excludeCredentials: account.passkeys.map(passkey => ({
            type: 'public-key',
            id: passkey.credential_id,
          })),
        });
      }
      case 'POST /passkeys/registration/finish': {
        const {account} = session(request)[1];
        const passkey = {
          credential_id: finishCeremony(sent, 'webauthn.create'),
          name: sent.name,
          created_at: new Date().toISOString(),
          last_used_at: null,
        };
        account.passkeys.push(passkey);
        credentials.set(passkey.credential_id, account);
        return {status: 201, json: passkey};
      }
      case 'POST /passkeys/authentication/start':
        return startCeremony({
          rpId: 'localhost',
          allowCredentials: [],
          userVerification: 'required',
        });
      case 'POST /passkeys/authentication/finish': {
        const account = credentials.get(finishCeremony(sent, 'webauthn.get'));
        if (!account) {
          throw new Refusal(401, 'accounts.passkey_refused');
        }
        return signIn(account, request);
      }
    }
    const [, keysOf] =
      /^(?:GET|POST) \/spaces\/([\w-]+)\/keys$/.exec(route) ?? [];
    if (keysOf) {
      const {account} = session(request)[1];
      if (keysOf !== account.user_id) {
        throw new Refusal(403, 'request.forbidden');
      }
      if (request.method === 'POST') {
        const key = {
          ...(sent as unknown as Record<string, unknown>),
          created_at: new Date().toISOString(),
        };
        account.spaceKeys.push(key);
        return {status: 201, json: key};
      }
      return {json: account.spaceKeys};
    }
    const [, purpose] = /^DELETE \/consents\/(.+)$/.exec(route) ?? [];
    if (purpose) {
      const given = session(request)[1].account.consents.find(
        consent =>
          consent.purpose === decodeURIComponent(purpose) &&
          !consent.revoked_at,
      );
      if (given) {
        given.revoked_at = new Date().toISOString();
        return {status: 204};
      }
    }
    const [, ended] = /^DELETE \/sessions\/([\w-]+)$/.exec(route) ?? [];
    if (ended && session(request)[1].account.elsewhere.delete(ended)) {
      return {status: 204};
    }
    throw new Refusal(404, 'request.not_found');
  }

  /** Refuses what the service refuses before any route: no client named, or another site's request. */
  function admit(request: IncomingMessage) {
    const {headers, method} = request;
    for (const header of ['user-agent', 'accept']) {
      if (!headers[header]) {
        throw new Refusal(400, 'request.headers_required', {header});
      }
    }
    const site = headers['sec-fetch-site'];
    const own = site
      ? ['same-origin', 'none'].includes(String(site))
      : headers.origin === servers.released;
    if (!['GET', 'HEAD'].includes(method!) && !own) {
      throw new Refusal(403, 'request.cross_origin');
    }
  }

  /** Answers the routes outside the accounts area: search, overlays, sync, groups, events, and trades. */
  async function elsewhere(request: IncomingMessage, url: URL) {
    if (/^\/v1\/(social|events|trading)\//.test(url.pathname)) {
      const me = session(request)[1].account.user_id;
      const sent = (await body(request)) as unknown as Record<string, unknown>;
      return groups.answer(me, request.method!, url, sent);
    }
    const [, game] = /^\/v1\/search\/(\w+)\/items$/.exec(url.pathname) ?? [];
    if (game) {
      return standInSearch(game, url);
    }
    if (url.pathname.startsWith('/v1/overlays/')) {
      return overlayRoute(request, url.pathname.slice('/v1/overlays'.length));
    }
    const [, space, step] =
      /^\/v1\/sync\/([\w-]+)\/(changes|digests|stream)$/.exec(url.pathname) ??
      [];
    if (space) {
      return syncRoute(request, url, space, step);
    }
    throw new Refusal(404, 'request.not_found');
  }

  // Each address's reads of overlays in the current window, and when the window started.
  const overlayWindows = new Map<string, {start: number; reads: number}>();

  /** Answers the overlays routes: the owner's own, and the page a broadcast tool reads. */
  async function overlayRoute(request: IncomingMessage, path: string) {
    const [, token] = /^\/live\/([\w-]+)$/.exec(path) ?? [];
    if (request.method === 'GET' && token) {
      const address = String(request.headers['cf-connecting-ip'] ?? 'local');
      const now = Date.now() / 1000;
      const window = overlayWindows.get(address);
      const current =
        window && now - window.start < overlayReads.window
          ? window
          : {start: now, reads: 0};
      current.reads += 1;
      overlayWindows.set(address, current);
      const headers = {
        'ratelimit-limit': String(overlayReads.limit),
        'ratelimit-remaining': String(
          Math.max(0, overlayReads.limit - current.reads),
        ),
        'ratelimit-reset': String(
          Math.ceil(current.start + overlayReads.window - now),
        ),
      };
      const shown = [...accounts.values()]
        .flatMap(account => account.overlays)
        .find(
          overlay =>
            overlay.token === token && overlay.enabled && !overlay.held,
        );
      if (!shown) {
        throw new Refusal(404, 'request.not_found');
      }
      return {json: shown.live, headers};
    }
    const {overlays} = session(request)[1].account;
    if (request.method === 'GET' && path === '/own') {
      return {
        json: overlays.map(ownerView),
      };
    }
    const [, id] = /^\/own\/([\w-]+)$/.exec(path) ?? [];
    const overlay = overlays.find(each => each.overlay_id === id);
    if (overlay && request.method === 'PUT') {
      overlay.enabled = Boolean((await body(request)).enabled);
      return {json: ownerView(overlay)};
    }
    if (overlay && request.method === 'DELETE') {
      overlays.splice(overlays.indexOf(overlay), 1);
      return {status: 204};
    }
    throw new Refusal(404, 'request.not_found');
  }

  /** The space a sync route names, made the first time it is named. */
  function spaceOf(space: string) {
    if (!spaces.has(space)) {
      spaces.set(space, new StandInSync(space));
    }
    return spaces.get(space)!;
  }

  /**
   * Answers a sync route. A space whose account was erased answers anyone as
   * erased; anything else is for the space's own signed-in user alone.
   */
  async function syncRoute(
    request: IncomingMessage,
    url: URL,
    space: string,
    step: string,
  ) {
    const kept = spaceOf(space);
    if (kept.erased && step === 'digests') {
      throw new Refusal(410, 'sync.erased');
    }
    if (!kept.erased && session(request)[1].account.user_id !== space) {
      throw new Refusal(404, 'request.not_found');
    }
    if (step === 'stream') {
      return {stream: kept};
    }
    if (step === 'digests') {
      return {json: kept.digests()};
    }
    if (request.method === 'POST') {
      try {
        return {json: kept.receive((await body(request)) as never)};
      } catch (thrown) {
        if (thrown instanceof Malformed) {
          throw new Refusal(422, thrown.code, thrown.params);
        }
        throw thrown;
      }
    }
    return {
      json: kept.pull(
        Number(url.searchParams.get('after') ?? 0),
        url.searchParams.has('snapshot'),
      ),
    };
  }

  async function respond(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url!, 'http://localhost');
    const inAccounts = url.pathname.startsWith(routes);
    const path = inAccounts ? request.url!.slice(routes.length) : request.url!;
    seen.push({
      method: request.method!,
      path,
      headers: request.headers,
      body: await body(request).catch(() => ({}) as Sent),
    });
    try {
      admit(request);
      const {
        status = 200,
        cookies = [],
        json,
        problem = false,
        stream,
        headers = {},
      } = (await (inAccounts
        ? answer(request, path)
        : elsewhere(request, url))) as {
        status?: number;
        cookies?: string[];
        json?: unknown;
        problem?: boolean;
        stream?: StandInSync;
        headers?: Record<string, string>;
      };
      if (stream) {
        response.writeHead(200, {'Content-Type': 'text/event-stream'});
        response.write(': watching\n\n');
        const stop = stream.watch(number =>
          response.write(`event: number\ndata: ${number}\n\n`),
        );
        request.on('close', stop);
        return;
      }
      response.writeHead(status, {
        ...headers,
        'Content-Type': problem
          ? 'application/problem+json'
          : 'application/json',
        'Set-Cookie': cookies,
      });
      response.end(json === undefined ? undefined : JSON.stringify(json));
    } catch (thrown) {
      const {status, code, params} =
        thrown instanceof Refusal || thrown instanceof Refused
          ? thrown
          : new Refusal(500, 'request.failed');
      response.writeHead(status, {'Content-Type': 'application/problem+json'});
      response.end(
        JSON.stringify({
          type: `urn:riffle:problem:${code}`,
          title,
          status,
          code,
          params,
        }),
      );
    }
  }

  const server = createServer(respond);
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(listensAt.port, listensAt.host, resolve);
  });
  return {
    seen,
    /**
     * Gives the account of a name an overlay that shows what is given, as
     * the app a streamer makes one in does, and returns its token.
     */
    addOverlay: (
      name: string,
      live: Record<string, unknown>,
      {enabled = true, held = false} = {},
    ) => {
      const token = `rfo_${randomBytes(8).toString('hex')}`;
      accounts.get(name)!.overlays.push({
        overlay_id: randomUUID(),
        channel: `${name}-channel`,
        kind: String(live.kind),
        sources: {},
        enabled,
        created_at: new Date().toISOString(),
        token,
        live,
        held,
      });
      return token;
    },
    /** Puts the accounts of some names in one group, and returns their ids in order. */
    addGroup: (name: string, members: string[]) => {
      const ids = members.map(member => accountOf(member).user_id);
      groups.groups.push({group_id: randomUUID(), name, members: ids});
      return ids;
    },
    /** Writes the profile of a name's account, as its owner does on the account page of an app. */
    setProfile: (name: string, profile: Profile) => {
      groups.profiles.set(accountOf(name).user_id, profile);
    },
    /** Has the account of one name block the account of another. */
    block: (name: string, blocked: string) => {
      const by = accountOf(name).user_id;
      const all = groups.blocks.get(by) ?? new Set();
      groups.blocks.set(by, all.add(accountOf(blocked).user_id));
    },
    /** Erases the account of a name, as its owner asking for erasure does. */
    erase: (name: string) => {
      spaceOf(accounts.get(name)!.user_id).erased = true;
    },
    close: () =>
      new Promise<void>(resolve => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}

/** Asks for a sign-in link, as a reader does on the sign-in page. */
export async function askForLink(page: Page, email = 'reader@example.com') {
  await page.goto('/sign-in');
  await page.getByLabel('Email address').fill(email);
  await page.getByRole('button', {name: 'Email me a link'}).click();
}

/** Opens the link an email would have carried, in the browser that asked for it. */
export async function openLink(page: Page, token: string) {
  await askForLink(page);
  await page.goto(`/sign-in/link?token=${token}`);
}

/**
 * Signs in with an emailed link. A browser that runs scripts goes on to the
 * account by itself, and any other follows the page's link there.
 */
export async function signIn(page: Page, token: string, scripts = true) {
  await openLink(page, token);
  await page.getByRole('button', {name: 'Sign in'}).click();
  if (!scripts) {
    await page.getByRole('link', {name: 'Go to your account'}).click();
  }
  await expect(page).toHaveURL('/account');
}

/** Makes a signed-in account's keys on a page that saves, and returns the recovery words shown once. */
export async function makeKeys(page: Page) {
  await page.getByRole('button', {name: 'Make my keys'}).click();
  const words = await page.locator('.words').textContent();
  await page.getByLabel('I have written the words down.').check();
  await page.getByRole('button', {name: 'Continue'}).click();
  return words!.trim();
}

/** Unlocks a page that saves with the recovery words. */
export async function unlockWith(page: Page, words: string) {
  await page.getByLabel('Recovery words', {exact: true}).last().fill(words);
  await page.getByRole('button', {name: 'Unlock'}).click();
}

/** Collects the bodies of the sync requests a page sends. */
export function syncBodies(page: Page) {
  const bodies: string[] = [];
  page.on('request', request => {
    if (new URL(request.url()).pathname.startsWith('/v1/sync/')) {
      bodies.push(request.postData() ?? '');
    }
  });
  return bodies;
}
