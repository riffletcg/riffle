import {readFileSync} from 'node:fs';
import type {Page} from '@playwright/test';
import {
  makeKeys,
  signIn,
  startService,
  syncBodies,
  unlockWith,
} from './service.ts';
import {servers} from '../../playwright.config.ts';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker,
// and each test goes on from what the one before it saved.
test.describe.configure({mode: 'serial'});

let service: Awaited<ReturnType<typeof startService>>;
let words: string;
let exported: string;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

const lots = (page: Page) =>
  page.getByRole('region', {name: /lots?$/}).getByRole('row');

test('a signed-out reader is asked to sign in, and nothing is saved', async ({
  page,
}) => {
  await openRunning(page, '/collection');
  await expect(page.getByRole('main')).toContainText(
    'A collection is kept with an account. Sign in to see yours.',
  );
});

test('cards are added on the device, sent only encrypted, and reported line by line', async ({
  page,
}) => {
  const sent = syncBodies(page);
  await signIn(page, 'rfl_known_collector');
  await openRunning(page, '/collection');
  words = await makeKeys(page);
  await page
    .getByLabel('Cards, one line each')
    .fill('2 Sol Ring (C21) 263\n1 Not A Card');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(page.getByRole('main')).toContainText(
    'Line 2, “1 Not A Card”: not matched.',
  );
  await expect(lots(page)).toHaveCount(2);
  await expect(lots(page).nth(1)).toContainText('Sol Ring');
  await expect(lots(page).nth(1)).toContainText('C21 263');
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  await expectNoViolation(page);
  const posted = sent.filter(Boolean).join('\n');
  expect(posted).toContain('"entity":"ledger_transactions"');
  expect(posted).not.toContain('sol-ring');
});

test('a change made offline waits in the browser and is sent once the service can be reached', async ({
  page,
  context,
}) => {
  await signIn(page, 'rfl_stale_collector');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('2');
  await context.setOffline(true);
  await page.getByRole('button', {name: '+1 Sol Ring'}).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toContainText(
    'Riffle cannot be reached. One change is saved in this browser and waits to be sent.',
  );
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'Sol Ring: 3 now.',
  );
  await context.setOffline(false);
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  await expect(lots(page).nth(1)).toContainText('3');
});

test('the collection downloads as collection.csv, and the file imports again', async ({
  page,
}, info) => {
  await signIn(page, 'rfl_known_collector-2');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('3');
  const download = page.waitForEvent('download');
  await page.getByRole('button', {name: 'Download collection.csv'}).click();
  const file = info.outputPath('collection.csv');
  await (await download).saveAs(file);
  exported = readFileSync(file, 'utf8');
  expect(exported.split('\r\n')[0]).toBe(
    'holding_id,product_id,name,set,number,quantity,finish,lang,condition,market,proxy,note,source',
  );
  expect(exported).toContain(',sol-ring-c21-263,Sol Ring,C21,263,3,nonfoil,');

  await page.getByLabel('Import a collection.csv file').setInputFiles(file);
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'One row was imported.',
  );
  await expect(lots(page)).toHaveCount(3);
});

test('a change that waits to be sent outlasts a reload', async ({page}) => {
  await signIn(page, 'rfl_known_collector-3');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('3');
  // Riffle cannot be reached, so the change is only in this browser.
  await page.route('**/v1/sync/**', route => route.abort());
  await page.getByRole('button', {name: '+1 Sol Ring'}).first().click();
  const waiting =
    'Riffle cannot be reached. One change is saved in this browser and waits to be sent.';
  await expect(page.getByRole('status')).toHaveText(waiting);
  await page.reload();
  await unlockWith(page, words);
  await expect(page.getByRole('status')).toHaveText(waiting);
  await expect(lots(page).nth(1)).toContainText('4');
  await page.unroute('**/v1/sync/**');
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  await expect(lots(page).nth(1)).toContainText('4');
});

test('where the browser lends no storage, a change waits in the tab, and leaving warns', async ({
  page,
}) => {
  // Without workers the core runs on the page, where the database stays in memory.
  await page.addInitScript(
    () => delete (globalThis as {Worker?: unknown}).Worker,
  );
  await signIn(page, 'rfl_known_collector-4');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('4');
  await page.route('**/v1/sync/**', route => route.abort());
  await page.getByRole('button', {name: '+1 Sol Ring'}).first().click();
  await expect(page.getByRole('status')).toHaveText(
    'Riffle cannot be reached. One change is saved in this tab and waits to be sent.',
  );
  const warned = page.waitForEvent('dialog');
  await page.close({runBeforeUnload: true});
  const dialog = await warned;
  expect(dialog.type()).toBe('beforeunload');
  await dialog.accept();
});

