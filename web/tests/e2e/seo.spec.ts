import type {APIRequestContext, Page} from '@playwright/test';
import {expect, test} from './site.ts';

// The address the site is deployed at, which `site.origin` names; the test
// runner cannot load that module, which reads the package's version.
const origin = 'https://riffle.gg';

const namespace = 'http://www.sitemaps.org/schemas/sitemap/0.9';

/**
 * Reads a sitemap or a sitemap index, checking it as the protocol's schema
 * does: the root element and its namespace, one `loc` in each entry, an
 * address shorter than 2,048 characters, between 1 and 50,000 entries, and
 * at most 50 MB. Returns the addresses it names, on this server.
 */
async function readSitemap(
  page: Page,
  request: APIRequestContext,
  path: string,
  root: 'urlset' | 'sitemapindex',
) {
  const response = await request.get(path);
  expect(response.status(), path).toBe(200);
  expect(response.headers()['content-type']).toBe(
    'application/xml; charset=utf-8',
  );
  const body = await response.text();
  expect(new TextEncoder().encode(body).length).toBeLessThanOrEqual(
    50 * 1024 * 1024,
  );
  const read = await page.evaluate(
    ({body, root}) => {
      const document = new DOMParser().parseFromString(body, 'application/xml');
      const top = document.documentElement;
      const entry = root === 'urlset' ? 'url' : 'sitemap';
      return {
        broken: document.getElementsByTagName('parsererror').length > 0,
        root: top.localName,
        namespace: top.namespaceURI,
        entries: [...top.children].map(each => ({
          name: each.localName,
          namespace: each.namespaceURI,
          parts: [...each.children].map(part => part.localName),
          loc: each.firstElementChild?.textContent ?? '',
        })),
        entry,
      };
    },
    {body, root},
  );
  expect(read.broken, path).toBe(false);
  expect(read.root).toBe(root);
  expect(read.namespace).toBe(namespace);
  expect(read.entries.length).toBeGreaterThan(0);
  expect(read.entries.length).toBeLessThanOrEqual(50_000);
  for (const {name, namespace: within, parts, loc} of read.entries) {
    expect({name, within, parts}).toEqual({
      name: read.entry,
      within: namespace,
      parts: ['loc'],
    });
    expect(loc.startsWith(`${origin}/`), loc).toBe(true);
    expect(loc.length).toBeLessThan(2048);
  }
  return read.entries.map(({loc}) => loc.slice(origin.length));
}

test('robots.txt names the sitemap', async ({request}) => {
  const robots = await (await request.get('/robots.txt')).text();
  expect(robots).toContain(`Sitemap: ${origin}/sitemap.xml`);
});

test('the sitemaps name every card, set, event, and deck of the releases, and each page answers', async ({
  page,
  request,
}) => {
  const sitemaps = await readSitemap(
    page,
    request,
    '/sitemap.xml',
    'sitemapindex',
  );
  const named: string[] = [];
  for (const sitemap of sitemaps) {
    named.push(...(await readSitemap(page, request, sitemap, 'urlset')));
  }
  expect(named).toEqual(
    expect.arrayContaining([
      '/mtg/card/sol-ring',
      '/mtg/set/set-m3c',
      '/mtg/event/event-fixture-open',
      '/mtg/deck/list-1',
      '/fab/card/bravo',
      '/fab/set/set-wtr',
    ]),
  );
  for (const path of named) {
    expect((await request.get(path)).status(), path).toBe(200);
  }
});

test('a public page names its canonical address and its link preview', async ({
  page,
}) => {
  await page.goto('/mtg/card/sol-ring?printing=1');
  const head = page.locator('head');
  await expect(head.locator('link[rel="canonical"]')).toHaveAttribute(
    'href',
    `${origin}/mtg/card/sol-ring`,
  );
  await expect(head.locator('meta[property="og:site_name"]')).toHaveAttribute(
    'content',
    'Riffle',
  );
  await expect(head.locator('meta[property="og:locale"]')).toHaveAttribute(
    'content',
    'en',
  );
  await expect(head.locator('meta[name="robots"]')).toHaveCount(0);
});

test('a private page is kept out of search engines, with no canonical address or preview', async ({
  page,
}) => {
  await page.goto('/collection');
  const head = page.locator('head');
  await expect(head.locator('meta[name="robots"]')).toHaveAttribute(
    'content',
    'noindex',
  );
  await expect(head.locator('link[rel="canonical"]')).toHaveCount(0);
  await expect(head.locator('meta[property^="og:"]')).toHaveCount(0);
});

test('signing in is open to crawlers and asks them, in its header and its page, not to list it', async ({
  page,
  request,
}) => {
  const robots = await (await request.get('/robots.txt')).text();
  expect(robots).not.toContain('Disallow: /sign-in');
  const answer = await request.get('/sign-in');
  expect(answer.headers()['x-robots-tag']).toBe('noindex');
  await page.goto('/sign-in');
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
    'content',
    'noindex',
  );
  await expect(page.locator('link[rel="canonical"]')).toHaveCount(0);
});
