import {createHash} from 'node:crypto';
import {isHttpError} from '@sveltejs/kit';
import {afterEach, describe, expect, it, vi} from 'vitest';
import * as account from '../../src/routes/account/+page.server.ts';
import * as exported from '../../src/routes/account/export/+server.ts';
import * as authorize from '../../src/routes/oauth/authorize/+page.server.ts';
import * as link from '../../src/routes/sign-in/link/+page.server.ts';
import * as signIn from '../../src/routes/sign-in/+page.server.ts';
import * as passkeys from '../../src/routes/v1/accounts/passkeys/[ceremony]/[step]/+server.ts';
import english from '../../messages/en/account.json';
import legal from '../../messages/en/legal.json';
import {returnCookie} from '#lib/server/account.ts';
import {
  refusal,
  requestFrom,
  serviceAnswering,
  type Answer,
} from './browser.ts';

vi.mock('cloudflare:workers', () => ({env: {}}));

afterEach(() => {
  vi.unstubAllGlobals();
});

const linkCookie =
  '__Host-riffle_link=rfb_b; Path=/; Max-Age=900; Secure; HttpOnly; SameSite=Lax';
const sessionCookie =
  '__Host-riffle_session=rfs_a; Path=/; Max-Age=7776000; Secure; HttpOnly; SameSite=Lax';
const signedIn = {cookie: '__Host-riffle_session=rfs_a'};

/**
 * Gives a request's cookies the reader and remover of the framework's own,
 * with the page a sign-in by email began from, if one was kept.
 */
function keeping<T>(made: T & {event: never}, kept?: string) {
  const removed: string[] = [];
  Object.assign((made.event as {cookies: object}).cookies, {
    get: (name: string) => (name === returnCookie ? kept : undefined),
    delete: (name: string) => removed.push(name),
  });
  return {...made, removed};
}

/** Returns what an action, a load, or a route threw. */
const thrownBy = (running: unknown) =>
  Promise.resolve(running).then(
    () => undefined,
    thrown => thrown,
  );

describe('asking for a sign-in link', () => {
  const asked = () => requestFrom('/sign-in', {form: {email: 'a@example.com'}});

  it('asks the service to send one to the address in the form', async () => {
    const sent = serviceAnswering({status: 202, json: {}});
    await signIn.actions.default(asked().event);
    expect([sent[0].method, sent[0].url]).toEqual([
      'POST',
      'http://localhost:8790/v1/accounts/email-links',
    ]);
    expect(await sent[0].json()).toEqual({email: 'a@example.com'});
  });

  it('leaves the browser the cookie that ties the link to it, and says the link was sent', async () => {
    serviceAnswering({status: 202, json: {}, cookies: [linkCookie]});
    const {event, cookiesSet} = asked();
    expect(await signIn.actions.default(event)).toEqual({
      email: 'a@example.com',
      sent: true,
    });
    expect(cookiesSet.map(([name, value]) => [name, value])).toEqual([
      ['__Host-riffle_link', 'rfb_b'],
    ]);
  });

  it('keeps the page to go back to, when it is one of the site’s own', async () => {
    for (const [given, kept] of [
      ['/oauth/authorize?client_id=c', '/oauth/authorize?client_id=c'],
      ['//elsewhere.example/', undefined],
      ['https://elsewhere.example/', undefined],
    ]) {
      serviceAnswering({status: 202, json: {}});
      const {event, cookiesSet} = requestFrom('/sign-in', {
        form: {email: 'a@example.com', return: given!},
      });
      await signIn.actions.default(event);
      expect(cookiesSet.map(([name, value]) => [name, value])).toEqual(
        kept ? [[returnCookie, kept]] : [],
      );
      expect(
        signIn.load(
          requestFrom(`/sign-in?return=${encodeURIComponent(given!)}`).event,
        ),
      ).toEqual({back: kept});
    }
  });

  it('gives the form back with the service’s reason when the service refuses', async () => {
    serviceAnswering(refusal(422, 'accounts.email_invalid'));
    expect(await signIn.actions.default(asked().event)).toMatchObject({
      status: 422,
      data: {
        email: 'a@example.com',
        problem: {code: 'accounts.email_invalid', params: {}},
      },
    });
  });
});