test('a sync the service refuses says why, and a refused change is undone and explained', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_collector-5');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('4');
  await page.route('**/v1/sync/*/changes', route =>
    route.request().method() === 'POST'
      ? route.fulfill({
          status: 403,
          contentType: 'application/problem+json',
          json: {code: 'request.scope_required', params: {}},
        })
      : route.fallback(),
  );
  await page.getByRole('button', {name: '+1 Sol Ring'}).first().click();
  await expect(page.getByRole('alert')).toHaveText(
    'This was asked with a token that was not made for it.',
  );
  await expect(page.getByRole('status')).toHaveText(
    'One change waits to be sent.',
  );
  await page.unroute('**/v1/sync/*/changes');
  await page.route('**/v1/sync/*/changes', route => {
    if (route.request().method() !== 'POST') {
      return route.fallback();
    }
    const {changes} = route.request().postDataJSON();
    return route.fulfill({
      json: {
        answers: changes.map(({change_id}: {change_id: string}) => ({
          change_id,
          kind: 'refused',
          code: 'sync.not_readable',
        })),
      },
    });
  });
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await expect(page.getByRole('main')).toContainText(
    'Riffle refused a change, so it was undone here.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Riffle keeps this only encrypted, and it arrived unencrypted, so it was not saved.',
  );
  await expect(lots(page).nth(1)).toContainText('4');
  await expectNoViolation(page);
});

test('a change another device makes appears without asking', async ({
  page,
  browser,
}) => {
  await signIn(page, 'rfl_known_collector-6');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('4');
  const other = await browser.newContext({baseURL: servers.released});
  const device = await other.newPage();
  await signIn(device, 'rfl_known_collector-7');
  await openRunning(device, '/collection');
  await unlockWith(device, words);
  await expect(lots(device).nth(1)).toContainText('4');
  await device.getByRole('button', {name: '+1 Sol Ring'}).first().click();
  await expect(lots(device).nth(1)).toContainText('5');
  await expect(lots(page).nth(1)).toContainText('5');
  await other.close();
});

test('a second tab waits for the first to let go of the saved data', async ({
  page,
  context,
}) => {
  await signIn(page, 'rfl_known_collector-9');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('5');
  const second = await context.newPage();
  await openRunning(second, '/collection');
  await unlockWith(second, words);
  await expect(second.getByRole('status')).toHaveText(
    'Your saved data is open in another tab of this browser. This tab opens it once that tab is closed.',
  );
  await expectNoViolation(second);
  await page.close();
  await expect(lots(second).nth(1)).toContainText('5');
  await expect(second.getByText('Every change is saved.')).toBeVisible();
  await second.close();
});

test('an erased account empties the browser', async ({page}) => {
  await signIn(page, 'rfl_known_collector-8');
  await openRunning(page, '/collection');
  await unlockWith(page, words);
  await expect(lots(page).nth(1)).toContainText('5');
  service.erase('collector');
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await expect(page.getByRole('status')).toHaveText(
    'This account was erased, so this browser has emptied its copy of your collection and lists.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Nothing is in your collection yet.',
  );
  await page.reload();
  expect((await stored(page)).join('')).not.toContain('sol-ring');
});

/** Every file the site keeps in this browser's private storage, read as text. */
const stored = (page: Page) =>
  page.evaluate(async () => {
    const texts: string[] = [];
    const read = async (folder: FileSystemDirectoryHandle) => {
      for await (const entry of folder.values()) {
        if (entry.kind === 'file') {
          texts.push(await (await entry.getFile()).text());
        } else {
          await read(entry);
        }
      }
    };
    await read(await navigator.storage.getDirectory());
    return texts;
  });

test('signing out leaves nothing of the person’s in the browser', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_leaver');
  await openRunning(page, '/collection');
  await makeKeys(page);
  await page.getByLabel('Cards, one line each').fill('2 Sol Ring (C21) 263');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(lots(page).nth(1)).toContainText('Sol Ring');
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  await page.reload();
  expect((await stored(page)).join('')).toContain('sol-ring-c21-263');
  await openRunning(page, '/account');
  await page.getByRole('button', {name: 'Sign out'}).click();
  await expect(page.getByRole('button', {name: 'Sign out'})).toHaveCount(0);
  await openRunning(page, '/collection');
  await expect(page.getByRole('main')).toContainText(
    'A collection is kept with an account.',
  );
  expect((await stored(page)).join('')).not.toContain('sol-ring');
});

test('a session the service says has ended leaves nothing in the browser', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_expired');
  await openRunning(page, '/collection');
  await makeKeys(page);
  await page.getByLabel('Cards, one line each').fill('2 Sol Ring (C21) 263');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(lots(page).nth(1)).toContainText('Sol Ring');
  await page.route('**/v1/sync/**', route =>
    route.fulfill({
      status: 401,
      contentType: 'application/problem+json',
      json: {code: 'request.sign_in_required', params: {}},
    }),
  );
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await expect(page.getByRole('alert')).toHaveText(
    'You are signed out. Sign in to do this.',
  );
  await page.reload();
  expect((await stored(page)).join('')).not.toContain('sol-ring');
});
