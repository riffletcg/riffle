import type {Page} from '@playwright/test';
import {refreshSeconds} from '../../src/lib/events.ts';
import {startService} from './service.ts';
import {makeKeys, personAt} from './stand-in-accounts.ts';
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

/** Holds an event for a group, as its organiser, with a plan if given, and returns its address. */
async function hold(
  page: Page,
  group: string,
  name: string,
  plan: {rounds?: string; cut?: string} = {},
) {
  await page.goto('/events');
  await page.getByLabel('For the group').selectOption({label: group});
  await page.getByLabel('Name').fill(name);
  await page.getByLabel('Format').fill('modern');
  await page.getByLabel('Kind').selectOption({label: 'Tournament'});
  await page.getByLabel('Starts (UTC)').fill('2026-12-10T18:00');
  await page.getByLabel('Swiss rounds').fill(plan.rounds ?? '');
  await page.getByLabel('Players in the top cut').fill(plan.cut ?? '');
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
  // The core seats the pair in an order of its own, from the event's seed, and
  // a result reads as the games the first player won, then the second's.
  const seated = [`Ann \\(@ann${run}\\)`, `Member ${bob.slice(0, 8)}`];
  const pairing = (annFirst: string, bobFirst: string) =>
    new RegExp(
      `1\\s*(${seated.join('\\s*')}\\s*${annFirst}|${seated.toReversed().join('\\s*')}\\s*${bobFirst})`,
    );
  await expect(round.getByRole('row')).toHaveText([
    /Table\s*First player\s*Second player\s*Result/,
    pairing('Not recorded yet', 'Not recorded yet'),
  ]);
  const table = org.getByRole('group', {name: /^Table 1:/});
  await table.getByLabel(`Games won by ${ann}`).fill('2');
  await table.getByLabel(`Games won by Member ${bob.slice(0, 8)}`).fill('1');
  await table.getByRole('button', {name: 'Record the result'}).click();
  await expect(round.getByRole('row').nth(1)).toHaveText(pairing('2–1', '1–2'));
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
    'Submitting sends the text of the version you have open to Riffle, readable and not encrypted, for the organiser and the judges of the event you choose. They and you are the only people who can read it.',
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
  await expect(
    registrations.getByRole('link', {
      name: `Report the list Member ${ids[1].slice(0, 8)} submitted`,
    }),
  ).toHaveAttribute(
    'href',
    new RegExp(`^/report\\?kind=events\\.list&id=[\\w-]+&author=${ids[1]}$`),
  );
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
    'A judge has been called to table 1. The organiser and the event’s judges have been told.',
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
    'Resolved by you: A warning for a missed trigger.',
  );
  await expect(calls.getByRole('button')).toHaveCount(0);
  await expectNoViolation(judged);
  await judged.context().close();
  await caller.context().close();
});

