import {expect, expectNoViolation, test} from './site.ts';

// The pages about Riffle as a project: its home, its data, its state, its changes, and its policies.
const projectPages = [
  '/',
  '/data',
  '/data/catalog',
  '/status',
  '/changelog',
  '/promises',
  '/support',
  '/costs',
  '/privacy',
  '/terms',
  '/notices',
  '/licence',
  '/accessibility',
];

for (const path of projectPages) {
  test(`${path} has no accessibility violation an automated scan can find`, async ({
    page,
  }) => {
    await page.goto(path);
    await expectNoViolation(page);
  });
}

test('the home page says what the site does now', async ({page}) => {
  await page.goto('/');
  const main = page.getByRole('main');
  await expect(main).toContainText('With one, keep your collection and lists');
  await expect(main).not.toContainText('a program you run');
});

test('the data page lists the releases served and the sources their manifests name', async ({
  page,
}) => {
  const response = await page.goto('/data');
  expect(response?.headers()['x-riffle-release']).toContain(
    'catalog/0.20261202.0',
  );
  const releases = page.getByRole('table').first();
  await expect(
    releases.getByRole('link', {name: 'catalog', exact: true}),
  ).toHaveAttribute('href', '/data/catalog');
  // The made-up releases each name one source, the tests themselves.
  const source = page.getByRole('row', {name: /^riffle/});
  await expect(source).toContainText('Written for the tests.');
  await expect(source.getByRole('link', {name: 'catalog'})).toBeVisible();
});

test('a dataset’s page lists its versions, a withdrawn one with its successor', async ({
  page,
}) => {
  const response = await page.goto('/data/catalog');
  expect(response?.headers()['x-riffle-release']).toBe('catalog/0.20261202.0');
  await expect(page.getByRole('heading', {level: 1})).toHaveText(
    'Dataset catalog',
  );
  const served = page.getByRole('row', {name: /^0\.20261202\.0/});
  await expect(served).toContainText('Being served');
  const withdrawn = page.getByRole('row', {name: /^0\.20261130\.0/});
  await expect(withdrawn).toContainText('Withdrawn');
  await expect(withdrawn).toContainText('Replaced by 0.20261202.0.');
  await expect(
    page.getByRole('link', {name: 'manifest.json'}).first(),
  ).toHaveAttribute('href', '/data/catalog/0.20261202.0/manifest.json');

  // The JSON-LD block is the schema.org description of the dataset.
  const blocks = await page
    .locator('script[type="application/ld+json"]')
    .allTextContents();
  expect(blocks).toHaveLength(1);
  expect(JSON.parse(blocks[0])).toMatchObject({
    '@context': 'https://schema.org',
    '@type': 'Dataset',
    name: 'catalog',
  });
});

test('a dataset the index does not name has no page', async ({page}) => {
  const response = await page.goto('/data/no-such-dataset');
  expect(response?.status()).toBe(404);
});

test('the status page says the service is not answering when it is not, and is kept by no cache', async ({
  page,
}) => {
  const response = await page.goto('/status');
  expect(response?.headers()['cache-control']).toBe('no-store');
  const main = page.getByRole('main');
  await expect(main).toContainText('Not answering');
  await expect(main).toContainText('The list of current releases is valid');
  await expect(page.getByRole('row', {name: /^catalog/})).toContainText(
    'December 2, 2026',
  );
});

test('the changelog page gives the API’s notice, and the website’s and the API’s changes', async ({
  page,
}) => {
  await page.goto('/changelog');
  const main = page.getByRole('main');
  await expect(main).toContainText('at least 12 months before it happens');
  await expect(
    main.getByRole('heading', {name: 'The website', exact: true}),
  ).toBeVisible();
  await expect(
    main.getByRole('heading', {name: 'The API', exact: true}),
  ).toBeVisible();
  // Each log has its own changes not released yet.
  await expect(
    main.getByRole('heading', {name: 'Not released yet'}),
  ).toHaveCount(2);
  await expect(main.locator('code').first()).toBeVisible();
});

test('each policy page says it is a draft', async ({page}) => {
  for (const path of ['/privacy', '/terms', '/notices', '/accessibility']) {
    await page.goto(path);
    await expect(page.getByRole('main'), path).toContainText(
      'This is a draft.',
    );
  }
});

test('the support page names where people, rights holders, and security reports write', async ({
  page,
}) => {
  await page.goto('/support');
  const main = page.getByRole('main');
  await expect(
    main.getByRole('link', {name: 'support@riffle.gg'}),
  ).toHaveAttribute('href', 'mailto:support@riffle.gg');
  await expect(
    main.getByRole('link', {name: 'legal@riffle.gg'}),
  ).toHaveAttribute('href', 'mailto:legal@riffle.gg');
  await expect(main).toContainText('within seven days');
  await expect(page.getByRole('contentinfo')).toContainText(
    '© 2026 the Riffle contributors.',
  );
});

test('the costs page says there is no bill yet', async ({page}) => {
  await page.goto('/costs');
  await expect(page.getByRole('main')).toContainText(
    'Riffle has no monthly bill yet.',
  );
});
