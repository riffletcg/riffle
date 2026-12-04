import {contentSecurityPolicy, staticHeaders} from '#lib/headers.ts';
import {expect, missing, pages, test} from './site.ts';

const expected = Object.entries(staticHeaders());
const policy = 'Content-Security-Policy';

const files = [
  '/wordmark.svg',
  '/favicon.ico',
  '/robots.txt',
  '/licences.txt',
  '/.well-known/security.txt',
  '/_app/version.json',
];

for (const path of [...pages, missing]) {
  test(`${path} carries every header, and a policy that lets only its own script run`, async ({
    request,
  }) => {
    const headers = (await request.get(path)).headers();
    for (const [name, value] of expected.filter(([name]) => name !== policy)) {
      expect(headers[name.toLowerCase()], name).toBe(value);
    }
    const directives = new Map(
      headers[policy.toLowerCase()].split('; ').map(directive => {
        const [name, ...sources] = directive.split(' ');
        return [name, sources];
      }),
    );
    expect([...directives.keys()].sort()).toEqual(
      Object.keys(contentSecurityPolicy).sort(),
    );
    for (const [name, sources] of directives) {
      const own = sources.filter(source => !source.startsWith("'nonce-"));
      expect(
        own.every(source => /^'.+'$/.test(source)),
        name,
      ).toBe(true);
      expect(sources.length - own.length, `nonces in ${name}`).toBe(
        name === 'script-src' ? 1 : 0,
      );
    }
  });
}

for (const path of files) {
  test(`${path} carries every header`, async ({request}) => {
    const response = await request.get(path);
    expect(response.status()).toBe(200);
    for (const [name, value] of expected) {
      expect(response.headers()[name.toLowerCase()], name).toBe(value);
    }
  });
}

test('a page’s scripts and styles carry every header', async ({
  page,
  request,
}) => {
  await page.goto('/');
  const built = await page
    .locator('link[rel="stylesheet"], link[rel="modulepreload"]')
    .evaluateAll(links => links.map(link => (link as HTMLLinkElement).href));
  expect(built.length).toBeGreaterThan(1);
  for (const address of built) {
    const headers = (await request.get(address)).headers();
    for (const [name, value] of expected) {
      expect(headers[name.toLowerCase()], `${name} on ${address}`).toBe(value);
    }
  }
});