test('a judge the organiser appoints sees who registered and resolves a call, and a player sees the pairing and their own time without reloading', async ({
  browser,
}) => {
  const {group, run, people, ids} = newGroup('boss', 'ref', 'pia', 'quin');
  const member = (at: number) => `Member ${ids[at].slice(0, 8)}`;
  const boss = await personAt(browser, people[0]);
  const event = await hold(boss, group, `Sunday Legacy ${run}`);
  await boss.getByLabel('Member to appoint').selectOption({label: member(1)});
  await boss.getByRole('button', {name: 'Appoint a judge'}).click();
  await expect(boss.getByRole('list', {name: 'Judges'})).toHaveText(
    new RegExp(`${member(1)}\\s*Stop ${member(1)} judging`),
  );
  await expectNoViolation(boss);

  const quin = await personAt(browser, people[3]);
  await openRunning(quin, event);
  await quin.getByRole('button', {name: 'Register'}).click();
  await expect(quin.getByRole('main')).toContainText('You registered');
  await quin.context().close();

  // Pia reads the event in New York.
  const pia = await personAt(browser, people[2], true, 'America/New_York');
  await openRunning(pia, event);
  await expect(pia.getByRole('main')).toContainText(
    /starting December 10, 2026 at 6:00\sPM UTC \(Dec 10, 2026, 1:00\sPM your time\)\./,
  );
  await expect(
    pia.getByRole('link', {name: 'Report this event'}),
  ).toHaveAttribute(
    'href',
    `/report?kind=events.event&id=${event.split('/').at(-1)}&author=${ids[0]}`,
  );
  await pia.getByRole('button', {name: 'Register'}).click();
  await expect(pia.getByRole('main')).toContainText('You registered');
  await expect(pia.getByLabel('Keep this page up to date')).toBeChecked();
  await expectNoViolation(pia);

  await boss.reload();
  await boss.getByRole('button', {name: 'Start the event'}).click();
  await boss.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(boss.getByRole('region', {name: 'Round 1'})).toBeVisible();

  // Pia's page follows the event's stream, and shows the round as it is paired.
  await expect(pia.getByRole('region', {name: 'Round 1'})).toBeVisible();
  await pia.getByRole('button', {name: 'Call a judge to table 1'}).click();
  await expect(pia.getByRole('status')).toHaveText(
    'A judge has been called to table 1. The organiser and the event’s judges have been told.',
  );

  const ref = await personAt(browser, people[1]);
  await openRunning(ref, event);
  await expect(ref.getByRole('main')).toContainText(
    'You judge this event: you see who registered, the lists they submitted, the pairings, the results, the standings, and its judge calls, and you resolve the calls.',
  );
  await expect(ref.getByRole('list', {name: 'Who registered'})).toContainText(
    'Registered',
  );
  const calls = ref.getByRole('list', {name: 'Judge calls'});
  await calls
    .getByLabel('How the call at table 1 was resolved')
    .fill('Play on: the trigger was not missed.');
  await calls.getByRole('button', {name: 'Resolve the call'}).click();
  await expect(calls).toContainText(
    'Resolved by you: Play on: the trigger was not missed.',
  );
  await expectNoViolation(ref);

  await boss.reload();
  const seen = boss.getByRole('list', {name: 'Judge calls'});
  await expect(seen).toContainText(
    `Resolved by ${member(1)}: Play on: the trigger was not missed.`,
  );
  await expect(
    seen.getByRole('link', {name: 'Report the ruling on the call at table 1'}),
  ).toHaveAttribute('href', /^\/report\?kind=events\.ruling&id=[\w-]+&author=/);
  await expectNoViolation(boss);
  for (const page of [boss, pia, ref]) {
    await page.context().close();
  }
});

test('an organiser enters players who have no account, who are paired and named, and takes an entry back', async ({
  browser,
}) => {
  const {group, run, people} = newGroup('desk', 'walkin');
  const desk = await personAt(browser, people[0]);
  const event = await hold(desk, group, `Walk-in Modern ${run}`);
  const entering = desk.getByRole('form', {
    name: 'Enter a player without an account',
  });
  for (const name of ['Pat Doe', 'Sam Roe']) {
    await entering.getByLabel('Their name').fill(name);
    await entering
      .getByLabel('The list they handed you')
      .fill('4 Lightning Bolt\n4 Goblin Guide');
    await entering.getByRole('button', {name: 'Enter the player'}).click();
  }
  const registrations = desk.getByRole('list', {name: 'Who registered'});
  await expect(registrations).toContainText('Pat Doe (no account)');
  await expect(registrations.locator('pre').first()).toHaveText(
    '4 Lightning Bolt\n4 Goblin Guide',
  );
  // The organiser wrote the entry, so it offers no report of their own words.
  await expect(registrations.getByRole('link')).toHaveCount(0);
  await expectNoViolation(desk);
  await registrations
    .getByRole('button', {name: 'Take back the entry of Sam Roe (no account)'})
    .click();
  await expect(registrations).not.toContainText('Sam Roe');

  const walkin = await personAt(browser, people[1]);
  await walkin.goto(event);
  await walkin.getByRole('button', {name: 'Register'}).click();
  await walkin.context().close();

  await desk.goto(event);
  await desk.getByRole('button', {name: 'Start the event'}).click();
  await expect(entering).toHaveCount(0);
  await expect(
    desk.getByRole('button', {name: /^Take back the entry/}),
  ).toHaveCount(0);
  await desk.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(desk.getByRole('region', {name: 'Round 1'})).toContainText(
    'Pat Doe (no account)',
  );
  await expect(desk.getByRole('region', {name: 'Standings'})).toContainText(
    'Pat Doe (no account)',
  );
  await expectNoViolation(desk);
  await desk.context().close();
});

