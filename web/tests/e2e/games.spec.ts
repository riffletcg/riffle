import {readdirSync, readFileSync} from 'node:fs';
import {servers} from '../../playwright.config.ts';
import {unitGame, units} from '../fixtures/units.ts';
import {expect, expectNoViolation, test} from './site.ts';

// The game's name and its publisher's, which no file of a build that leaves
// the game out may hold.
const naming = /star wars:? legion|atomic mass/i;

const unit = units[0];

/** Every address the game's pages would answer at, and its sitemaps'. */
const addresses = [
  `/${unitGame.code}/units`,
  `/${unitGame.code}/unit/${unit.item_id}`,
  `/${unitGame.code}/search`,
  `/${unitGame.code}/sets`,
  `/${unitGame.code}/card/${unit.item_id}`,
  `/sitemaps/${unitGame.code}/units/1.xml`,
  `/sitemaps/${unitGame.code}/cards/1.xml`,
];

test.describe('a game whose pages wait for its publisher, left out of the build', () => {
  test('answers 404 at every address, though the bucket holds its data', async ({
    request,
  }) => {
    for (const address of addresses) {
      expect((await request.get(address)).status(), address).toBe(404);
    }
  });

  test('is named and linked nowhere', async ({page, request}) => {
    for (const path of ['/', '/cards']) {
      await page.goto(path);
      await expect(page.locator('body')).not.toContainText(naming);
      await expect(page.locator(`a[href*="/${unitGame.code}/"]`)).toHaveCount(
        0,
      );
    }
    const index = await (await request.get('/sitemap.xml')).text();
    expect(index).not.toContain(`/${unitGame.code}/`);
  });

  test('is named by no built file', () => {
    // The build the browser tests are served, which leaves the game out.
    const built = '.svelte-kit/cloudflare';
    const named = readdirSync(built, {recursive: true, withFileTypes: true})
      .filter(entry => entry.isFile())
      .map(entry => `${entry.parentPath}/${entry.name}`)
      .filter(file => naming.test(readFileSync(file, 'latin1')));
    expect(named).toEqual([]);
  });
});

test.describe('a game built from units, in a build that shows it', () => {
  test.use({baseURL: servers.legion});

  test('is listed with the card games, by the name its release gives', async ({
    page,
  }) => {
    await page.goto('/cards');
    const panel = page
      .locator('section')
      .filter({has: page.getByRole('heading', {name: unitGame.name})});
    await panel.getByRole('link', {name: /units/i}).click();
    await expect(page).toHaveURL(`/${unitGame.code}/units`);
    await expect(page.getByRole('heading', {level: 1})).toHaveText(
      `${unitGame.name} units`,
    );
    await expect(page.getByRole('row', {name: /Test Commander/})).toContainText(
      'commander',
    );
    await expect(page.getByText(unitGame.notice)).toBeVisible();
    await expectNoViolation(page);
  });

  test('shows a unit’s points, rank, and upgrades with its notice', async ({
    page,
  }) => {
    await page.goto(`/${unitGame.code}/units`);
    await page.getByRole('link', {name: unit.name}).click();
    await expect(page.getByRole('heading', {level: 1})).toHaveText(unit.name);
    // The points under the edition in force, and under the one before.
    await expect(page.locator('.stats')).toContainText('46');
    await expect(page.locator('.stats')).toContainText(unit.role);
    const points = page.getByRole('table');
    await expect(points.getByRole('row', {name: /June 2026/})).toContainText(
      '46',
    );
    await expect(points.getByRole('row', {name: /January 2026/})).toContainText(
      '44',
    );
    await expect(
      page.getByRole('heading', {name: 'heavy weapon, 1 slot'}),
    ).toBeVisible();
    await expect(
      page.getByRole('heading', {name: 'gear, 2 slots'}),
    ).toBeVisible();
    await expect(
      page.getByRole('listitem').filter({hasText: 'Test Rifle'}),
    ).toContainText('20 points');
    await expect(page.getByText(unitGame.notice)).toBeVisible();
    await expectNoViolation(page);
  });

  test('is in the sitemaps, and has no card pages', async ({request}) => {
    const index = await (await request.get('/sitemap.xml')).text();
    expect(index).toContain(`/sitemaps/${unitGame.code}/units/1.xml`);
    expect(index).not.toContain(`/sitemaps/${unitGame.code}/cards/`);
    const sitemap = await request.get(`/sitemaps/${unitGame.code}/units/1.xml`);
    expect(await sitemap.text()).toContain(
      `/${unitGame.code}/unit/${unit.item_id}`,
    );
    for (const address of [
      `/${unitGame.code}/search`,
      `/${unitGame.code}/card/${unit.item_id}`,
    ]) {
      expect((await request.get(address)).status(), address).toBe(404);
    }
  });
});
