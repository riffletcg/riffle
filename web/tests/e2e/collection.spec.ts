import {readFileSync} from 'node:fs';
import type {Page} from '@playwright/test';
import {startService} from './service.ts';
import {makeKeys, signIn, unlockWith} from './stand-in-accounts.ts';
import {syncBodies} from './stand-in-sync.ts';
import {servers} from '../../playwright.config.ts';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker,
// and each test goes on from what the one before it saved.
test.describe.configure({mode: 'serial'});

let service: Awaited<ReturnType<typeof startService>>;
let words: string;
let exported: string;
let importerWords: string;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

const lots = (page: Page) =>
  page.getByRole('region', {name: /lots?$/}).getByRole('row');

/** Imports the collection file the page shows as it would be imported. */
const importShown = (page: Page) =>
  page.getByRole('button', {name: /^Import it, adding/}).click();

test('a signed-out price check is valued in the tab, downloads, and warns before it is lost', async ({
  page,
}) => {
  await openRunning(page, '/collection');
  await expect(page.getByRole('main')).toContainText(
    'A collection is kept with an account. Sign in to see yours.',
  );
  await page
    .getByLabel('Cards, one line each')
    .fill('2 Sol Ring (C21) 263\n1 Goblin Guide');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(page.getByRole('main')).toContainText(
    'Line 1, “2 Sol Ring (C21) 263”: Sol Ring C21 263.',
  );
  await expect(lots(page)).toHaveCount(3);
  // Two copies at the lowest price in any condition; Goblin Guide has none.
  const value = page.getByRole('definition').filter({hasText: '$1.80'});
  await expect(value).toBeVisible();
  await expect(page.getByRole('main')).toContainText(
    'One lot has no price, so its value is unknown.',
  );
  await expect(
    lots(page).filter({hasText: 'Goblin Guide'}).getByRole('cell').nth(3),
  ).toHaveText('Unknown');
  await expect(page.getByRole('main')).toContainText(
    'A lot is valued at the lowest price a vendor in its market sells its printing for',
  );
  // The header stays at the top of the window, over whatever was scrolled beneath it.
  await page.evaluate(() => scrollTo(0, 0));
  await expectNoViolation(page);

  const warned = page.waitForEvent('dialog');
  await page.close({runBeforeUnload: true});
  const dialog = await warned;
  expect(dialog.type()).toBe('beforeunload');
  await dialog.accept();
});

test('a downloaded price check leaves without a warning', async ({
  page,
}, info) => {
  await openRunning(page, '/collection');
  await page.getByLabel('Cards, one line each').fill('1 Lightning Bolt');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(lots(page)).toHaveCount(2);
  const download = page.waitForEvent('download');
  await page.getByRole('button', {name: 'Download collection.csv'}).click();
  const file = info.outputPath('price-check.csv');
  await (await download).saveAs(file);
  expect(readFileSync(file, 'utf8')).toMatch(
    /\n[0-9a-f-]{36},mtg,,Lightning Bolt,STA,,42,,,2015,borderless,yes,normal,en,,1,/,
  );
  let warned = false;
  page.on('dialog', () => (warned = true));
  await page.close({runBeforeUnload: true});
  expect(warned).toBe(false);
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
  // The lot and the ledger transaction that books its copy wait as two rows,
  // and the person made one change.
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
  expect(exported.split('\n')[0]).toBe(
    'lot_id,game,card_id,name,set_code,edition,collector_number,art_variation,pitch,frame,border,promo,finish,language,condition,quantity,first_saved,last_changed',
  );
  expect(exported).toContain(
    ',mtg,,Sol Ring,C21,,263,,,2015,black,no,normal,en,,3,',
  );

  // Read back, the file's row is the lot it was written from, so its copies join it.
  await page.getByLabel('Import a file').setInputFiles(file);
  await importShown(page);
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'One row was imported.',
  );
  await expect(lots(page)).toHaveCount(2);
  await expect(lots(page).nth(1)).toContainText('6');
  const imported = page.getByRole('region', {name: 'collection.csv'});
  await expect(imported).toContainText('collection_csv');
  await expect(imported).toContainText('1 matched');
  await expectNoViolation(page);

  await imported.getByRole('button', {name: 'Undo this import'}).click();
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'The import was undone, taking back 3 copies.',
  );
  await expect(lots(page).nth(1)).toContainText('3');
  await expect(imported).toContainText('Undone');
  await expect(
    imported.getByRole('button', {name: 'Undo this import'}),
  ).toHaveCount(0);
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