describe('the page a sign-in link opens', () => {
  const address = '/sign-in/link?token=rfl_t';
  const opened = (form: Record<string, string> = {}, kept?: string) =>
    keeping(
      requestFrom(address, {form, cookie: '__Host-riffle_link=rfb_b'}),
      kept,
    );

  it('redeems nothing when it is only looked at', () => {
    const sent = serviceAnswering();
    const {event, setHeaders} = requestFrom(address);
    expect(link.load(event)).toEqual({held: true, oldest: 150});
    expect(sent).toEqual([]);
    expect(setHeaders).toHaveBeenCalledWith({
      'Cache-Control': 'no-store',
    });
  });

  it('says so when the link carries no token', () => {
    expect(link.load(requestFrom('/sign-in/link').event).held).toBe(false);
  });

  it('redeems the link’s token with the cookie of the browser that asked', async () => {
    const sent = serviceAnswering({json: {}});
    await link.actions.default(opened().event);
    expect(sent[0].url).toBe(
      'http://localhost:8790/v1/accounts/email-links/redeem',
    );
    expect(await sent[0].json()).toEqual({token: 'rfl_t'});
    expect(sent[0].headers.get('Cookie')).toBe('__Host-riffle_link=rfb_b');
  });

  it('signs the browser in, and says so', async () => {
    serviceAnswering({json: {}, cookies: [sessionCookie]});
    const {event, cookiesSet} = opened();
    expect(await link.actions.default(event)).toEqual({
      step: 'done',
      back: undefined,
    });
    expect(cookiesSet[0].slice(0, 2)).toEqual([
      '__Host-riffle_session',
      'rfs_a',
    ]);
  });

  it('goes back to the page the sign-in began from, once', async () => {
    serviceAnswering({json: {}, cookies: [sessionCookie]});
    const {event, removed} = opened({}, '/oauth/authorize?client_id=c');
    expect(await link.actions.default(event)).toEqual({
      step: 'done',
      back: '/oauth/authorize?client_id=c',
    });
    expect(removed).toEqual([returnCookie]);
  });

  it('says so when the link confirms a new address, which signs nobody in', async () => {
    serviceAnswering({status: 204});
    expect(await link.actions.default(opened().event)).toEqual({
      step: 'changed',
    });
  });

  it('asks for an age when the link would make an account', async () => {
    serviceAnswering(refusal(422, 'accounts.age_required'));
    expect(await link.actions.default(opened().event)).toMatchObject({
      status: 422,
      data: {step: 'age', problem: undefined},
    });
  });

  it('sends the age with the same link', async () => {
    const sent = serviceAnswering({json: {}});
    await link.actions.default(opened({age: '34'}).event);
    expect(await sent[0].json()).toEqual({token: 'rfl_t', age: 34});
  });

  it.each(['', ' ', 'twelve', '-3', '12.5', '151', '1e2'])(
    'sends no age for “%s”, and asks again for a whole number',
    async age => {
      const sent = serviceAnswering(refusal(422, 'accounts.age_required'));
      const result = await link.actions.default(opened({age}).event);
      expect(await sent[0].json()).toEqual({token: 'rfl_t'});
      expect(result).toMatchObject({
        data: {step: 'age', problem: {code: 'site.age_invalid'}},
      });
    },
  );

  it.each([
    [422, 'accounts.link_invalid'],
    [403, 'accounts.link_elsewhere'],
    [403, 'accounts.too_young'],
    [429, 'request.rate_limited'],
  ])(
    'gives the reason when the service answers %i %s',
    async (status, code) => {
      serviceAnswering(refusal(status, code));
      expect(await link.actions.default(opened().event)).toMatchObject({
        status,
        data: {step: 'refused', problem: {code}},
      });
    },
  );
});

