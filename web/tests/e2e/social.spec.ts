import {servers} from '../../playwright.config.ts';
import {startService} from './service.ts';
import {makeKeys, personAt} from './stand-in-accounts.ts';
import type {NewList} from './stand-in-social.ts';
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

// Each run of a test has people and lists of its own, so the tests can be
// repeated against one stand-in.
let runs = 0;

/** A person of this run with a public profile, and their account id. */
function personOf(name: string, run: number, shown = true) {
  const who = `${name}${run}`;
  service.setProfile(who, {
    handle: `${name}${run}`,
    display_name: name[0].toUpperCase() + name.slice(1),
    public: shown,
  });
  return {who, id: service.idOf(who), handle: `${name}${run}`};
}

const burn: Omit<NewList, 'name' | 'visibility'> = {
  game: 'mtg',
  format: 'modern',
  text: '4 Lightning Bolt\n4 Goblin Guide\n\nSideboard:\n2 Sol Ring',
};

test('a list shared by link opens signed out, with JavaScript off, until its link is removed', async ({
  browser,
  page: scripted,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  const {list} = service.social.share(ann.id, {
    ...burn,
    name: `Linked Burn ${run}`,
    visibility: 'link',
  });
  const token = service.social.link(list);
  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: false,
  });
  const page = await context.newPage();
  const response = await page.goto(`/lists/link/${token}`);
  expect(response?.headers()['cache-control']).toBe('no-store');
  const main = page.getByRole('main');
  await expect(
    page.getByRole('heading', {level: 1, name: `Linked Burn ${run}`}),
  ).toBeVisible();
  await expect(main).toContainText('A Magic: The Gathering list for modern');
  await expect(main).toContainText('4 Lightning Bolt');
  await expect(page.getByRole('heading', {name: 'sideboard'})).toBeVisible();
  await expect(main).toContainText('2 Sol Ring');
  await expect(main.getByRole('link', {name: 'Report'})).toBeVisible();
  // The scan runs scripts, so it reads the page where they run.
  await scripted.goto(`/lists/link/${token}`);
  await expectNoViolation(scripted);

  service.social.unlink(list);
  await page.reload();
  await expect(main).toContainText('This link opens no list');
  await expect(main).not.toContainText('Lightning Bolt');
  await context.close();
});

test('a link to a list moderation holds opens nothing', async ({page}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  const {list} = service.social.share(ann.id, {
    ...burn,
    name: `Held Burn ${run}`,
    visibility: 'link',
    held: true,
  });
  await page.goto(`/lists/link/${service.social.link(list)}`);
  await expect(page.getByRole('main')).toContainText('This link opens no list');
});

