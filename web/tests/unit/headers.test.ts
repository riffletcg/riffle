import {describe, expect, it} from 'vitest';
import {headersFile, policyHeader, staticHeaders} from '#lib/headers.ts';

const directives = [
  ['default-src', "'none'"],
  ['script-src', "'self' 'wasm-unsafe-eval'"],
  ['style-src', "'self'"],
  [
    'style-src-attr',
    "'unsafe-hashes' 'sha256-S8qMpvofolR8Mpjy4kQvEm7m1q8clzU4dfDH0AmvZjo='",
  ],
  ['img-src', "'self'"],
  ['font-src', "'self'"],
  ['connect-src', "'self'"],
  ['form-action', "'self'"],
  ['base-uri', "'none'"],
  ['frame-ancestors', "'none'"],
];

describe('the content security policy', () => {
  const policy = policyHeader().split('; ');

  it.each(directives)('sets %s to %s', (directive, sources) => {
    expect(policy).toContain(`${directive} ${sources}`);
  });

  it('has no directive besides those', () => {
    expect(policy).toHaveLength(directives.length);
  });

  it('names no origin, so nothing can load from another site', () => {
    const sources = policy.flatMap(directive => directive.split(' ').slice(1));
    for (const source of sources) {
      expect(source).toMatch(/^'.+'$/);
    }
  });
});

describe('the other headers', () => {
  it.each([
    ['Strict-Transport-Security', 'max-age=31536000; includeSubDomains'],
    ['X-Content-Type-Options', 'nosniff'],
    ['Referrer-Policy', 'same-origin'],
    ['Cross-Origin-Opener-Policy', 'same-origin'],
    [
      'Permissions-Policy',
      'camera=(), geolocation=(), microphone=(), payment=(), browsing-topics=()',
    ],
  ])('set %s to %s', (name, value) => {
    expect(staticHeaders()[name]).toBe(value);
  });

  it('carry the policy too', () => {
    expect(staticHeaders()['Content-Security-Policy']).toBe(policyHeader());
  });

  it.each(['Cross-Origin-Embedder-Policy', 'Cross-Origin-Resource-Policy'])(
    'leave out %s',
    name => {
      expect(staticHeaders()).not.toHaveProperty(name);
    },
  );
});

describe('the headers file for static files', () => {
  it('gives every address every header', () => {
    const [rule, ...lines] = headersFile().trimEnd().split('\n');
    expect(rule).toBe('/*');
    expect(lines).toEqual(
      Object.entries(staticHeaders()).map(
        ([name, value]) => `  ${name}: ${value}`,
      ),
    );
  });
});
