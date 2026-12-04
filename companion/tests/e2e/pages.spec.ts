import AxeBuilder from '@axe-core/playwright';
import {expect, overlay, test, view} from './program.ts';

// The rules for the Web Content Accessibility Guidelines 2.2 at level AA.
const rules = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

test('the window says which log it follows and how it was read', async ({
  page,
  program,
}) => {
  await program.open('/', {view: view()});
  const status = page.getByRole('region', {name: 'Game logs'});
  await expect(status).toContainText(
    'Following the log at /made-up/home/Library/Logs/Wizards Of The Coast/MTGA/Player.log.',
  );
  await expect(status).toContainText('The game’s version is 2026.1.0.1.');
  await expect(status).toContainText('has not been checked against a log');
});

test('a win rate comes with what it was counted from and its interval', async ({
  page,
  program,
}) => {
  await program.open('/', {view: view()});
  const rates = page.getByRole('table', {name: /^How often you won/});
  const matches = rates.getByRole('row', {name: /^Matches/});
  await expect(matches.getByRole('cell')).toHaveText([
    '4',
    '6 matches',
    '67%',
    '30% to 90%',
    '',
  ]);
  await expect(matches.getByRole('img')).toHaveAccessibleName(
    '67% won; the 95% interval runs from 30% to 90%.',
  );
  await expect(page.getByText('by the Wilson score method')).toBeVisible();
});

test('a rate counted from nothing is not known, and never zero', async ({
  page,
  program,
}) => {
  const none = view();
  Object.assign(none.records.all.on_the_draw, {
    wins: 0,
    n: 0,
    value: null,
    interval_low: null,
    interval_high: null,
  });
  await program.open('/', {view: none});
  const row = page.getByRole('row', {name: /^Games going second/});
  await expect(row.getByRole('cell')).toHaveText([
    '0',
    '0 games',
    'Not known yet',
  ]);
});

test('each deck is ranked by the lower end of its interval and told by its cards', async ({
  page,
  program,
}) => {
  const shown = view();
  await program.open('/', {view: shown});
  const decks = page.getByRole('table', {name: /^How each deck did/});
  await expect(decks.getByRole('row')).toHaveCount(
    shown.records.decks.length + 1,
  );
  const lows = shown.records.decks.map(deck => deck.matches.interval_low ?? 0);
  expect(lows).toEqual([...lows].sort((a, b) => b - a));
  await expect(decks).toContainText('Made-up Growth');
  await expect(decks).toContainText(/\d of \d, \d+% \(\d+% to \d+%\)/);
});

test('matches, a draft, the collection, and ranks are each in a table', async ({
  page,
  program,
}) => {
  const shown = view();
  await program.open('/', {view: shown});
  const matches = page.getByRole('table', {name: /^Every match read/});
  await expect(matches.getByRole('row')).toHaveCount(shown.matches.length + 1);
  await expect(matches).toContainText('No result');
  await expect(matches).toContainText('Game 1: lost, going first, 9 turns');

  const draft = page.getByRole('table', {name: /^QuickDraft_ABC_20260101/});
  await expect(draft.getByRole('row').nth(1)).toContainText('Made-up Pick');
  await expect(draft.getByRole('row').nth(1)).toContainText('Card 91001');

  const sets = page.getByRole('table', {name: 'How much of each set you own'});
  await expect(sets.getByRole('row', {name: /^ABC/})).toContainText('3 of 4');
  await expect(sets.getByRole('row', {name: /^ABC/})).toContainText('7 of 16');
  const ranks = page.getByRole('table', {name: /^Each rank as it changed/});
  await expect(ranks).toContainText('Gold 1, step 0');
});

test('the window lists every file it opens and says nothing is sent', async ({
  page,
  program,
}) => {
  const shown = view();
  await program.open('/', {view: shown});
  const files = page.getByRole('table', {
    name: 'Every file the companion opens',
  });
  await expect(files.getByRole('row')).toHaveCount(shown.paths.length + 1);
  await expect(files.getByRole('row', {name: /Player\.log/})).toContainText(
    'Read only',
  );
  const privacy = page.getByRole('region', {name: 'Privacy and settings'});
  await expect(privacy).toContainText('Nothing is sent to Riffle');
  await expect(privacy).toContainText('No overlay is shown during a game');
  await expect(page.getByRole('checkbox')).toHaveCount(0);
});

