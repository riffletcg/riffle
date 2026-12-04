import {expect, missing, openRunning, pages, test} from './site.ts';

for (const path of pages) {
  test(`${path} loads with one main heading and every landmark`, async ({
    page,
  }) => {
    const response = await page.goto(path);
    expect(response?.status()).toBe(200);
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page).toHaveTitle(/Riffle/);
    await expect(page.getByRole('heading', {level: 1})).toHaveCount(1);
    await expect(page.getByRole('banner')).toBeVisible();
    await expect(page.getByRole('main')).toBeVisible();
    await expect(page.getByRole('contentinfo')).toBeVisible();
    await expect(page.getByRole('navigation')).toHaveCount(2);
  });
}

test('an address with no page answers 404 with the site around it', async ({
  page,
}) => {
  const response = await page.goto(missing);
  expect(response?.status()).toBe(404);
  await expect(page.getByRole('heading', {level: 1})).toHaveText(
    'Page not found',
  );
  await page.getByRole('main').getByRole('link').click();
  await expect(page).toHaveURL('/');
});

test('the navigation opens a page without loading the site again', async ({
  page,
}) => {
  await openRunning(page, '/');
  await page.evaluate(() => {
    document.documentElement.dataset.sameDocument = 'yes';
  });
  await page.getByRole('link', {name: 'Promises', exact: true}).click();
  await expect(page).toHaveURL('/promises');
  await expect(page.getByRole('heading', {level: 1})).toHaveText('Promises');
  await expect(page.locator('html')).toHaveAttribute(
    'data-same-document',
    'yes',
  );
  await expect(page.locator('#svelte-announcer')).toHaveText(
    'Promises · Riffle',
  );
});

test('the navigation marks the page being read', async ({page}) => {
  await page.goto('/privacy');
  await expect(page.locator('[aria-current="page"]')).toHaveText('Privacy');
});

test('every notice carries Wizards of the Coast’s words', async ({page}) => {
  for (const path of [...pages, missing]) {
    await page.goto(path);
    await expect(page.getByRole('contentinfo')).toContainText(
      'Riffle is unofficial Fan Content permitted under the Fan Content Policy. Not approved/endorsed by Wizards. Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC.',
    );
  }
});

test('the licence page links to the source of the version being served', async ({
  page,
}) => {
  await page.goto('/licence');
  const main = page.getByRole('main');
  await expect(
    main.getByRole('link', {name: 'Riffle’s repository on GitHub'}),
  ).toHaveAttribute('href', 'https://github.com/riffletcg/riffle');
  await expect(main).toContainText(/under the tag web\/v\d+\.\d+\.\d+/);
});

test('the licence page links to the licences of the code built into the site', async ({
  page,
  request,
}) => {
  await page.goto('/licence');
  const link = page.getByRole('link', {name: 'Their licences'});
  const licences = await request.get((await link.getAttribute('href'))!);
  expect(await licences.text()).toMatch(/^svelte [\d.]+ \(MIT\)$/m);
});

test.describe('with JavaScript off', () => {
  test.use({javaScriptEnabled: false});

  test('every page shows its words and its navigation works', async ({
    page,
  }) => {
    for (const path of pages) {
      await page.goto(path);
      await expect(page.getByRole('heading', {level: 1})).toBeVisible();
      await expect(page.getByRole('main').locator('p').first()).toBeVisible();
    }
    await page.getByRole('link', {name: 'Data', exact: true}).click();
    await expect(page).toHaveURL('/data');
    await expect(page.getByRole('heading', {level: 1})).toHaveText('Data');
  });
});
