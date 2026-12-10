import {isHttpError} from '@sveltejs/kit';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {failed} from '#lib/problems.ts';
import {
  answered,
  ask,
  callService,
  every,
  relay,
  serviceRequest,
  type Call,
} from '#lib/server/service.ts';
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
  vi.unstubAllEnvs();
  vi.useRealTimers();
  delete worker.env.SERVICE_ORIGIN;
});

/** The request the service is sent, for a Worker that knows where the service is. */
const sentFor = (from: Request, path: string, call?: Call) =>
  serviceRequest(from, path, call)!;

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
    expect(sentFor(from, '/me').url).toBe(
      'https://service.example/v1/accounts/me',
    );
  });

  it('goes to this computer when the Worker is told nothing', () => {
    expect(new URL(sentFor(from, '/me').url).hostname).toBe('localhost');
  });

  it('goes to this computer for a Worker answering there, whatever it is told', () => {
    worker.env.SERVICE_ORIGIN = 'https://service.example';
    const local = new Request('http://localhost:8791/account');
    expect(sentFor(local, '/me').url).toBe(
      'http://localhost:8790/v1/accounts/me',
    );
  });

  it('goes nowhere from a deployed Worker that was told nothing', () => {
    vi.stubEnv('DEV', false);
    expect(serviceRequest(from, '/me')).toBeUndefined();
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
    expect(sentFor(from, '/me').headers.get(header)).toBe(value);
  });

  it('claims nothing the browser did not send', () => {
    const bare = sentFor(new Request(`${site}/account`), '/me');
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
    const request = sentFor(from, '/email-links', {
      method: 'POST',
      body: '{"email":"a@example.com"}',
    });
    expect(request.method).toBe('POST');
    expect(request.headers.get('Content-Type')).toBe('application/json');
    expect(await request.json()).toEqual({email: 'a@example.com'});
  });

  it('has no body, and names no kind of body, when it is given none', () => {
    const request = sentFor(from, '/session', {method: 'DELETE'});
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

  it('names the data release that answered, when one did', async () => {
    vi.stubGlobal('fetch', async () =>
      Response.json([], {headers: {'X-Riffle-Release': 'search/0.2'}}),
    );
    const {event} = requestFrom('/mtg/search');
    expect(await ask(event, '/mtg/items', {area: 'search'})).toEqual({
      data: [],
      release: 'search/0.2',
    });
  });

  it('is a failure when the service cannot be reached', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('fetch failed')));
    const {event} = requestFrom('/account');
    expect(await ask(event, '/me')).toEqual({status: 502, problem: failed});
  });

  it('is a failure when the service is too slow to start answering', async () => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'fetch',
      (_request: Request, {signal}: RequestInit) =>
        new Promise((_answer, refuse) =>
          signal!.addEventListener('abort', () => refuse(signal!.reason)),
        ),
    );
    const {event} = requestFrom('/account');
    const asked = ask(event, '/me');
    await vi.advanceTimersByTimeAsync(12_000);
    expect(await asked).toEqual({
      status: 503,
      problem: {code: 'request.too_slow', params: {}},
    });
  });

  it('is a failure, without a call, when the Worker does not know where the service is', async () => {
    vi.stubEnv('DEV', false);
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const sent = serviceAnswering({json: {}});
    const {event} = requestFrom('/account');
    expect(await ask(event, '/me')).toEqual({status: 503, problem: failed});
    expect(sent).toEqual([]);
  });

  it('sends what it is asked to send as JSON', async () => {
    const sent = serviceAnswering({status: 202, json: {}});
    const {event} = requestFrom('/sign-in');
    await ask(event, '/email-links', {method: 'POST', body: {email: 'a@b.c'}});
    expect(await sent[0].json()).toEqual({email: 'a@b.c'});
  });
});

