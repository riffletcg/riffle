import type {Browser} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {signIn, startService} from './service.ts';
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

// Each run of a test has people and a group of its own, so the tests can be
// repeated against one stand-in.
let runs = 0;

/** Puts new people in a new group, and returns the run, their names, and their ids. */
function newGroup(...names: string[]) {
  const run = ++runs;
  const people = names.map(name => `${name}${run}`);
  return {run, people, ids: service.addGroup(`Group ${run}`, people)};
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

test('a signed-out reader is asked to sign in', async ({page}) => {
  await page.goto('/trades');
  await expect(page.getByRole('main')).toContainText(
    'You are not signed in. Sign in to see your trades.',
  );
});

test('a trade of cards and money is offered with its cards matched in the browser, and accepted with JavaScript off', async ({
  browser,
}) => {
  const {people, ids} = newGroup('alice', 'carl');
  const member = `Member ${ids[1].slice(0, 8)}`;
  const alice = await personAt(browser, people[0]);
  await openRunning(alice, '/trades');
  await alice.getByLabel('Offer it to').selectOption({label: member});
  await alice.getByLabel('Cards you give').fill('4 Lightning Bolt');
  await alice.getByLabel('Cards they give').fill('1 Not A Card');
  await alice.getByRole('button', {name: 'Offer the trade'}).click();
  await expect(alice.getByRole('alert')).toHaveText(
    'These lines match no card, so nothing was offered: 1 Not A Card.',
  );

  await alice.getByLabel('Cards they give').fill('1 Sol Ring');
  await alice.getByLabel('Money they give', {exact: true}).fill('5.00');
  await alice.getByLabel('Currency of the money they give').fill('usd');
  await alice.getByLabel('Note').fill('For the cube');
  await alice.getByRole('button', {name: 'Offer the trade'}).click();
  await expect(alice.getByRole('status')).toHaveText(
    'The trade was offered. The other side is told once its note has passed moderation.',
  );
  const offered = alice.getByRole('list', {name: 'Your trades'});
  await expect(offered).toContainText(`You offered ${member} a trade`);
  await expect(offered).toContainText(/You give\s*4 × Lightning Bolt \(/);
  await expect(offered).toContainText(
    new RegExp(`${member} gives\\s*1 × Sol Ring \\(`),
  );
  await expect(offered).toContainText('5.00 USD');
  await expect(offered).toContainText('Waiting for an answer.');
  await expectNoViolation(alice);

  const answering = await personAt(browser, people[1], false);
  await answering.goto('/trades');
  await expect(answering.getByRole('button', {name: 'Withdraw'})).toHaveCount(
    0,
  );
  await answering.getByRole('button', {name: 'Accept'}).click();
  await expect(
    answering.getByRole('list', {name: 'Your trades'}),
  ).toContainText('Accepted.');

  await alice.reload();
  await expect(offered).toContainText('Accepted.');
  await expect(alice.getByRole('button', {name: 'Withdraw'})).toHaveCount(0);
  await alice.context().close();
  await answering.context().close();
});

test('with JavaScript off, money alone is offered, cards are refused with the reason, and an offer is withdrawn', async ({
  browser,
}) => {
  const {people, ids} = newGroup('eve', 'dora');
  const eve = await personAt(browser, people[0], false);
  await eve.goto('/trades');
  await eve
    .getByLabel('Offer it to')
    .selectOption({label: `Member ${ids[1].slice(0, 8)}`});
  await eve.getByLabel('Cards you give').fill('4 Lightning Bolt');
  await eve.getByRole('button', {name: 'Offer the trade'}).click();
  await expect(eve.getByRole('alert')).toHaveText(
    'Cards are matched to their printings in your browser, so offering cards needs JavaScript. Money alone can be offered without it.',
  );

  await eve.getByLabel('Money you give', {exact: true}).fill('20');
  await eve.getByLabel('Currency of the money you give').fill('EUR');
  await eve.getByRole('button', {name: 'Offer the trade'}).click();
  const trades = eve.getByRole('list', {name: 'Your trades'});
  await expect(trades).toContainText(/You give\s*20 EUR/);
  await eve.getByRole('button', {name: 'Withdraw'}).click();
  await expect(trades).toContainText('Withdrawn.');
  await eve.context().close();
});

test('people are named by a profile the reader may see, and otherwise by their id', async ({
  browser,
}) => {
  const {run, people, ids} = newGroup('reader', 'shown', 'private', 'blocked');
  const [reader, shown, hidden, blocked] = people;
  service.setProfile(reader, {
    handle: `reader${run}`,
    display_name: 'Reader',
    public: false,
  });
  service.setProfile(shown, {
    handle: `shown${run}`,
    display_name: 'Shown',
    public: true,
  });
  service.setProfile(hidden, {
    handle: `private${run}`,
    display_name: 'Private',
    public: false,
  });
  service.setProfile(blocked, {
    handle: `blocked${run}`,
    display_name: 'Blocked',
    public: true,
  });
  service.block(reader, blocked);

  const page = await personAt(browser, reader, false);
  await page.goto('/trades');
  const partners = page.getByLabel('Offer it to').getByRole('option');
  const expected = new Map([
    [ids[1], `Shown (@shown${run})`],
    [ids[2], `Member ${ids[2].slice(0, 8)}`],
    [ids[3], `Member ${ids[3].slice(0, 8)}`],
  ]);
  await expect(partners).toHaveText(
    [...expected.keys()].sort().map(id => expected.get(id)!),
  );
  await page.context().close();
});