test('a judge reads the pairings, the results, the standings, and the lists, each read logged for its player, and a deleted player keeps their place', async ({
  browser,
}) => {
  const {group, run, people, ids} = newGroup('chief', 'floor', 'una', 'vic');
  const member = (at: number) => `Member ${ids[at].slice(0, 8)}`;
  const event = service.holdEvent(people[0], group, `Judged Modern ${run}`);
  for (const player of [people[2], people[3]]) {
    service.register(player, event, '4 Lightning Bolt');
  }
  const chief = await personAt(browser, people[0]);
  await openRunning(chief, `/events/${event}`);
  await chief.getByLabel('Member to appoint').selectOption({label: member(1)});
  await chief.getByRole('button', {name: 'Appoint a judge'}).click();
  await expect(chief.getByRole('list', {name: 'Judges'})).toContainText(
    member(1),
  );
  await chief.getByRole('button', {name: 'Start the event'}).click();
  await chief.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(chief.getByRole('region', {name: 'Round 1'})).toBeVisible();

  const floor = await personAt(browser, people[1]);
  await openRunning(floor, `/events/${event}`);
  await expect(floor.getByRole('region', {name: 'Round 1'})).toBeVisible();
  await expect(floor.getByRole('region', {name: 'Standings'})).toBeVisible();
  const registrations = floor.getByRole('list', {name: 'Who registered'});
  await expect(floor.getByRole('main')).toContainText(
    'Each list you read here is written in its player’s access log, so they can see that a judge read it.',
  );
  await expect(registrations.locator('pre')).toHaveText([
    '4 Lightning Bolt',
    '4 Lightning Bolt',
  ]);
  // A judge writes judge calls alone: no result, no pairing, and no plan.
  for (const name of [
    'Record the result',
    'Pair the next round',
    'Save the plan',
  ]) {
    await expect(floor.getByRole('button', {name})).toHaveCount(0);
  }
  await expectNoViolation(floor);

  const una = await personAt(browser, people[2]);
  await openRunning(una, '/account');
  const access = una.locator('#access').locator('..').locator('..');
  await expect(access).toContainText('A judge of an event you registered for');
  await expect(access).toContainText(`GET /v1/events/${event}/registrations`);
  await expectNoViolation(una);
  await una.context().close();

  service.erase(people[3]);
  await floor.reload();
  await expect(floor.getByRole('region', {name: 'Standings'})).toContainText(
    'Deleted player',
  );
  await expect(registrations.locator('pre')).toHaveCount(1);
  await expect(registrations).toContainText('Deleted player');
  for (const page of [chief, floor]) {
    await page.context().close();
  }
});

test('where the service cannot stream an event, the page reads it again every so often', async ({
  browser,
}) => {
  const {group, run, people} = newGroup('poller', 'polled', 'other');
  const poller = await personAt(browser, people[0]);
  const event = await hold(poller, group, `Polled Pioneer ${run}`);
  const other = await personAt(browser, people[2]);
  await openRunning(other, event);
  await other.getByRole('button', {name: 'Register'}).click();
  await expect(other.getByRole('main')).toContainText('You registered');
  await other.context().close();
  service.groups.streamsOn = false;
  try {
    const polled = await personAt(browser, people[1]);
    await polled.clock.install();
    await openRunning(polled, event);
    await expect(polled.getByRole('main')).toContainText(
      `Riffle cannot follow this event live just now, so while it is open or running the page reads it again every ${refreshSeconds} seconds.`,
    );
    await polled.getByRole('button', {name: 'Register'}).click();
    await expect(polled.getByRole('main')).toContainText('You registered');
    await poller.reload();
    await poller.getByRole('button', {name: 'Start the event'}).click();
    await poller.getByRole('button', {name: 'Pair the next round'}).click();
    await polled.clock.runFor(refreshSeconds * 1000);
    await expect(polled.getByRole('region', {name: 'Round 1'})).toBeVisible();
    await polled.context().close();
  } finally {
    service.groups.streamsOn = true;
  }
  await poller.context().close();
});

