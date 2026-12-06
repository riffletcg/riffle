import {servers} from '../../playwright.config.ts';
import {expect, pages, test} from './site.ts';

test.describe('in the long, accented test language', () => {
  test.use({baseURL: servers.languages, locale: 'en-XA'});

  test('every page fits a narrow screen without scrolling sideways', async ({
    page,
  }) => {
    await page.setViewportSize({width: 320, height: 640});
    for (const path of pages) {
      await page.goto(path);
      await expect(page.locator('html')).toHaveAttribute('lang', 'en-XA');
      const overflow = await page.evaluate(
        () =>
          document.documentElement.scrollWidth -
          document.documentElement.clientWidth,
      );
      expect(overflow, path).toBe(0);
    }
  });

  test('the words are the accented ones, before and after the scripts run', async ({
    page,
  }) => {
    await page.goto('/promises');
    const heading = page.getByRole('heading', {level: 1});
    await expect(heading).toHaveText('Próómííséés');
    await page.getByRole('link', {name: 'Dáátáá', exact: true}).click();
    await expect(page).toHaveURL('/data');
    await expect(heading).toHaveText('Dáátáá');
  });
});

test.describe('in the right-to-left test language', () => {
  test.use({baseURL: servers.languages, locale: 'en-XB'});

  test('every page is laid out from the right', async ({page}) => {
    for (const path of pages) {
      await page.goto(path);
      await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
    }
    const links = page.getByRole('contentinfo').getByRole('link');
    const first = (await links.nth(0).boundingBox())!;
    const second = (await links.nth(1).boundingBox())!;
    expect(first.x).toBeGreaterThan(second.x);
  });

  test('the skip link appears at the right edge', async ({page}) => {
    await page.goto('/');
    await page.keyboard.press('Tab');
    const skip = (await page.locator('.skip').boundingBox())!;
    const width = page.viewportSize()!.width;
    expect(width - (skip.x + skip.width)).toBeLessThan(skip.x);
  });
});

test('the released site does not offer the test languages', async ({
  browser,
}) => {
  const context = await browser.newContext({locale: 'en-XB'});
  const page = await context.newPage();
  await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.locator('html')).toHaveAttribute('dir', 'ltr');
  await context.close();
});

test.describe('for a reader who asks for a language the site lacks', () => {
  test.use({locale: 'fr-FR'});

  test('the site answers in English', async ({page}) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  });
});

test('a page tells a cache that its language depends on the reader’s', async ({
  request,
}) => {
  const response = await request.get('/');
  expect(response.headers()['vary']).toContain('Accept-Language');
});