test('copies move to another printing of their card, as one change with no money', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_mover');
  await openRunning(page, '/collection');
  await makeKeys(page);
  await page.getByLabel('Cards, one line each').fill('2 Sol Ring (C21) 263');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  await expect(lots(page)).toHaveCount(2);
  const moving = page.getByRole('form', {name: 'Change the printing'});
  await expect(moving.getByLabel('The right printing')).toHaveValue(
    'sol-ring-m3c-283',
  );
  await expectNoViolation(page);
  await moving.getByRole('button', {name: 'Change the printing'}).click();
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'One copy of Sol Ring moved to M3C 283.',
  );
  await expect(lots(page)).toHaveCount(3);
  await expect(lots(page).filter({hasText: 'C21 263'})).toContainText('1');
  await expect(lots(page).filter({hasText: 'M3C 283'})).toContainText('1');
  await expect(page.getByText('Every change is saved.')).toBeVisible();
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

/** Counts the calls each page makes to the core's worker, and can make the next batch of changes fail at its end. */
const watchWorker = (page: Page) =>
  page.addInitScript(() => {
    const seen = globalThis as unknown as {asked: string[]; spoil: boolean};
    seen.asked = [];
    seen.spoil = false;
    const send = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (
      this: Worker,
      message: {id: number; name: string; args: unknown[]},
      ...rest: []
    ) {
      seen.asked.push(message.name);
      if (message.name === 'sync_apply_all' && seen.spoil) {
        // The first change again, which opens a lot that is already open.
        const [database, changes] = message.args as [string, unknown[]];
        message = {...message, args: [database, [...changes, changes[0]]]};
      }
      return send.call(this, message, ...rest);
    };
  });

const asked = (page: Page) =>
  page.evaluate(() => (globalThis as unknown as {asked: string[]}).asked);

test('a list file and another app’s export import with a report, and an empty file is refused', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_importer');
  await openRunning(page, '/collection');
  importerWords = await makeKeys(page);
  await page.getByLabel('Import a file').setInputFiles({
    name: 'deck.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('Deck\n4 Lightning Bolt\n1 Not A Card\n'),
  });
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'One row was imported.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Line 2, “4 Lightning Bolt”: Lightning Bolt STA 42, borderless, promo.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Line 3, “1 Not A Card”: not matched.',
  );
  await page.getByLabel('Import a file').setInputFiles({
    name: 'ManaBox.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(
      'Name,Set code,Collector number,Quantity\r\nSol Ring,c21,263,1\r\nSol Ring,,,2\r\n',
    ),
  });
  // The file is shown as it would be imported, and nothing is saved until it is.
  const preview = page.getByRole('region', {name: 'Importing “ManaBox.csv”'});
  await expect(preview).toContainText('manabox');
  await expect(preview).toContainText('1 matched');
  await expect(preview).toContainText('1 unreadable');
  await expect(lots(page)).toHaveCount(2);
  await expectNoViolation(page);
  await importShown(page);
  await expect(page.getByRole('main')).toContainText(
    '“ManaBox.csv”: one row matched a card, adding one copy; one row is left as it was, shown below.',
  );
  await expect(lots(page)).toHaveCount(3);
  const imported = page.getByRole('region', {name: 'ManaBox.csv'});
  await imported.getByText('Show its 2 rows').click();
  const rows = imported.getByRole('row');
  await expect(rows.nth(1)).toContainText('Sol Ring C21 263');
  await expect(rows.nth(1)).toContainText('Matched');
  await expect(rows.nth(2)).toContainText('Could not be read');
  await expect(rows.nth(2)).toContainText(
    'This row has nothing in “Set code”, which it needs, so it was left out.',
  );
  await page.getByLabel('Import a file').setInputFiles({
    name: 'empty.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('\r\n'),
  });
  await expect(page.getByRole('alert')).toHaveText(
    '“empty.csv” is empty, so nothing was imported.',
  );
  await expectNoViolation(page);
});

test('a file that names no currency is read again once the person names one, then imported', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_moxfield');
  await openRunning(page, '/collection');
  await makeKeys(page);
  await page.getByLabel('Import a file').setInputFiles({
    name: 'moxfield.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(
      'Count,Tradelist Count,Name,Edition,Condition,Language,Foil,Tags,Last Modified,Collector Number,Alter,Proxy,Purchase Price\r\n2,0,Sol Ring,c21,Near Mint,English,,,2026-11-01,263,False,False,1.50\r\n',
    ),
  });
  const preview = page.getByRole('region', {name: 'Importing “moxfield.csv”'});
  await expect(preview).toContainText('moxfield');
  await expect(preview).toContainText('does not say their currency');
  const currency = page.getByLabel('Currency of the file’s prices');
  await currency.fill('USD');
  await currency.press('Tab');
  await expect(preview).not.toContainText('does not say their currency');
  await importShown(page);
  await expect(page.getByRole('main')).toContainText(
    '“moxfield.csv”: one row matched a card, adding 2 copies.',
  );
});

