import type {Browser, Page} from '@playwright/test';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

/** The pages of the calculators and the rules. */
const pages = [
  '/tools',
  '/tools/draw',
  '/tools/hand',
  '/tools/mulligans',
  '/tools/mana',
  '/tools/draw?wanted=9',
  '/mtg/rules',
  '/mtg/rules?q=glimmerstep',
  '/mtg/rules/mtg-cr-2026-11',
  '/mtg/rules/mtg-tournament-2026',
  '/mtg/rules/questions',
  '/mtg/rules/glossary',
  '/fab/rules',
];

const percent = (share: number) =>
  new Intl.NumberFormat('en', {
    style: 'percent',
    maximumFractionDigits: 1,
  }).format(share);

/** The number of ways to choose `k` of `n`, exactly. */
function choose(n: number, k: number): bigint {
  let ways = 1n;
  for (let step = 0n; step < BigInt(k); step++) {
    ways = (ways * (BigInt(n) - step)) / (step + 1n);
  }
  return ways;
}

/** A page with scripts off, as a reader without JavaScript has it. */
async function withoutScripts(browser: Browser) {
  const context = await browser.newContext({javaScriptEnabled: false});
  return {page: await context.newPage(), close: () => context.close()};
}

/** The value of one figure of a calculator's answer. */
const figure = (page: Page, label: string) =>
  page
    .getByRole('status')
    .locator('.stat')
    .filter({has: page.getByText(label, {exact: true})})
    .locator('dd.value');

for (const path of pages) {
  test(`${path} has no accessibility violation an automated scan can find`, async ({
    page,
  }) => {
    await page.goto(path);
    await expectNoViolation(page);
  });
}

test('the calculators are listed, each with what it works out', async ({
  page,
}) => {
  await page.goto('/tools');
  for (const name of [
    'Drawing a card',
    'Opening hand',
    'Mulligans',
    'Paying a cost',
  ]) {
    await expect(
      page.getByRole('link', {name: new RegExp(name)}),
    ).toBeVisible();
  }
});

test('a mana base is answered as the core’s own test counts it', async ({
  page,
}) => {
  // Two red and one more from nine cards of sixty, with fourteen red sources and ten green.
  let payable = 0n;
  for (let red = 2; red <= 9; red++) {
    for (let green = 0; green <= 9 - red; green++) {
      if (red + green >= 3) {
        payable +=
          choose(14, red) * choose(10, green) * choose(36, 9 - red - green);
      }
    }
  }
  const hands = choose(60, 9);
  const grouped = new Intl.NumberFormat('en');
  await page.goto(
    '/tools/mana?deck=60&hand=7&turn=3&order=play&cost=1RR&makes1=R&count1=14&makes2=G&count2=10',
  );
  await expect(figure(page, 'Cards seen')).toHaveText('9');
  await expect(figure(page, 'Can pay the cost')).toHaveText(
    percent(Number(payable) / Number(hands)),
  );
  let [a, b] = [payable, hands];
  while (b) {
    [a, b] = [b, a % b];
  }
  await expect(page.getByRole('row', {name: /^Turn 3 /})).toContainText(
    // Exact counts are grouped as the page's language groups digits.
    `${grouped.format(payable / a)} in ${grouped.format(hands / a)}`,
  );
});

test('the device answers as the server does, and the address follows the form', async ({
  page,
  browser,
}) => {
  await openRunning(page, '/tools/mana');
  await page.getByLabel('Cost', {exact: true}).fill('2RG');
  await page
    .getByRole('group', {name: 'Sources 3'})
    .getByLabel('Makes')
    .fill('RG');
  await page
    .getByRole('group', {name: 'Sources 3'})
    .getByLabel('How many')
    .fill('4');
  await expect(page).toHaveURL(/cost=2RG.*makes3=RG&count3=4/);
  const served = await withoutScripts(browser);
  await served.page.goto(page.url());
  const onServer = await served.page.getByRole('status').textContent();
  await expect(page.getByRole('status')).toHaveText(onServer!);
  await served.close();
});

test('a calculator answers with JavaScript off when its form is sent', async ({
  browser,
}) => {
  const {page, close} = await withoutScripts(browser);
  await page.goto('/tools/draw');
  await page.getByLabel('Copies in the deck').fill('24');
  await page.getByLabel('By turn').fill('1');
  await page.getByLabel('Copies wanted').fill('3');
  await page.getByRole('button', {name: 'Work it out'}).click();
  await expect(page).toHaveURL(/copies=24/);
  await expect(figure(page, 'Exactly 3')).toHaveText(
    percent((2024 * 58905) / 386206920),
  );
  await expect(page.getByRole('table')).toBeVisible();
  await close();
});

