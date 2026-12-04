import {expect, pages, test} from './site.ts';

// A page's canonical address names the released site, wherever a test serves it.
const released = 'https://riffletcg.gg';

test('the site sets no cookie and keeps only the router’s record of the tab', async ({
  page,
  context,
}) => {
  for (const path of pages) {
    await page.goto(path);
  }
  await page.getByRole('link', {name: 'Privacy', exact: true}).click();
  await expect(page).toHaveURL('/privacy');
  await page.reload();

  expect(await context.cookies()).toEqual([]);
  const kept = await page.evaluate(() => ({
    local: Object.keys(localStorage),
    session: Object.keys(sessionStorage),
  }));
  expect(kept.local).toEqual([]);
  expect(kept.session.every(key => key.startsWith('sveltekit:'))).toBe(true);
});

test('an outside link is a plain link, and nothing else points off the site', async ({
  page,
}) => {
  for (const path of pages) {
    await page.goto(path);
    const outside = await page
      .locator('[src], [href], [srcset], [action], [poster], [data]')
      .evaluateAll(
        (elements, own) =>
          elements
            .filter(element =>
              ['src', 'href', 'action', 'poster', 'data'].some(name => {
                const value = element.getAttribute(name);
                const address = new URL(value ?? '', location.href);
                return ![location.origin, own].includes(address.origin);
              }),
            )
            .map(element => element.tagName),
        released,
      );
    expect(new Set(outside), path).toEqual(
      new Set(outside.length ? ['A'] : []),
    );
  }
});
