import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import type {Page} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {versions} from '../fixtures/release.ts';
import {expect, expectNoViolation, openRunning, pages, test} from './site.ts';

const path = '/lists/playtest';
const burn = '4 Lightning Bolt\n4 Llanowar Elves\n16 Mountain\n16 Forest';
const tested = '4 Lightning Bolt\n16 Mountain';
// The opponent's deck holds a card that is in neither of the person's lists.
const islands = '40 Island';
const fab = [
  'Hero: Bravo, Showstopper',
  'Weapons: Anothos',
  '',
  '6 Crippling Crush (red)',
  '6 Enlightened Strike (red)',
  '6 Snatch (red)',
  '6 Leg Tap (red)',
  '6 Sink Below (red)',
  '6 Sink Below (blue)',
].join('\n');

/**
 * Opens the playtest page and writes the lists, which starts the engine, and
 * waits until the engine has said what it can play.
 */
async function openWith(
  page: Page,
  list: string,
  opponent = '',
  game = 'Magic: The Gathering',
) {
  await openRunning(page, path);
  await page.getByLabel('Game', {exact: true}).selectOption({label: game});
  await page.getByLabel('Your list', {exact: true}).fill(list);
  await page.getByLabel('Your opponent’s list', {exact: true}).fill(opponent);
  await expect(page.getByText(/^Engine \d/)).toBeVisible();
  await expect(
    page.getByRole('heading', {name: 'Your list: what the engine can play'}),
  ).toBeVisible();
  await expect(
    page.getByRole('region', {name: 'Your list: what the engine can play'}),
  ).toContainText(
    list
      .split('\n')[0]
      .replace(/^(\d+|\w+:) /, '')
      .replace(/ \(\w+\)$/, ''),
  );
}

/** The text of the game's part of the page, from the first thing it says. */
const game = (page: Page) => page.locator('.decision');

/** Starts a game against the opponent's list played at random, from a fixed seed. */
async function startGame(page: Page) {
  await openWith(page, tested, islands);
  await page
    .getByLabel('Play against')
    .selectOption({label: 'Your opponent’s list, choosing at random'});
  await page.getByLabel('Seed for the game').fill('9');
  const start = page.getByRole('button', {name: 'Start a game'});
  await start.focus();
  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('heading', {name: 'Keep this hand, or take a mulligan?'}),
  ).toBeVisible();
}

/** Makes the next decision by keyboard: the option that reads as given, or else the first. */
async function decide(page: Page, name?: RegExp) {
  const options = game(page).getByRole('button');
  const wanted = name ? options.filter({hasText: name}) : options;
  const option = (await wanted.count()) ? wanted.first() : options.first();
  await option.focus();
  await page.keyboard.press('Enter');
  await expect(game(page).getByRole('heading')).toBeFocused();
}

test('the page says it is no client for a publisher’s game, and what it needs with JavaScript off', async ({
  browser,
}) => {
  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: false,
  });
  const page = await context.newPage();
  await page.goto(path);
  await expect(page.getByRole('main')).toContainText(
    'It is not a way to play Magic: The Gathering in place of Wizards of the Coast’s own games',
  );
  // Playwright's text matching passes over a noscript element, so its words are read directly.
  const said = page.locator('noscript p');
  await expect(said).toBeVisible();
  expect(await said.textContent()).toContain(
    'The rules engine runs in your browser, so playtesting needs JavaScript.',
  );
  await expect(page.getByText('Loading the cards and the engine…')).toHaveCount(
    0,
  );
  await context.close();
});

