import {startService} from './service.ts';
import {personAt} from './stand-in-accounts.ts';
import type {Page} from '@playwright/test';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

// The stand-in service listens on one port, so these tests share one worker.
test.describe.configure({mode: 'default'});

let service: Awaited<ReturnType<typeof startService>>;

test.beforeAll(async () => {
  service = await startService();
});

test.afterAll(async () => {
  await service.close();
});

// Each test has people of its own, so the tests can be repeated against one stand-in.
let runs = 0;
const named = (name: string) => `${name}${++runs}`;

/** Fills a copyright notice, as a claimant does, with every statement ticked unless one is named. */
async function fillNotice(page: Page, unticked?: string) {
  await page
    .getByLabel('The work you hold the copyright in')
    .fill('My article on burn decks');
  await page.getByLabel('Your full name').fill('Ada Claimant');
  await page.getByLabel('Your phone number').fill('+1 555 0100');
  await page.getByLabel('Your email address').fill('ada@example.com');
  await page
    .getByLabel('Your postal address')
    .fill('1 Main Street\nSpringfield');
  for (const statement of [
    'I believe in good faith',
    'The information in this notice',
  ]) {
    if (statement !== unticked) {
      await page.getByLabel(statement).check();
    }
  }
  await page.getByLabel('Your signature').fill('Ada Claimant');
}

/** What a claimant sends the service, as the notice form sends it. */
const noticeOf = (kind: string, target_id: string) => ({
  kind,
  target_id,
  work: 'My article on burn decks',
  claimant_name: 'Ada Claimant',
  claimant_address: '1 Main Street',
  claimant_phone: '+1 555 0100',
  claimant_email: 'ada@example.com',
  good_faith: true,
  accurate: true,
  signature: 'Ada Claimant',
});

/** Asks the stand-in's moderation something as one account, as that account's browser would. */
const asked = (user: string, method: string, path: string, sent = {}) =>
  service.moderation.answer(
    () => user,
    method,
    new URL(`/v1/moderation${path}`, 'http://localhost'),
    sent,
  );

/** A list someone shared, and the address of the page that reports it. */
function sharedList(author: string) {
  const authorId = service.idOf(author);
  const id = service.moderation.show('lists.list', authorId, 'Burn, by me');
  return {
    id,
    authorId,
    report: `/report?kind=lists.list&id=${id}&author=${authorId}`,
  };
}

