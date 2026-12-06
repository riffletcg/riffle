import {versions} from '../fixtures/release.ts';
import {expect, test} from './site.ts';

test.describe('with JavaScript off', () => {
  test.use({javaScriptEnabled: false});

  test('a card’s page reads in full and names the release it was built from', async ({
    page,
  }) => {
    const response = await page.goto('/mtg/card/sol-ring');
    expect(response?.headers()['x-riffle-release']).toBe(
      `catalog/${versions.catalog}`,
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
    'Flesh and Blood and its card images are © Legend Story Studios.',
  );
  await expect(page.getByRole('main').locator('img')).toHaveCount(0);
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
