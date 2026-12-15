import {randomUUID} from 'node:crypto';
import type {Page} from '@playwright/test';
import {policyHeader, staticHeaders} from '#lib/headers.ts';
import {servers} from '../../playwright.config.ts';
import {startService, title} from './service.ts';
import {askForLink, makeKeys, openLink, signIn} from './stand-in-accounts.ts';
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
    /script-src 'self' 'wasm-unsafe-eval'( 'sha256-[^' ]+')+(;|$)/,
  );
  // The framework adds the hashes of its inline scripts to `script-src` alone.
  const scripts = /(script-src 'self' 'wasm-unsafe-eval')( 'sha256-[^' ]+')+/;
  expect(directives(headers[policy].replace(scripts, '$1'))).toEqual(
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

test('lists are made readable, so they can be shared by link, and made private again', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_linker');
  const lists = page.locator('form').filter({hasText: 'Share lists by link'});
  await expect(lists.getByRole('heading')).toContainText('Off');
  await lists.getByRole('button', {name: 'Turn on'}).click();
  await expect(lists.getByRole('heading')).toContainText('On');
  await expect(page.locator('#readable ~ .rows')).toContainText(
    'Every version of your lists',
  );
  // The scan counts a button the sticky header covers mid-scroll as too small, so it reads the page from the top.
  await page.evaluate(() => window.scrollTo(0, 0));
  await expectNoViolation(page);
  await lists.getByRole('button', {name: 'Stop'}).click();
  await expect(lists.getByRole('heading')).toContainText('Off');
  await expect(page.locator('#readable')).toHaveCount(0);
  const asked = (await sentWith(page, '__Host-riffle_session'))
    .filter(request => request.path.startsWith('/consents'))
    .map(request => `${request.method} ${decodeURIComponent(request.path)}`);
  expect(asked.filter(request => !request.startsWith('GET'))).toEqual([
    'POST /consents',
    'POST /consents',
    'DELETE /consents/server_readable:lists',
    'DELETE /consents/server_readable:list_versions',
  ]);
});

test('suggestions read lists only by a consent that names the model’s provider, and only while there is one', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_suggested');
  const suggestions = page
    .locator('form')
    .filter({hasText: 'Let suggestions read your lists'});
  await expect(suggestions).toContainText(
    'Riffle has no model provider yet, so suggestions cannot read your lists, and this cannot be turned on.',
  );
  await expect(suggestions.getByRole('button')).toHaveCount(0);

  service.models.provider = 'Example Models';
  try {
    await page.reload();
    await expect(suggestions).toContainText(
      'Riffle sends them to Example Models to make suggestions; Example Models may not keep them or train on them.',
    );
    await suggestions.getByRole('button', {name: 'Turn on'}).click();
    await expect(suggestions.getByRole('heading')).toContainText('On');
    await expect(page.locator('#readable ~ .rows')).toContainText(
      'Your lists, for suggestions',
    );
    await page.evaluate(() => window.scrollTo(0, 0));
    await expectNoViolation(page);
  } finally {
    service.models.provider = null;
  }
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

test('a handle is claimed, hidden at once, verified by its code, and given up', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_claimer');
  const handles = page.locator('#handles').locator('..').locator('..');
  await expect(handles).toContainText('You have claimed no handle.');
  await expect(handles.getByLabel('Source').getByRole('option')).toHaveText([
    'Melee (Magic: The Gathering and Flesh and Blood)',
    'TopDeck (Magic: The Gathering)',
  ]);
  const titles = {melee: 'Melee', topdeck: 'TopDeck'};
  const claim = async (source: keyof typeof titles, handle: string) => {
    await handles.getByLabel('Source').selectOption(source);
    await handles.getByLabel('Your handle there').fill(handle);
    await handles.getByRole('button', {name: 'Claim the handle'}).click();
    await expect(handles).toContainText(`${handle} at ${titles[source]}`);
  };
  const row = (text: string) =>
    handles.getByRole('listitem').filter({hasText: text});

  await claim('melee', 'someone');
  await expect(row('someone at Melee')).toContainText('Hidden');
  await expect(row('someone at Melee')).toContainText(
    'Put this code on your profile at Melee, then check it:',
  );
  await expect(row('someone at Melee').locator('code')).toHaveText(
    /^riffle-proof_\w+$/,
  );
  await expect(
    row('someone at Melee').getByRole('link', {
      name: 'https://melee.example/players/someone',
    }),
  ).toHaveAttribute('href', 'https://melee.example/players/someone');
  await expectNoViolation(page);
  await row('someone at Melee')
    .getByRole('button', {name: 'Check the code'})
    .click();
  await expect(handles.getByRole('alert')).toHaveText(
    'Riffle read your profile at the source and did not find the code. Check that the code is on the profile, saved, and public, then try again.',
  );

  await claim('topdeck', 'elsewhere');
  await row('elsewhere at TopDeck')
    .getByRole('button', {name: 'Check the code'})
    .click();
  await expect(handles.getByRole('alert')).toHaveText(
    'Riffle cannot check handles from this source yet. The handle stays hidden while you keep the claim.',
  );

  await claim('melee', 'provenplayer');
  await row('provenplayer at Melee')
    .getByRole('button', {name: 'Check the code'})
    .click();
  await expect(handles.getByRole('status')).toHaveText(
    'Riffle found the code, so the handle is verified as yours.',
  );
  await expect(row('provenplayer at Melee')).toContainText('Verified');
  await expect(
    row('provenplayer at Melee').getByRole('button', {name: 'Check the code'}),
  ).toHaveCount(0);
  await expectNoViolation(page);

  await row('someone at Melee')
    .getByRole('button', {name: 'Give up the claim'})
    .click();
  await expect(handles).not.toContainText('someone at Melee');
});