test.describe('reporting', () => {
  test('a signed-in reader reports a list and blocks its author', async ({
    browser,
  }) => {
    const author = named('author');
    const list = sharedList(author);
    const reader = await personAt(browser, named('reader'));
    await openRunning(reader, list.report);
    await expect(
      reader.getByRole('group', {name: 'You are reporting a list. Why?'}),
    ).toBeVisible();
    await reader.getByLabel('Spam').check();
    await reader.getByRole('button', {name: 'Send the report'}).click();
    await expect(reader.getByRole('status')).toHaveText(
      'Your report was received.',
    );
    await reader.getByRole('button', {name: 'Block them'}).click();
    await expect(reader.getByRole('status')).toHaveText('You blocked them.');
    await expectNoViolation(reader);

    await reader.getByRole('link', {name: 'People you blocked'}).click();
    const blocked = reader.getByRole('list', {name: 'Blocked'});
    await expect(blocked).toContainText(`Member ${list.authorId.slice(0, 8)}`);
    await expectNoViolation(reader);
    await reader.getByRole('button', {name: /^Unblock/}).click();
    await expect(reader.getByRole('status')).toHaveText(
      'They are no longer blocked.',
    );
    await expect(reader.getByRole('main')).toContainText(
      'You have blocked no one.',
    );
    await reader.context().close();
  });

  test('a report works with JavaScript off', async ({browser}) => {
    const list = sharedList(named('author'));
    const reader = await personAt(browser, named('reader'), false);
    await reader.goto(list.report);
    await reader.getByLabel('Abuse').check();
    await reader.getByRole('button', {name: 'Send the report'}).click();
    await expect(reader.getByRole('status')).toHaveText(
      'Your report was received.',
    );
    await reader.context().close();
  });

  test('a signed-out reader is asked to sign in, and can send a copyright notice without', async ({
    page,
  }) => {
    const list = sharedList(named('author'));
    await page.goto(list.report);
    await expect(page.getByRole('main')).toContainText(
      'You are not signed in. Sign in to report what someone wrote.',
    );
    await page.getByRole('link', {name: 'Send a copyright notice'}).click();
    await expect(page.getByRole('main')).toContainText(
      'Your notice is about a list.',
    );
    await fillNotice(page);
    await expectNoViolation(page);
    await page.getByRole('button', {name: 'Send the notice'}).click();
    await expect(page.getByRole('status')).toHaveText(
      /Your notice was received\. Its number is [\da-f-]{36}\.$/,
    );
    await expectNoViolation(page);
  });

  test('a notice with a statement left unticked is refused, naming it', async ({
    page,
  }) => {
    const list = sharedList(named('author'));
    await page.goto(`/report/copyright?kind=lists.list&id=${list.id}`);
    await fillNotice(page, 'The information in this notice');
    // A browser that checks no field sends the form as it is.
    await page.locator('form[action$="&/notice"]').evaluate(form => {
      (form as HTMLFormElement).noValidate = true;
    });
    await page.getByRole('button', {name: 'Send the notice'}).click();
    await expect(page.getByRole('alert')).toHaveText(
      'Tick the statement that your notice is accurate and that you may act for the owner. The law asks for it.',
    );
  });

  test('the author is told at once, reads the notice, and answers it with a counter-notice', async ({
    browser,
    page,
  }) => {
    const author = named('author');
    const list = sharedList(author);
    await page.goto(`/report/copyright?kind=lists.list&id=${list.id}`);
    await fillNotice(page);
    await page.getByRole('button', {name: 'Send the notice'}).click();
    await expect(page.getByRole('status')).toContainText('Its number is');

    const writer = await personAt(browser, author);
    await openRunning(writer, '/notifications');
    const told = writer
      .getByRole('list', {name: 'Your notifications'})
      .getByRole('listitem')
      .filter({hasText: 'copyright notice'});
    await expect(told).toContainText(
      'Ada Claimant sent a copyright notice about a list you wrote, saying it copies My article on burn decks. It is hidden until this is settled.',
    );
    await told.getByRole('link', {name: 'Open'}).click();
    const main = writer.getByRole('main');
    await expect(main).toContainText('Received');
    await expect(main).toContainText('My article on burn decks');
    // The claimant's address, phone, and email are never shown to the author.
    await expect(main).not.toContainText('ada@example.com');
    await expect(main).not.toContainText('Main Street');
    await expectNoViolation(writer);

    await writer.getByLabel('Your full name').fill('Bea Author');
    await writer.getByLabel('Your phone number').fill('+1 555 0199');
    await writer.getByLabel('Your postal address').fill('2 High Street');
    await writer.getByLabel('Under penalty of perjury').check();
    await writer.getByLabel('I consent to the jurisdiction').check();
    await writer.getByLabel('Your signature').fill('Bea Author');
    await writer.getByRole('button', {name: 'Send the counter-notice'}).click();
    await expect(writer.getByRole('status')).toHaveText(
      'Your counter-notice was received, and is sent on to the person who sent the notice.',
    );
    await expect(main).toContainText('Answered by a counter-notice');
    await expect(main).toContainText('Shown again on');
    await expect(
      writer.getByRole('button', {name: 'Send the counter-notice'}),
    ).toHaveCount(0);
    await expectNoViolation(writer);
    await writer.context().close();
  });

  test('three upheld notices end an author’s posting, and say so', async ({
    browser,
  }) => {
    const author = named('author');
    const staff = named('staff');
    service.moderation.staff.add(service.idOf(staff));
    for (const shown of [1, 2, 3].map(() => sharedList(author).id)) {
      const {takedown_id} = service.moderation.notice(
        noticeOf('lists.list', shown),
      );
      asked(
        service.idOf(staff),
        'POST',
        `/staff/takedowns/${takedown_id}/decide`,
        {
          upheld: true,
        },
      );
    }
    const writer = await personAt(browser, author);
    await openRunning(writer, '/people');
    await writer.getByLabel('Handle').fill(author);
    await writer.getByLabel('Name shown to others').fill('Bea');
    await writer.getByRole('button', {name: 'Save my profile'}).click();
    await expect(writer.getByRole('alert')).toHaveText(
      'You can no longer post anything others can read: three copyright notices about what you wrote were upheld. You can still read Riffle and keep your own collection and lists.',
    );
    await writer.context().close();
  });

  test('the content policy is a page anyone can read', async ({page}) => {
    await page.goto('/report/policy');
    await expect(page.getByRole('heading', {level: 1})).toHaveText(
      'Content policy',
    );
    await expect(
      page.getByRole('link', {name: 'support@riffle.gg'}),
    ).toHaveAttribute('href', 'mailto:support@riffle.gg');
    // The service says how long the oldest held text has waited.
    await expect(page.getByRole('main')).toContainText(
      /(waiting for a person now|waiting for a person has waited)/,
    );
    await expectNoViolation(page);
  });
});

