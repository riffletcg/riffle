import {randomUUID} from 'node:crypto';
import type {Page} from '@playwright/test';
import {policyHeader, staticHeaders} from '#lib/headers.ts';
import {servers} from '../../playwright.config.ts';
import {askForLink, openLink, signIn, startService, title} from './service.ts';
import {expect, expectNoViolation, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

const policy = 'content-security-policy';

/** Checks that a page is headed and laid out as every page of the site is. */
async function expectAPage(page: Page, heading: string) {
  await expect(page.getByRole('heading', {level: 1})).toHaveText(heading);
  await expect(page).toHaveTitle(/ · Riffle$/);
  for (const landmark of ['banner', 'main', 'contentinfo'] as const) {
    await expect(page.getByRole(landmark)).toBeVisible();
  }
  // No page shows the service's own words for a refusal.
  await expect(page.getByText(title)).toHaveCount(0);
}

/** Checks a page's headers: every one the site sets, and a policy that lets only its own script run. */
function expectEveryHeader(headers: Record<string, string>) {
  for (const [name, value] of Object.entries(staticHeaders())) {
    if (name.toLowerCase() !== policy) {
      expect(headers[name.toLowerCase()], name).toBe(value);
    }
  }
  const directives = (value: string) => value.split('; ').sort();
  expect(headers[policy]).toMatch(
    /script-src 'self' 'wasm-unsafe-eval' 'nonce-[^' ]+'(;|$)/,
  );
  expect(directives(headers[policy].replace(/ 'nonce-[^' ]+'/, ''))).toEqual(
    directives(policyHeader()),
  );
}

const signedOut = 'You are not signed in. Sign in to see your account.';

const shareable = [
  'Your lists',
  'Your collection',
  'Your match results',
  'The packs you open',
];

/** The button that turns one kind of sharing on or off, by the words of its kind. */
const sharingButton = (page: Page, kind: string) =>
  page
    .locator('.sharing li')
    .filter({hasText: kind})
    .getByRole('button', {description: new RegExp(`^${kind}`)});

/** Checks that the account shares the kinds named, and no other. */
async function expectSharing(page: Page, shared: string[]) {
  for (const kind of shareable) {
    const on = shared.includes(kind);
    await expect(
      page.locator('.sharing li').filter({hasText: kind}),
    ).toContainText(on ? /Shared since \w+ \d+, \d{4}\./ : 'Not shared.');
    await expect(sharingButton(page, kind)).toHaveText(
      on ? 'Stop sharing this' : 'Share this',
    );
  }
}

// Other tests' pages reach the stand-in at the same time, so a test finds its
// own requests by what only they carry, never by their place in the list.

/** How many times a link's token has been redeemed. */
const redeemed = (token: string) =>
  service.seen.filter(
    request =>
      request.path === '/email-links/redeem' && request.body.token === token,
  ).length;

/** The requests the stand-in saw carrying this browser's cookie of a name. */
async function sentWith(page: Page, name: string) {
  const cookie = (await page.context().cookies()).find(
    each => each.name === name,
  );
  return service.seen.filter(
    request =>
      cookie &&
      String(request.headers.cookie ?? '')
        .split('; ')
        .includes(`${name}=${cookie.value}`),
  );
}

// A cookie the site passes on to the service, which tells a browser's requests apart.
const mark = '__Host-riffle_mark';

/**
 * Gives a browser a mark of its own. A `__Host-` cookie must be secure, so it
 * is set for the site's address as the browser treats it, a secure context.
 */
const markBrowser = (page: Page) =>
  page.context().addCookies([
    {
      name: mark,
      value: randomUUID(),
      url: servers.released.replace(/^http:/, 'https:'),
      secure: true,
    },
  ]);

const cookieNames = async (page: Page) =>
  (await page.context().cookies()).map(cookie => cookie.name);

test('the sign-in page has a labelled form, every header, and no accessibility violation', async ({
  page,
}) => {
  const response = await page.goto('/sign-in');
  expect(response?.status()).toBe(200);
  expectEveryHeader(response!.headers());
  await expectAPage(page, 'Sign in');
  await expect(page.getByRole('heading', {level: 2})).toHaveText([
    'Sign in by email',
    'Sign in with a passkey',
  ]);
  await expect(page.getByLabel('Email address')).toHaveAttribute(
    'type',
    'email',
  );
  await expect(
    page.getByRole('form', {name: 'Sign in by email'}),
  ).toBeVisible();
  await expectNoViolation(page);
});

test('the keyboard reaches the form’s field and button, and each shows a focus ring', async ({
  page,
}) => {
  await page.goto('/sign-in');
  await page.getByRole('main').focus();
  for (const tag of ['INPUT', 'BUTTON']) {
    await page.keyboard.press('Tab');
    const ring = await page.evaluate(() => {
      const focused = document.activeElement!;
      const {outlineStyle, outlineWidth} = getComputedStyle(focused);
      return {
        tag: focused.tagName,
        visible: outlineStyle !== 'none' && parseFloat(outlineWidth) >= 2,
      };
    });
    expect(ring).toEqual({tag, visible: true});
  }
});

test('sharing is offered one kind at a time, and the page stays accessible', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_offered');
  await expectSharing(page, []);
  await sharingButton(page, 'The packs you open').click();
  await expectSharing(page, ['The packs you open']);
  const sent = (await sentWith(page, '__Host-riffle_session')).filter(
    request => request.method === 'POST' && request.path === '/consents',
  );
  expect(sent).toHaveLength(1);
  await expectNoViolation(page);
});