test('a 500-row import is one transaction, and one that fails leaves nothing written', async ({
  page,
}) => {
  await watchWorker(page);
  await signIn(page, 'rfl_known_importer-2');
  await openRunning(page, '/collection');
  await unlockWith(page, importerWords);
  await expect(lots(page)).toHaveCount(3);
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  const big = {
    name: 'big.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('1 Sol Ring (C21) 263\n'.repeat(500)),
  };

  await page.evaluate(() => {
    (globalThis as unknown as {spoil: boolean}).spoil = true;
  });
  await page.getByLabel('Import a file').setInputFiles(big);
  await expect(page.getByRole('main')).toContainText(
    'Nothing of this was saved.',
  );
  await page.reload();
  await unlockWith(page, importerWords);
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  await expect(lots(page)).toHaveCount(3);

  await page.getByLabel('Import a file').setInputFiles(big);
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    '500 rows were imported.',
  );
  await expect(lots(page)).toHaveCount(503);
  const calls = await asked(page);
  expect(calls.filter(name => name === 'sync_apply_all')).toHaveLength(1);
  expect(calls).not.toContain('sync_apply');
  await expect(page.getByText('Every change is saved.')).toBeVisible();
});

test('a price entered for copies is kept with the money it moved, and the gains are worked out from it', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_importer-3');
  await openRunning(page, '/collection');
  await unlockWith(page, importerWords);
  await expect(page.getByText('Every change is saved.')).toBeVisible();
  const record = page.getByRole('form', {name: 'Record a purchase or a sale'});
  const announced = page.locator('[aria-live="polite"]');
  await record
    .getByLabel('Lot')
    .selectOption({label: 'Lightning Bolt STA 42, borderless, promo'});
  await record.getByLabel('Copies', {exact: true}).fill('2');
  await record.getByLabel('Paid for them all').fill('10.00');
  await record.getByLabel('Currency').fill('USD');
  await record.getByLabel('Day').fill('2024-01-02');
  await record.getByRole('button', {name: 'Record'}).click();
  await expect(announced).toHaveText('Lightning Bolt: 6 now.');

  await record.getByLabel('I sold copies').check();
  await record.getByLabel('Got for them all').fill('9');
  await record.getByLabel('Day').fill('2026-12-01');
  await record.getByRole('button', {name: 'Record'}).click();
  await expect(announced).toHaveText('Lightning Bolt: 4 now.');
  await expect(page.getByText('Every change is saved.')).toBeVisible();

  // The two copies bought first are the ones sold, held for more than a year.
  const gains = page.getByRole('region', {name: 'Each disposal'});
  await expect(gains.getByRole('row').nth(1)).toContainText(
    /Lightning Bolt STA 42, borderless, promo\s*January 2, 2024\s*December 1, 2026\s*More than a year\s*2\s*\$10\.00\s*\$9\.00\s*-\$1\.00/,
  );
  const totals = page.getByRole('region', {
    name: 'Totals by year, currency, and holding period',
  });
  await expect(totals.getByRole('row').nth(1)).toContainText(
    /2026\s*USD\s*More than a year\s*2\s*\$10\.00\s*\$9\.00\s*-\$1\.00/,
  );
  await expect(page.getByRole('main')).toContainText(
    'Copies are taken from a lot oldest first (first in, first out)',
  );
  await expectNoViolation(page);
});

