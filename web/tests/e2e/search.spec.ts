import type {Browser} from '@playwright/test';
import {startService} from './service.ts';
import {expect, openRunning, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

/** What a search shows: its summary, its error words, and the cards it found, in order. */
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
  const hits = page.locator('ol.hits');
  const shown = {
    by: (await hits.count()) ? await hits.getAttribute('data-answered-by') : '',
    status: await status.innerText(),
    errors: await page.locator('ul.errors li').allInnerTexts(),
    cards: await page.locator('ol.hits a').allInnerTexts(),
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
    expect({...onDevice, by: ''}).toEqual({...served, by: ''});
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