describe('a list the service gives a page at a time', () => {
  it('is read page by page, from the first, as one list', async () => {
    const sent = serviceAnswering(
      {json: {items: [1, 2], next_page_token: 'p2'}},
      {json: {items: [3], next_page_token: null}},
    );
    const {event} = requestFrom('/trades');
    expect(await every(event, '/trades', 'trading')).toEqual({
      data: [1, 2, 3],
    });
    expect(sent.map(request => request.url)).toEqual([
      'http://localhost:8790/v1/trading/trades?page_size=100',
      'http://localhost:8790/v1/trading/trades?page_size=100&page_token=p2',
    ]);
  });

  it('is the first refusal, when a page is refused', async () => {
    serviceAnswering(
      {json: {items: [1], next_page_token: 'p2'}},
      refusal(403, 'request.forbidden'),
    );
    const {event} = requestFrom('/events');
    expect(await every(event, '/x/registrations', 'events')).toEqual({
      status: 403,
      problem: {code: 'request.forbidden', params: {}},
    });
  });
});

describe('a page the service refused', () => {
  const refused = (status: number) => () =>
    answered({status, problem: {code: 'request.failed', params: {}}});
  const statusOf = (failing: () => unknown) => {
    try {
      failing();
    } catch (thrown) {
      return isHttpError(thrown) ? thrown.status : undefined;
    }
  };

  it.each([401, 403, 404, 409, 429, 503])(
    'answers %i as the service did',
    status => {
      expect(statusOf(refused(status))).toBe(status);
    },
  );

  it.each([400, 422, 500])('answers %i as a bad gateway', status => {
    expect(statusOf(refused(status))).toBe(502);
  });

  it('hands the error page the service’s reason, so it can say why', () => {
    const closed = {code: 'accounts.closed', params: {}};
    try {
      answered({status: 403, problem: closed});
    } catch (thrown) {
      expect(isHttpError(thrown) && thrown.body.problem).toEqual(closed);
    }
    expect.assertions(1);
  });
});

describe('a request a page’s script makes of the service', () => {
  function relayed(answer: Response, asked: Record<string, string> = {}) {
    const sent: Request[] = [];
    vi.stubGlobal('fetch', async (request: Request) => {
      sent.push(request);
      return answer;
    });
    const {event} = requestFrom('/v1/sync/space/changes');
    const {headers} = (event as {request: Request}).request;
    for (const [name, value] of Object.entries(asked)) {
      headers.set(name, value);
    }
    return {sent, answer: relay(event, '/space/changes', 'sync')};
  }

  it('carries what the service acts on', async () => {
    const asked = {
      'Idempotency-Key': 'k1',
      'If-None-Match': '"v1"',
      'Last-Event-ID': '7',
    };
    const {sent, answer} = relayed(Response.json({}), asked);
    await answer;
    for (const [name, value] of Object.entries(asked)) {
      expect(sent[0].headers.get(name), name).toBe(value);
    }
  });

  it('is answered with what a script reads, and kept by no cache', async () => {
    const headers = {
      ETag: '"v2"',
      'X-Riffle-Release': 'catalog/0.2',
      'Retry-After': '30',
      'RateLimit-Remaining': '0',
      'X-Request-Id': 'r1',
    };
    const {answer} = relayed(Response.json({}, {status: 429, headers}));
    const passed = await answer;
    expect(passed.status).toBe(429);
    expect(passed.headers.get('Cache-Control')).toBe('no-store');
    for (const [name, value] of Object.entries(headers)) {
      expect(passed.headers.get(name), name).toBe(value);
    }
  });

  it('is answered 304, with no body, when the script holds the version', async () => {
    const {answer} = relayed(
      new Response(null, {status: 304, headers: {ETag: '"v1"'}}),
      {'If-None-Match': '"v1"'},
    );
    const passed = await answer;
    expect(passed.status).toBe(304);
    expect(passed.body).toBeNull();
    expect(passed.headers.get('ETag')).toBe('"v1"');
  });
});
