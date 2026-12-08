import AxeBuilder from '@axe-core/playwright';
import {expect, test as base, type Page} from '@playwright/test';
import {policyHeader, staticHeaders} from '#lib/headers.ts';
import {servers} from '../../playwright.config.ts';
import {unitGame, units} from '../fixtures/units.ts';

/**
 * Every page of the site a reader reaches signed out without the service, by
 * its address on the released build; the pages of a game that waits for its
 * publisher are on the build that shows it.
 */
export const pages = [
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
  '/sign-in',
  '/report/policy',
  '/report/copyright',
  '/cards',
  '/tools',
  '/tools/draw',
  '/tools/hand',
  '/tools/mulligans',
  '/tools/mana',
  '/lists',
  '/lists/playtest',
  '/lists/public',
  '/collection',
  '/people',
  '/mtg/card/sol-ring',
  '/mtg/sets',
  '/mtg/set/set-m3c',
  '/mtg/search',
  '/mtg/search?q=t%3Aartifact',
  '/mtg/search/syntax',
  '/mtg/metagame',
  '/mtg/archetype/modern/Burn',
  '/mtg/event/event-fixture-open',
  '/mtg/deck/list-1',
  '/mtg/photos',
  '/mtg/rules',
  '/mtg/rules/mtg-cr-2026-11',
  '/mtg/rules/questions',
  '/mtg/rules/glossary',
  `${servers.legion}/${unitGame.code}/units`,
  `${servers.legion}/${unitGame.code}/unit/${units[0].item_id}`,
  '/fab/card/bravo',
  '/fab/sets',
  '/fab/set/set-wtr',
  '/fab/search',
  '/fab/search/syntax',
  '/fab/rules',
  '/fab/photos',
];

/** An address with no page. */
export const missing = '/no-such-page';

const own = new Set(Object.values(servers));

/**
 * Watches a page for what no page may do: ask another site for anything,
 * break the content security policy, or throw. Returns what it saw, which a
 * test expects to be nothing.
 */
export function watch(page: Page) {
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
  return problems;
}

/** A test fails if its page does what no page may. */
export const test = base.extend({
  page: async ({page}, use) => {
    const problems = watch(page);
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

/** Expects a page to be whole: in English, titled, with one main heading and the site's landmarks. */
export async function expectWhole(page: Page) {
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page).toHaveTitle(/Riffle/);
  await expect(page.getByRole('heading', {level: 1})).toHaveCount(1);
  await expect(page.getByRole('banner')).toBeVisible();
  await expect(page.getByRole('main')).toBeVisible();
  await expect(page.getByRole('contentinfo')).toBeVisible();
  // The site's own navigation, at the top and in the footer; a page may add its own.
  await expect(page.getByRole('banner').getByRole('navigation')).toHaveCount(1);
  await expect(
    page.getByRole('contentinfo').getByRole('navigation'),
  ).toHaveCount(1);
}

/** Expects a page to fit its screen without scrolling sideways. */
export async function expectFits(page: Page, path: string) {
  const overflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );
  expect(overflow, path).toBe(0);
}

const policy = 'Content-Security-Policy';

/** Reads a policy's directives, each with its sources. */
function directives(policy: string) {
  return new Map(
    policy.split('; ').map(directive => {
      const [name, ...sources] = directive.split(' ');
      return [name, sources];
    }),
  );
}

/** The headers every answer carries, by name. */
export const everyHeader = Object.entries(staticHeaders());

/**
 * Expects a page's answer to carry every header, and a policy that lets only
 * its own script run.
 */
export function expectHeaders(headers: Record<string, string>) {
  for (const [name, value] of everyHeader.filter(([name]) => name !== policy)) {
    expect(headers[name.toLowerCase()], name).toBe(value);
  }
  const declared = directives(policyHeader());
  const sent = directives(headers[policy.toLowerCase()]);
  expect([...sent.keys()].sort()).toEqual([...declared.keys()].sort());
  // The framework adds the hash of the page's one inline script, and nothing else.
  for (const [name, sources] of sent) {
    const added = sources.filter(
      source => !declared.get(name)!.includes(source),
    );
    expect(added, `sources added to ${name}`).toEqual(
      name === 'script-src' ? [expect.stringMatching(/^'sha256-.+'$/)] : [],
    );
  }
}

// A cable connection: 5 megabits a second down, 1 up, and 28 milliseconds of
// delay on every request.
const cable = {
  offline: false,
  downloadThroughput: (5_000_000 / 8) | 0,
  uploadThroughput: (1_000_000 / 8) | 0,
  latency: 28,
};

/**
 * Opens a page on a cable connection, prints what it weighs and how soon it
 * is ready, and expects it ready within three seconds, drawn within two and a
 * half, and steady.
 */
export async function expectQuick(page: Page, path: string) {
  const sizes: Array<{sent: number; whole: number}> = [];
  page.on('requestfinished', async request => {
    const response = await request.response();
    sizes.push({
      sent: (await request.sizes()).responseBodySize,
      whole: (await response!.body()).length,
    });
  });

  const network = await page.context().newCDPSession(page);
  await network.send('Network.enable');
  await network.send('Network.emulateNetworkConditions', cable);
  await page.goto(path, {waitUntil: 'networkidle'});

  const timing = await page.evaluate(
    () =>
      new Promise<{ready: number; paint: number; shift: number}>(resolve => {
        let paint = 0;
        let shift = 0;
        new PerformanceObserver(list => {
          paint = list.getEntries().at(-1)!.startTime;
        }).observe({type: 'largest-contentful-paint', buffered: true});
        new PerformanceObserver(list => {
          for (const entry of list.getEntries()) {
            shift += (entry as PerformanceEntry & {value: number}).value;
          }
        }).observe({type: 'layout-shift', buffered: true});
        const ready = Math.max(
          ...performance
            .getEntriesByType('resource')
            .map(entry => (entry as PerformanceResourceTiming).responseEnd),
          performance.getEntriesByType('navigation')[0].duration,
        );
        // The observers report what they buffered on the next turn.
        setTimeout(() => resolve({ready, paint, shift}), 100);
      }),
  );

  const total = (key: 'sent' | 'whole') =>
    (sizes.reduce((sum, size) => sum + size[key], 0) / 1000).toFixed(1);
  console.log(
    `weight of ${path}: ${sizes.length} requests, ${total('sent')} kB sent compressed, ${total('whole')} kB whole; ready in ${Math.round(timing.ready)} ms, largest paint at ${Math.round(timing.paint)} ms, layout shift ${timing.shift.toFixed(3)}`,
  );

  // Everything the page needs has arrived, and its largest part is drawn.
  expect(timing.ready).toBeLessThan(3000);
  expect(timing.paint).toBeGreaterThan(0);
  expect(timing.paint).toBeLessThan(2500);
  expect(timing.shift).toBeLessThan(0.1);
}