test('an organiser plans the rounds and the cut, and each player sees their chance of making it', async ({
  browser,
}) => {
  const {group, run, people} = newGroup('planner', 'una', 'vic', 'wes');
  const planner = await personAt(browser, people[0]);
  const event = await hold(planner, group, `Planned Modern ${run}`, {
    rounds: '1',
  });
  await expect(planner.getByRole('main')).toContainText(
    'One Swiss round planned.',
  );
  for (const name of people) {
    const player = name === people[0] ? planner : await personAt(browser, name);
    await openRunning(player, event);
    await player.getByRole('button', {name: 'Register'}).click();
    await expect(player.getByRole('main')).toContainText('You registered');
    if (player !== planner) {
      await player.context().close();
    }
  }
  await planner.getByRole('button', {name: 'Start the event'}).click();
  await planner.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(planner.getByRole('region', {name: 'Round 1'})).toBeVisible();
  for (const table of ['Table 1', 'Table 2']) {
    const result = planner.getByRole('group', {name: new RegExp(`^${table}:`)});
    await result.getByRole('spinbutton').first().fill('2');
    await result.getByRole('spinbutton').nth(1).fill('0');
    await result.getByRole('button', {name: 'Record the result'}).click();
    await expect(planner.getByRole('alert')).toHaveCount(0);
  }
  await planner.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(planner.getByRole('alert')).toHaveText(
    'Every Swiss round planned has been paired. Plan more rounds to pair another.',
  );

  await planner.getByLabel('Swiss rounds').fill('3');
  await planner.getByLabel('Players in the top cut').fill('2');
  await planner.getByRole('button', {name: 'Save the plan'}).click();
  await expect(planner.getByRole('main')).toContainText(
    '3 Swiss rounds, then a top 2.',
  );
  await planner.getByRole('button', {name: 'Pair the next round'}).click();
  await expect(planner.getByRole('region', {name: 'Round 2'})).toBeVisible();
  const odds = planner.locator('section', {
    has: planner.getByRole('heading', {name: 'Chances of making the top 2'}),
  });
  await expect(odds).toContainText(
    'after 2 more Swiss rounds, if every match left is as likely won as lost, with the share below drawn.',
  );
  // The made-up release holds too few matches to learn a share drawn from.
  const drawn = odds.getByLabel('Matches drawn, in percent');
  await expect(drawn).toHaveValue('0');
  await expect(odds).toContainText(
    'Riffle has published too few of this game’s matches to say how many are drawn',
  );
  await expect(odds).toContainText(
    'Every way the matches left can end was counted, so these chances are exact.',
  );
  const ifDrawn = odds.getByText(/If you draw this round against/);
  await expect(ifDrawn).toContainText(/\d+%/);
  const evenOdds = await ifDrawn.textContent();
  // A share of drawn matches changes the chances.
  await drawn.fill('20');
  await expect(ifDrawn).not.toHaveText(evenOdds!);
  const chances = planner.getByRole('region', {name: 'Each player’s chance'});
  await expect(chances.getByRole('row')).toHaveCount(5);
  await expectNoViolation(planner);
  await planner.context().close();
});

test('members like an event and comment on it, and report another’s comment', async ({
  browser,
}) => {
  const {group, run, people, ids} = newGroup('liked', 'fan');
  const liked = await personAt(browser, people[0]);
  const event = await hold(liked, group, `Liked Legacy ${run}`);
  const fan = await personAt(browser, people[1]);
  await openRunning(fan, event);
  await fan.getByRole('button', {name: /^Like/}).click();
  await expect(fan.getByRole('button', {name: /^Like/})).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(fan.getByRole('main')).toContainText('1 person likes this.');
  await fan.getByLabel('Write a comment').fill('See you there.');
  await fan.getByRole('button', {name: 'Post the comment'}).click();
  await expect(fan.getByRole('list', {name: 'Comments'})).toContainText(
    'See you there.',
  );
  await expectNoViolation(fan);

  await liked.reload();
  const comments = liked.getByRole('list', {name: 'Comments'});
  await expect(comments).toContainText('See you there.');
  await expect(comments.getByRole('link', {name: 'Report'})).toHaveAttribute(
    'href',
    new RegExp(`^/report\\?kind=social\\.comment&id=[\\w-]+&author=${ids[1]}$`),
  );
  await liked.context().close();
  await fan.context().close();
});