test('coverage is shown before anything runs, naming each card the engine cannot play and why', async ({
  page,
}) => {
  await openWith(page, `${burn}\n4 Goblin Guide\n1 Not A Card`);
  const rows = page
    .getByRole('region', {name: 'Your list: what the engine can play'})
    .getByRole('row');
  await expect(rows).toHaveText([
    /Count\s*Card\s*Section\s*What the engine can do/,
    /4\s*Lightning Bolt\s*main\s*Plays it: tested/,
    /4\s*Llanowar Elves\s*main\s*Plays it: runs, not tested/,
    /16\s*Mountain\s*main\s*Plays it: tested/,
    /16\s*Forest\s*main\s*Plays it: tested/,
    /4\s*Goblin Guide\s*main\s*Cannot play it: no behaviour for this card yet/,
    /1\s*Not A Card\s*main\s*Cannot play it: no card of this name in the catalog/,
  ]);
  await expect(page.getByRole('main')).toContainText(
    'The engine cannot play 2 cards in this list, so it plays no game with it.',
  );
  await expect(
    page.getByRole('button', {name: 'Run the experiment'}),
  ).toBeDisabled();
  await expect(page.getByRole('button', {name: 'Start a game'})).toBeDisabled();
  await expect(page.getByRole('heading', {name: 'Results'})).toHaveCount(0);
  await expectNoViolation(page);
});

test('a behaviour that cannot be read is refused in words, and nothing runs', async ({
  page,
}) => {
  await page.route('**/data/behaviours/*/behaviours/*.json', route =>
    route.fulfill({status: 500}),
  );
  await openRunning(page, path);
  await page.getByLabel('Your list', {exact: true}).fill(tested);
  await expect(
    page.getByRole('status').filter({hasText: 'Riffle could not read'}),
  ).toHaveText(
    'Riffle could not read the catalog or the engine’s behaviours as they were published, so the engine cannot play here now. Try again later.',
  );
  await expect(
    page.getByRole('button', {name: 'Run the experiment'}),
  ).toBeDisabled();
  await expect(page.getByRole('button', {name: 'Start a game'})).toBeDisabled();
});

test('a list the engine would refuse whatever its cards says why, without interrupting the typing', async ({
  page,
}) => {
  await openWith(
    page,
    fab.split('\n').slice(2).join('\n'),
    '',
    'Flesh and Blood',
  );
  await expect(
    page.getByRole('region', {name: 'Your list: what the engine can play'}),
  ).toBeVisible();
  await expect(page.getByRole('main')).toContainText(
    'A Flesh and Blood list needs exactly one hero, and this one has none.',
  );
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(
    page.getByRole('button', {name: 'Run the experiment'}),
  ).toHaveAccessibleDescription(
    'The engine needs to be able to play every card of each list it uses.',
  );
});

test('an experiment with a card below tested waits for the person’s say-so', async ({
  page,
}) => {
  await openWith(page, burn);
  const run = page.getByRole('button', {name: 'Run the experiment'});
  await expect(run).toBeDisabled();
  await expect(run).toHaveAccessibleDescription(
    'Some cards are not tested. Tick the box above to run with them.',
  );
  await page
    .getByLabel('Use cards that are not tested, and say so in the results')
    .check();
  await expect(run).toBeEnabled();
});

test('a goldfish experiment runs in a dedicated worker while the page stays responsive', async ({
  page,
}) => {
  const workers: string[] = [];
  page.on('worker', worker => workers.push(worker.url()));
  await openWith(page, burn);
  await page.getByLabel('Games', {exact: true}).fill('4000');
  await page.getByLabel('Seed', {exact: true}).fill('20261202');
  await page
    .getByLabel('Use cards that are not tested, and say so in the results')
    .check();
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  await expect(
    page.getByText('Running 4,000 games in the background…'),
  ).toBeVisible();
  // While the engine works, the page answers at once and takes typing.
  let slowest = 0;
  while (await page.getByRole('button', {name: 'Stop'}).isVisible()) {
    const asked = Date.now();
    await page.evaluate(() => performance.now());
    slowest = Math.max(slowest, Date.now() - asked);
  }
  expect(slowest).toBeLessThan(250);
  expect(workers.filter(url => url.includes('engine.worker'))).toHaveLength(2);
  await expect(page.getByRole('main')).toContainText(
    '4,000 games were played. The 3 estimates with an exact value agree with them, as far as chance allows.',
  );
  await expect(page.getByRole('main')).toContainText(
    'One card used was not tested: Llanowar Elves.',
  );
});