test('public lists are browsed by game and searched, and each opens signed out', async ({
  page,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  service.social.share(ann.id, {
    ...burn,
    name: `Burn ${run}`,
    visibility: 'public',
  });
  service.social.share(ann.id, {
    game: 'fab',
    text: '3 Snatch',
    name: `Rhinar ${run}`,
    visibility: 'public',
  });
  service.social.share(ann.id, {
    ...burn,
    name: `Secret Burn ${run}`,
    visibility: 'link',
  });
  service.social.share(ann.id, {
    game: 'mtg',
    text: '4 Questing Beast',
    name: `Beasts ${run}`,
    visibility: 'public',
  });

  await page.goto('/lists/public');
  const lists = page.getByRole('list', {name: 'Newest lists'});
  await expect(lists).toContainText(`Burn ${run}`);
  await expect(lists).toContainText(`Rhinar ${run}`);
  await expect(lists).not.toContainText(`Secret Burn ${run}`);
  await expectNoViolation(page);

  await page
    .getByRole('navigation', {name: 'Lists by game'})
    .getByRole('link', {name: 'Flesh and Blood'})
    .click();
  await expect(lists).toContainText(`Rhinar ${run}`);
  await expect(lists).not.toContainText(`Burn ${run}`);

  // A search finds a list by the names of its cards, and names its owner by the handle it carries.
  await page
    .getByLabel('Search public lists and people')
    .fill('questing beast');
  await page.getByRole('button', {name: 'Search'}).click();
  const byCard = page.getByRole('list', {
    name: 'Lists found for “questing beast”',
  });
  await expect(byCard).toContainText(`Beasts ${run}`);
  await expect(
    byCard.getByRole('link', {name: `@ann${run}`}).first(),
  ).toHaveAttribute('href', `/people/ann${run}`);

  await page.getByLabel('Search public lists and people').fill(`burn ${run}`);
  await page.getByRole('button', {name: 'Search'}).click();
  const found = page.getByRole('list', {name: `Lists found for “burn ${run}”`});
  await expect(found).toContainText(`Burn ${run}`);
  await expect(found).not.toContainText(`Secret Burn ${run}`);
  await expect(found).not.toContainText(`Rhinar ${run}`);

  await page.getByLabel('Search public lists and people').fill(`ann${run}`);
  await page.getByRole('button', {name: 'Search'}).click();
  const people = page.getByRole('list', {name: 'People'});
  await expect(people).toHaveText(`Ann (@ann${run})`);
  await expectNoViolation(page);

  await page.goBack();
  await page.getByRole('link', {name: `Burn ${run}`, exact: true}).click();
  await expect(
    page.getByRole('heading', {level: 1, name: `Burn ${run}`}),
  ).toBeVisible();
  await expect(page.getByRole('main')).toContainText('4 Goblin Guide');
  await expect(page.getByRole('main')).toContainText('What it lacks');
  await expectNoViolation(page);
});

test('a profile shows its public lists signed out, and is followed, liked, and commented on with JavaScript off', async ({
  browser,
  page,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  const bob = personOf('bob', run);
  service.social.share(ann.id, {
    ...burn,
    name: `Burn ${run}`,
    visibility: 'public',
  });
  service.social.share(ann.id, {
    ...burn,
    name: `Private Burn ${run}`,
    visibility: 'private',
  });

  await page.goto(`/people/${ann.handle}`);
  await expect(
    page.getByRole('heading', {level: 1, name: 'Ann'}),
  ).toBeVisible();
  const lists = page.getByRole('list', {name: 'Public lists'});
  await expect(lists).toContainText(`Burn ${run}`);
  await expect(lists).not.toContainText(`Private Burn ${run}`);
  await expect(page.getByRole('main')).toContainText('No one likes this yet.');
  await expect(page.getByRole('main')).toContainText('Sign in to comment.');
  await expectNoViolation(page);

  const reader = await personAt(browser, bob.who, false);
  await reader.goto(`/people/${ann.handle}`);
  await reader.getByRole('button', {name: 'Follow'}).click();
  await expect(reader.getByRole('status')).toContainText(
    'You follow Ann now. They have been told.',
  );
  await expect(
    reader.getByRole('button', {name: 'Follow', exact: true}),
  ).toHaveCount(0);
  await reader.getByRole('button', {name: 'Like the profile of Ann'}).click();
  await expect(reader.getByRole('main')).toContainText('1 person likes this.');
  await expect(
    reader.getByRole('button', {name: 'Like the profile of Ann'}),
  ).toHaveAttribute('aria-pressed', 'true');
  await reader.getByLabel('Write a comment').fill('Good lists.');
  await reader.getByRole('button', {name: 'Post the comment'}).click();
  const comments = reader.getByRole('list', {name: 'Comments'});
  await expect(comments).toContainText('Good lists.');
  await expect(comments).toContainText('You');

  await reader.goto('/people');
  await expect(reader.getByRole('list', {name: 'You follow'})).toHaveText(
    `Ann (@ann${run})`,
  );

  // Another reader may report the comment, and block its author from there.
  await page.reload();
  const shown = page.getByRole('list', {name: 'Comments'});
  await expect(shown).toContainText('Good lists.');
  await expect(shown.getByRole('link', {name: 'Report'})).toHaveAttribute(
    'href',
    new RegExp(`kind=social\\.comment.*author=${bob.id}`),
  );
  await expect(page.getByRole('main')).toContainText('1 person likes this.');
  await expectNoViolation(page);
  await reader.context().close();
});

test('a person makes a profile, which only they see while moderation holds it', async ({
  browser,
}) => {
  const run = ++runs;
  const cat = `cat${run}`;
  const page = await personAt(browser, cat);
  await page.goto('/people');
  await expect(page.getByRole('main')).toContainText(
    'You have no profile yet.',
  );
  await page.getByLabel('Handle').fill('No Spaces Here');
  await page.getByLabel('Name shown to others').fill('Cat');
  await page.getByRole('button', {name: 'Save my profile'}).click();
  await expect(page.getByRole('alert')).toContainText(
    'A handle is 3 to 30 letters',
  );

  await page.getByLabel('Handle').fill(`Cat${run}`);
  await page.getByLabel('About you').fill('Cube drafter. Hold me.');
  await page.getByLabel('Moon').check();
  await page.getByLabel('Anyone may see my profile').check();
  await page.getByRole('button', {name: 'Save my profile'}).click();
  await expect(page.getByRole('status')).toContainText(
    'Others see it once moderators have checked its words.',
  );
  await expectNoViolation(page);

  await page.getByRole('link', {name: `Open your profile, @cat${run}`}).click();
  await expect(page.getByRole('main')).toContainText(
    'Only you see your profile while moderators check its words.',
  );
  const stranger = await browser.newPage({baseURL: servers.released});
  const response = await stranger.goto(`/people/cat${run}`);
  expect(response?.status()).toBe(404);

  service.social.moderate(service.idOf(cat), 'shown');
  await stranger.reload();
  await expect(
    stranger.getByRole('heading', {level: 1, name: 'Cat'}),
  ).toBeVisible();
  await expect(stranger.getByRole('main')).toContainText(
    'Cube drafter. Hold me.',
  );
  await stranger.close();
  await page.context().close();
});

test('search engines are asked not to list a profile and its public lists when their owner says so', async ({
  browser,
  page,
}) => {
  const run = ++runs;
  const dee = `dee${run}`;
  const {list} = service.social.share(service.idOf(dee), {
    ...burn,
    name: `Quiet Burn ${run}`,
    visibility: 'public',
  });
  const owner = await personAt(browser, dee);
  await owner.goto('/people');
  await owner.getByLabel('Handle').fill(dee);
  await owner.getByLabel('Name shown to others').fill('Dee');
  await owner.getByLabel('Anyone may see my profile').check();
  await owner.getByRole('button', {name: 'Save my profile'}).click();
  await expect(owner.getByRole('status')).toHaveText('Your profile was saved.');

  // Listed until its owner asks otherwise.
  const pages = [
    `/people/${dee}`,
    `/lists/public/${service.idOf(dee)}/${list}`,
  ];
  for (const path of pages) {
    const response = await page.goto(path);
    expect(response?.headers()['x-robots-tag']).toBeUndefined();
    await expect(page.locator('meta[name="robots"]')).toHaveCount(0);
  }

  await owner
    .getByLabel('Ask search engines not to index my profile and public lists')
    .check();
  await owner.getByRole('button', {name: 'Save my profile'}).click();
  await expect(owner.getByRole('status')).toHaveText('Your profile was saved.');
  await expectNoViolation(owner);
  for (const path of pages) {
    const response = await page.goto(path);
    expect(response?.headers()['x-robots-tag']).toBe('noindex');
    await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
      'content',
      'noindex',
    );
  }
  await owner.context().close();
});

test('a person someone blocked is hidden from them everywhere they appear', async ({
  browser,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  const bob = personOf('bob', run);
  const {list} = service.social.share(ann.id, {
    ...burn,
    name: `Burn ${run}`,
    visibility: 'public',
  });
  const token = service.social.link(list);
  service.block(bob.who, ann.who);

  const page = await personAt(browser, bob.who, false);
  await page.goto('/lists/public');
  await expect(page.getByRole('main')).not.toContainText(`Burn ${run}`);
  await page.getByLabel('Search public lists and people').fill(`ann${run}`);
  await page.getByRole('button', {name: 'Search'}).click();
  await expect(page.getByRole('list', {name: 'People'})).toHaveCount(0);
  await page.getByLabel('Search public lists and people').fill(`burn ${run}`);
  await page.getByRole('button', {name: 'Search'}).click();
  await expect(page.getByRole('main')).not.toContainText(`Burn ${run}`);
  expect((await page.goto(`/people/${ann.handle}`))?.status()).toBe(404);
  await page.goto(`/lists/public/${ann.id}/${list}`);
  await expect(page.getByRole('main')).toContainText(
    'This list is not shown to you',
  );
  await page.goto(`/lists/link/${token}`);
  await expect(page.getByRole('main')).toContainText('This link opens no list');
  await page.context().close();
});

test('a reader compares public lists with their collection on their device', async ({
  browser,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  service.social.share(ann.id, {
    ...burn,
    name: `Burn ${run}`,
    visibility: 'public',
  });
  const page = await personAt(browser, `dan${run}`);
  await page.goto('/lists/public');
  await page.getByRole('button', {name: 'Compare with my collection'}).click();
  await makeKeys(page);
  await expect(page.getByRole('status')).toContainText(
    'Compared with the paper copies in your collection',
  );
  const lists = page.getByRole('list', {name: 'Newest lists'});
  await expect(lists).toContainText('You own 0 of 10 cards.');
  await page.getByLabel('Only lists I own every card of').check();
  await expect(page.getByRole('main')).toContainText(
    'No list here is one you own every card of.',
  );
  await expectNoViolation(page);
  await page.context().close();
});

test('public lists and profiles say so while public content is closed, and comments while they are', async ({
  page,
}) => {
  const run = ++runs;
  const ann = personOf('ann', run);
  service.social.commentsOn = false;
  await page.goto(`/people/${ann.handle}`);
  await expect(page.getByRole('main')).toContainText(
    'Comments are not open yet.',
  );
  service.social.publicContentOn = false;
  try {
    await page.goto('/lists/public');
    await expect(page.getByRole('main')).toContainText(
      'Sharing what people make with each other is not open yet.',
    );
    await page.getByLabel('Search public lists and people').fill('burn');
    await page.getByRole('button', {name: 'Search'}).click();
    await expect(page.getByRole('main')).toContainText(
      'Sharing what people make with each other is not open yet.',
    );
    await page.goto(`/people/${ann.handle}`);
    await expect(page.getByRole('main')).toContainText(
      'Sharing what people make with each other is not open yet.',
    );
    await expectNoViolation(page);
  } finally {
    service.social.publicContentOn = true;
    service.social.commentsOn = true;
  }
});
