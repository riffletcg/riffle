import AxeBuilder from '@axe-core/playwright';
import {expect, test as base, type Page} from '@playwright/test';
import {servers} from '../../playwright.config.ts';

/** Every page of the site. */
export const pages = [
  '/',
  '/data',
  '/promises',
  '/privacy',
  '/terms',
  '/notices',
  '/licence',
  '/accessibility',
  '/cards',
  '/lists',
  '/lists/playtest',
  '/collection',
  '/mtg/card/sol-ring',
  '/mtg/sets',
  '/mtg/set/set-m3c',
  '/mtg/search',
  '/mtg/search?q=t%3Aartifact',
  '/mtg/metagame',
  '/mtg/event/event-fixture-open',
  '/mtg/deck/list-1',
  '/mtg/photos',
  '/fab/card/bravo',
  '/fab/sets',
  '/fab/set/set-wtr',
  '/fab/search',
  '/fab/photos',
];

/** An address with no page. */
export const missing = '/no-such-page';

const own = new Set(Object.values(servers));

/**
 * A test fails if its page asks another site for anything, breaks the
 * content security policy, or throws.
 */
export const test = base.extend({
  page: async ({page}, use) => {
    const problems: string[] = [];
    page.on('request', request => {
      const {protocol, origin} = new URL(request.url());
      if (protocol.startsWith('http') && !own.has(origin)) {
        problems.push(`asked another site: ${request.url()}`);
      }
    });
    page.on('console', message => {
      if (message.text().includes('Content Security Policy')) {
        problems.push(message.text());
      }
    });
    page.on('pageerror', error => problems.push(`threw: ${error.message}`));
    await use(page);
    expect(problems).toEqual([]);
  },
});

export {expect};

/**
 * Opens a page and waits until the client router runs it. Until then a click
 * on a link or a form's button is the browser's own, which loads a new page.
 * The router's first step is to take over scroll restoration, in the same
 * task in which it starts listening for clicks; only a reload that restores a
 * scroll position takes it over earlier, and no test that reloads clicks a
 * link afterwards.
 */
export async function openRunning(page: Page, path: string) {
  const response = await page.goto(path);
  await page.waitForFunction(() => history.scrollRestoration === 'manual');
  return response;
}

// The rules for the Web Content Accessibility Guidelines 2.2 at level AA.
const rules = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

/** Scans the page as it stands and fails on any violation, returning the scan. */
export async function expectNoViolation(page: Page) {
  const scan = await new AxeBuilder({page}).withTags(rules).analyze();
  expect(scan.violations).toEqual([]);
  return scan;
}
