import {
  everyHeader,
  expect,
  expectHeaders,
  missing,
  pages,
  test,
} from './site.ts';

const files = [
  '/wordmark.svg',
  '/favicon.ico',
  '/robots.txt',
  '/licences.txt',
  '/.well-known/security.txt',
  '/_app/version.json',
];

for (const path of [...pages, missing]) {
  test(`${path} carries every header, and a policy that lets only its own script run`, async ({
    request,
  }) => {
    expectHeaders((await request.get(path)).headers());
  });
}

for (const path of files) {
  test(`${path} carries every header`, async ({request}) => {
    const response = await request.get(path);
    expect(response.status()).toBe(200);
    for (const [name, value] of everyHeader) {
      expect(response.headers()[name.toLowerCase()], name).toBe(value);
    }
  });
}

test('a page’s scripts and styles carry every header', async ({
  page,
  request,
}) => {
  await page.goto('/');
  const built = await page
    .locator('link[rel="stylesheet"], link[rel="modulepreload"]')
    .evaluateAll(links => links.map(link => (link as HTMLLinkElement).href));
  expect(built.length).toBeGreaterThan(1);
  for (const address of built) {
    const headers = (await request.get(address)).headers();
    for (const [name, value] of everyHeader) {
      expect(headers[name.toLowerCase()], `${name} on ${address}`).toBe(value);
    }
  }
});

test('a page’s text is set in Inter, served by the site', async ({page}) => {
  await page.goto('/');
  await page.evaluate(() => document.fonts.ready);
  // The browser says which font it drew the heading's letters in, by the
  // font's own name, and whether the page supplied it.
  const browser = await page.context().newCDPSession(page);
  await browser.send('DOM.enable');
  await browser.send('CSS.enable');
  const {root} = await browser.send('DOM.getDocument');
  const {nodeId} = await browser.send('DOM.querySelector', {
    nodeId: root.nodeId,
    selector: 'h1',
  });
  const {fonts} = await browser.send('CSS.getPlatformFontsForNode', {nodeId});
  expect(fonts).toEqual([
    expect.objectContaining({familyName: 'Inter', isCustomFont: true}),
  ]);
});
