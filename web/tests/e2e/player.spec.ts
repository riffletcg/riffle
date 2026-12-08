import {startService} from './service.ts';
import {personAt} from './stand-in-accounts.ts';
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

const player = '7c9e6679-7425-40de-944b-e07fc1f90ae7';

test('a player’s page lists their lists under their pseudonym, with their match win rate', async ({
  page,
}) => {
  await page.goto('/mtg/deck/list-1');
  await page.getByRole('link', {name: 'This player’s lists'}).click();
  await expect(page).toHaveURL(`/mtg/player/${player}`);
  await expect(page.getByRole('heading', {level: 1})).toHaveText(
    'A player’s lists',
  );
  await expect(page.getByText(`Their pseudonym: ${player}`)).toBeVisible();
  // Their verified claim shows their handle, linked to their profile.
  await expect(page.getByRole('link', {name: 'FixtureFan'})).toHaveAttribute(
    'href',
    '/people/fixturefan',
  );
  const rows = page.getByRole('region', {name: 'Their lists'}).getByRole('row');
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(1)).toContainText('Fixture Open');
  await expect(rows.nth(2)).toContainText('Fixture Challenge');
  // 7–0–0 and 2–1–0: nine of ten decided matches won.
  await expect(page.getByRole('main')).toContainText('9–1–0');
  await expect(page.getByRole('main')).toContainText('90%');
  await expectNoViolation(page);
});

test('an event’s lists name the players whose handles may be shown', async ({
  page,
}) => {
  await page.goto('/mtg/event/event-fixture-open');
  const rows = page.getByRole('region', {name: 'Standings'}).getByRole('row');
  await expect(rows.first()).toContainText('Player');
  await expect(
    rows.nth(1).getByRole('link', {name: 'FixtureFan'}),
  ).toBeVisible();
  await expect(rows.nth(2)).toContainText('Not shown');
});

test('the metagame’s pages are asked for again by every cache, and never kept for a signed-in reader', async ({
  browser,
  request,
}) => {
  const reader = await personAt(browser, 'metagame_reader');
  for (const path of [
    '/mtg/event/event-fixture-open',
    '/mtg/deck/list-1',
    `/mtg/player/${player}`,
  ]) {
    expect((await request.get(path)).headers()['cache-control']).toBe(
      'no-cache',
    );
    expect((await reader.request.get(path)).headers()['cache-control']).toBe(
      'private, no-store',
    );
  }
  await reader.context().close();
});

test('a pseudonym with no list is not found', async ({page}) => {
  const response = await page.goto('/mtg/player/nobody');
  expect(response?.status()).toBe(404);
});
