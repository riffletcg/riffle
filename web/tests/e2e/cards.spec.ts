import {versions} from '../fixtures/release.ts';
import {startService} from './service.ts';
import {expect, expectNoViolation, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

const {catalog, market} = versions;

test.describe('with JavaScript off', () => {
  test.use({javaScriptEnabled: false});

  test('a card’s page shows its newest printing’s prices by vendor, credited, and their history', async ({
    page,
  }) => {
    const response = await page.goto('/mtg/card/sol-ring');
    expect(response?.headers()['x-riffle-release']).toBe(
      `catalog/${catalog}, market/${market}`,
    );
    const prices = page.getByRole('region', {name: 'Prices', exact: true});
    await expect(prices.getByRole('row')).toHaveCount(6);
    await expect(
      prices.getByRole('row', {name: /Lightly Played/}),
    ).toContainText('$1.05');
    await expect(prices.getByRole('row', {name: /GoatBots/})).toContainText(
      'TIX',
    );
    await expect(page.getByRole('link', {name: 'tcgcsv'})).toHaveAttribute(
      'href',
      'https://tcgcsv.com/',
    );
    await expect(page.getByRole('link', {name: 'GoatBots'})).toHaveAttribute(
      'href',
      'https://www.goatbots.com/',
    );
    await expect(page.getByRole('link', {name: 'Cardmarket'})).toBeVisible();
    await expect(
      page.getByRole('region', {name: 'Graded copies'}),
    ).toContainText('PSA 10');
    const chart = page.getByRole('img', {name: 'TCGplayer, Non-foil, in USD'});
    await expect(chart).toHaveAccessibleDescription(
      '3 days, from November 30, 2026 to December 2, 2026. Lowest $1.05, highest $1.40, and $1.05 on the last day.',
    );
    await expect(chart.locator('polyline')).toHaveCount(1);
    await expect(
      page
        .getByRole('figure', {name: 'TCGplayer, Non-foil, in USD'})
        .locator('tbody tr'),
    ).toHaveCount(3);
    await expect(
      page.getByRole('img', {name: 'Cardmarket, Non-foil, in EUR'}),
    ).toBeVisible();
    await expect(page.getByRole('main')).toContainText(
      `market release ${market}`,
    );
  });

  test('a price history starts on the day asked for, and keeps the currency chosen', async ({
    page,
  }) => {
    await page.goto('/mtg/card/sol-ring?currency=EUR');
    const from = page.getByLabel('From', {exact: true});
    const history = page.locator('form').filter({has: from});
    await from.fill('2026-12-01');
    await history.getByRole('button', {name: 'Show'}).click();
    await expect(page).toHaveURL(
      '/mtg/card/sol-ring?currency=EUR&since=2026-12-01',
    );
    await expect(
      page.getByRole('img', {name: 'TCGplayer, Non-foil, in USD'}),
    ).toHaveAccessibleDescription(
      /^2 days, from December 1, 2026 to December 2, 2026\./,
    );
    await expect(from).toHaveValue('2026-12-01');
    // A day that cannot be read is not asked for.
    await page.goto('/mtg/card/sol-ring?since=2026-02-30');
    await expect(
      page.getByRole('img', {name: 'TCGplayer, Non-foil, in USD'}),
    ).toHaveAccessibleDescription(/^3 days,/);
  });

  test('an unknown price reads unknown, never zero', async ({page}) => {
    await page.goto('/mtg/card/sol-ring');
    const printings = page.getByRole('region', {name: 'Printings'});
    const c21 = printings.getByRole('row', {name: /C21/});
    await expect(c21.getByRole('cell')).toContainText([
      'Unknown',
      'Unknown',
      '$0.90',
    ]);
    await page.goto('/mtg/card/counterspell');
    await expect(page.getByRole('main')).toContainText(
      'No vendor’s price of this printing is known.',
    );
  });

  test('each printing has its own address, linked from the others', async ({
    page,
  }) => {
    await page.goto('/mtg/card/sol-ring');
    await page
      .getByRole('region', {name: 'Printings'})
      .getByRole('link', {name: /C21/})
      .click();
    await expect(page).toHaveURL('/mtg/card/sol-ring/sol-ring-c21-263');
    await expect(page).toHaveTitle('Sol Ring (C21 263) · Riffle');
    const current = page
      .getByRole('region', {name: 'Printings'})
      .getByRole('row', {name: /C21/});
    await expect(current).toContainText('Shown on this page');
    await expect(page.getByRole('main')).toContainText(
      'The printing in C21, number 263.',
    );
    await expect(page.getByRole('main')).toContainText(
      'No earlier price of this printing is known.',
    );
    for (const path of [
      '/mtg/card/sol-ring/no-such-printing',
      '/mtg/card/sol-ring/lightning-bolt-sta-42',
    ]) {
      expect((await page.goto(path))?.status(), path).toBe(404);
    }
  });

  test('legality and text history render, a later record correcting an earlier one', async ({
    page,
  }) => {
    await page.goto('/mtg/card/sol-ring');
    const legality = page.getByRole('region', {name: 'Legality history'});
    await expect(legality.getByRole('row')).toHaveCount(3);
    await expect(legality).toContainText('Restricted');
    await expect(legality).not.toContainText('Banned');
    await expect(page.getByRole('main')).toContainText('Mono Artifact');
    await expect(page.getByRole('main')).toContainText(
      'From August 5, 1993 to October 4, 2004',
    );
  });

  test('a price is shown also in the currency asked for', async ({page}) => {
    await page.goto('/mtg/card/sol-ring?currency=EUR');
    const prices = page.getByRole('region', {name: 'Prices', exact: true});
    await expect(
      prices.getByRole('row', {name: /Lightly Played/}),
    ).toContainText('about €0.97');
    await expect(prices.getByRole('row', {name: /GoatBots/})).not.toContainText(
      'about',
    );
    await expect(page.getByRole('main')).toContainText(
      'European Central Bank’s reference rates of December 2, 2026',
    );
  });

  test('the card’s other facts: tags, names in other languages, related cards', async ({
    page,
  }) => {
    await page.goto('/mtg/card/sol-ring');
    await expect(page.getByRole('main')).toContainText('Mana rock');
    await expect(page.locator('dd[lang="ja"]')).toHaveText('太陽の指輪');
    await expect(page.getByRole('main')).toContainText('Telling a real copy');
    await page.goto('/mtg/card/twin-a');
    await page.getByRole('link', {name: 'Twin', exact: true}).click();
    await expect(page).toHaveURL('/mtg/card/twin-b');
  });

  test('a set’s count of cards is the catalog’s, a dash where it has none', async ({
    page,
  }) => {
    await page.goto('/mtg/sets');
    await expect(page.getByRole('row', {name: /Unfinity/})).toContainText('–');
    await expect(
      page
        .getByRole('row', {name: /Zendikar/})
        .getByRole('cell')
        .nth(2),
    ).toHaveText('1');
    await page.goto('/mtg/set/set-unf');
    await expect(page.getByRole('main')).toContainText('–');
  });
});

for (const path of [
  '/mtg/card/sol-ring',
  '/mtg/card/sol-ring/sol-ring-c21-263',
  '/mtg/card/sol-ring?currency=GBP',
  '/mtg/card/sol-ring?since=2026-12-01',
  '/mtg/card/twin-a',
  '/mtg/card/counterspell',
  '/fab/card/bravo',
  '/mtg/sets',
  '/mtg/set/set-m3c',
  '/mtg/set/set-unf',
]) {
  test(`${path} has no accessibility violation, with every part open`, async ({
    page,
  }) => {
    expect((await page.goto(path))?.status()).toBe(200);
    await expectNoViolation(page);
    await page
      .locator('details')
      .evaluateAll(all =>
        all.forEach(each => ((each as HTMLDetailsElement).open = true)),
      );
    await expectNoViolation(page);
  });
}
