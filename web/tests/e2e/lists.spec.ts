import {readFile} from 'node:fs/promises';
import type {Page} from '@playwright/test';
import {startService} from './service.ts';
import {makeKeys, signIn, unlockWith} from './stand-in-accounts.ts';
import {syncBodies} from './stand-in-sync.ts';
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

const list = '4 Lightning Bolt\n1 Not A Card\n1 Black Lotus';

test('a list is read, matched, and checked in the browser, and nothing is sent', async ({
  page,
}) => {
  const sent = syncBodies(page);
  await openRunning(page, '/lists');
  await expect(page.getByRole('status').first()).toHaveText('0 cards.');
  await page.getByLabel('Format').selectOption('vintage');
  await page.getByLabel('The list').fill(list);
  await expect(page.getByRole('status').first()).toHaveText(
    'Not legal. 6 cards.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Line 2: Problem: Nothing is named “Not A Card”.',
  );
  await expect(
    page.getByRole('region', {name: 'Cards', exact: true}).getByRole('row'),
  ).toHaveCount(4);
  await expectNoViolation(page);
  expect(sent).toEqual([]);
  expect(await page.evaluate(() => localStorage.length)).toBe(0);
});

test('the keyboard alone changes a count, and a screen reader is told', async ({
  page,
}) => {
  await openRunning(page, '/lists');
  await page.getByLabel('The list').fill(list);
  const add = page.getByRole('button', {name: '+1 Lightning Bolt'});
  await add.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByLabel('The list')).toHaveValue(
    '5 Lightning Bolt\n1 Not A Card\n1 Black Lotus',
  );
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'Lightning Bolt: 5.',
  );
  await page.getByRole('button', {name: 'Remove Not A Card'}).focus();
  await page.keyboard.press('Space');
  await expect(page.getByLabel('The list')).toHaveValue(
    '5 Lightning Bolt\n1 Black Lotus',
  );
});

test('the odds of drawing a group are worked exactly', async ({page}) => {
  await openRunning(page, '/lists');
  await page.getByLabel('The list').fill(list);
  await page.getByLabel('Cards that match this search').fill('t:instant');
  await expect(page.getByRole('main')).toContainText(
    'With 4 matching cards of 6, the chance of at least 1 by turn 1',
  );
});

test('a signed-in list is saved as versions, sent only encrypted, and compared', async ({
  page,
}) => {
  const sent = syncBodies(page);
  await signIn(page, 'rfl_known_lister');
  await openRunning(page, '/lists');
  await makeKeys(page);
  await page.getByLabel('Name').fill('Burn');
  await page.getByLabel('The list').fill('4 Lightning Bolt');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await expect(page.getByRole('heading', {name: 'One version'})).toBeVisible();
  await page.getByLabel('The list').fill('4 Lightning Bolt\n2 Goblin Guide');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await expect(page.getByRole('heading', {name: '2 versions'})).toBeVisible();
  const versions = page.getByLabel('Compare');
  await versions.selectOption({index: 1});
  await page.getByLabel('with').selectOption({index: 0});
  await expect(page.getByRole('main')).toContainText(
    'main, Goblin Guide: 0 to 2',
  );
  await expectNoViolation(page);
  const posted = sent.filter(Boolean).join('\n');
  expect(posted).toContain('"entity":"list_versions"');
  expect(posted).not.toContain('Lightning Bolt');
  expect(posted).not.toContain('Burn');
});

// A first save makes the list and its first version: two rows, and one change.
test('a version saved while Riffle cannot be reached outlasts a reload', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_reloader');
  await openRunning(page, '/lists');
  const words = await makeKeys(page);
  await page.route('**/v1/sync/**', route => route.abort());
  await page.getByLabel('Name').fill('Burn');
  await page.getByLabel('The list').fill('4 Lightning Bolt');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await expect(page.getByText('One change waits to be sent.')).toBeVisible();
  await page.reload();
  await unlockWith(page, words);
  await expect(page.getByText('One change waits to be sent.')).toBeVisible();
  await page.getByRole('button', {name: 'Burn'}).click();
  await expect(page.getByLabel('The list')).toHaveValue('4 Lightning Bolt');
});

/** Downloads the file a button makes, and reads it as text. */
async function downloaded(page: Page, button: string) {
  const file = page.waitForEvent('download');
  await page.getByRole('button', {name: button}).click();
  return readFile((await (await file).path())!, 'latin1');
}

test('a list is written for Arena and Magic Online, and each reads back the same', async ({
  page,
}) => {
  await openRunning(page, '/lists');
  const box = page.getByLabel('The list');
  await box.fill('4 Lightning Bolt\n1 Sol Ring\nSideboard\n2 Goblin Guide');
  const arena = await downloaded(page, 'For Arena');
  expect(arena).toBe(
    'Deck\n4 Lightning Bolt\n1 Sol Ring\n\nSideboard\n2 Goblin Guide',
  );
  const mtgo = await downloaded(page, 'For Magic Online');
  expect(mtgo).toBe('4 Lightning Bolt\n1 Sol Ring\n\n2 Goblin Guide');
  for (const written of [arena, mtgo]) {
    await box.fill(written);
    await expect(
      page.getByRole('region', {name: 'Cards', exact: true}).getByRole('row'),
    ).toHaveCount(4);
    await expect(page.getByRole('status').first()).toHaveText('7 cards.');
  }
  expect(await downloaded(page, 'Registration sheet (PDF)')).toMatch(
    /^%PDF-1\.4\n[\s\S]*\(Goblin Guide\) Tj[\s\S]*%%EOF\n$/,
  );
  expect(await downloaded(page, 'Playtest slips (PDF)')).toContain(
    '(Playtest card. Not for sale.) Tj',
  );
});