describe('the account page', () => {
  const at = '2026-12-01T10:00:00Z';

  const signedOut = refusal(401, 'request.sign_in_required');
  const failing = refusal(500, 'request.failed');

  // The page asks fourteen things of the service, in this order.
  const asked = [
    '/v1/accounts/me',
    '/v1/accounts/passkeys',
    '/v1/accounts/sessions',
    '/v1/accounts/consents',
    '/v1/overlays/own',
    '/v1/accounts/tokens',
    '/v1/accounts/grants',
    '/v1/accounts/handles',
    '/v1/accounts/device-approvals',
    '/v1/accounts/access-log',
    '/v1/accounts/security-events',
    '/v1/social/profile',
    '/v1/models/provider',
    '/v1/accounts/handles/sources',
  ];
  const every = (answer: Answer) => asked.map(() => answer);
  const source = {
    source: 'melee',
    title: 'Melee',
    games: ['mtg'],
    profile_url: 'https://melee.example/players/{handle}',
  };
  const emptyLog = {json: {items: []}};

  it('has no account to show a signed-out browser', async () => {
    serviceAnswering(...every(signedOut));
    const {event} = requestFrom('/account');
    expect(await account.load(event)).toEqual({account: undefined});
  });

  it('shows no part of an account whose session ended while it was read', async () => {
    serviceAnswering(
      {json: {email: 'a@example.com'}},
      {json: []},
      signedOut,
      ...every({json: []}).slice(3, 8),
      emptyLog,
      emptyLog,
      {json: {handle: 'ann'}},
    );
    const {event} = requestFrom('/account', signedIn);
    expect(await account.load(event)).toEqual({account: undefined});
  });

  it('is an error, and not a signed-out page, when the service fails', async () => {
    serviceAnswering(...every(failing));
    const thrown = await thrownBy(account.load(requestFrom('/account').event));
    expect(isHttpError(thrown, 502)).toBe(true);
  });

  it('shows the address, the passkeys, the sessions, and what is shared, and nothing else of them', async () => {
    const sent = serviceAnswering(
      {
        json: {
          email: 'a@example.com',
          user_id: 'u',
          space_id: 'p',
          has_keys: true,
          staff: false,
        },
      },
      {
        json: [
          {
            credential_id: 'c',
            name: 'Laptop',
            created_at: at,
            last_used_at: null,
          },
        ],
      },
      {
        json: [
          {
            session_id: 's',
            kind: 'browser',
            method: 'email_link',
            user_agent: 'A browser',
            ip_prefix: null,
            created_at: at,
            last_seen_at: at,
            expires_at: at,
            current: true,
          },
        ],
      },
      {
        json: [
          {
            consent_id: 'a',
            purpose: 'share_with_riffle:lists',
            text_version: 'v',
            granted_at: at,
            revoked_at: null,
          },
          {
            consent_id: 'b',
            purpose: 'share_with_riffle:collection',
            text_version: 'v',
            granted_at: at,
            revoked_at: at,
          },
          {
            consent_id: 'c',
            purpose: 'public_profile',
            text_version: 'v',
            granted_at: at,
            revoked_at: null,
          },
          {
            consent_id: 'd',
            purpose: 'server_readable:holdings',
            text_version: 'v',
            granted_at: at,
            revoked_at: null,
          },
        ],
      },
      {
        json: [
          {
            overlay_id: 'o',
            channel: 'my-channel',
            kind: 'list',
            sources: {list_id: 'l'},
            enabled: false,
            created_at: at,
          },
        ],
      },
      {
        json: [
          {
            token_id: 't',
            name: 'My script',
            scopes: ['lists:read'],
            created_at: at,
            expires_at: at,
            last_used_at: null,
            revoked_at: null,
          },
        ],
      },
      {
        json: [
          {
            grant_id: 'g',
            client_id: 'app',
            client_name: 'An app',
            client_uri: null,
            client_verified: false,
            resource: 'https://api.riffle.gg/mcp',
            scopes: ['collection:read'],
            created_at: at,
          },
        ],
      },
      {
        json: [
          {
            claim_id: 'h',
            source: 'melee',
            handle: 'ann',
            proof: 'riffle-proof_x',
            state: 'hidden',
            claimed_at: at,
            verified_at: null,
          },
        ],
      },
      {
        json: [
          {
            request_id: 'r',
            new_device_public_key: 'k',
            state: 'pending',
            created_at: at,
            expires_at: at,
          },
        ],
      },
      {
        json: {
          items: [
            {
              entry_id: 1,
              actor: 'token',
              actor_id: 't',
              action: 'GET /v1/lists/own',
              at,
            },
          ],
          next_page_token: 'older',
        },
      },
      {
        json: {
          items: [
            {
              event_id: 2,
              kind: 'signed_in',
              at,
              detail: {method: 'passkey'},
              ip_prefix: '203.0.113.0/24',
            },
          ],
        },
      },
      {json: {handle: 'ann'}},
      {json: {provider: null}},
      {json: [source]},
    );
    const {event, setHeaders} = requestFrom('/account?access=newer', signedIn);
    expect(await account.load(event)).toEqual({
      account: {
        email: 'a@example.com',
        handle: 'ann',
        user: {user_id: 'u', space_id: 'p', has_keys: true},
        passkeys: [
          {id: 'c', name: 'Laptop', created: new Date(at), used: undefined},
        ],
        sessions: [
          {
            id: 's',
            current: true,
            method: 'email_link',
            browser: 'A browser',
            network: undefined,
            created: new Date(at),
            seen: new Date(at),
          },
        ],
        sharing: [
          {kind: 'lists', since: new Date(at)},
          {kind: 'collection', since: undefined},
          {kind: 'match_results', since: undefined},
          {kind: 'opened_packs', since: undefined},
        ],
        overlays: [
          {
            id: 'o',
            channel: 'my-channel',
            kind: 'list',
            on: false,
            created: new Date(at),
          },
        ],
        tokens: [
          {
            id: 't',
            name: 'My script',
            scopes: ['lists:read'],
            created: new Date(at),
            expires: new Date(at),
            used: undefined,
            revoked: undefined,
          },
        ],
        apps: [
          {
            id: 'g',
            name: 'An app',
            uri: undefined,
            verified: false,
            client: 'app',
            resource: 'agents',
            scopes: ['collection:read'],
            created: new Date(at),
            used: undefined,
            revoked: undefined,
          },
        ],
        claims: [
          {
            id: 'h',
            source: 'melee',
            handle: 'ann',
            proof: 'riffle-proof_x',
            verified: false,
            claimed: new Date(at),
          },
        ],
        sources: [source],
        readable: [{set: 'holdings', since: new Date(at)}],
        switches: [
          {name: 'lists', on: false},
          {name: 'suggestions', on: false},
        ],
        // The service names no model provider here.
        provider: undefined,
        approvals: [
          {
            request_id: 'r',
            new_device_public_key: 'k',
            state: 'pending',
            created_at: at,
            expires_at: at,
            asked: new Date(at),
          },
        ],
        access: {
          entries: [
            {
              id: 1,
              actor: 'token',
              token: 'My script',
              action: 'GET /v1/lists/own',
              at: new Date(at),
            },
          ],
          older: 'older',
        },
        events: {
          entries: [
            {
              id: 2,
              kind: 'signed_in',
              method: 'passkey',
              network: '203.0.113.0/24',
              at: new Date(at),
            },
          ],
          older: undefined,
        },
        exportRefused: undefined,
      },
    });
    expect(sent.map(request => new URL(request.url).pathname)).toEqual(asked);
    // A link to older entries of one log asks the service for that page of it.
    expect(new URL(sent[9].url).search).toBe('?page_size=20&page_token=newer');
    expect(new URL(sent[10].url).search).toBe('?page_size=20');
    expect(sent[0].headers.get('Cookie')).toBe(signedIn.cookie);
    expect(setHeaders).toHaveBeenCalledWith({
      'Cache-Control': 'no-store',
    });
  });

  it('signs out: ends the session, and drops its cookie', async () => {
    const sent = serviceAnswering({
      status: 204,
      cookies: [
        '__Host-riffle_session=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax',
      ],
    });
    const {event, cookiesSet} = requestFrom('/account?/signOut', {
      ...signedIn,
      form: {},
    });
    expect(await account.actions.signOut(event)).toBeUndefined();
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'DELETE',
      '/v1/accounts/session',
    ]);
    expect(cookiesSet[0]).toMatchObject([
      '__Host-riffle_session',
      '',
      {maxAge: 0},
    ]);
  });

  it('ends the session the form names', async () => {
    const sent = serviceAnswering({status: 204});
    const {event} = requestFrom('/account?/endSession', {
      ...signedIn,
      form: {session: '0191e7a0-0000-7000-8000-000000000001'},
    });
    expect(await account.actions.endSession(event)).toBeUndefined();
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'DELETE',
      '/v1/accounts/sessions/0191e7a0-0000-7000-8000-000000000001',
    ]);
  });

  it('cannot be made to ask the service for another route', async () => {
    const sent = serviceAnswering(refusal(404, 'request.not_found'));
    const {event} = requestFrom('/account?/endSession', {
      ...signedIn,
      form: {session: '../erase?now'},
    });
    await account.actions.endSession(event);
    expect(new URL(sent[0].url).pathname).toBe(
      '/v1/accounts/sessions/..%2Ferase%3Fnow',
    );
  });

  it('gives the reason when a session cannot be ended', async () => {
    serviceAnswering(refusal(429, 'request.rate_limited', {retry_after: 30}));
    const {event} = requestFrom('/account?/endSession', {
      ...signedIn,
      form: {session: 's'},
    });
    expect(await account.actions.endSession(event)).toMatchObject({
      status: 429,
      data: {problem: {code: 'request.rate_limited'}},
    });
  });

  it('takes what is already gone as done', async () => {
    serviceAnswering(signedOut, refusal(404, 'request.not_found'));
    const asked = () =>
      requestFrom('/account', {...signedIn, form: {session: 's'}}).event;
    expect(await account.actions.signOut(asked())).toBeUndefined();
    expect(await account.actions.endSession(asked())).toBeUndefined();
  });

  it('shares one kind of data, under the version of the words shown', async () => {
    const sent = serviceAnswering({json: {}});
    const {event} = requestFrom('/account?/share', {
      ...signedIn,
      form: {kind: 'opened_packs'},
    });
    expect(await account.actions.share(event)).toBeUndefined();
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'POST',
      '/v1/accounts/consents',
    ]);
    const words = english['account.sharing.opened_packs'];
    expect(await sent[0].json()).toEqual({
      purpose: 'share_with_riffle:opened_packs',
      text_version: createHash('sha256')
        .update(words)
        .digest('hex')
        .slice(0, 16),
    });
  });

  it('stops sharing one kind of data, and takes what was not shared as done', async () => {
    const sent = serviceAnswering(refusal(404, 'request.not_found'));
    const {event} = requestFrom('/account?/stopSharing', {
      ...signedIn,
      form: {kind: 'match_results'},
    });
    expect(await account.actions.stopSharing(event)).toBeUndefined();
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'DELETE',
      '/v1/accounts/consents/share_with_riffle%3Amatch_results',
    ]);
  });

  it.each(['', 'email', 'share_with_riffle', '__proto__'])(
    'refuses to share “%s” without asking the service',
    async kind => {
      const sent = serviceAnswering();
      const {event} = requestFrom('/account?/share', {
        ...signedIn,
        form: {kind},
      });
      expect(await account.actions.share(event)).toMatchObject({
        status: 422,
        data: {problem: {code: 'accounts.purpose_unknown'}},
      });
      expect(sent).toEqual([]);
    },
  );

  it('turns an overlay on, and deletes one, by the id the form names', async () => {
    const sent = serviceAnswering(
      {json: {}},
      refusal(404, 'request.not_found'),
    );
    const asked = (action: string, form: Record<string, string>) =>
      requestFrom(`/account?/${action}`, {...signedIn, form}).event;
    expect(
      await account.actions.switchOverlay(
        asked('switchOverlay', {overlay: 'o/../x', on: 'true'}),
      ),
    ).toBeUndefined();
    expect(
      await account.actions.deleteOverlay(
        asked('deleteOverlay', {overlay: 'o'}),
      ),
    ).toBeUndefined();
    expect(
      sent.map(request => [request.method, new URL(request.url).pathname]),
    ).toEqual([
      ['PUT', '/v1/overlays/own/o%2F..%2Fx'],
      ['DELETE', '/v1/overlays/own/o'],
    ]);
    expect(await sent[0].json()).toEqual({enabled: true});
  });

  it('gives the reason when the browser cannot be signed out', async () => {
    serviceAnswering(failing);
    const {event} = requestFrom('/account?/signOut', {...signedIn, form: {}});
    expect(await account.actions.signOut(event)).toMatchObject({
      status: 500,
      data: {problem: {code: 'request.failed'}},
    });
  });
});