test('each estimate is shown with its interval, as a chart in one colour and as a table of the same numbers', async ({
  page,
}) => {
  await openWith(page, burn);
  await page.getByLabel('Games', {exact: true}).fill('500');
  await page.getByLabel('Seed', {exact: true}).fill('7');
  await page
    .getByLabel('Use cards that are not tested, and say so in the results')
    .check();
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  const figures = page.getByRole('figure');
  await expect(figures).toHaveCount(4);
  await expect(figures.first()).toContainText(
    'Share of games in which 20 damage had been dealt, by each turn',
  );
  for (const figure of await figures.all()) {
    const chart = figure.getByRole('img');
    await expect(chart).toHaveAccessibleName(/.+/);
    await expect(chart).toHaveAccessibleDescription(/95%/);
    const bars = await figure.locator('rect.bar').count();
    const rows = figure.getByRole('row');
    await expect(rows).toHaveCount(
      (await figure.locator('tbody tr').count()) + 1,
    );
    expect(bars).toBeLessThanOrEqual((await rows.count()) - 1);
    await expect(
      figure.getByRole('columnheader', {name: '95% interval'}),
    ).toBeVisible();
    const fills = await figure
      .locator('rect.bar')
      .evaluateAll(rects => [
        ...new Set(rects.map(rect => getComputedStyle(rect).fill)),
      ]);
    expect(fills).toEqual(['rgb(168, 85, 247)']);
  }
  const kept = figures.filter({hasText: 'Share of hands kept at each look'});
  await expect(
    kept.getByRole('columnheader', {name: 'Exact value'}),
  ).toBeVisible();
  await expectNoViolation(page);
});

test('a run downloads as what it was, naming the catalog and behaviours releases the page read', async ({
  page,
}, info) => {
  await openWith(page, tested);
  await page.getByLabel('Games', {exact: true}).fill('50');
  await page.getByLabel('Seed', {exact: true}).fill('5');
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  const download = page.waitForEvent('download');
  await page
    .getByRole('button', {name: 'Download what this run was (experiment.json)'})
    .click();
  const file = info.outputPath('experiment.json');
  await (await download).saveAs(file);
  const manifest = await (
    await page.request.get(`/data/catalog/${versions.catalog}/manifest.json`)
  ).body();
  const ran = JSON.parse(readFileSync(file, 'utf8'));
  expect(ran.releases.catalog).toEqual({
    dataset: 'catalog',
    version: versions.catalog,
    manifest_sha256: createHash('sha256').update(manifest).digest('hex'),
  });
  expect(ran.releases.behaviours.version).toBe(versions.behaviours);
  expect(ran.definition).toMatchObject({games: 50, seed: 5});
});

test('a matchup experiment shows each list’s share of wins with its interval', async ({
  page,
}) => {
  await openWith(page, tested, '20 Forest\n4 Lightning Bolt\n16 Mountain');
  await page.getByLabel('A matchup: your list against your opponent’s').check();
  await page.getByLabel('Games', {exact: true}).fill('40');
  await page.getByLabel('Seed', {exact: true}).fill('3');
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  const won = page
    .getByRole('figure')
    .filter({hasText: 'Share of games each list won'});
  await expect(won.getByRole('row')).toHaveText([
    /Results\s*Games\s*Share\s*95% interval/,
    /Your list won\s*\d+ of 40\s*[\d.]+%\s*[\d.]+% to [\d.]+%/,
    /Your opponent’s list won\s*\d+ of 40/,
    /Drawn or unfinished\s*\d+ of 40/,
  ]);
  await expect(
    page
      .getByRole('figure')
      .filter({hasText: 'Mean length of a game, in turns'}),
  ).toBeVisible();
  await expectNoViolation(page);
});

test('an experiment can be stopped', async ({page}) => {
  await openWith(page, tested, islands);
  await page.getByLabel('A matchup: your list against your opponent’s').check();
  await page.getByLabel('Who plays Your list').selectOption('search');
  await page.getByLabel('Games', {exact: true}).fill('500');
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  await page.getByRole('button', {name: 'Stop'}).click();
  await expect(page.getByText('The experiment was stopped.')).toBeVisible();
  await expect(
    page.getByRole('button', {name: 'Run the experiment'}),
  ).toBeEnabled();
});