test.describe('the staff pages', () => {
  test('are reachable only with the staff role', async ({browser, page}) => {
    expect((await page.goto('/staff'))?.status()).toBe(404);
    const reader = await personAt(browser, named('reader'), false);
    expect((await reader.goto('/staff'))?.status()).toBe(404);
    await reader.context().close();
  });

  test('decide on a reported list and read its reports', async ({browser}) => {
    const list = sharedList(named('author'));
    const reader = await personAt(browser, named('reader'), false);
    await reader.goto(list.report);
    await reader.getByLabel('Illegal').check();
    await reader.getByRole('button', {name: 'Send the report'}).click();
    await expect(reader.getByRole('status')).toHaveText(
      'Your report was received.',
    );
    await reader.context().close();

    const name = named('staff');
    service.moderation.staff.add(service.idOf(name));
    const staff = await personAt(browser, name);
    await openRunning(staff, '/staff');
    const held = staff
      .getByRole('list', {name: 'Held texts'})
      .getByRole('listitem')
      .filter({hasText: list.authorId.slice(0, 8)});
    await expect(held).toContainText('Burn, by me');
    await expect(held).toContainText('Reported');
    await expectNoViolation(staff);

    await held.getByRole('link', {name: 'Read the reports'}).click();
    await expect(staff.getByRole('list', {name: 'Reports'})).toContainText(
      'Illegal',
    );
    await expectNoViolation(staff);
    await staff.getByRole('link', {name: 'Back to the held texts'}).click();
    await held.getByRole('button', {name: 'Remove it'}).click();
    await expect(staff.getByRole('status')).toHaveText(
      'The text was removed, and its author told.',
    );
    await expect(held).toHaveCount(0);
    await staff.context().close();
  });
});