describe('the account’s tokens, apps, and data', () => {
  const posted = (action: string, form: Record<string, string>) =>
    requestFrom(`/account?/${action}`, {...signedIn, form}).event;
  const route = (request: Request) => [
    request.method,
    new URL(request.url).pathname,
  ];

  it('makes a token that reaches what the form chose, and shows its secret once', async () => {
    const sent = serviceAnswering({
      status: 201,
      json: {token_id: 't', name: 'Script', secret: 'rft_secret'},
    });
    const made = await account.actions.makeToken(
      posted('makeToken', {
        name: 'Script',
        days: '30',
        'reach-lists': 'write',
        'reach-collection': 'read',
        'reach-events': 'none',
        'reach-accounts': 'write',
      }),
    );
    expect(made).toEqual({made: {name: 'Script', secret: 'rft_secret'}});
    expect(route(sent[0])).toEqual(['POST', '/v1/accounts/tokens']);
    expect(await sent[0].json()).toEqual({
      name: 'Script',
      scopes: ['lists:read', 'lists:write', 'collection:read'],
      expires_in_days: 30,
    });
  });

  it('refuses a token that reaches nothing without asking the service', async () => {
    const sent = serviceAnswering();
    expect(
      await account.actions.makeToken(posted('makeToken', {name: 'Script'})),
    ).toMatchObject({
      status: 422,
      data: {at: 'tokens', problem: {code: 'site.token_unscoped'}},
    });
    expect(sent).toEqual([]);
  });

  it('shows a refusal in the part of the page whose form was refused', async () => {
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    expect(
      await account.actions.erase(posted('erase', {email: 'a@example.com'})),
    ).toMatchObject({
      status: 403,
      data: {at: 'data', problem: {code: 'request.reauthentication_required'}},
    });
  });

  it('revokes a token, an app, and what an app made readable, by what the form names', async () => {
    const sent = serviceAnswering(
      {status: 204},
      {status: 204},
      {status: 204},
      {status: 204},
    );
    await account.actions.revokeToken(posted('revokeToken', {token: 't/1'}));
    await account.actions.revokeGrant(posted('revokeGrant', {grant: 'g'}));
    await account.actions.unreadable(posted('unreadable', {set: 'holdings'}));
    await account.actions.removePasskey(
      posted('removePasskey', {passkey: 'c-_'}),
    );
    expect(sent.map(route)).toEqual([
      ['DELETE', '/v1/accounts/tokens/t%2F1'],
      ['DELETE', '/v1/accounts/grants/g'],
      ['DELETE', '/v1/accounts/consents/server_readable%3Aholdings'],
      ['DELETE', '/v1/accounts/passkeys/c-_'],
    ]);
  });

  it('claims a handle, checks its code, and gives it up, by what the form names', async () => {
    const sent = serviceAnswering(
      {status: 201, json: {}},
      {json: {}},
      {status: 204},
    );
    await account.actions.claimHandle(
      posted('claimHandle', {source: ' melee ', handle: ' Ann '}),
    );
    expect(
      await account.actions.verifyHandle(
        posted('verifyHandle', {claim: 'h/1'}),
      ),
    ).toEqual({handleVerified: true});
    await account.actions.dropHandle(posted('dropHandle', {claim: 'h'}));
    expect(sent.map(route)).toEqual([
      ['POST', '/v1/accounts/handles'],
      ['POST', '/v1/accounts/handles/h%2F1/verification'],
      ['DELETE', '/v1/accounts/handles/h'],
    ]);
    expect(await sent[0].json()).toEqual({source: 'melee', handle: 'Ann'});
  });

  it('makes lists readable, so they can be shared by link, and stops it', async () => {
    const sent = serviceAnswering(
      {status: 201, json: {}},
      {status: 201, json: {}},
      {status: 204},
      refusal(404, 'request.not_found'),
    );
    await account.actions.readable(posted('readable', {switch: 'lists'}));
    await account.actions.unreadable(posted('unreadable', {switch: 'lists'}));
    const version = createHash('sha256')
      .update(english['account.readable.lists.explain'])
      .digest('hex')
      .slice(0, 16);
    expect(
      await Promise.all(sent.slice(0, 2).map(each => each.json())),
    ).toEqual([
      {purpose: 'server_readable:lists', text_version: version},
      {purpose: 'server_readable:list_versions', text_version: version},
    ]);
    expect(sent.slice(2).map(route)).toEqual([
      ['DELETE', '/v1/accounts/consents/server_readable%3Alists'],
      ['DELETE', '/v1/accounts/consents/server_readable%3Alist_versions'],
    ]);
  });

  it('refuses a switch it does not know', async () => {
    const sent = serviceAnswering();
    const refused = await account.actions.readable(
      posted('readable', {switch: 'holdings'}),
    );
    expect(refused).toMatchObject({status: 422});
    expect(sent).toEqual([]);
  });

  it('refuses a new device’s request', async () => {
    const sent = serviceAnswering({json: {state: 'refused'}});
    expect(
      await account.actions.refuseDevice(
        posted('refuseDevice', {request: 'r'}),
      ),
    ).toBeUndefined();
    expect(route(sent[0])).toEqual([
      'POST',
      '/v1/accounts/device-approvals/r/refuse',
    ]);
  });

  it('asks to change the address, and erases the account with its address typed', async () => {
    const sent = serviceAnswering({status: 202, json: {}}, {status: 204});
    expect(
      await account.actions.changeEmail(
        posted('changeEmail', {email: ' new@example.com '}),
      ),
    ).toEqual({emailSent: 'new@example.com'});
    expect(
      await account.actions.erase(posted('erase', {email: 'a@example.com'})),
    ).toEqual({erased: true});
    expect(sent.map(route)).toEqual([
      ['POST', '/v1/accounts/email'],
      ['POST', '/v1/accounts/erasure'],
    ]);
    expect(await sent[0].json()).toEqual({email: 'new@example.com'});
    expect(await sent[1].json()).toEqual({email: 'a@example.com'});
  });
});

