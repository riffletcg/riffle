import {randomUUID} from 'node:crypto';
import {devices, type Browser} from '@playwright/test';
import {startService} from './service.ts';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

/** What a search shows: its summary, its error words, and the cards it found, in order, each with its cost, type, sets, and price. */
async function searchFor(
  browser: Browser,
  game: string,
  q: string,
  scripts: boolean,
) {
  const context = await browser.newContext({javaScriptEnabled: scripts});
  const page = await context.newPage();
  if (scripts) {
    await openRunning(page, `/${game}/search`);
  } else {
    await page.goto(`/${game}/search`);
  }
  await page.getByLabel('Search', {exact: true}).fill(q);
  await page.getByRole('button', {name: 'Search', exact: true}).click();
  const status = page.getByRole('status');
  await expect(status).not.toBeEmpty();
  await expect(status).not.toHaveText('Searching…');
  const hits = page.locator('ol.hits');
  const shown = {
    by: (await hits.count()) ? await hits.getAttribute('data-answered-by') : '',
    status: await status.innerText(),
    errors: await page.locator('ul.errors li').allInnerTexts(),
    cards: await page.locator('ol.hits a').allInnerTexts(),
    entries: await page.locator('ol.hits li').allInnerTexts(),
    links: await page
      .locator('ol.hits a')
      .evaluateAll(links =>
        links.map(link => new URL((link as HTMLAnchorElement).href).pathname),
      ),
    url: new URL(page.url()).search,
  };
  await context.close();
  return shown;
}

for (const [game, q] of [
  ['mtg', 't:artifact'],
  ['mtg', 'c:r mv<=2'],
  ['mtg', 'Lightning'],
  ['fab', 'class:guardian'],
  ['fab', 'pitch=1'],
  ['mtg', 'mv<'],
  ['mtg', 'no card has this name'],
] as const) {
  test(`“${q}” finds the same ${game} cards on the device as the server does without JavaScript`, async ({
    browser,
  }) => {
    const served = await searchFor(browser, game, q, false);
    const onDevice = await searchFor(browser, game, q, true);
    expect(served.by || 'service').toBe('service');
    expect(onDevice.by || 'device').toBe('device');
    expect({...onDevice, by: '', url: ''}).toEqual({
      ...served,
      by: '',
      url: '',
    });
    expect(onDevice.url).toBe(`?${new URLSearchParams({q})}`);
  });
}

test('a search the server answers works with JavaScript off', async ({
  browser,
}) => {
  const served = await searchFor(browser, 'mtg', 't:artifact', false);
  expect(served.cards).toContain('Sol Ring');
  expect(served.links).toContain('/mtg/card/sol-ring');
});

test('a search that cannot be read says why, in words', async ({browser}) => {
  const served = await searchFor(browser, 'mtg', 'mv<', false);
  expect(served.status).toBe('Riffle could not read this search.');
  expect(served.errors.length).toBeGreaterThan(0);
});

/**
 * A browser of its own, which the stand-in service knows by the name it
 * sends, since other tests' pages search beside it; and how many searches
 * the service was asked for it so far.
 */
async function ownBrowser(browser: Browser) {
  const userAgent = `${devices['Desktop Chrome'].userAgent} (${randomUUID()})`;
  const page = await (await browser.newContext({userAgent})).newPage();
  const searchesAsked = () =>
    service.seen.filter(
      request =>
        request.path.startsWith('/v1/search/') &&
        request.headers['user-agent'] === userAgent,
    ).length;
  return {page, searchesAsked};
}