test.describe('copyright notices and closed accounts, for staff', () => {
  test('a countered notice shows what each side sent, waits to be sent on by hand, and is marked gone to court', async ({
    browser,
  }) => {
    const author = named('author');
    const authorId = service.idOf(author);
    const {takedown_id} = service.moderation.notice(
      noticeOf('lists.list', sharedList(author).id),
    );
    // Without a mail provider, the counter-notice waits for staff to send it on.
    service.mail.on = false;
    try {
      asked(authorId, 'POST', `/takedowns/${takedown_id}/counter-notice`, {
        name: 'Bea Author',
        address: '2 High Street',
        phone: '+1 555 0199',
        mistake: true,
        consent: true,
        signature: 'Bea Author',
      });
    } finally {
      service.mail.on = true;
    }

    const name = named('staff');
    service.moderation.staff.add(service.idOf(name));
    const staff = await personAt(browser, name);
    await openRunning(staff, '/staff');
    const notice = staff
      .getByRole('list', {name: 'Copyright notices'})
      .getByRole('listitem')
      .filter({hasText: takedown_id});
    await expect(notice).toContainText('Answered by a counter-notice');
    await expect(notice).toContainText('1 Main Street');
    await expect(notice).toContainText('2 High Street');
    await expect(notice).toContainText(
      'Not yet: Riffle sends no email, so send it by hand, then mark it sent.',
    );
    await expectNoViolation(staff);

    await notice.getByRole('button', {name: 'Mark it sent on by hand'}).click();
    await expect(staff.getByRole('status')).toHaveText(
      'The counter-notice is marked as sent on.',
    );
    await expect(
      notice.getByRole('button', {name: 'Mark it sent on by hand'}),
    ).toHaveCount(0);
    await notice
      .getByRole('button', {name: 'The claimant went to court'})
      .click();
    await expect(staff.getByRole('status')).toContainText(
      'The claimant is marked as gone to court',
    );
    await expect(notice).toContainText('In court');
    await expect(notice).not.toContainText('Shown again on');
    await staff.context().close();

    const writer = await personAt(browser, author);
    await openRunning(writer, '/notifications');
    await expect(
      writer.getByRole('list', {name: 'Your notifications'}),
    ).toContainText(
      'The person who sent a copyright notice about a list you wrote told Riffle they went to court',
    );
    await writer.context().close();
  });

  test('close an account, whose owner reads why and may still export, and nothing else', async ({
    browser,
  }) => {
    const subject = named('subject');
    const subjectId = service.idOf(subject);
    service.setProfile(subject, {
      handle: subject,
      display_name: 'Subject',
      public: true,
    });
    const name = named('staff');
    service.moderation.staff.add(service.idOf(name));
    const staff = await personAt(browser, name);
    await openRunning(staff, `/people/${subject}`);
    await expect(staff.getByRole('heading', {level: 1})).toContainText(
      'Subject',
    );
    await openRunning(staff, `/staff/accounts/${subjectId}`);
    await expect(staff.getByRole('main')).toContainText(subjectId);
    await expectNoViolation(staff);
    await staff.getByLabel('Why').fill('Selling counterfeit cards.');
    await staff.getByRole('button', {name: 'Close the account'}).click();
    await expect(staff.getByRole('status')).toContainText(
      'The account is closed. Its owner can export their data until',
    );
    // A second closure is refused.
    await openRunning(staff, `/staff/accounts/${subjectId}`);
    await staff.getByLabel('Why').fill('Again.');
    await staff.getByRole('button', {name: 'Close the account'}).click();
    await expect(staff.getByRole('alert')).toHaveText(
      'This account is closed already.',
    );
    // A closed account's profile is hidden from everyone else at once.
    const hidden = await staff.goto(`/people/${subject}`);
    expect(hidden?.status()).toBe(404);
    await staff.context().close();

    const owner = await personAt(browser, subject);
    const main = owner.getByRole('main');
    await expect(main).toContainText('Riffle closed your account on');
    await expect(main).toContainText('Selling counterfeit cards.');
    await expect(main).toContainText(
      'You can still export your data, below, until',
    );
    await expect(
      owner.getByRole('button', {name: 'Export my data'}),
    ).toBeVisible();
    await expect(owner.getByLabel('New email address')).toHaveCount(0);
    await expectNoViolation(owner);
    await openRunning(owner, '/notifications');
    await expect(main).toContainText(
      'Riffle closed your account, so it can do nothing else here.',
    );
    await expectNoViolation(owner);
    await owner.context().close();
  });
});

