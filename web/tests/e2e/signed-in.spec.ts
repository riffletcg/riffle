import type {Browser, Cookie} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {startService} from './service.ts';
import {signIn} from './stand-in-accounts.ts';
import {
  expect,
  expectFits,
  expectHeaders,
  expectNoViolation,
  expectQuick,
  expectWhole,
  test,
  watch,
} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

// What the stand-in holds for the pages to show, named once it holds it.
const held: Record<string, string> = {};

/** The cookies of a reader signed in as staff, in a group that holds an event. */
let signedIn: Cookie[];

test.beforeAll(async ({browser}) => {
  service = await startService();
  const reader = 'reader';
  service.moderation.staff.add(service.idOf(reader));
  service.addGroup('Friday Night', [reader, 'rival']);
  held.event = service.holdEvent(reader, 'Friday Night', 'Friday Modern');
  service.setProfile('ann', {handle: 'ann', display_name: 'Ann', public: true});
  const ann = service.idOf('ann');
  const text = '4 Lightning Bolt\n4 Goblin Guide\n\nSideboard:\n2 Sol Ring';
  const shared = {game: 'mtg', format: 'modern', text} as const;
  const {list} = service.social.share(ann, {
    ...shared,
    name: 'Public Burn',
    visibility: 'public',
  });
  held.space = ann;
  held.list = list;
  held.token = service.social.link(
    service.social.share(ann, {
      ...shared,
      name: 'Linked Burn',
      visibility: 'link',
    }).list,
  );
  held.reported = service.moderation.show('lists.list', ann, 'Burn, by Ann');
  held.notice = service.moderation.notice({
    kind: 'lists.list',
    target_id: service.moderation.show(
      'lists.list',
      service.idOf(reader),
      'Burn, by the reader',
    ),
    work: 'An article on burn decks',
    claimant_name: 'Ada Claimant',
    claimant_address: '1 Main Street',
    claimant_phone: '+1 555 0100',
    claimant_email: 'ada@example.com',
    good_faith: true,
    accurate: true,
    signature: 'Ada Claimant',
  }).takedown_id;

  const context = await browser.newContext({baseURL: servers.released});
  await signIn(await context.newPage(), `rfl_known_${reader}`);
  signedIn = await context.cookies();
  await context.close();
});

test.afterAll(async () => {
  await service.close();
});

/**
 * The pages whose words the service gives, each read signed out or signed in,
 * by their address with a name in braces for what the stand-in holds.
 */
const served: Array<[string, 'signed out' | 'signed in']> = [
  ['/mtg/player/7c9e6679-7425-40de-944b-e07fc1f90ae7', 'signed out'],
  ['/people/ann', 'signed out'],
  ['/lists/public/{space}/{list}', 'signed out'],
  ['/lists/link/{token}', 'signed out'],
  ['/account', 'signed in'],
  ['/collection', 'signed in'],
  ['/lists', 'signed in'],
  ['/lists/public', 'signed in'],
  ['/people', 'signed in'],
  ['/people/ann', 'signed in'],
  ['/events', 'signed in'],
  ['/events/{event}', 'signed in'],
  ['/trades', 'signed in'],
  ['/notifications', 'signed in'],
  ['/report?kind=lists.list&id={reported}&author={space}', 'signed in'],
  ['/report/blocks', 'signed in'],
  ['/staff', 'signed in'],
  ['/staff/accounts/{space}', 'signed in'],
  ['/report/counter?notice={notice}', 'signed in'],
];

/** An address with what the stand-in holds in place of each name in braces. */
const filled = (path: string) =>
  path.replace(/\{(\w+)\}/g, (_v, name: string) => held[name]);

/** A browser of its own on one server, in one language, signed in or not, and what its page did that no page may. */
async function readerAt(
  browser: Browser,
  baseURL: string,
  locale: string,
  signed: boolean,
) {
  const context = await browser.newContext({baseURL, locale});
  if (signed) {
    await context.addCookies(signedIn);
  }
  const page = await context.newPage();
  return {page, problems: watch(page)};
}

for (const [path, as] of served) {
  const signed = as === 'signed in';

  test(`${path}, ${as}, is whole, carries every header, has no accessibility violation, and fits a narrow screen`, async ({
    page,
  }) => {
    if (signed) {
      await page.context().addCookies(signedIn);
    }
    const response = await page.goto(filled(path));
    expect(response?.status()).toBe(200);
    expectHeaders(response!.headers());
    await expectWhole(page);
    await expectNoViolation(page);
    await page.setViewportSize({width: 320, height: 640});
    await page.reload();
    await expectFits(page, path);
  });

  test(`${path}, ${as}, fits in the long test language, and is laid out from the right in the right-to-left one`, async ({
    browser,
  }) => {
    const long = await readerAt(browser, servers.languages, 'en-XA', signed);
    await long.page.setViewportSize({width: 320, height: 640});
    await long.page.goto(filled(path));
    await expect(long.page.locator('html')).toHaveAttribute('lang', 'en-XA');
    await expectFits(long.page, path);
    const mirrored = await readerAt(
      browser,
      servers.languages,
      'en-XB',
      signed,
    );
    await mirrored.page.goto(filled(path));
    await expect(mirrored.page.locator('html')).toHaveAttribute('dir', 'rtl');
    expect([...long.problems, ...mirrored.problems]).toEqual([]);
    await long.page.context().close();
    await mirrored.page.context().close();
  });

  test(`${path}, ${as}, is ready within three seconds on a cable connection`, async ({
    page,
  }) => {
    if (signed) {
      await page.context().addCookies(signedIn);
    }
    // The event page keeps its stream open, so the stream is refused here and the
    // page falls back to reading the event again, as a browser does when the
    // service cannot stream.
    await page.route('**/events/*/stream', route =>
      route.fulfill({status: 204}),
    );
    await expectQuick(page, filled(path));
  });
}