test('signed out, every card is to buy, priced at the cheapest copy with its vendor named', async ({
  page,
}) => {
  await openRunning(page, '/lists');
  await page.getByLabel('The list').fill('4 Lightning Bolt\n1 Sol Ring');
  const main = page.getByRole('main');
  await expect(main).toContainText(
    'Every card is counted as one to buy. Sign in and unlock to compare the list with your collection.',
  );
  await expect(main).toContainText(
    '5 cards are lacking. Buying the cheapest copy of each costs $8.90. Buying all of them from TCGplayer costs $8.90.',
  );
  const lines = page.getByRole('region', {name: 'What it lacks'});
  await expect(lines.getByRole('row', {name: /Sol Ring/})).toHaveText(
    /Sol Ring\s*0\s*1\s*\$0\.90\s*TCGplayer/,
  );
  await page.getByLabel('Currency').selectOption('EUR');
  await expect(main).toContainText('One line has no price in this currency.');
  await expectNoViolation(page);
});

/** The requests for the core's WebAssembly the page and its worker make from now on. */
function coreDownloads(page: Page) {
  const seen: string[] = [];
  page.context().on('request', each => {
    if (/riffle_core_bg.*\.wasm$/.test(each.url())) {
      seen.push(each.url());
    }
  });
  return seen;
}

test('signed in, the copies the collection holds are not counted as lacking, and each page downloads the core once', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_finisher');
  const downloads = coreDownloads(page);
  await openRunning(page, '/collection');
  const words = await makeKeys(page);
  await page
    .getByLabel('Cards, one line each')
    .fill('2 Lightning Bolt (STA) 42');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'One lot was added.',
  );
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  // Keys, the local database, and the card search share the one worker's core.
  expect(downloads).toHaveLength(1);
  downloads.length = 0;
  await openRunning(page, '/lists');
  await unlockWith(page, words);
  await page.getByLabel('The list').fill('4 Lightning Bolt\n1 Sol Ring');
  await expect(page.getByRole('main')).toContainText(
    '3 cards are lacking. Buying the cheapest copy of each costs $4.90.',
  );
  await expect(
    page
      .getByRole('region', {name: 'What it lacks'})
      .getByRole('row', {name: /Lightning Bolt/}),
  ).toHaveText(/Lightning Bolt\s*2\s*2\s*\$2\.00\s*TCGplayer/);
  await page.getByLabel('Name').fill('Burn');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await expect(page.getByRole('button', {name: 'Burn'})).toBeVisible();
  await expect(page.getByText('3 cards to buy')).toBeVisible();
  expect(downloads).toHaveLength(1);
});

test('who can read a saved list is kept with it, sent only encrypted', async ({
  page,
}) => {
  const sent = syncBodies(page);
  await signIn(page, 'rfl_known_sharer');
  await openRunning(page, '/lists');
  await makeKeys(page);
  await page.getByLabel('Name').fill('Burn');
  await page.getByLabel('The list').fill('4 Lightning Bolt');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await page.getByLabel('Who can read it').selectOption('link');
  await page.getByRole('button', {name: 'Change who can read it'}).click();
  await expect(
    page.getByText('Who can read the list was changed.'),
  ).toBeVisible();
  await expect(page.getByRole('button', {name: 'Make a link'})).toBeVisible();
  await expectNoViolation(page);
  const posted = sent.filter(Boolean).join('\n');
  expect(posted).toContain('"entity":"lists"');
  expect(posted).not.toContain('Burn');
});

test('a list its owner made readable gets a link that opens it signed out, until every link stops', async ({
  page,
  browser,
}) => {
  await signIn(page, 'rfl_known_linkmaker');
  const readable = page
    .locator('form')
    .filter({hasText: 'Share lists by link'});
  await readable.getByRole('button', {name: 'Turn on'}).click();
  await expect(readable.getByRole('heading')).toContainText('On');
  await openRunning(page, '/lists');
  await makeKeys(page);
  await page.getByLabel('Name').fill('Linked Burn');
  await page.getByLabel('The list').fill('4 Lightning Bolt');
  await page.getByRole('button', {name: 'Save a new version'}).click();
  await page.getByLabel('Who can read it').selectOption('link');
  await page.getByRole('button', {name: 'Change who can read it'}).click();
  await expect(
    page.getByText('Who can read the list was changed.'),
  ).toBeVisible();
  await page.getByRole('button', {name: 'Make a link'}).click();
  const link = await page.getByLabel('The link').inputValue();
  await expectNoViolation(page);

  const reader = await browser.newPage({javaScriptEnabled: false});
  await reader.goto(link);
  await expect(
    reader.getByRole('heading', {level: 1, name: 'Linked Burn'}),
  ).toBeVisible();
  await expect(reader.getByRole('main')).toContainText('4 Lightning Bolt');

  await page.getByRole('button', {name: 'Stop every link'}).click();
  await expect(page.getByRole('main')).toContainText(
    'Every link to the list stopped working.',
  );
  await reader.reload();
  await expect(reader.getByRole('main')).toContainText(
    'This link opens no list',
  );
  await reader.context().close();
});
