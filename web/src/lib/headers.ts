/**
 * The response headers every address on the site carries.
 *
 * This is the one place they are written. The framework reads the policy's
 * directives for pages, the server hook sets the rest on what the Worker
 * answers, and the build writes the same headers for the static files.
 */
import type {Config} from '@sveltejs/kit/vite';

type Directives = NonNullable<NonNullable<Config['csp']>['directives']>;

/**
 * The content security policy, as directives and their sources.
 *
 * Everything starts forbidden and each kind of content is then allowed from
 * the site's own origin alone. On a page, the framework adds the hash of the
 * one inline script it writes, so nothing else inline can run. A hash, unlike
 * a nonce made for each answer, stays true when a cache serves the page
 * again. The shared core runs as WebAssembly, which `wasm-unsafe-eval` lets
 * the site's own scripts compile; it allows no JavaScript `eval`. Published
 * data is read through the site's own `/data` addresses, so `connect-src`
 * stays the site, and the typeface is served with the site's own files.
 */
export const contentSecurityPolicy = {
  'default-src': ['none'],
  'script-src': ['self', 'wasm-unsafe-eval'],
  'style-src': ['self'],
  // The framework's router hides the element that tells a screen reader which
  // page was reached with one `style` attribute. Its hash allows that
  // attribute's exact text and no other.
  'style-src-attr': [
    'unsafe-hashes',
    'sha256-S8qMpvofolR8Mpjy4kQvEm7m1q8clzU4dfDH0AmvZjo=',
  ],
  'img-src': ['self'],
  'font-src': ['self'],
  'connect-src': ['self'],
  'form-action': ['self'],
  'base-uri': ['none'],
  'frame-ancestors': ['none'],
} satisfies Directives;

// A keyword or a hash is written in quotes; an origin is not.
const quoted = /^(none|self|unsafe-hashes|wasm-unsafe-eval|sha256-.+)$/;

/** Returns the policy as one header value, for a response with no inline script. */
export function policyHeader(): string {
  return Object.entries(contentSecurityPolicy)
    .map(([directive, sources]) =>
      [
        directive,
        ...sources.map(source =>
          quoted.test(source) ? `'${source}'` : source,
        ),
      ].join(' '),
    )
    .join('; ');
}

/**
 * The other headers.
 *
 * The opener policy puts each page in a browsing context group of its own, so
 * a window from another site that opens it, or that it opens, holds no handle
 * to it; that guards the pages that hold passkeys and keys. The other
 * cross-origin isolation headers are left out on purpose: they would block
 * pictures linked from other sites, and nothing here needs threads.
 */
export const securityHeaders = {
  // Browsers come back over HTTPS for a year, on every subdomain.
  'Strict-Transport-Security': 'max-age=31536000; includeSubDomains',
  'X-Content-Type-Options': 'nosniff',
  // Other sites are never told which page a reader came from.
  'Referrer-Policy': 'same-origin',
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Permissions-Policy':
    'camera=(), geolocation=(), microphone=(), payment=(), browsing-topics=()',
} as const;

/**
 * The addresses search engines are asked not to list, by how they start:
 * an account's pages, signing in, stream overlays, and lists shared by link.
 * robots.txt leaves them open, since a crawler kept out never reads the
 * request and can still list a linked address bare; each answers with
 * `X-Robots-Tag: noindex` and carries the same request in its page.
 */
const unlisted = ['/account', '/sign-in', '/overlays/', '/lists/link/'];

/** Says whether search engines are asked not to list an address. */
export const isUnlisted = (pathname: string) =>
  unlisted.some(start => pathname.startsWith(start));

/**
 * Says whether search engines may list a page that shows what someone made,
 * as its owner chose, and when they may not, has the page answer with
 * `X-Robots-Tag: noindex` as an address `isUnlisted` names does. The page's
 * `Head` carries the same request when it is given the answer.
 */
export function listedAsChosen(locals: App.Locals, indexing: boolean) {
  if (!indexing) {
    locals.unlisted = true;
  }
  return indexing;
}

/** Returns every header for a response the framework did not give a policy. */
export function staticHeaders(): Record<string, string> {
  return {'Content-Security-Policy': policyHeader(), ...securityHeaders};
}

/** Returns the static files' headers in the form Cloudflare reads beside them. */
export function headersFile(): string {
  const lines = Object.entries(staticHeaders()).map(
    ([name, value]) => `  ${name}: ${value}`,
  );
  return ['/*', ...lines, ''].join('\n');
}
