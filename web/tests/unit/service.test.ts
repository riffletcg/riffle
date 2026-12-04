import {afterEach, describe, expect, it, vi} from 'vitest';
import {failed} from '#lib/problems.ts';
import {ask, callService, serviceRequest} from '#lib/server/service.ts';
import {
  browser,
  refusal,
  requestFrom,
  serviceAnswering,
  site,
} from './browser.ts';

const worker = vi.hoisted(() => ({env: {} as {SERVICE_ORIGIN?: string}}));
vi.mock('cloudflare:workers', () => worker);

afterEach(() => {
  vi.unstubAllGlobals();
  delete worker.env.SERVICE_ORIGIN;
});

describe('a request the site sends the service', () => {
  const from = new Request(`${site}/account`, {
    headers: {
      ...browser,
      Cookie:
        'theme=dark; __Host-riffle_session=rfs_a; __cf_bm=x; __Host-riffle_link=rfb_b',
    },
  });

  it('goes to the service’s accounts routes, where the Worker is told the service is', () => {
    worker.env.SERVICE_ORIGIN = 'https://service.example';
    expect(serviceRequest(from, '/me').url).toBe(
      'https://service.example/v1/accounts/me',
    );
  });

  it('goes to this computer when the Worker is told nothing', () => {
    expect(new URL(serviceRequest(from, '/me').url).hostname).toBe('localhost');
  });

  it.each([
    ['the visitor’s address', 'CF-Connecting-IP', '203.0.113.7'],
    ['the browser’s name for itself', 'User-Agent', 'A browser'],
    ['where the browser says its request came from', 'Origin', site],
    ['what the browser says of that place', 'Sec-Fetch-Site', 'same-origin'],
    [
      'the service’s own two cookies and no other',
      'Cookie',
      '__Host-riffle_session=rfs_a; __Host-riffle_link=rfb_b',
    ],
    [
      'what the site reads in answer',
      'Accept',
      'application/json, application/problem+json',
    ],
  ])('carries %s', (_what, header, value) => {
    expect(serviceRequest(from, '/me').headers.get(header)).toBe(value);
  });

  it('claims nothing the browser did not send', () => {
    const bare = serviceRequest(new Request(`${site}/account`), '/me');
    for (const header of [
      'CF-Connecting-IP',
      'Origin',
      'Sec-Fetch-Site',
      'Cookie',
    ]) {
      expect(bare.headers.has(header), header).toBe(false);
    }
    expect(bare.headers.get('User-Agent')).toMatch(/^riffle-web\/\d/);
  });

  it('carries a body as JSON, with the method it is given', async () => {
    const request = serviceRequest(from, '/email-links', {
      method: 'POST',
      body: '{"email":"a@example.com"}',
    });
    expect(request.method).toBe('POST');
    expect(request.headers.get('Content-Type')).toBe('application/json');
    expect(await request.json()).toEqual({email: 'a@example.com'});
  });

  it('has no body, and names no kind of body, when it is given none', () => {
    const request = serviceRequest(from, '/session', {method: 'DELETE'});
    expect(request.body).toBeNull();
    expect(request.headers.has('Content-Type')).toBe(false);
  });
});

describe('the service’s answer', () => {
  it('hands the browser the service’s own cookies, as the service wrote them', async () => {
    serviceAnswering({
      cookies: [
        '__Host-riffle_link=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax',
        '__Host-riffle_session=rfs_%2Fa; Path=/; Max-Age=7776000; Secure; HttpOnly; SameSite=Lax',
        'tracker=1; Domain=example.com',
      ],
      json: {},
    });
    const {event, cookiesSet} = requestFrom('/sign-in/link');
    await callService(event, '/email-links/redeem', {method: 'POST'});

    const rules = {path: '/', secure: true, httpOnly: true, sameSite: 'Lax'};
    expect(cookiesSet).toEqual([
      [
        '__Host-riffle_link',
        '',
        {...rules, maxAge: 0, encode: expect.any(Function)},
      ],
      [
        '__Host-riffle_session',
        'rfs_%2Fa',
        {...rules, maxAge: 7776000, encode: expect.any(Function)},
      ],
    ]);
    const [, value, {encode}] = cookiesSet[1];
    expect((encode as (value: string) => string)(value)).toBe('rfs_%2Fa');
  });

  it('is read as what was asked for', async () => {
    serviceAnswering({json: {email: 'a@example.com'}});
    const {event} = requestFrom('/account');
    expect(await ask(event, '/me')).toEqual({data: {email: 'a@example.com'}});
  });

  it('is read as nothing when the service has nothing to say', async () => {
    serviceAnswering({status: 204});
    const {event} = requestFrom('/account');
    expect(await ask(event, '/session', {method: 'DELETE'})).toEqual({
      data: undefined,
    });
  });

  it('is read as a refusal, by its code and never its title', async () => {
    serviceAnswering(refusal(403, 'accounts.too_young', {minimum_age: 13}));
    const {event} = requestFrom('/sign-in/link');
    expect(await ask(event, '/email-links/redeem', {method: 'POST'})).toEqual({
      status: 403,
      problem: {code: 'accounts.too_young', params: {minimum_age: 13}},
    });
  });

  it('is a failure when the service cannot be reached', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('fetch failed')));
    const {event} = requestFrom('/account');
    expect(await ask(event, '/me')).toEqual({status: 502, problem: failed});
  });

  it('sends what it is asked to send as JSON', async () => {
    const sent = serviceAnswering({status: 202, json: {}});
    const {event} = requestFrom('/sign-in');
    await ask(event, '/email-links', {method: 'POST', body: {email: 'a@b.c'}});
    expect(await sent[0].json()).toEqual({email: 'a@b.c'});
  });
});
