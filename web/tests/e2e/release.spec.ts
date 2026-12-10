import {versions} from '../fixtures/release.ts';
import {expect, test} from './site.ts';

test.describe('with JavaScript off', () => {
  test.use({javaScriptEnabled: false});

  test('a card’s page reads in full and names the release it was built from', async ({
    page,
  }) => {
    const response = await page.goto('/mtg/card/sol-ring');
    expect(response?.headers()['x-riffle-release']).toBe(
      `catalog/${versions.catalog}, market/${versions.market}`,
    );
    await expect(page.getByRole('heading', {level: 1})).toHaveText('Sol Ring');
    const printings = page.getByRole('region', {name: 'Printings'});
    await expect(printings.getByRole('row')).toHaveCount(3);
    await expect(printings.getByRole('link', {name: 'M3C'})).toBeVisible();
    await expect(page.getByRole('main')).toContainText(
      `catalog release ${versions.catalog}`,
    );
  });

  test('a set’s page lists its cards, linked to each card', async ({page}) => {
    await page.goto('/mtg/set/set-m3c');
    await page.getByRole('link', {name: 'Sol Ring'}).click();
    await expect(page).toHaveURL('/mtg/card/sol-ring');
  });

  test('a deck list reads in full, linked from its event', async ({page}) => {
    await page.goto('/mtg/event/event-fixture-open');
    await page
      .getByRole('link', {name: /^Open the list/})
      .first()
      .click();
    await expect(page).toHaveURL(/\/mtg\/deck\/list-\d+$/);
    await expect(page.locator('ul.entries a').first()).toBeVisible();
    await expect(page.getByRole('region', {name: 'As text'})).not.toBeEmpty();
  });
});

test('an event’s chart has a description and a table of the same numbers', async ({
  page,
}) => {
  await page.goto('/mtg/event/event-fixture-open');
  const chart = page.getByRole('img', {name: /^Share of the/});
  await expect(chart).toHaveAccessibleDescription(/95% Wilson interval/);
  const bars = await chart.locator('rect').count();
  expect(bars).toBeGreaterThan(0);
  await expect(page.getByRole('figure').getByRole('row')).toHaveCount(bars + 1);
});

test('a Flesh and Blood card carries its publisher’s notice and no picture', async ({
  page,
}) => {
  await page.goto('/fab/card/bravo');
  await expect(page.getByRole('main')).toContainText(
    'Flesh and Blood is a trademark of Legend Story Studios.',
  );
  await expect(page.getByRole('main').locator('img')).toHaveCount(0);
});

test.describe('a set’s page at the edge', () => {
  // A page built from the release alone, which no answer of the service's changes.
  const path = '/mtg/set/set-m3c';

  test('is served from the cache the second time', async ({request}) => {
    await request.get(path);
    const again = await request.get(path);
    expect(again.headers()['cache-status']).toBe('riffle-pages; hit');
    expect(await again.text()).toContain('Sol Ring');
  });

  test('answers 304 to a browser that holds its version', async ({request}) => {
    const {etag} = (await request.get(path)).headers();
    expect(etag).toBeTruthy();
    const again = await request.get(path, {headers: {'If-None-Match': etag}});
    expect(again.status()).toBe(304);
  });
});

test('a card the release does not hold is not found', async ({page}) => {
  const response = await page.goto('/mtg/card/no-such-card');
  expect(response?.status()).toBe(404);
});

test.describe('a published file', () => {
  test('is served from the site, kept for a year', async ({request}) => {
    const response = await request.get(
      `/data/catalog/${versions.catalog}/manifest.json`,
    );
    expect(response.status()).toBe(200);
    expect(response.headers()['cache-control']).toBe(
      'public, max-age=31536000, immutable',
    );
    expect(response.headers()['etag']).toBeTruthy();
  });

  test('is served in part, as a Parquet reader asks for it', async ({
    request,
  }) => {
    const response = await request.get(
      `/data/search/${versions.search}/search_items.parquet`,
      {headers: {Range: 'bytes=0-99'}},
    );
    expect(response.status()).toBe(206);
    expect(response.headers()['content-range']).toMatch(/^bytes 0-99\/\d+$/);
    expect((await response.body()).length).toBe(100);
  });

  test('that is not there answers a problem document', async ({request}) => {
    const response = await request.get(
      `/data/catalog/${versions.catalog}/nothing.json`,
    );
    expect(response.status()).toBe(404);
    expect(response.headers()['content-type']).toBe('application/problem+json');
    expect(await response.json()).toMatchObject({code: 'request.not_found'});
  });

  test('of a withdrawn version answers 451 and names what replaced it', async ({
    request,
  }) => {
    const response = await request.get(
      `/data/catalog/${versions.withdrawn}/manifest.json`,
    );
    expect(response.status()).toBe(451);
    expect(await response.json()).toMatchObject({
      code: 'release.withdrawn',
      params: {successor: versions.catalog},
    });
  });
});