describe('exporting the account', () => {
  const asking = (accept?: string) => {
    const made = requestFrom('/account/export', {...signedIn, body: ''});
    if (accept) {
      (made.event as {request: Request}).request.headers.set('Accept', accept);
    }
    return made.event;
  };

  it('hands the browser the service’s export as a file to keep', async () => {
    const sent = serviceAnswering({json: {format: 'riffle-export'}});
    const response = await exported.POST(asking());
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'POST',
      '/v1/accounts/export',
    ]);
    expect(response.headers.get('Content-Disposition')).toMatch(
      /^attachment; filename="riffle-account-\d{4}-\d{2}-\d{2}\.json"$/,
    );
    expect(response.headers.get('Cache-Control')).toBe('no-store');
    expect(await response.json()).toEqual({format: 'riffle-export'});
  });

  it('gives a script the refusal as the service wrote it', async () => {
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    const response = await exported.POST(asking('application/json'));
    expect(response.status).toBe(403);
    expect((await response.json()).code).toBe(
      'request.reauthentication_required',
    );
  });

  it('sends a form back to the account page with the reason', async () => {
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    const thrown = await thrownBy(exported.POST(asking()));
    expect(thrown).toMatchObject({
      status: 303,
      location: '/account?refused=request.reauthentication_required#data',
    });
  });
});