test('a question that cannot be answered is told in the core’s words', async ({
  page,
}) => {
  await page.goto('/tools/draw?turn=1&wanted=9');
  await expect(page.getByRole('status')).toContainText(
    'The value of wanted is 9, and it can be at most 7.',
  );
  await expect(page.getByRole('table')).toHaveCount(0);

  await page.goto('/tools/mana?cost=%7B1%7D%7BR%2FG%7D%7BQ%7D');
  await expect(page.getByRole('status')).toContainText(
    '“{Q}” is not a mana symbol this calculator reads.',
  );
  await expect(page.getByRole('table')).toHaveCount(0);
});

test('the mulligan table follows the rule chosen', async ({page}) => {
  await openRunning(page, '/tools/mulligans');
  await page.getByLabel('Hands looked at, at most').fill('3');
  await page.getByLabel('Each new hand').selectOption('fewer');
  await expect(page.getByRole('row', {name: /^Hand 3 /})).toContainText('5');
  await expect(figure(page, 'Has kept by hand 3')).not.toBeEmpty();
});

test('a rules document is searched on the device', async ({page}) => {
  await openRunning(page, '/mtg/rules');
  await page.getByLabel('Search the rules').fill('GLIMMERSTÉP library');
  await expect(page.getByRole('status')).toHaveText('One section matches.');
  const hit = page.getByRole('link', {name: '10 Glimmerstep'});
  await expect(hit).toHaveAttribute(
    'href',
    '/mtg/rules/mtg-cr-2026-11#section-10',
  );
  await expect(page).toHaveURL(/q=GLIMMERST/);
  // An older version of a document is not searched.
  await page.getByLabel('Search the rules').fill('not a permanent');
  await expect(page.getByRole('status')).toHaveText('No section matches.');
});

test('the rules are searched with JavaScript off too', async ({browser}) => {
  const {page, close} = await withoutScripts(browser);
  await page.goto('/mtg/rules');
  await page.getByLabel('Search the rules').fill('teapot');
  await page.getByRole('button', {name: 'Search', exact: true}).click();
  await expect(page.getByRole('status')).toHaveText('One section matches.');
  await expect(page.getByRole('link', {name: '1 Teapots'})).toBeVisible();
  await close();
});

test('a document lists its sections in its own numbering, and finds in them', async ({
  page,
}) => {
  await openRunning(page, '/mtg/rules/mtg-cr-2026-11');
  await expect(
    page.getByRole('main').getByRole('heading', {level: 2}),
  ).toHaveText(['1 Teapots', '2 Biscuits', '10 Glimmerstep']);
  await page.getByLabel('Find in this document').fill('biscuit');
  await expect(page.getByRole('status')).toHaveText('One section matches.');
  await expect(
    page.getByRole('main').getByRole('heading', {level: 2}),
  ).toHaveText(['2 Biscuits']);
});

test('a document whose text is not released shows its headings and the publisher’s copy', async ({
  page,
}) => {
  await page.goto('/mtg/rules/mtg-tournament-2026');
  await expect(page.getByText('holds this document’s headings')).toBeVisible();
  await expect(
    page.getByRole('link', {name: 'The publisher’s copy'}),
  ).toHaveAttribute('href', 'https://rules.example/mtg/tournament-2026.pdf');
  await expect(
    page.getByRole('main').getByRole('heading', {level: 2}),
  ).toHaveText(['3.1 Late arrivals']);
});

test('an earlier version points to the newest', async ({page}) => {
  await page.goto('/mtg/rules');
  await page.getByRole('link', {name: '2026-08-01'}).click();
  await expect(page.getByText('This is an earlier version.')).toBeVisible();
  await page.getByRole('link', {name: /Read the newest/}).click();
  await expect(page).toHaveURL('/mtg/rules/mtg-cr-2026-11');
});

test('the rules questions are searched by their answers', async ({page}) => {
  await openRunning(page, '/mtg/rules/questions');
  await expect(
    page.getByRole('main').getByRole('heading', {level: 2}),
  ).toHaveCount(2);
  await page.getByLabel('Find a question').fill('top of the library');
  await expect(
    page.getByRole('main').getByRole('heading', {level: 2}),
  ).toHaveText(['Does glimmerstep work from the graveyard?']);
});

test('the glossary leads to the section that defines each term', async ({
  page,
}) => {
  await page.goto('/mtg/rules/glossary');
  await expect(page.getByRole('definition')).toContainText([
    'A made-up keyword',
    'A made-up place a teapot is set down on.',
    'A made-up permanent with no colour.',
  ]);
  // A term whose section was not found is named, and leads nowhere.
  await expect(
    page.getByRole('term').filter({hasText: 'Saucer'}),
  ).toBeVisible();
  await expect(page.getByRole('link', {name: 'Saucer'})).toHaveCount(0);
  await page.getByRole('link', {name: 'Glimmerstep'}).click();
  await expect(page).toHaveURL('/mtg/rules/mtg-cr-2026-11#section-10');
  await expect(page.locator('#section-10')).toBeInViewport();
});