test('a Flesh and Blood collection downloaded from the site imports again to the same printings, a row that fits two cards is matched to the one chosen, and a matched row’s printing can be changed', async ({
  page,
}, info) => {
  await signIn(page, 'rfl_known_fabber');
  await openRunning(page, '/collection');
  await makeKeys(page);
  await page.getByLabel('Game').selectOption({label: 'Flesh and Blood'});
  await page
    .getByLabel('Cards, one line each')
    .fill('1 Bravo, Showstopper (WTR) WTR001\n2 Crippling Crush (WTR) WTR043');
  await page.getByRole('button', {name: 'Add these cards'}).click();
  // One card id printed in two editions waits for a choice; the other is one printing.
  await expect(page.getByRole('main')).toContainText(
    'Line 1, “1 Bravo, Showstopper (WTR) WTR001”: it fits more than one printing.',
  );
  await expect(page.getByRole('main')).toContainText(
    'Line 2, “2 Crippling Crush (WTR) WTR043”: Crippling Crush WTR WTR043, Alpha, Extended art, pitch 1.',
  );
  await expectNoViolation(page);
  await page
    .getByLabel('Printing for line 1')
    .selectOption({label: 'Bravo, Showstopper WTR WTR001, Unlimited'});
  await page.getByRole('button', {name: 'Add as this printing'}).click();
  await expect(page.getByRole('main')).toContainText(
    'Line 1, “1 Bravo, Showstopper (WTR) WTR001”: Bravo, Showstopper WTR WTR001, Unlimited.',
  );
  await expect(lots(page)).toHaveCount(3);
  await expect(page.getByText('Every change is saved.')).toBeVisible();

  const download = page.waitForEvent('download');
  await page.getByRole('button', {name: 'Download collection.csv'}).click();
  const file = info.outputPath('fab-collection.csv');
  await (await download).saveAs(file);
  const written = readFileSync(file, 'utf8');
  expect(written).toContain(
    ',fab,WTR001,"Bravo, Showstopper",WTR,unlimited,WTR001,,,,,,normal,en,,1,',
  );
  expect(written).toContain(
    ',fab,WTR043,Crippling Crush,WTR,alpha,WTR043,extended_art,1,,,,normal,en,,2,',
  );

  await page.getByLabel('Import a file').setInputFiles(file);
  await importShown(page);
  await expect(page.getByRole('main')).toContainText(
    '“fab-collection.csv”: 2 rows matched cards, adding 3 copies.',
  );
  // Each row matched the printing it was written from, so its copies joined that lot.
  await expect(lots(page)).toHaveCount(3);
  await expect(
    lots(page).filter({hasText: 'Bravo, Showstopper'}),
  ).toContainText('WTR WTR001, Unlimited');
  await expect(
    lots(page).filter({hasText: 'Bravo, Showstopper'}),
  ).toContainText('2');
  await expect(lots(page).filter({hasText: 'Crippling Crush'})).toContainText(
    '4',
  );
  const imported = page.getByRole('region', {name: 'fab-collection.csv'});
  await imported.getByText('Show its 2 rows').click();
  await expect(
    imported.getByRole('row').filter({hasText: 'Bravo, Showstopper'}),
  ).toContainText(/Bravo, Showstopper WTR WTR001, Unlimited\s*1\s*Matched/);
  await expect(
    imported.getByRole('row').filter({hasText: 'Crippling Crush'}),
  ).toContainText(
    /Crippling Crush WTR WTR043, Alpha, Extended art, pitch 1\s*2\s*Matched/,
  );
  await expectNoViolation(page);

  // A row whose name fits two cards waits for a choice of one.
  await page.getByLabel('Import a file').setInputFiles({
    name: 'sink-below.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(
      'Product Line,Product Name,Condition,Total Quantity\r\nFlesh and Blood TCG,Sink Below,Near Mint,2\r\n',
    ),
  });
  await importShown(page);
  const fitting = page.getByRole('region', {name: 'sink-below.csv'});
  await fitting.getByText('Show its row').click();
  await expect(fitting.getByRole('row').nth(1)).toContainText(
    'Fits several cards',
  );
  await expectNoViolation(page);
  await fitting
    .getByLabel('Card for line 2')
    .selectOption({label: 'Sink Below WTR WTR214, Alpha, pitch 3'});
  await fitting.getByRole('button', {name: 'Match to this card'}).click();
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'The card chosen was matched, adding 2 copies.',
  );
  await expect(fitting.getByRole('row').nth(1)).toContainText('Matched');
  await expect(fitting.getByLabel('Card for line 2')).toHaveCount(0);
  await expect(lots(page).filter({hasText: 'Sink Below'})).toContainText('2');

  // A row of an edition the release lacks is matched to its card, whose two
  // printings at its set and number it may be, and its printing can be changed.
  const [header, bravo] = written
    .split('\n')
    .filter(line => line.startsWith('lot_id') || line.includes('WTR001'));
  await page.getByLabel('Import a file').setInputFiles({
    name: 'first-edition.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(
      `${header}\n${bravo.replace('WTR,unlimited,WTR001', 'WTR,first,WTR001')}\n`,
    ),
  });
  await importShown(page);
  const correcting = page.getByRole('region', {name: 'first-edition.csv'});
  await correcting.getByText('Show its row').click();
  await expect(correcting.getByRole('row').nth(1)).toContainText('Matched');
  await expectNoViolation(page);
  await correcting
    .getByLabel('Printing for line 2')
    .selectOption({label: 'Bravo, Showstopper WTR WTR001, Alpha'});
  await correcting.getByRole('button', {name: 'Change the printing'}).click();
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'The row’s copies moved to the printing chosen.',
  );
  await expect(correcting.getByRole('row').nth(1)).toContainText(
    /Bravo, Showstopper WTR WTR001, Alpha\s*1\s*Matched/,
  );
  await expect(lots(page).filter({hasText: 'WTR WTR001, Alpha'})).toContainText(
    '1',
  );
  await expect(
    correcting.getByLabel('Printing for line 2').getByRole('option'),
  ).toHaveText(['Bravo, Showstopper WTR WTR001, Unlimited']);
});
