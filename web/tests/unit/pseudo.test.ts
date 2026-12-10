import {describe, expect, it} from 'vitest';
import {loadCatalogue, Messages} from '#lib/i18n.ts';
import {accent, mirror} from '#lib/pseudo.ts';

describe('the accented test language', async () => {
  const messages = new Messages('en-XA', await loadCatalogue('en-XA'));

  it('accents and lengthens a word', () => {
    expect(accent('Promises')).toBe('Próómííséés');
  });

  it('changes a message’s words and leaves its values alone', () => {
    expect(messages.text('layout.title', {page: 'Data'})).toBe(
      'Data · Rííffléé',
    );
  });

  it('keeps a message’s branches', () => {
    expect(messages.text('error.title', {status: 404})).toBe(
      accent('Page not found'),
    );
  });

  it('keeps a message’s tags', () => {
    expect(messages.parts('error.home', ['home'])).toEqual([
      {tag: 'home', text: accent('Go to Riffle’s home page')},
    ]);
  });
});

describe('the right-to-left test language', async () => {
  const messages = new Messages('en-XB', await loadCatalogue('en-XB'));

  it('wraps a word so that it is drawn right to left', () => {
    expect(mirror('Data')).toBe('\u202eData\u202c');
  });

  it('is written right to left', () => {
    expect(messages.direction).toBe('rtl');
  });

  it('changes a message’s words and leaves its values alone', () => {
    expect(messages.text('error.status', {status: 404})).toBe(
      `${mirror('Error ')}404`,
    );
  });
});