test('a game against the engine is played one decision at a time, by keyboard alone', async ({
  page,
}) => {
  await startGame(page);
  await decide(page, /^Keep this hand$/);
  await expect(game(page).getByRole('heading')).toHaveText(
    'You may act, or pass.',
  );
  await decide(page, /^Play Mountain/);
  await decide(page, /^Cast Lightning Bolt/);
  await expect(game(page).getByRole('heading')).toHaveText(
    'Choose a target for Lightning Bolt.',
  );
  await decide(page, /^Your opponent$/);
  for (let made = 0; made < 3; made++) {
    await decide(page);
  }
  await expect(
    page.getByRole('list', {name: 'Your choices'}).getByRole('listitem'),
  ).toHaveCount(7);
  await expect(page.getByRole('row', {name: /^Your opponent/})).toContainText(
    '17',
  );
});

test('the person sees only what their seat may see', async ({page}) => {
  await startGame(page);
  await expect(
    page.getByRole('list', {name: 'Your hand'}).getByRole('listitem'),
  ).toHaveCount(7);
  await expect(
    page.getByRole('table', {name: 'Players'}).getByRole('columnheader'),
  ).toHaveText(['Player', 'Life', 'Library', 'Hand', 'Graveyard', 'Sideboard']);
  await expect(
    page.getByRole('row', {name: /^Your opponent/}).getByRole('cell'),
  ).toHaveText(['20', /^\d+$/, /^\d+$/, '0', '0']);
  await expect(
    page.getByRole('heading', {name: 'Your opponent’s hand'}),
  ).toHaveCount(0);
  const shown = await page.getByRole('main').innerText();
  expect(shown.split('Play a game')[1]).not.toContain('Island');
});

test('a screen reader hears where the game stands, and each option is a button named by what it does', async ({
  page,
}) => {
  await startGame(page);
  const said = page.locator('[aria-live="polite"]');
  await expect(said).toHaveText('Before the first turn: opening hands.');
  await expect(game(page).getByRole('button')).toHaveText([
    'Keep this hand',
    'Take a mulligan',
  ]);
  await expectNoViolation(page);
  await decide(page, /^Keep this hand$/);
  await expect(said).toHaveText('Turn 1, your turn: first main phase.');
  await expect(
    game(page).getByRole('button', {name: /^Play Mountain \(1 of \d\)$/}),
  ).toBeVisible();
  await expectNoViolation(page);
});

test('the log of choices downloads, and replays to the same game', async ({
  page,
}, info) => {
  await startGame(page);
  await decide(page, /^Keep this hand$/);
  await decide(page, /^Play Mountain/);
  await decide(page, /^Cast Lightning Bolt/);
  await decide(page, /^Your opponent$/);
  const choices = page
    .getByRole('list', {name: 'Your choices'})
    .getByRole('listitem');
  const before = await choices.allInnerTexts();
  const where = await game(page).getByRole('heading').innerText();
  const download = page.waitForEvent('download');
  await page.getByRole('button', {name: 'Download this game'}).click();
  const file = info.outputPath('playtest.json');
  await (await download).saveAs(file);
  const saved = JSON.parse(readFileSync(file, 'utf8'));
  expect(saved).toMatchObject({seed: 9, game: 'mtg'});
  expect(saved.log.length).toBeGreaterThanOrEqual(4);

  await openWith(page, tested, islands);
  await page.getByLabel('Replay a downloaded game').setInputFiles(file);
  await expect(choices).toHaveText(before);
  await expect(game(page).getByRole('heading')).toHaveText(where);
});

test('a file that is not a game is refused', async ({page}) => {
  await openWith(page, tested);
  await page.getByLabel('Replay a downloaded game').setInputFiles({
    name: 'not-a-game.json',
    mimeType: 'application/json',
    buffer: Buffer.from('{"seed": 1}'),
  });
  await expect(page.getByRole('alert')).toHaveText(
    'This file is not a game this page downloaded.',
  );
});