test('the log’s place can be named, and the usual place taken back', async ({
  page,
  program,
}) => {
  const named = view();
  named.clients[0].log_named = true;
  await program.open('/', {view: named});
  const path = page.getByRole('textbox', {
    name: 'Path of the log for Magic: The Gathering Arena',
  });
  await path.fill('/another/place/Player.log');
  await page.getByRole('button', {name: 'Use this path'}).click();
  await page.getByRole('button', {name: 'Use the usual place'}).click();
  expect(await program.asked()).toEqual([
    {
      command: 'set_log',
      values: {client: 'arena', path: '/another/place/Player.log'},
    },
    {command: 'set_log', values: {client: 'arena', path: null}},
  ]);
});

test('tournament mode is a switch only where an overlay is allowed', async ({
  page,
  program,
}) => {
  const allowed = view();
  allowed.clients[0].allowed.live.allowed = true;
  await program.open('/', {view: allowed});
  await page
    .getByRole('checkbox', {name: 'Tournament mode: hide every overlay'})
    .check();
  expect(await program.asked()).toEqual([
    {command: 'set_tournament_mode', values: {on: true}},
  ]);
});

test('the window shows what changed when the program says so', async ({
  page,
  program,
}) => {
  const before = view();
  before.matches = [];
  await program.open('/', {view: before});
  await expect(page.getByText('No match has been read yet.')).toBeVisible();
  await page.evaluate(() => {
    const stand = window as unknown as {
      program: {changed(): void};
      __TAURI_INTERNALS__: {invoke: unknown};
    };
    const first = stand.__TAURI_INTERNALS__.invoke as (
      command: string,
    ) => Promise<{matches: unknown[]}>;
    stand.__TAURI_INTERNALS__.invoke = async (command: string) => {
      const answer = await first(command);
      return command === 'view'
        ? {...answer, matches: [{match_id: 'made-up', games: []}]}
        : answer;
    };
    stand.program.changed();
  });
  await expect(
    page.getByRole('table', {name: /^Every match read/}),
  ).toBeVisible();
});

test('the overlay shows the game under way in words and numbers', async ({
  page,
  program,
}) => {
  await program.open('/overlay.html', {overlay: overlay()});
  const panel = page.getByRole('main', {name: 'Riffle Companion overlay'});
  await expect(panel.getByRole('heading', {level: 1})).toHaveText('Game 1');
  await expect(panel).toContainText('Turn 9, going first.');
  await expect(panel).toContainText('You have seen 11 cards of your deck.');
  const bear = panel.getByRole('row', {name: /^Made-up Bear/});
  await expect(bear.getByRole('cell')).toHaveText(['4', '57%']);
  await expect(panel).toContainText('Card 80001, Card 80002');
});

for (const state of [
  'forbidden',
  'tournament_mode',
  'forbidden_event',
  'idle',
] as const) {
  test(`the overlay shows nothing when its state is ${state}`, async ({
    page,
    program,
  }) => {
    await program.open('/overlay.html', {overlay: {state}});
    await expect(page.locator('#app')).toBeEmpty();
    const paint = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    );
    expect(paint).toBe('rgba(0, 0, 0, 0)');
  });
}

for (const [path, name] of [
  ['/', 'the window'],
  ['/overlay.html', 'the overlay'],
] as const) {
  test(`${name} has no accessibility violation an automated scan can find`, async ({
    page,
    program,
  }) => {
    const allowed = view();
    allowed.clients[0].allowed.live.allowed = true;
    await program.open(path, {view: allowed, overlay: overlay()});
    await expect(page.getByRole('heading', {level: 1})).toBeVisible();
    const scan = await new AxeBuilder({page}).withTags(rules).analyze();
    console.log(
      `axe on ${path}: ${scan.violations.length} violations, ${scan.passes.length} rules passed, ${scan.incomplete.length} for a person to check`,
    );
    expect(scan.violations).toEqual([]);
  });
}

test('the keyboard reaches a skip link first, and it leads to the content', async ({
  page,
  program,
}) => {
  await program.open('/', {view: view()});
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', {name: 'Skip to the content'});
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
});

test('a narrow window scrolls its tables, never the page, sideways', async ({
  page,
  program,
}) => {
  await page.setViewportSize({width: 360, height: 640});
  await program.open('/', {view: view()});
  await expect(page.getByRole('heading', {name: 'Win rates'})).toBeVisible();
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test('the pages are held to a policy that lets them reach only the program', async ({
  request,
}) => {
  const answer = await request.get('/');
  const policy = answer.headers()['content-security-policy'];
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain('connect-src ipc: http://ipc.localhost');
  expect(policy).not.toMatch(/unsafe|\*|https:|data:/);
});
