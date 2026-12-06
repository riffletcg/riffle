import {picture} from '../fixtures/release.ts';
import {expect, expectNoViolation, openRunning, test} from './site.ts';

const photo = (name: string) => ({
  name,
  mimeType: 'image/png',
  buffer: Buffer.from(picture(name)),
});

test('an index made by a method the core cannot make says so, and takes no photo', async ({
  page,
}) => {
  await openRunning(page, '/mtg/photos');
  await expect(page.getByRole('status')).toHaveText(
    /was made by a method this version of Riffle cannot make fingerprints by/,
  );
  await expect(page.getByLabel('Choose photos')).toBeDisabled();
});

test('a picture an index was made from is named, or asked about, in the browser', async ({
  page,
}) => {
  const requests: string[] = [];
  await openRunning(page, '/fab/photos');
  await expect(page.getByRole('status')).toContainText(
    'recognises a picture only when it is one of the files the index was made from',
  );
  await expect(page.getByRole('status')).toContainText(
    'This browser cannot read the printed text on a card',
  );
  // The page has read the index and the cards' names by now, so any request
  // from here on would carry a photo away.
  page.on('request', request => requests.push(request.url()));
  const choose = page.getByLabel('Choose photos');
  await choose.setInputFiles(photo('anothos.png'));
  await expect(page.locator('[aria-live="polite"]')).toHaveText(
    'Recognised Anothos.',
  );
  await choose.setInputFiles(photo('bravo.png'));
  await expect(page.getByRole('group', {name: /bravo\.png/})).toContainText(
    'Two cards look alike.',
  );
  await page
    .getByRole('button', {name: /^Bravo, Showstopper/})
    .first()
    .click();
  await expect(page.getByRole('main')).toContainText(
    'bravo.png: Bravo, Showstopper (your choice).',
  );
  await expectNoViolation(page);
  expect(requests).toEqual([]);
});
