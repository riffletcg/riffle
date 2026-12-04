import type {Browser, Page} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {makeKeys, signIn, startService} from './service.ts';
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

// Each run of a test has people, a group, and an event of its own, so the
// tests can be repeated against one stand-in.
let runs = 0;

/** Puts new people in a new group, and returns the group's name, their names, and their ids. */
function newGroup(...names: string[]) {
  const run = ++runs;
  const people = names.map(name => `${name}${run}`);
  return {
    group: `Group ${run}`,
    run,
    people,
    ids: service.addGroup(`Group ${run}`, people),
  };
}

/** A browser of its own for one person, signed in. */
async function personAt(browser: Browser, name: string, scripts = true) {
  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: scripts,
  });
  const page = await context.newPage();
  await signIn(page, `rfl_known_${name}`, scripts);
  return page;
}

/** Holds an event for a group, as its organiser, and returns its address. */
async function hold(page: Page, group: string, name: string) {
  await page.goto('/events');
  await page.getByLabel('For the group').selectOption({label: group});
  await page.getByLabel('Name').fill(name);
  await page.getByLabel('Format').fill('modern');
  await page.getByLabel('Kind').selectOption({label: 'Tournament'});
  await page.getByLabel('Starts (UTC)').fill('2026-12-10T18:00');
  await page.getByRole('button', {name: 'Hold the event'}).click();
  await expect(page.getByRole('status')).toContainText('The event was held.');
  await page.getByRole('link', {name: 'Open its page'}).click();
  await expect(page.getByRole('heading', {level: 1})).toHaveText(name);
  return new URL(page.url()).pathname;
}

test('a signed-out reader is asked to sign in', async ({page}) => {
  await page.goto('/events');
  await expect(page.getByRole('main')).toContainText(
    'You are not signed in. Sign in to see your groups’ events.',
  );
});

test('an event is held, registered for, played round by round, and finished, with JavaScript off', async ({
  browser,
}) => {
  const {group, run, people, ids} = newGroup('org', 'ann', 'bob');
  const [, , bob] = ids;
  // Ann shows her name to anyone; Bob has no profile, so he is named by his id.
  service.setProfile(people[1], {
    handle: `ann${run}`,
    display_name: 'Ann',
    public: true,
  });
  const ann = `Ann (@ann${run})`;
  const org = await personAt(browser, people[0], false);
  const event = await hold(org, group, `Thursday Modern ${run}`);
  await expect(org.getByRole('main')).toContainText(
    'Magic: The Gathering, modern. Tournament, starting December 10, 2026 at 6:00 PM UTC.',
  );

  for (const name of people.slice(1)) {
    const player = await personAt(browser, name, false);
    await player.goto('/events');
    await player.getByRole('link', {name: `Thursday Modern ${run}`}).click();
    await player.getByRole('button', {name: 'Register'}).click();
    await expect(player.getByRole('main')).toContainText('You registered');
    await expect(player.getByRole('button', {name: 'Register'})).toHaveCount(0);
    await player.getByRole('button', {name: 'Withdraw'}).click();
    await expect(player.getByRole('button', {name: 'Withdraw'})).toHaveCount(0);
    await player.getByRole('button', {name: 'Register'}).click();
    await player.context().close();
  }

  await org.goto(event);
  await expect(org.getByRole('main')).toContainText(
    '2 people have registered.',
  );
  await org.getByRole('button', {name: 'Start the event'}).click();
  await expect(org.getByRole('main')).toContainText('Running.');
  await org.getByRole('button', {name: 'Pair the next round'}).click();
  const round = org.getByRole('region', {name: 'Round 1'});
  await expect(round.getByRole('row')).toHaveText([
    /Table\s*First player\s*Second player\s*Result/,
    new RegExp(
      `1\\s*Ann \\(@ann${run}\\)\\s*Member ${bob.slice(0, 8)}\\s*Not recorded yet`,
    ),
  ]);
  const table = org.getByRole('group', {name: /^Table 1:/});
  await table.getByLabel(`Games won by ${ann}`).fill('2');
  await table.getByLabel(`Games won by Member ${bob.slice(0, 8)}`).fill('1');
  await table.getByRole('button', {name: 'Record the result'}).click();
  await expect(round.getByRole('row').nth(1)).toContainText('2–1');
  await expect(
    org.getByRole('region', {name: 'Standings'}).getByRole('row').nth(1),
  ).toHaveText(new RegExp(`1\\s*Ann \\(@ann${run}\\)\\s*3\\s*1\\s*0\\s*0`));
  await org.getByRole('button', {name: 'Finish the event'}).click();
  await expect(org.getByRole('main')).toContainText('Finished.');
  await org.context().close();
});

