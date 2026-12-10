import {readFileSync} from 'node:fs';
import {picture} from '../fixtures/recognition.ts';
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

test('a photo of a card is read from its pixels and named, or asked about, in the browser', async ({
  page,
}) => {
  const requests: string[] = [];
  await openRunning(page, '/fab/photos');
  await expect(page.getByRole('status')).toContainText(
    'take each card alone, upright, and filling the picture',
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

  // The cards download as collection.csv, written by the core.
  const download = page.waitForEvent('download');
  await page.getByRole('button', {name: 'Download collection.csv'}).click();
  const file = readFileSync((await (await download).path())!, 'utf8');
  expect(file).toMatch(
    /\n[0-9a-f-]{36},fab,WTR040,Anothos,WTR,alpha,WTR040,,,,,,normal,en,NM,1,/,
  );
  expect(file).toContain(',fab,WTR001,"Bravo, Showstopper",');
});
