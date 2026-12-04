import {
  makeKeys,
  signIn,
  startService,
  syncBodies,
  unlockWith,
} from './service.ts';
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