test('the sign-in pages fit a narrow screen without scrolling sideways', async ({
  page,
}) => {
  await page.setViewportSize({width: 320, height: 640});
  await signIn(page, 'rfl_known_narrow');
  for (const path of ['/account', '/sign-in', '/sign-in/link?token=rfl_t']) {
    await page.goto(path);
    const overflow = await page.evaluate(
      () =>
        document.documentElement.scrollWidth -
        document.documentElement.clientWidth,
    );
    expect(overflow, path).toBe(0);
  }
});

test('a signed-out browser that asks for the account is shown the way to sign in', async ({
  page,
}) => {
  const response = await page.goto('/account');
  expect(response?.status()).toBe(200);
  expectEveryHeader(response!.headers());
  expect(response!.headers()['cache-control']).toBe('no-store');
  await expectAPage(page, 'Your account');
  await expect(page.getByRole('main').getByRole('paragraph')).toHaveText([
    signedOut,
  ]);
  await expectNoViolation(page);
  await page.getByRole('main').getByRole('link', {name: 'Sign in'}).click();
  await expect(page).toHaveURL('/sign-in');
});

test('a browser that runs scripts keeps the account’s address when a session ends and when it signs out', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_scripted');
  await page.getByRole('button', {name: 'End this session'}).click();
  await expect(page.locator('.sessions > li')).toHaveCount(1);
  await expect(page).toHaveURL('/account');
  await page.getByRole('button', {name: 'Sign out'}).click();
  await expect(page.getByRole('main')).toContainText(signedOut);
  await expect(page).toHaveURL('/account');
  expect(await cookieNames(page)).not.toContain('__Host-riffle_session');
});

// The scan is itself a script, so it reads each step in a browser that runs them.
test('no step of signing in has an accessibility violation an automated scan can find', async ({
  page,
}) => {
  await askForLink(page, 'reader@example');
  await expect(page.getByRole('alert')).toBeVisible();
  await expectNoViolation(page);
  await askForLink(page);
  await expectAPage(page, 'Check your email');
  await expectNoViolation(page);

  await page.goto('/sign-in/link?token=rfl_new_scanned');
  await expectNoViolation(page);
  await page.getByRole('button', {name: 'Sign in'}).click();
  await page.getByLabel('Your age, in years').fill('12');
  await expectNoViolation(page);
  await page.getByRole('button', {name: 'Make my account'}).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await expectNoViolation(page);

  await signIn(page, 'rfl_known_scanned');
  await expectNoViolation(page);
});

