import {servers} from '../../playwright.config.ts';
import {startService} from './service.ts';
import {signIn} from './stand-in-accounts.ts';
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

const burn = {
  kind: 'list',
  list: {
    space_id: '0191e7a0-0000-7000-8000-000000000001',
    list_id: 'burn',
    name: 'Burn',
    game: 'mtg',
    visibility: 'private',
    group_id: null,
    updated_at: '2026-12-02T10:00:00Z',
    version: {
      version_id: 'burn-1',
      text: '4 Lightning Bolt\n16 Mountain\n\nSideboard\n2 Pyroblast',
      saved_at: '2026-12-02T10:00:00Z',
      entries: [
        {
          line: 1,
          count: 4,
          name: 'Lightning Bolt',
          section: 'main',
          item_id: 'lightning-bolt',
        },
        {
          line: 2,
          count: 16,
          name: 'Mountain',
          section: 'main',
          item_id: 'mountain',
        },
        {
          line: 5,
          count: 2,
          name: 'Pyroblast',
          section: 'sideboard',
          item_id: null,
        },
      ],
    },
  },
};

const draft = {
  kind: 'draft',
  draft: {
    seat: 2,
    round: 1,
    pick: 3,
    pack: ['lightning-bolt', 'sol-ring'],
    pool: ['mountain', 'llanowar-elves'],
    done: false,
  },
};

const overlay = (token: string) => `/overlays/live/${token}`;

test('a list overlay shows the list’s lines by section, alone on the page, for whoever holds its token', async ({
  browser,
}) => {
  const owner = await browser.newPage();
  await signIn(owner, 'rfl_known_streamer');
  const token = service.addOverlay('streamer', burn);
  // A broadcast tool holds no session.
  const context = await browser.newContext({baseURL: servers.released});
  const page = await context.newPage();
  const response = await page.goto(overlay(token));
  // The token is the overlay's only lock, so no cache keeps the page.
  expect(response?.headers()['cache-control']).toBe('no-store');
  await expect(page.getByRole('heading', {level: 1})).toHaveText('Burn');
  await expect(page.getByRole('main')).toContainText(
    /A Magic: The Gathering list, last changed on \w+ \d+, \d{4}\./,
  );
  await expect(page.getByRole('heading', {level: 2})).toHaveText([
    'main',
    'sideboard',
  ]);
  await expect(page.getByRole('listitem')).toHaveText([
    '4 Lightning Bolt',
    '16 Mountain',
    '2 Pyroblast',
  ]);
  await expect(page.getByRole('banner')).toHaveCount(0);
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
    'content',
    'noindex',
  );
  await expectNoViolation(page);
  await context.close();
  await owner.close();
});

test('a draft overlay shows the seat’s pack and what it took, by the cards’ names', async ({
  browser,
  page,
}) => {
  const owner = await browser.newPage();
  await signIn(owner, 'rfl_known_drafter');
  await page.goto(overlay(service.addOverlay('drafter', draft)));
  await expect(page.getByRole('heading', {level: 1})).toHaveText(
    'Draft: round 1, pick 3',
  );
  await expect(page.getByRole('heading', {level: 2})).toHaveText([
    'In the pack: 2 cards',
    'Taken: 2 cards',
  ]);
  await expect(page.getByRole('listitem')).toHaveText([
    'Lightning Bolt',
    'Sol Ring',
    'Mountain',
    'Llanowar Elves',
  ]);
  await expectNoViolation(page);
  await owner.close();
});

test('an overlay that is off, or shows a list moderation holds, shows nothing', async ({
  browser,
  page,
}) => {
  const owner = await browser.newPage();
  await signIn(owner, 'rfl_known_quiet');
  const off = 'This overlay is off, or its address is no longer in use.';
  for (const shown of [
    service.addOverlay('quiet', burn, {enabled: false}),
    service.addOverlay('quiet', burn, {held: true}),
    'rfo_never_made',
  ]) {
    await page.goto(overlay(shown));
    await expect(page.getByRole('main')).toContainText(off);
    await expect(page.getByRole('main')).not.toContainText('Lightning Bolt');
  }
  await owner.close();
});

test('the overlay is read again as often as the service allows, with JavaScript on or off', async ({
  browser,
  page,
}) => {
  const owner = await browser.newPage();
  await signIn(owner, 'rfl_known_refresher');
  const token = service.addOverlay('refresher', burn);
  const reads = () =>
    service.seen.filter(request => request.path.includes(token)).length;
  await page.goto(overlay(token));
  const before = reads();
  // The stand-in allows 120 reads a minute, so the page reads again within a second or two.
  await expect.poll(reads, {timeout: 5000}).toBeGreaterThan(before + 1);

  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: false,
  });
  const still = await context.newPage();
  await still.goto(overlay(token));
  // With scripts off, the browser reads what the noscript element holds as markup.
  await expect(still.locator('meta[http-equiv="refresh"]')).toHaveAttribute(
    'content',
    /^[12]$/,
  );
  await context.close();
  await owner.close();
});

test('the account turns its overlays off and on, and deletes one, so its address stops working', async ({
  browser,
}) => {
  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: false,
  });
  const page = await context.newPage();
  await signIn(page, 'rfl_known_switcher', false);
  const token = service.addOverlay('switcher', burn);
  const viewer = await browser.newPage({baseURL: servers.released});
  const shows = async (text: string) => {
    await viewer.goto(overlay(token));
    await expect(viewer.getByRole('main')).toContainText(text);
  };

  await page.goto('/account');
  const item = page.locator('.overlays li');
  await expect(item).toContainText('switcher-channel');
  await expect(item).toContainText(/Shows a list\. On\. Made on/);
  await shows('4 Lightning Bolt');

  await item.getByRole('button', {name: 'Turn off'}).click();
  await expect(item).toContainText('Shows a list. Off.');
  await shows('This overlay is off');

  await item.getByRole('button', {name: 'Turn on'}).click();
  await expect(item).toContainText('Shows a list. On.');
  await shows('4 Lightning Bolt');

  await item.getByRole('button', {name: 'Delete'}).click();
  await expect(page.getByRole('main')).toContainText(
    'This account has no stream overlay.',
  );
  await shows('This overlay is off');
  await viewer.close();
  await context.close();
});