describe('the page an app sends the person to for consent', () => {
  const query =
    '?response_type=code&client_id=app&redirect_uri=https%3A%2F%2Fapp.example%2Fback&scope=collection%3Aread+collection%3Awrite+lists%3Aread&state=s&code_challenge=c&code_challenge_method=S256&resource=https%3A%2F%2Fapi.riffle.gg%2Fmcp';
  const opened = () => requestFrom(`/oauth/authorize${query}`, signedIn).event;

  it('asks the service about the request as the app wrote it, and asks a signed-out browser to sign in', async () => {
    const sent = serviceAnswering(refusal(401, 'request.sign_in_required'));
    expect(await authorize.load(opened())).toEqual({
      here: `/oauth/authorize${query}`,
      asked: undefined,
    });
    expect(new URL(sent[0].url).pathname + new URL(sent[0].url).search).toBe(
      `/v1/accounts/oauth/authorization${query}`,
    );
  });

  it.each([
    'accounts.oauth_client_unknown',
    'accounts.oauth_redirect_unregistered',
  ])('shows %s and sends nobody anywhere', async code => {
    serviceAnswering(refusal(400, code));
    expect(await authorize.load(opened())).toMatchObject({
      refused: {code},
    });
  });

  it('sends the person back to the app when the fault is the app’s to hear of', async () => {
    serviceAnswering(
      refusal(400, 'accounts.oauth_request_refused', {
        error: 'invalid_scope',
        redirect_to: 'https://app.example/back?error=invalid_scope&state=s',
      }),
    );
    expect(await thrownBy(authorize.load(opened()))).toMatchObject({
      status: 303,
      location: 'https://app.example/back?error=invalid_scope&state=s',
    });
  });

  it('shows who asks, for what, and what allowing makes readable', async () => {
    serviceAnswering({
      json: {
        client: {client_id: 'app', name: 'An app', uri: null, verified: false},
        redirect_uri: 'https://app.example/back',
        resource: 'https://api.riffle.gg/mcp',
        scopes: [
          {
            scope: 'collection:read',
            area: 'collection',
            right: 'read',
            readable: ['holdings', 'binders'],
          },
          {
            scope: 'collection:write',
            area: 'collection',
            right: 'write',
            readable: [],
          },
          {
            scope: 'lists:read',
            area: 'lists',
            right: 'read',
            readable: ['lists'],
          },
        ],
        granted: false,
      },
    });
    expect((await authorize.load(opened())).asked).toEqual({
      app: 'An app',
      uri: undefined,
      verified: false,
      client: 'app',
      returnsTo: 'app.example',
      resource: 'agents',
      reaches: [
        {area: 'collection', reach: 'write'},
        {area: 'lists', reach: 'read'},
      ],
      readable: ['holdings', 'binders', 'lists'],
      granted: false,
    });
  });

  it('sends the answer with the request and the version of the words shown, and says where the app waits', async () => {
    const sent = serviceAnswering({
      json: {redirect_to: 'https://app.example/back?code=rfgc_x&state=s'},
    });
    const {event} = requestFrom(`/oauth/authorize${query}`, {
      ...signedIn,
      form: {approved: 'true'},
    });
    expect(await authorize.actions.default(event)).toEqual({
      returnTo: 'https://app.example/back?code=rfgc_x&state=s',
    });
    const words = [
      english['oauth.explain'],
      english['oauth.readable.explain'],
    ].join('\n');
    expect(await sent[0].json()).toEqual({
      response_type: 'code',
      client_id: 'app',
      redirect_uri: 'https://app.example/back',
      scope: 'collection:read collection:write lists:read',
      state: 's',
      code_challenge: 'c',
      code_challenge_method: 'S256',
      resource: 'https://api.riffle.gg/mcp',
      approved: true,
      text_version: createHash('sha256')
        .update(words)
        .digest('hex')
        .slice(0, 16),
    });
  });

  it('asks for a recent sign-in when the service does', async () => {
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    const {event} = requestFrom(`/oauth/authorize${query}`, {
      ...signedIn,
      form: {approved: 'true'},
    });
    expect(await authorize.actions.default(event)).toMatchObject({
      status: 403,
      data: {problem: {code: 'request.reauthentication_required'}},
    });
  });
});

