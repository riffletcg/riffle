import {readdirSync, readFileSync} from 'node:fs';
import {
  parse,
  TYPE,
  type MessageFormatElement,
} from '@formatjs/icu-messageformat-parser';
import {describe, expect, it} from 'vitest';
import {loadWords, sourceLocale} from '#lib/i18n.ts';
import {linkedFiles, linkedPages} from '#lib/navigation.ts';
import {links} from '#lib/site.ts';

const english = await loadWords(sourceLocale);
const messages = Object.entries(english);

function tags(elements: MessageFormatElement[]): string[] {
  return elements.flatMap(element => {
    switch (element.type) {
      case TYPE.tag:
        return [element.value, ...tags(element.children)];
      case TYPE.select:
      case TYPE.plural:
        return Object.values(element.options).flatMap(option =>
          tags(option.value),
        );
      default:
        return [];
    }
  });
}

const source = readdirSync('src', {recursive: true, encoding: 'utf8'})
  .filter(file => /\.(ts|svelte)$/.test(file))
  .map(file => readFileSync(`src/${file}`, 'utf8'))
  .join('\n');

describe('the English messages', () => {
  it.each(messages)('%s is well formed', (_key, message) => {
    expect(() => parse(message)).not.toThrow();
  });

  it.each(messages)(
    '%s links only to a place the site knows',
    (_key, message) => {
      const targets = {...links, ...linkedFiles, ...linkedPages};
      for (const tag of tags(parse(message))) {
        expect(targets).toHaveProperty(tag);
      }
    },
  );

  // A refusal's words are found by its code, as `problemWords` reads them.
  it.each(messages.filter(([key]) => !key.startsWith('problem.')))(
    '%s is shown somewhere',
    key => {
      expect(source).toMatch(
        new RegExp(`['"]${key.replaceAll('.', '\\.')}['"]`),
      );
    },
  );

  it.each(messages)('%s has typeset apostrophes', (_key, message) => {
    expect(message).not.toContain("'");
  });

  it('are each in one area’s file', () => {
    const keys = readdirSync(`messages/${sourceLocale}`).flatMap(file =>
      Object.keys(
        JSON.parse(readFileSync(`messages/${sourceLocale}/${file}`, 'utf8')),
      ),
    );
    expect(keys).toHaveLength(messages.length);
  });

  it('never use one tag for two places', () => {
    const tags = [links, linkedFiles, linkedPages].flatMap(Object.keys);
    expect(tags).toEqual([...new Set(tags)]);
  });

  it('give Wizards of the Coast’s notice word for word', () => {
    expect(english['notice.wizards']).toBe(
      'Riffle is unofficial Fan Content permitted under the Fan Content Policy. Not approved/endorsed by Wizards. Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC.',
    );
  });
});
