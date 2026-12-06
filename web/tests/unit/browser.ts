/**
 * A browser's request as the site's server is handed it, and a service that
 * answers what a test tells it to.
 */
import {vi} from 'vitest';

export const site = 'https://riffletcg.gg';

/** What a browser sends with every request these tests make. */
export const browser = {
  'User-Agent': 'A browser',
  'CF-Connecting-IP': '203.0.113.7',
  Origin: site,
  'Sec-Fetch-Site': 'same-origin',
};

/** One cookie the answer to a request sets: its name, its value, and its rules. */
type SetCookie = [string, string, Record<string, unknown>];

const attributes: Record<string, string> = {
  'max-age': 'maxAge',
  httponly: 'httpOnly',
  samesite: 'sameSite',
};

/** Reads a `Set-Cookie` header into the parts the framework's reader gives. */
function parse(header: string) {
  const [[name, value], ...rules] = header
    .split(';')
    .map(part => part.trim().split('='));
  return {
    name,
    value,
    ...Object.fromEntries(
      rules.map(([rule, setting]) => [
        attributes[rule.toLowerCase()] ?? rule.toLowerCase(),
        setting === undefined
          ? true
          : /^\d+$/.test(setting)
            ? Number(setting)
            : setting,
      ]),
    ),
  };
}

/** Makes the event of a browser's request, and records the cookies its answer sets. */
export function requestFrom(
  path: string,
  {
    cookie,
    form,
    body,
    params = {},
  }: {
    cookie?: string;
    form?: Record<string, string>;
    body?: string;
    params?: Record<string, string>;
  } = {},
) {
  const url = new URL(path, site);
  const headers = new Headers(browser);
  if (cookie) {
    headers.set('Cookie', cookie);
  }
  const request = new Request(url, {
    method: form || body !== undefined ? 'POST' : 'GET',
    headers,
    body: form ? new URLSearchParams(form) : body,
  });
  const cookiesSet: SetCookie[] = [];
  const event = {
    request,
    url,
    params,
    setHeaders: vi.fn(),
    cookies: {
      parse,
      set: (...cookie: SetCookie) => cookiesSet.push(cookie),
    },
  };
  // These are the parts of an event the site's own code reads, so the event
  // stands for whichever kind a load, an action, or a route is handed.
  return {event: event as never, setHeaders: event.setHeaders, cookiesSet};
}

/** One answer of the service: a status, and a body or cookies if it has them. */
export interface Answer {
  status?: number;
  json?: unknown;
  cookies?: string[];
}

/** Answers as the service does, with a problem document for a refusal. */
export function answer({status = 200, json, cookies = []}: Answer): Response {
  const headers = new Headers({
    'Content-Type':
      status < 400 ? 'application/json' : 'application/problem+json',
  });
  for (const cookie of cookies) {
    headers.append('Set-Cookie', cookie);
  }
  return new Response(json === undefined ? null : JSON.stringify(json), {
    status,
    headers,
  });
}

/** A refusal, as the service's problem document. */
export const refusal = (
  status: number,
  code: string,
  params?: Record<string, unknown>,
): Answer => ({
  status,
  json: {
    type: `urn:riffle:problem:${code}`,
    title: 'Words of the service that no page shows',
    status,
    code,
    params,
  },
});

/**
 * Puts a service in place of `fetch` that gives the answers in turn, and
 * returns the requests it was sent. A request for a path is one a page's
 * script made of the site.
 */
export function serviceAnswering(...answers: Answer[]): Request[] {
  const sent: Request[] = [];
  vi.stubGlobal(
    'fetch',
    async (asked: Request | string, init?: RequestInit) => {
      sent.push(
        asked instanceof Request
          ? asked.clone()
          : new Request(site + asked, init),
      );
      return answer(answers[sent.length - 1]);
    },
  );
  return sent;
}
