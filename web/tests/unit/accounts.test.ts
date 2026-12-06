import {createHash} from 'node:crypto';
import {isHttpError} from '@sveltejs/kit';
import {afterEach, describe, expect, it, vi} from 'vitest';
import * as account from '../../src/routes/account/+page.server.ts';
import * as link from '../../src/routes/sign-in/link/+page.server.ts';
import * as signIn from '../../src/routes/sign-in/+page.server.ts';
import * as passkeys from '../../src/routes/v1/accounts/passkeys/[ceremony]/[step]/+server.ts';
import english from '../../messages/en.json';
import {refusal, requestFrom, serviceAnswering} from './browser.ts';

vi.mock('cloudflare:workers', () => ({env: {}}));

afterEach(() => {
  vi.unstubAllGlobals();
});

const linkCookie =
  '__Host-riffle_link=rfb_b; Path=/; Max-Age=900; Secure; HttpOnly; SameSite=Lax';
const sessionCookie =
  '__Host-riffle_session=rfs_a; Path=/; Max-Age=7776000; Secure; HttpOnly; SameSite=Lax';
const signedIn = {cookie: '__Host-riffle_session=rfs_a'};

/** Returns what an action, a load, or a route threw. */
const thrownBy = (running: Promise<unknown>) =>
  running.then(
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
  const opened = (form: Record<string, string> = {}) =>
    requestFrom(address, {form, cookie: '__Host-riffle_link=rfb_b'});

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
    expect(await link.actions.default(event)).toEqual({step: 'done'});
    expect(cookiesSet[0].slice(0, 2)).toEqual([
      '__Host-riffle_session',
      'rfs_a',
    ]);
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

  it('has no account to show a signed-out browser', async () => {
    serviceAnswering(signedOut, signedOut, signedOut, signedOut, signedOut);
    const {event} = requestFrom('/account');
    expect(await account.load(event)).toEqual({account: undefined});
  });

  it('shows no part of an account whose session ended while it was read', async () => {
    serviceAnswering(
      {json: {email: 'a@example.com'}},
      {json: []},
      signedOut,
      {json: []},
      {json: []},
    );
    const {event} = requestFrom('/account', signedIn);
    expect(await account.load(event)).toEqual({account: undefined});
  });

  it('is an error, and not a signed-out page, when the service fails', async () => {
    serviceAnswering(failing, failing, failing, failing, failing);
    const thrown = await thrownBy(account.load(requestFrom('/account').event));
    expect(isHttpError(thrown, 502)).toBe(true);
  });

  it('shows the address, the passkeys, the sessions, and what is shared, and nothing else of them', async () => {
    const sent = serviceAnswering(
      {json: {email: 'a@example.com', user_id: 'u', staff: false}},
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
    );
    const {event, setHeaders} = requestFrom('/account', signedIn);
    expect(await account.load(event)).toEqual({
      account: {
        email: 'a@example.com',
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
      },
    });
    expect(sent.map(request => new URL(request.url).pathname)).toEqual([
      '/v1/accounts/me',
      '/v1/accounts/passkeys',
      '/v1/accounts/sessions',
      '/v1/accounts/consents',
      '/v1/overlays/own',
    ]);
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