test('a page opened with a search shows the service’s answer, then readies the device once', async ({
  browser,
}) => {
  const {page, searchesAsked} = await ownBrowser(browser);
  const cores: string[] = [];
  page.context().on('request', request => {
    if (request.url().includes('riffle_core_bg')) {
      cores.push(request.url());
    }
  });
  const asked = searchesAsked();
  const names = page.waitForResponse(response =>
    response.url().endsWith('/search_names.parquet'),
  );
  // An address no other page opens, so the site's cache holds no answer to it.
  await openRunning(page, `/mtg/search?q=t%3Aartifact&for=${randomUUID()}`);
  await names;
  await expect(page.locator('ol.hits')).toHaveAttribute(
    'data-answered-by',
    'service',
  );
  expect(searchesAsked()).toBe(asked + 1);
  expect(cores).toHaveLength(1);

  // The next search is the device's alone, with the core it already has.
  await page.getByLabel('Search', {exact: true}).fill('Lightning');
  await page.getByRole('button', {name: 'Search', exact: true}).click();
  await expect(page.locator('ol.hits')).toHaveAttribute(
    'data-answered-by',
    'device',
  );
  expect(searchesAsked()).toBe(asked + 1);
  expect(cores).toHaveLength(1);
  await page.context().close();
});

test('a search reached from another page is answered on the device alone', async ({
  browser,
}) => {
  const {page, searchesAsked} = await ownBrowser(browser);
  await openRunning(page, '/mtg/search');
  const asked = searchesAsked();
  await page.getByRole('link', {name: 't:artifact'}).click();
  await expect(page.locator('ol.hits')).toHaveAttribute(
    'data-answered-by',
    'device',
  );
  await expect(page.locator('ol.hits a').first()).toBeVisible();
  expect(searchesAsked()).toBe(asked);
  await page.context().close();
});

test('a name that finds nothing offers the nearest name a card has', async ({
  browser,
}) => {
  const {page} = await ownBrowser(browser);
  await openRunning(page, '/mtg/search');
  await page.getByLabel('Search', {exact: true}).fill('Lightnig Bolt');
  await page.getByRole('button', {name: 'Search', exact: true}).click();
  await page.getByRole('link', {name: 'Did you mean Lightning Bolt?'}).click();
  await expect(page.locator('ol.hits a').first()).toHaveText(/Lightning Bolt/);
  await page.context().close();
});

test('the cards found are in the order of their names', async ({browser}) => {
  const {cards} = await searchFor(browser, 'mtg', 't:artifact', true);
  expect(cards.length).toBeGreaterThan(1);
  expect(cards).toEqual(
    [...cards].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase())),
  );
});

test('a currency choice changes the prices, on the device and on the server alike', async ({
  browser,
  page,
}) => {
  const solRing = page.locator('ol.hits li', {hasText: 'Sol Ring'});
  await openRunning(page, '/mtg/search');
  await page.getByLabel('Search', {exact: true}).fill('t:artifact');
  await page.getByRole('button', {name: 'Search', exact: true}).click();
  await expect(solRing.locator('.price')).toHaveText('from $1.25');
  await page.getByLabel('Prices in').selectOption({label: 'Euros'});
  await expect(solRing.locator('.price')).toHaveText('from €1.10');
  expect(new URL(page.url()).searchParams.get('currency')).toBe('eur');

  const context = await browser.newContext({javaScriptEnabled: false});
  const served = await context.newPage();
  await served.goto('/mtg/search?q=t%3Aartifact&currency=eur');
  await expect(
    served.locator('ol.hits li', {hasText: 'Sol Ring'}).locator('.price'),
  ).toHaveText('from €1.10');
  await context.close();
});

test('a search is checked as it is typed', async ({page}) => {
  await openRunning(page, '/mtg/search');
  const field = page.getByLabel('Search', {exact: true});
  await field.fill('mv<');
  await expect(page.locator('#q-errors li')).not.toHaveCount(0);
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await field.fill('mv<2');
  await expect(page.locator('#q-errors')).toHaveCount(0);
});

test('the page that explains the search lists every field, and passes the accessibility checks', async ({
  page,
}) => {
  await openRunning(page, '/mtg/search/syntax');
  const manaValue = page.getByRole('row', {name: /Mana value/});
  await expect(manaValue.locator('code').first()).toHaveText('mv');
  await page.getByRole('link', {name: 't:creature c:r mv<=2'}).click();
  await expect(page.locator('ol.hits')).toHaveAttribute(
    'data-answered-by',
    'device',
  );
  await openRunning(page, '/fab/search/syntax');
  await expect(page.getByRole('row', {name: /Pitch/})).toBeVisible();
  await expectNoViolation(page);
});