test.describe('with JavaScript off', () => {
  test.use({javaScriptEnabled: false});

  test('an emailed link signs in: asked for, opened, and redeemed only by the button', async ({
    page,
  }) => {
    await page
      .context()
      .addCookies([{name: 'another', value: 'cookie', url: servers.released}]);
    await askForLink(page, 'opened@example.com');
    await expectAPage(page, 'Check your email');
    await expect(page.getByRole('main')).toContainText(
      'Riffle sent a sign-in link to opened@example.com.',
    );
    await expect(page.getByRole('main')).toContainText(
      'this page does not say whether the address has an account',
    );
    const asked = service.seen.findLast(
      request =>
        request.path === '/email-links' &&
        request.body.email === 'opened@example.com',
    )!;
    // The service judges the browser's own request: its name, and where it came from.
    expect(asked.headers).toMatchObject({
      'user-agent': expect.stringContaining('Chrome'),
      origin: servers.released,
      'sec-fetch-site': 'same-origin',
    });
    expect(asked.headers.cookie).toBeUndefined();
    expect(await page.context().cookies()).toContainEqual(
      expect.objectContaining({
        name: '__Host-riffle_link',
        httpOnly: true,
        secure: true,
        sameSite: 'Lax',
        path: '/',
      }),
    );

    const token = `rfl_known_reader-${Date.now()}`;
    const response = await page.goto(`/sign-in/link?token=${token}`);
    expectEveryHeader(response!.headers());
    expect(response!.headers()['cache-control']).toBe('no-store');
    await expectAPage(page, 'Finish signing in');
    await expect(page.getByRole('main').getByRole('button')).toHaveText([
      'Sign in',
    ]);
    await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
      'content',
      'noindex',
    );
    // Opening the link redeems nothing: a mail scanner opens links too.
    expect(redeemed(token)).toBe(0);

    await page.getByRole('button', {name: 'Sign in'}).click();
    await expectAPage(page, 'Finish signing in');
    await expect(page.getByRole('main').getByRole('paragraph')).toHaveText([
      'You are signed in. Go to your account.',
    ]);
    expect(redeemed(token)).toBe(1);
    await page.getByRole('link', {name: 'Go to your account'}).click();
    await expect(page).toHaveURL('/account');
    await expectAPage(page, 'Your account');
    await expect(page.getByRole('main')).toContainText(
      'You are signed in as reader@example.com.',
    );
    expect(await cookieNames(page)).toEqual(
      expect.arrayContaining(['__Host-riffle_session']),
    );
    expect(await cookieNames(page)).not.toContain('__Host-riffle_link');
    // The service is sent its own cookie and no other.
    const signedIn = await sentWith(page, '__Host-riffle_session');
    expect(signedIn.length).toBeGreaterThan(0);
    for (const request of signedIn) {
      expect(request.headers.cookie).toMatch(/^__Host-riffle_session=rfs_\w+$/);
    }
  });

  test('a link works once', async ({page}) => {
    await signIn(page, 'rfl_known_once', false);
    await openLink(page, 'rfl_known_once');
    await page.getByRole('button', {name: 'Sign in'}).click();
    await expectAPage(page, 'Finish signing in');
    await expect(page.getByRole('alert')).toHaveText(
      'This link was already used, has run out, or was never sent.',
    );
    await expect(page.getByRole('main').getByRole('button')).toHaveCount(0);
    await page.getByRole('link', {name: 'Ask for a new link'}).click();
    await expect(page).toHaveURL('/sign-in');
  });

  test('a link opened in a browser that did not ask for it is refused', async ({
    page,
  }) => {
    await page.goto('/sign-in/link?token=rfl_known_elsewhere');
    await page.getByRole('button', {name: 'Sign in'}).click();
    await expect(page.getByRole('alert')).toHaveText(
      'This link was asked for in another browser or app. Open it there, or ask for a new link in this browser.',
    );
    expect(await cookieNames(page)).toEqual([]);
  });

  test('a link with no token asks the service nothing', async ({page}) => {
    await markBrowser(page);
    await page.goto('/sign-in/link');
    await expect(page.getByRole('alert')).toHaveText(
      'This link was already used, has run out, or was never sent.',
    );
    await expect(page.getByRole('main').getByRole('button')).toHaveCount(0);
    expect(await sentWith(page, mark)).toEqual([]);
  });

  test('a new account is made only once an age is given', async ({page}) => {
    await openLink(page, 'rfl_new_player');
    await page.getByRole('button', {name: 'Sign in'}).click();
    await expectAPage(page, 'Finish signing in');
    await expect(page.getByRole('main')).toContainText(
      'Your answer is checked once and is not stored.',
    );
    const age = page.getByLabel('Your age, in years');
    await expect(age).toHaveAttribute('type', 'number');
    await expect(page.getByRole('alert')).toHaveCount(0);

    await age.fill('34');
    await page.getByRole('button', {name: 'Make my account'}).click();
    await page.getByRole('link', {name: 'Go to your account'}).click();
    await expect(page).toHaveURL('/account');
    await expect(page.getByRole('main')).toContainText(
      'You are signed in as player@example.com.',
    );
  });

  test('someone too young is told so, and is not signed in', async ({page}) => {
    await openLink(page, 'rfl_new_child');
    await page.getByRole('button', {name: 'Sign in'}).click();
    await page.getByLabel('Your age, in years').fill('12');
    await page.getByRole('button', {name: 'Make my account'}).click();
    await expectAPage(page, 'Finish signing in');
    await expect(page.getByRole('alert')).toHaveText(
      'You are not old enough to have a Riffle account.',
    );
    await expect(page.getByRole('main').getByRole('button')).toHaveCount(0);
    expect(await cookieNames(page)).not.toContain('__Host-riffle_session');
  });

  test('an address the service refuses is given back with the reason', async ({
    page,
  }) => {
    await askForLink(page, 'reader@example');
    await expectAPage(page, 'Sign in');
    const email = page.getByLabel('Email address');
    await expect(email).toHaveValue('reader@example');
    await expect(email).toHaveAttribute('aria-invalid', 'true');
    await expect(email).toHaveAccessibleDescription(
      'That is not an email address. Check it and try again.',
    );
  });

  test('too many attempts are told how long to wait', async ({page}) => {
    await askForLink(page, 'busy@example.com');
    await expect(page.getByRole('alert')).toHaveText(
      'Too many attempts. Try again in 2 minutes.',
    );
  });

  test('the account lists its sessions, ends another one, and signs out', async ({
    page,
  }) => {
    await signIn(page, 'rfl_known_owner', false);
    await expect(page.getByRole('heading', {level: 2})).toHaveText([
      'Passkeys',
      'Where you are signed in',
      'Stream overlays',
      'Sharing with Riffle’s statistics',
    ]);
    const main = page.getByRole('main');
    await expect(main).toContainText('This account has no passkey.');
    await expect(main).toContainText(
      'Adding a passkey needs JavaScript and a browser that supports passkeys.',
    );
    const sessions = page.locator('.sessions > li');
    await expect(sessions).toHaveCount(2);
    await expect(sessions.first()).toContainText('Chrome');
    await expect(sessions.first()).toContainText('This browser.');
    await expect(sessions.first()).toContainText('Network: 203.0.113.0/24.');
    await expect(sessions.first()).toContainText(
      /Signed in with an emailed link on \w+ \d+, \d{4}\./,
    );

    const end = page.getByRole('button', {name: 'End this session'});
    await expect(end).toHaveAccessibleDescription(/^Another browser/);
    await end.click();
    await expectAPage(page, 'Your account');
    await expect(sessions).toHaveCount(1);
    await expect(end).toHaveCount(0);

    await page.getByRole('button', {name: 'Sign out'}).click();
    await expect(main).toContainText(signedOut);
    expect(await cookieNames(page)).not.toContain('__Host-riffle_session');
    await page.goto('/account');
    await expect(main).toContainText(signedOut);
  });

  test('each kind of sharing is turned on and off on its own', async ({
    page,
  }) => {
    await signIn(page, 'rfl_known_sharer', false);
    await expectSharing(page, []);
    await sharingButton(page, 'Your match results').click();
    await expectSharing(page, ['Your match results']);
    await sharingButton(page, 'Your lists').click();
    await expectSharing(page, ['Your lists', 'Your match results']);
    await sharingButton(page, 'Your match results').click();
    await expectSharing(page, ['Your lists']);
  });

  test('the passkey button is not offered', async ({page}) => {
    await page.goto('/sign-in');
    await expect(
      page.getByRole('button', {name: 'Sign in with a passkey'}),
    ).toHaveCount(0);
    await expect(page.getByRole('main')).toContainText(
      'Signing in with a passkey needs JavaScript and a browser that supports passkeys.',
    );
  });
});