describe('the passkey script’s way to the service', () => {
  const step = (ceremony: string, step: string, body = '') =>
    requestFrom(`/v1/accounts/passkeys/${ceremony}/${step}`, {
      ...signedIn,
      body,
      params: {ceremony, step},
    });

  it.each([
    ['authentication', 'start'],
    ['authentication', 'finish'],
    ['registration', 'start'],
    ['registration', 'finish'],
  ])('passes on %s/%s', async (ceremony, part) => {
    const sent = serviceAnswering({json: {}});
    await passkeys.POST(step(ceremony, part).event);
    expect([sent[0].method, new URL(sent[0].url).pathname]).toEqual([
      'POST',
      `/v1/accounts/passkeys/${ceremony}/${part}`,
    ]);
  });

  it.each([
    ['registration', 'remove'],
    ['..', 'erase'],
    ['authentication', '..'],
  ])('passes on nothing for %s/%s', async (ceremony, part) => {
    const sent = serviceAnswering({json: {}});
    const thrown = await thrownBy(
      Promise.resolve().then(() => passkeys.POST(step(ceremony, part).event)),
    );
    expect(isHttpError(thrown, 404)).toBe(true);
    expect(sent).toEqual([]);
  });

  it('carries the browser’s body and cookie there, and the answer and its cookies back', async () => {
    const sent = serviceAnswering({
      json: {session_id: 's'},
      cookies: [sessionCookie],
    });
    const {event, cookiesSet} = step(
      'authentication',
      'finish',
      '{"ceremony":"rfc_c","credential":{"id":"c"}}',
    );
    const response = await passkeys.POST(event);

    expect(await sent[0].json()).toEqual({
      ceremony: 'rfc_c',
      credential: {id: 'c'},
    });
    expect(sent[0].headers.get('Cookie')).toBe(signedIn.cookie);
    expect(sent[0].headers.get('Sec-Fetch-Site')).toBe('same-origin');
    expect(await response.json()).toEqual({session_id: 's'});
    expect(response.headers.get('Cache-Control')).toBe('no-store');
    expect(cookiesSet[0].slice(0, 2)).toEqual([
      '__Host-riffle_session',
      'rfs_a',
    ]);
  });

  it('gives the script the service’s refusal as the service wrote it', async () => {
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    const response = await passkeys.POST(step('registration', 'start').event);
    expect(response.status).toBe(403);
    expect(response.headers.get('Content-Type')).toBe(
      'application/problem+json',
    );
    expect((await response.json()).code).toBe(
      'request.reauthentication_required',
    );
  });
});

describe('the privacy notice', () => {
  it('names each cookie signing in can set', () => {
    for (const cookie of [linkCookie, sessionCookie, returnCookie]) {
      expect(legal['privacy.account.cookies']).toContain(cookie.split('=')[0]);
    }
  });
});
