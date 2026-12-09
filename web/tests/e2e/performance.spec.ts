import {gzipSync} from 'node:zlib';
import type {Locator, Page} from '@playwright/test';
import {versions} from '../fixtures/release.ts';
import {copyName, volume, volumeSearchFiles} from '../fixtures/volume.ts';
import {expect, expectQuick, openRunning, pages, test} from './site.ts';

// A run of tests shares one processor, so the timings are taken one at a time.
test.describe.configure({mode: 'serial'});

for (const path of pages) {
  test(`${path} is ready within three seconds on a cable connection`, async ({
    page,
  }) => {
    await expectQuick(page, path);
  });
}

/**
 * The budget of the core's WebAssembly, held from a measured build on (design
 * page 03): its size compressed with gzip, in bytes, and how long a browser
 * takes to start it, compiled and instantiated, in milliseconds. The core
 * grew on purpose on December 7, 2026, with its collection readers, its
 * expected win rate, its rules search, its search index, its collection
 * imports and ledger gains, and its resampled matchups, and on December 8,
 * with its search index matching lists and collections and keeping imports,
 * each game's scoring and recommended plans, a search's suggestion, and its
 * counts and moves of a lot's copies, and a Magic printing's frame, border,
 * and promo, a Flesh and Blood printing's pitch, its rule for when two
 * printings are the same, a matched import row settled again, and its count
 * of things waiting to be sent; that build measured 1,315,785 bytes. A machine
 * compiles SQLite's C with its own clang, which moves the size a little, so the
 * budget is that build and 1% more. A start is quick and varies with the
 * processor, so its budget leaves room.
 */
const coreBudget = {compressed: 1_329_000, started: 50};

// The design's budget for a search over one game's catalog on the device,
// once the game's search file is loaded, in milliseconds.
const searchWithin = 100;

// The design's budget for an edit to a collection or a list to show.
const editWithin = 100;

test('the core’s WebAssembly is within the size and the start time its first measured build fixed', async ({
  page,
  request,
}) => {
  const asked = page
    .context()
    .waitForEvent('request', each =>
      /riffle_core_bg.*\.wasm$/.test(each.url()),
    );
  await openRunning(page, '/mtg/search?q=t%3Aartifact');
  const address = (await asked).url();
  const bytes = await (await request.get(address)).body();
  const compressed = gzipSync(bytes).length;
  // The middle of three starts, so one slow turn of the processor is not
  // counted. Nothing runs as it starts, so the functions it imports from its
  // script are stood in for.
  const started = await page.evaluate(async address => {
    const bytes = await (await fetch(address)).arrayBuffer();
    const times: number[] = [];
    for (let turn = 0; turn < 3; turn++) {
      const start = performance.now();
      const module = await WebAssembly.compile(bytes);
      const imports: Record<string, Record<string, () => void>> = {};
      for (const {module: from, name} of WebAssembly.Module.imports(module)) {
        imports[from] = {...imports[from], [name]: () => {}};
      }
      await WebAssembly.instantiate(module, imports);
      times.push(performance.now() - start);
    }
    return times.sort((a, b) => a - b)[1];
  }, address);
  console.log(
    `the core’s WebAssembly: ${(bytes.length / 1000).toFixed(1)} kB, ${(compressed / 1000).toFixed(1)} kB compressed with gzip; started in ${started.toFixed(1)} ms`,
  );
  expect(compressed).toBeLessThanOrEqual(coreBudget.compressed);
  expect(started).toBeLessThanOrEqual(coreBudget.started);
});

/**
 * Clicks a button and returns how long the page took, in milliseconds, until
 * an element it watches says something new that an answer says, and not that
 * it is busy.
 */
async function timedClick(button: Locator, watched: Locator, answer: RegExp) {
  const pressed = await button.elementHandle();
  return watched.evaluate(
    (watched, [button, source]) =>
      new Promise<number>(resolve => {
        const answered = new RegExp(source);
        const before = watched.textContent;
        const start = performance.now();
        new MutationObserver((_v, observer) => {
          const now = watched.textContent ?? '';
          if (now !== before && answered.test(now) && !now.includes('…')) {
            observer.disconnect();
            resolve(performance.now() - start);
          }
        }).observe(watched, {
          subtree: true,
          childList: true,
          characterData: true,
        });
        (button as HTMLButtonElement).click();
      }),
    [pressed, answer.source] as const,
  );
}

test.describe(`over ${volume.toLocaleString('en')} printings, a real game’s size`, () => {
  // The dataset at volume takes the device a while to ready.
  test.describe.configure({timeout: 300_000});

  let files: Map<string, Uint8Array>;

  test.beforeAll(() => {
    files = volumeSearchFiles(versions.search);
  });

  /**
   * Answers the device's requests for the search dataset with the files at
   * volume, and returns how many it answered so far.
   */
  async function atVolume(page: Page) {
    const served = `/data/search/${versions.search}/`;
    let answered = 0;
    await page.context().route(`**${served}**`, route => {
      const path = new URL(route.request().url()).pathname.slice(served.length);
      const body = files.get(path);
      answered += body ? 1 : 0;
      return body ? route.fulfill({body: Buffer.from(body)}) : route.continue();
    });
    return () => answered;
  }

  /**
   * Fills a field with each text in turn and clicks a button, and returns how
   * long the page took to show each answer.
   */
  async function timedAsks(
    field: Locator,
    button: Locator,
    watched: Locator,
    asked: Array<[string, RegExp]>,
  ) {
    const timings: Array<{text: string; ms: number}> = [];
    for (const [text, answer] of asked) {
      await field.fill(text);
      const ms = Math.round(await timedClick(button, watched, answer));
      timings.push({text, ms});
    }
    return timings;
  }

  test('a search is answered on the device within a tenth of a second', async ({
    page,
  }) => {
    const answered = await atVolume(page);
    await openRunning(page, '/mtg/search');
    // The first search downloads the dataset and readies the core.
    const [readied, ...searches] = await timedAsks(
      page.getByLabel('Search', {exact: true}),
      page.getByRole('button', {name: 'Search', exact: true}),
      page.locator('.summary'),
      [copyName(1), 't:artifact'].map(q => [q, /match/]),
    );
    console.log(
      `searches over ${volume} printings on the device: readied with the first in ${readied.ms} ms; ${searches.map(({text, ms}) => `“${text}” in ${ms} ms`).join(', ')}`,
    );
    expect(answered()).toBeGreaterThan(0);
    expect(Math.max(...searches.map(each => each.ms))).toBeLessThan(
      searchWithin,
    );
  });

  test('a card added to a price check shows within a tenth of a second', async ({
    page,
  }) => {
    const answered = await atVolume(page);
    await openRunning(page, '/collection');
    // The first card added downloads the dataset and readies the core.
    const [readied, ...added] = await timedAsks(
      page.getByLabel('Cards, one line each'),
      page.getByRole('button', {name: 'Add these cards'}),
      page.getByRole('main'),
      [1, 24_999, 7].map(number => {
        const line = `1 ${copyName(number)}`;
        return [line, new RegExp(`“${line}”`)];
      }),
    );
    console.log(
      `cards added to a price check over ${volume} printings: readied with the first in ${readied.ms} ms; ${added.map(({text, ms}) => `“${text}” in ${ms} ms`).join(', ')}`,
    );
    expect(answered()).toBeGreaterThan(0);
    expect(Math.max(...added.map(each => each.ms))).toBeLessThan(editWithin);
  });
});