test.describe('with a passkey', () => {
  /** Gives the browser a passkey holder that answers every prompt. */
  async function holdPasskeys(page: Page) {
    const browser = await page.context().newCDPSession(page);
    await browser.send('WebAuthn.enable');
    await browser.send('WebAuthn.addVirtualAuthenticator', {
      options: {
        protocol: 'ctap2',
        transport: 'internal',
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        automaticPresenceSimulation: true,
      },
    });
  }

  test('an account adds a passkey, and the passkey signs in', async ({
    page,
  }) => {
    await holdPasskeys(page);
    await markBrowser(page);
    await signIn(page, 'rfl_known_keyholder');
    const response = await page.reload();
    expectEveryHeader(response!.headers());
    expect(response!.headers()['cache-control']).toBe('no-store');

    await page.getByLabel('A name for the passkey').fill('Test key');
    await page.getByRole('button', {name: 'Add a passkey'}).click();
    await expect(page.getByRole('status')).toHaveText('The passkey was added.');
    await expect(
      page.getByRole('listitem').filter({hasText: 'Test key'}),
    ).toContainText(/Added on \w+ \d+, \d{4}\./);
    await expectNoViolation(page);

    await page.getByRole('button', {name: 'Sign out'}).click();
    await page.getByRole('main').getByRole('link', {name: 'Sign in'}).click();
    await page.getByRole('button', {name: 'Sign in with a passkey'}).click();
    await expect(page).toHaveURL('/account');
    await expect(page.getByRole('main')).toContainText(
      'You are signed in as keyholder@example.com.',
    );
    // The script's requests reach the service as the browser's own.
    const finished = (await sentWith(page, mark)).findLast(
      request => request.path === '/passkeys/authentication/finish',
    )!;
    expect(finished.headers).toMatchObject({
      origin: servers.released,
      'sec-fetch-site': 'same-origin',
    });
  });

  test('a passkey no account holds does not sign in', async ({page}) => {
    await holdPasskeys(page);
    await page.goto('/sign-in');
    await page.getByRole('button', {name: 'Sign in with a passkey'}).click();
    // The holder has no passkey for the site, so the browser ends the prompt.
    await expect(page.getByRole('alert')).toHaveText(
      'The passkey was not used. The prompt was closed, or it ran out of time.',
    );
    await expect(page).toHaveURL('/sign-in');
  });

  test('adding a passkey after a sign-in that is no longer recent says to sign in again', async ({
    page,
  }) => {
    await holdPasskeys(page);
    await signIn(page, 'rfl_stale_returning');
    await page.getByLabel('A name for the passkey').fill('Test key');
    await page.getByRole('button', {name: 'Add a passkey'}).click();
    const refusal = page.getByRole('alert');
    await expect(refusal).toHaveText(
      'This needs a recent sign-in. Sign in again, then come back.',
    );
    await refusal.getByRole('link', {name: 'Sign in again'}).click();
    await expect(page).toHaveURL('/sign-in');
  });

  test('a browser without passkeys is not offered them', async ({page}) => {
    await page.addInitScript(() => {
      Reflect.deleteProperty(window, 'PublicKeyCredential');
    });
    await page.goto('/sign-in');
    await expect(page.getByRole('main')).toContainText(
      'Signing in with a passkey needs JavaScript and a browser that supports passkeys.',
    );
    await expect(
      page.getByRole('button', {name: 'Sign in with a passkey'}),
    ).toHaveCount(0);
  });
});