test('one version of a private list is shared with an event by an explicit choice, and the organiser checks it', async ({
  browser,
}) => {
  const {group, run, people, ids} = newGroup('host', 'player');
  const host = await personAt(browser, people[0]);
  const event = await hold(host, group, `Friday Modern ${run}`);
  await expectNoViolation(host);

  const player = await personAt(browser, people[1]);
  await openRunning(player, event);
  await player.getByRole('button', {name: 'Register'}).click();
  await expect(player.getByRole('main')).toContainText(
    'One person has registered.',
  );
  await expect(player.getByRole('main')).toContainText(
    'No list submitted yet.',
  );
  await expectNoViolation(player);

  await openRunning(player, '/lists');
  await makeKeys(player);
  await player.getByLabel('Name').fill('Burn');
  await player.getByLabel('The list').fill('4 Lightning Bolt');
  await player.getByRole('button', {name: 'Save a new version'}).click();
  await expect(
    player.getByRole('heading', {name: 'One version'}),
  ).toBeVisible();
  const submit = player.getByRole('form', {name: 'Submit to an event'});
  await expect(player.getByRole('main')).toContainText(
    'Submitting sends the text of the version you have open to Riffle, readable and not encrypted, for the organiser of the event you choose. The organiser and you are the only people who can read it.',
  );
  await submit.getByLabel('Event', {exact: true}).selectOption({
    label: `Friday Modern ${run}`,
  });
  // Nothing is shared until the person ticks the box that says what is shared.
  const share = submit.getByLabel(
    /^Share the text of the version saved .* with the event’s organiser$/,
  );
  await submit.getByRole('button', {name: 'Submit this list'}).click();
  expect(
    await share.evaluate(
      box => (box as HTMLInputElement).validity.valueMissing,
    ),
  ).toBe(true);
  await expect(player).toHaveURL(/\/lists$/);
  await share.check();
  await submit.getByRole('button', {name: 'Submit this list'}).click();
  await expect(player.getByRole('heading', {level: 1})).toHaveText(
    `Friday Modern ${run}`,
  );
  await expect(player.getByRole('alert')).toHaveCount(0);
  await expect(player.getByRole('main')).toContainText('Submitted a list');
  await expectNoViolation(player);

  await host.reload();
  const registrations = host.getByRole('list', {name: 'Who registered'});
  await expect(registrations).toContainText('Submitted a list');
  await expect(registrations).toContainText(
    `The list Member ${ids[1].slice(0, 8)} submitted`,
  );
  await expect(registrations.locator('pre')).toHaveText('4 Lightning Bolt');
  await expectNoViolation(host);
  await host.context().close();
  await player.context().close();
});

test('a refusal is worded by its code, and a judge is called by keyboard', async ({
  browser,
}) => {
  const {group, run, people} = newGroup('judged', 'caller');
  const judged = await personAt(browser, people[0]);
  const event = await hold(judged, group, `Saturday Pauper ${run}`);
  await judged.getByRole('button', {name: 'Start the event'}).click();
  await expect(judged.getByRole('alert')).toHaveText(
    'An event starts once, when two or more people have registered.',
  );
  await judged.getByRole('button', {name: 'Register'}).click();

  const caller = await personAt(browser, people[1]);
  await openRunning(caller, event);
  await caller.getByRole('button', {name: 'Register'}).click();
  await judged.reload();
  await judged.getByRole('button', {name: 'Start the event'}).click();
  await judged.getByRole('button', {name: 'Pair the next round'}).click();

  await openRunning(caller, event);
  await caller.getByRole('button', {name: 'Call a judge to table 1'}).focus();
  await caller.keyboard.press('Enter');
  await expect(caller.getByRole('status')).toHaveText(
    'A judge has been called to table 1. The organiser has been told.',
  );
  await expectNoViolation(caller);

  await judged.reload();
  const calls = judged.getByRole('list', {name: 'Judge calls'});
  await expect(calls).toContainText(
    /called a judge to table 1 in round 1, .* UTC\.\s+Not resolved yet\./,
  );
  await calls
    .getByLabel('How the call at table 1 was resolved')
    .fill('A warning for a missed trigger.');
  await calls.getByRole('button', {name: 'Resolve the call'}).press('Enter');
  await expect(calls).toContainText(
    'Resolved: A warning for a missed trigger.',
  );
  await expect(calls.getByRole('button')).toHaveCount(0);
  await expectNoViolation(judged);
  await judged.context().close();
  await caller.context().close();
});