test('the list editor hands its list to the playtest page', async ({page}) => {
  await openRunning(page, '/lists');
  await page.getByLabel('The list').fill(tested);
  await page.getByRole('button', {name: 'Playtest this list'}).click();
  await expect(page).toHaveURL(path);
  await expect(page.getByLabel('Your list', {exact: true})).toHaveValue(tested);
});

/** The addresses of the engine's WebAssembly that a page asked for. */
function engineAsked(page: Page) {
  const asked: string[] = [];
  page.on('request', request => {
    if (/riffle_engine_bindings/.test(request.url())) {
      asked.push(request.url());
    }
  });
  return asked;
}

// One test a page, so each has its own time to settle.
for (const each of pages.filter(each => each !== path)) {
  test(`the engine’s WebAssembly does not load on ${each}`, async ({page}) => {
    const asked = engineAsked(page);
    await page.goto(each, {waitUntil: 'networkidle'});
    expect(asked).toEqual([]);
  });
}

test('the engine’s WebAssembly loads on the playtest page', async ({page}) => {
  const asked = engineAsked(page);
  await openWith(page, tested);
  expect(asked.length).toBeGreaterThan(0);
});

test('a Flesh and Blood game asks the person to pitch, to defend, and to fill the arsenal, by keyboard, and shows what each seat has', async ({
  page,
}) => {
  await openWith(page, fab, fab, 'Flesh and Blood');
  await expect(page.getByRole('main')).toContainText(
    'It is not a way to play Flesh and Blood in place of Legend Story Studios’ own games',
  );
  await expect(
    page.getByText('Flesh and Blood is a trademark of Legend Story Studios.', {
      exact: false,
    }),
  ).toBeVisible();
  await expect(
    page
      .getByRole('region', {name: 'Your list: what the engine can play'})
      .getByRole('row', {name: /Anothos/}),
  ).toHaveText(/1\s*Anothos\s*weapons\s*Plays it: tested/);
  await page
    .getByLabel('Play against')
    .selectOption({label: 'Your opponent’s list, choosing at random'});
  await page.getByLabel('Seed for the game').fill('5');
  await page.getByRole('button', {name: 'Start a game'}).focus();
  await page.keyboard.press('Enter');
  const asked = game(page).getByRole('heading');
  await expect(asked).toHaveText('You may act, or pass.');
  // Life, how many cards each of the seat's zones holds, and the action points.
  await expect(
    page.getByRole('row', {name: /^You\b/}).getByRole('cell'),
  ).toHaveText(['20', /^\d+$/, '4', '0', '0', '0', '0', '1']);
  await expect(page.getByRole('columnheader')).toContainText([
    'Deck',
    'Pitch zone',
    'Arsenal',
    'Action points',
  ]);

  // The last option each time: an attack, a card to pitch, a card for the arsenal.
  const heard = new Set<string>();
  for (let made = 0; made < 40 && heard.size < 3; made++) {
    const question = await asked.innerText();
    if (/pitch|defend|arsenal/.test(question)) {
      heard.add(question.replace(/against .+ with/, 'against an attack with'));
    }
    await game(page).getByRole('button').last().focus();
    await page.keyboard.press('Enter');
    await expect(asked).toBeFocused();
  }
  expect([...heard].sort()).toEqual([
    'Which card do you defend against an attack with?',
    'Which card do you pitch to pay the cost?',
    'Which card do you put into your arsenal?',
  ]);
  await expect(
    page.getByRole('list', {name: 'Your arsenal'}).getByRole('listitem'),
  ).toHaveCount(1);
  await expectNoViolation(page);
});

test('a Flesh and Blood goldfish is played by its own pilot and asks nothing about lands', async ({
  page,
}) => {
  await openWith(page, fab, '', 'Flesh and Blood');
  await expect(page.getByLabel('Lands played')).toHaveCount(0);
  await page.getByLabel('Games', {exact: true}).fill('200');
  await page.getByLabel('Damage dealt').fill('10');
  await page.getByRole('button', {name: 'Run the experiment'}).click();
  await expect(page.getByRole('main')).toContainText('200 games were played.');
  await expect(
    page.getByText(/in which 10 damage had been dealt, by each turn/).first(),
  ).toBeVisible();
});