test('before a players release, a handle is claimed at a source named in words, and hidden', async ({
  page,
}) => {
  await signIn(page, 'rfl_known_early_claimer');
  const handles = page.locator('#handles').locator('..').locator('..');
  await expect(handles).toContainText('Riffle cannot check any source yet.');
  await handles.getByLabel('Source').fill('melee');
  await handles.getByLabel('Your handle there').fill('someone');
  await handles.getByRole('button', {name: 'Claim the handle'}).click();
  const row = handles
    .getByRole('listitem')
    .filter({hasText: 'someone at melee'});
  await expect(row).toContainText('Hidden');
  await expect(row.getByRole('link')).toHaveCount(0);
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
    const given = new Set(await cookieNames(page));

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

    // The privacy notice names every cookie signing in gave this browser.
    for (const name of await cookieNames(page)) {
      given.add(name);
    }
    given.delete('another');
    await page.goto('/privacy');
    for (const name of given) {
      await expect(page.getByRole('main')).toContainText(name);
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

  test('a service that sends no email says so, and points to a passkey', async ({
    page,
  }) => {
    service.mail.on = false;
    try {
      await askForLink(page, 'unmailed@example.com');
      await expect(page.getByRole('alert')).toHaveText(
        'Riffle sends no email yet, so nothing was sent. If you have added a passkey, sign in with it instead.',
      );
    } finally {
      service.mail.on = true;
    }
  });

  test('the account lists its sessions, ends another one, and signs out', async ({
    page,
  }) => {
    await signIn(page, 'rfl_known_owner', false);
    await expect(page.getByRole('heading', {level: 2})).toHaveText([
      'Passkeys',
      'Unlocking on a new device',
      'Where you are signed in',
      'Personal tokens',
      'Outside apps',
      'Your handles in tournament results',
      'Stream overlays',
      'Sharing with Riffle’s statistics',
      'Your data',
      'Security events',
      'Access log',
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
  /**
   * Gives the browser a passkey holder that answers every prompt, and that
   * derives a secret from a passkey when asked to hold such passkeys.
   */
  async function holdPasskeys(page: Page, hasPrf = false) {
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
        ...(hasPrf ? {hasPrf} : {}),
      },
    });
  }

  /** Adds a passkey on the account page. */
  async function addPasskey(page: Page) {
    await page.getByLabel('A name for the passkey').fill('Test key');
    await page.getByRole('button', {name: 'Add a passkey'}).click();
    await expect(page.getByText('The passkey was added.')).toBeVisible();
  }

  /** Goes to the account page without loading it afresh, so the tab keeps its keys. */
  async function toAccount(page: Page) {
    await page.locator('a[href="/account"]').first().click();
    await expect(page).toHaveURL('/account');
  }

  test('an account exports, then erases, everything once a passkey confirms it is the owner', async ({
    page,
  }) => {
    await holdPasskeys(page);
    await signIn(page, 'rfl_known_eraser');
    await addPasskey(page);
    await page.getByRole('button', {name: 'Sign out'}).click();
    // A sign-in too old for export or erasure.
    await signIn(page, 'rfl_stale_eraser-2');

    const data = page.locator('#data').locator('..').locator('..');
    await page.getByRole('button', {name: 'Export my data'}).click();
    await expect(page.getByRole('alert')).toHaveText(
      'This needs a recent sign-in. Sign in again, then come back.',
    );
    await expectNoViolation(page);
    await page
      .getByRole('button', {name: 'Confirm it’s you with a passkey'})
      .click();
    await expect(
      page.getByText('You signed in again. Try once more.'),
    ).toBeVisible();

    const downloading = page.waitForEvent('download');
    await page.getByRole('button', {name: 'Export my data'}).click();
    const file = await downloading;
    expect(file.suggestedFilename()).toMatch(
      /^riffle-account-\d{4}-\d{2}-\d{2}\.json$/,
    );
    const {readFile} = await import('node:fs/promises');
    const exported = JSON.parse(await readFile((await file.path())!, 'utf8'));
    expect(exported).toMatchObject({
      format: 'riffle-export',
      areas: {accounts: {email: 'eraser@example.com'}},
    });
    await expect(data.getByRole('status').first()).toHaveText(
      'Your export was downloaded.',
    );

    await page
      .getByLabel('Type your address, eraser@example.com, to confirm')
      .fill('eraser@example.com');
    await page.getByRole('button', {name: 'Erase my account'}).click();
    await expect(page.getByRole('main')).toContainText(
      'Your account was erased, and this browser’s copy of your data with it.',
    );
    await expectNoViolation(page);
    await page.goto('/account');
    await expect(page.getByRole('main')).toContainText(signedOut);
    const asked = (await sentWith(page, '__Host-riffle_session')).map(
      request => `${request.method} ${request.path}`,
    );
    expect(asked).toContain('POST /erasure');
  });

  test('a second browser unlocks by the approval of one already unlocked', async ({
    page,
    browser,
  }) => {
    await signIn(page, 'rfl_known_approver');
    await page.goto('/collection');
    await makeKeys(page);
    await toAccount(page);
    await expect(
      page.getByText('No new device is waiting for approval.'),
    ).toBeVisible();

    const other = await (await browser.newContext()).newPage();
    await signIn(other, 'rfl_known_approver-2');
    await other.goto('/collection');
    await other.getByRole('button', {name: 'Ask another device'}).click();
    const code = (await other.locator('.code').textContent())!.trim();
    expect(code).toMatch(/^\d{4} \d{4}$/);
    await expectNoViolation(other);

    await page.getByRole('button', {name: 'Check for new devices'}).click();
    const waiting = page.locator('li').filter({hasText: 'A device asked on'});
    await expect(waiting).toContainText(code);
    await expectNoViolation(page);
    await waiting.getByRole('button', {name: 'Approve'}).click();
    await expect(
      page.getByText('The device was approved. It unlocks in a moment.'),
    ).toBeVisible();

    await expect(
      other.getByRole('heading', {name: 'Waiting for approval'}),
    ).toHaveCount(0, {timeout: 15_000});
    await expect(
      other.getByRole('button', {name: 'Ask another device'}),
    ).toHaveCount(0);
    await other.context().close();
  });

  test('a passkey that derives a secret unlocks a tab', async ({page}) => {
    await holdPasskeys(page, true);
    await signIn(page, 'rfl_known_prfholder');
    await addPasskey(page);
    await page.goto('/collection');
    const words = await makeKeys(page);
    await toAccount(page);
    await page
      .getByRole('button', {name: 'Set up a passkey to unlock'})
      .click();
    const outcome = page
      .getByText('The passkey now unlocks your data on a new device.')
      .or(page.getByRole('alert'));
    await expect(outcome).toBeVisible();
    // A browser whose holder derives no secret says so, and unlocks another way.
    test.skip(
      await page.getByRole('alert').isVisible(),
      'this browser’s virtual passkey holder derives no secret',
    );
    await expect(
      page.getByText('Unlocks your data.', {exact: true}),
    ).toBeVisible();
    await expectNoViolation(page);

    // A tab loaded afresh holds no keys, and the passkey opens them again.
    await page.goto('/collection');
    await page.getByRole('button', {name: 'Unlock with a passkey'}).click();
    await expect(
      page.getByRole('button', {name: 'Unlock with a passkey'}),
    ).toHaveCount(0);
    expect(words.split(' ')).toHaveLength(24);
  });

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
    await expect(
      page.getByRole('status').filter({hasText: 'The passkey was added.'}),
    ).toBeVisible();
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

test.describe('an app asking to act for an account', () => {
  const asking = (scope: string, resource?: string) =>
    `/oauth/authorize?${new URLSearchParams({
      response_type: 'code',
      client_id: 'app',
      redirect_uri: `${servers.released}/`,
      scope,
      state: 's1',
      code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
      code_challenge_method: 'S256',
      ...(resource ? {resource} : {}),
    })}`;

  test('is shown what it asks for and what allowing makes readable, and is sent back with a code', async ({
    page,
  }) => {
    await signIn(page, 'rfl_known_appuser');
    await page.goto(
      asking('collection:read lists:read', 'http://localhost:8790/mcp'),
    );
    await expectAPage(page, 'Allow Deck Helper?');
    const main = page.getByRole('main');
    await expect(main).toContainText(
      'this app can use Riffle agent tools as you',
    );
    await expect(main.getByRole('listitem')).toContainText([
      'Collection: read',
      'Lists: read',
      'The cards you own',
      'Your binders',
    ]);
    await expect(main).toContainText(
      'The app calls itself Deck Helper, which nobody has checked. It sends you back to localhost:8791.',
    );
    await expect(main).toContainText('Unverified app');
    await expectNoViolation(page);

    await page.getByRole('button', {name: 'Allow', exact: true}).click();
    await expect(page).toHaveURL(
      `${servers.released}/?code=rfgc_code&state=s1`,
    );
    await page.goto('/account');
    const apps = page.locator('#apps').locator('..').locator('..');
    await expect(apps).toContainText('Deck Helper');
    await expect(apps).toContainText('Unverified app');
    await expect(apps).toContainText('Uses Riffle agent tools.');
  });

  test('an app Riffle checked is named so, and allowing it needs a recent sign-in', async ({
    page,
  }) => {
    await signIn(page, 'rfl_stale_allower');
    await page.goto(
      asking('lists:read').replace('client_id=app', 'client_id=checked'),
    );
    await expectAPage(page, 'Allow Table Timer?');
    const main = page.getByRole('main');
    await expect(main).toContainText(
      'Riffle has checked this app, which calls itself Table Timer. It sends you back to localhost:8791.',
    );
    await expect(main).not.toContainText('Unverified app');
    await page.getByRole('button', {name: 'Allow', exact: true}).click();
    await expect(page.getByRole('alert')).toHaveText(
      'This needs a recent sign-in. Sign in again, then come back.',
    );
    await expect(
      page.getByRole('link', {
        name: 'Or sign in again by email, then come back here',
      }),
    ).toBeVisible();
    await expectNoViolation(page);
    await page.goto('/account');
    await expect(
      page.locator('#apps').locator('..').locator('..'),
    ).toContainText('No outside app acts for this account.');
  });

  test('an app the service does not know sends nobody anywhere', async ({
    page,
  }) => {
    await signIn(page, 'rfl_known_appuser-2');
    const address = asking('lists:read').replace(
      'client_id=app',
      'client_id=nope',
    );
    await page.goto(address);
    await expect(page.getByRole('alert')).toBeVisible();
    await expect(
      page.getByRole('button', {name: 'Allow', exact: true}),
    ).toHaveCount(0);
    expect(page.url()).toBe(`${servers.released}${address}`);
  });

  test('a signed-out reader signs in by email and comes back to the request', async ({
    page,
  }) => {
    const address = asking('lists:read');
    await page.goto(address);
    await expectNoViolation(page);
    await page.getByRole('main').getByRole('link', {name: 'Sign in'}).click();
    await page.getByLabel('Email address').fill('returner@example.com');
    await page.getByRole('button', {name: 'Email me a link'}).click();
    await page.goto('/sign-in/link?token=rfl_known_returner');
    await page.getByRole('button', {name: 'Sign in'}).click();
    await expect(page).toHaveURL(address);
    await expectAPage(page, 'Allow Deck Helper?');
  });
});
