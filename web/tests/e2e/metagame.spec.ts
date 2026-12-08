import {expect, expectNoViolation, openRunning, test} from './site.ts';
import type {Page} from '@playwright/test';

/** The table of the page's one chart, by the rows it gives in order. */
const chartRows = (page: Page) => page.getByRole('figure').getByRole('row');

test.describe('the metagame page', () => {
  test('ranks every archetype against the field, with an interval and a table of the same numbers', async ({
    page,
  }) => {
    await page.goto('/mtg/metagame');
    const chart = page.getByRole('img', {name: /^Expected match win rate/});
    await expect(chart).toHaveAccessibleDescription(
      /95% percentile bootstrap interval, from 2,000 resamplings/,
    );
    const rows = chartRows(page);
    await expect(rows).toHaveCount(4);
    const ranked = [
      ['Burn (few matches)', '18', '66%'],
      ['Elves (few matches)', '16', '50%'],
      ['Control (few matches)', '14', '23.3%'],
    ];
    for (const [at, cells] of ranked.entries()) {
      const row = rows.nth(at + 1);
      await expect(row.getByRole('rowheader')).toHaveText(cells[0]);
      await expect(row.getByRole('cell').nth(0)).toHaveText(cells[1]);
      await expect(row.getByRole('cell').nth(1)).toHaveText(cells[2]);
      await expect(row.getByRole('cell').last()).toHaveText('100%');
    }
    await expectNoViolation(page);
  });

  test('moves the ranking as the reader moves the field', async ({page}) => {
    await openRunning(page, '/mtg/metagame');
    for (const [archetype, share] of [
      ['Burn', '0'],
      ['Elves', '0'],
      ['Control', '100'],
    ]) {
      await page.getByRole('spinbutton', {name: archetype}).fill(share);
    }
    const rows = chartRows(page);
    await expect(rows.nth(1)).toContainText('Burn (few matches)887.5%');
    await expect(rows.nth(2)).toContainText('Elves (few matches)683.3%');
    await expect(rows.nth(3)).toContainText('Control (few matches)050%');
    await expect(page).toHaveURL('/mtg/metagame');
  });

  test.describe('with scripts off', () => {
    test.use({javaScriptEnabled: false});

    test('works the field out on the server', async ({page}) => {
      await page.goto('/mtg/metagame');
      for (const [archetype, share] of [
        ['Burn', '0'],
        ['Elves', '0'],
        ['Control', '100'],
      ]) {
        await page.getByRole('spinbutton', {name: archetype}).fill(share);
      }
      await page.getByRole('button', {name: 'Work it out'}).click();
      await expect(page).toHaveURL(/field%3AControl=100/);
      await expect(chartRows(page).nth(1)).toContainText('87.5%');
      await page.getByRole('link', {name: 'Use the field as played'}).click();
      await expect(chartRows(page).nth(1)).toContainText('66%');
    });
  });

  test('links each archetype to its page', async ({page}) => {
    await page.goto('/mtg/metagame');
    await page
      .getByRole('region', {name: 'Archetypes'})
      .getByRole('link', {name: 'Elves', exact: true})
      .click();
    await expect(page).toHaveURL('/mtg/archetype/modern/Elves?days=30');
    await expect(page.getByRole('heading', {level: 1})).toHaveText('Elves');
  });
});

test.describe('an archetype page', () => {
  test('shows its win rate without mirrors and each matchup, with intervals and a table of the same numbers', async ({
    page,
  }) => {
    await page.goto('/mtg/archetype/modern/Burn');
    const chart = page.getByRole('img', {name: /^Match win rate of Burn/});
    await expect(chart).toHaveAccessibleDescription(
      /6 mirror matches are left out/,
    );
    const rows = chartRows(page);
    await expect(rows).toHaveCount(4);
    await expect(rows.nth(1)).toContainText(
      'Every other archetype14 of 1877.8%',
    );
    await expect(rows.nth(2)).toContainText('Elves (few matches)7 of 1070%');
    await expect(rows.nth(3)).toContainText('Control (few matches)7 of 887.5%');
    await expect(rows.nth(3).getByRole('cell').last()).toHaveText('1');
    await expectNoViolation(page);
  });

  test('names the cards its lists play, with the share of lists playing each', async ({
    page,
  }) => {
    await page.goto('/mtg/archetype/modern/Burn');
    const cards = page.getByRole('region', {name: 'Main deck'});
    await expect(
      cards.getByRole('row', {name: /^Lightning Bolt/}),
    ).toContainText('5 of 5100%');
    await expect(
      cards
        .getByRole('row', {name: /^Lightning Bolt/})
        .getByRole('cell')
        .last(),
    ).toHaveText('4 in 5 lists');
    await expect(cards.getByRole('row', {name: /^Goblin Guide/})).toContainText(
      '4 of 580%',
    );
    await expect(
      page.getByRole('region', {name: 'Its lists'}).getByRole('row'),
    ).toHaveCount(6);
  });

  test('is reached from a deck list, which names its player', async ({
    page,
  }) => {
    await page.goto('/mtg/deck/list-10');
    await expect(
      page.getByRole('link', {name: 'This player’s lists'}),
    ).toHaveAttribute('href', /\/mtg\/player\/7c9e6679-/);
    await page
      .getByRole('link', {name: /every list of this archetype/})
      .click();
    await expect(page).toHaveURL('/mtg/archetype/modern/Burn');
  });

  test('opens a deck list grouped by type, from what its own file says of each card', async ({
    page,
  }) => {
    await page.goto('/mtg/deck/list-1');
    for (const heading of ['Creatures 4', 'Instants 4', 'Lands 20']) {
      await expect(
        page.getByRole('heading', {level: 3, name: heading}),
      ).toBeVisible();
    }
  });

  test('of an archetype no list was played under is not found', async ({
    page,
  }) => {
    const response = await page.goto('/mtg/archetype/modern/Merfolk?days=0');
    expect(response?.status()).toBe(404);
  });
});