test.describe('notifications', () => {
  test('a signed-out reader is asked to sign in, and sees no count', async ({
    page,
  }) => {
    await openRunning(page, '/notifications');
    await expect(page.getByRole('main')).toContainText(
      'You are not signed in. Sign in to see your notifications.',
    );
    await openRunning(page, '/trades');
    await expect(page.getByText(/new notification/)).toHaveCount(0);
  });

  test('are counted beside the header, listed, and marked read', async ({
    browser,
  }) => {
    const name = named('reader');
    const id = service.idOf(name);
    service.notifications.notify(id, 'trading.offered', {trade_id: 'x'});
    service.notifications.notify(id, 'events.judge_called', {
      event_id: 'e',
      round: 2,
      table_no: 7,
    });
    service.notifications.notify(id, 'moderation.decision', {
      kind: 'lists.list',
      decision: 'removed',
    });
    const reader = await personAt(browser, name);
    await openRunning(reader, '/trades');
    await reader.getByRole('link', {name: '3 new notifications'}).click();

    const listed = reader.getByRole('list', {name: 'Your notifications'});
    await expect(listed.getByRole('listitem')).toHaveCount(3);
    await expect(listed).toContainText(
      'Riffle’s staff looked at a list you wrote, and removed it.',
    );
    await expect(listed).toContainText(
      'A judge was called to table 7 in round 2.',
    );
    await expectNoViolation(reader);

    await listed
      .getByRole('listitem')
      .filter({hasText: 'You were offered a trade.'})
      .getByRole('button', {name: 'Mark as read'})
      .click();
    await expect(listed.getByText('New', {exact: true})).toHaveCount(2);
    await reader.getByRole('button', {name: 'Mark all as read'}).click();
    await expect(listed.getByText('New', {exact: true})).toHaveCount(0);
    await openRunning(reader, '/trades');
    await expect(reader.getByText(/new notification/)).toHaveCount(0);
    await reader.context().close();
  });

  test('a handle someone else verified links to the account’s handle claims', async ({
    browser,
  }) => {
    const name = named('reader');
    service.notifications.notify(service.idOf(name), 'accounts.handle_taken', {
      handle: 'FixtureFan',
      source: 'mtgtop8',
    });
    const reader = await personAt(browser, name);
    await openRunning(reader, '/notifications');
    const notice = reader
      .getByRole('list', {name: 'Your notifications'})
      .getByRole('listitem');
    await expect(notice).toHaveText(
      /Someone else verified a claim to the handle FixtureFan at mtgtop8, so its results no longer link to your profile\./,
    );
    await expect(notice.getByRole('link', {name: 'Open'})).toHaveAttribute(
      'href',
      '/account#handles',
    );
    await reader.context().close();
  });

  test('are also sent by email or a webhook, each stopped again', async ({
    browser,
  }) => {
    const reader = await personAt(browser, named('reader'));
    await openRunning(reader, '/notifications');
    await reader.getByLabel('Notifications about').selectOption({
      label: 'Trades offered to you',
    });
    await reader.getByRole('button', {name: 'Add'}).click();
    await expect(reader.getByRole('status')).toHaveText(
      'You will be told by email.',
    );
    const channels = reader.getByRole('list', {name: 'Other ways to be told'});
    await expect(channels).toContainText('Trades offered to you, by Email');

    await reader.getByLabel('Webhook', {exact: true}).check();
    await reader
      .getByLabel('Webhook address')
      .fill('https://hooks.example.com/riffle');
    await reader.getByRole('button', {name: 'Add'}).click();
    await expect(reader.getByRole('main')).toContainText(
      'Copy it now: it is not shown again.',
    );
    await expect(channels).toContainText('Everything, by Webhook');
    await expectNoViolation(reader);

    await channels
      .getByRole('listitem')
      .filter({hasText: 'by Email'})
      .getByRole('button', {name: 'Stop'})
      .click();
    await expect(reader.getByRole('status')).toHaveText(
      'That channel was stopped.',
    );
    await expect(channels.getByRole('listitem')).toHaveCount(1);
    await reader.context().close();
  });

  test('are not sent by email while the service sends no email, and say so', async ({
    browser,
  }) => {
    const reader = await personAt(browser, named('reader'));
    await openRunning(reader, '/notifications');
    service.mail.on = false;
    try {
      await reader.getByRole('button', {name: 'Add'}).click();
      await expect(reader.getByRole('alert')).toHaveText(
        'Riffle cannot tell you that way yet. Every notification is still listed on this page.',
      );
      await expectNoViolation(reader);
    } finally {
      service.mail.on = true;
    }
    await reader.context().close();
  });
});
