import {readdirSync, readFileSync} from 'node:fs';
import {
  parse,
  TYPE,
  type MessageFormatElement,
} from '@formatjs/icu-messageformat-parser';
import {describe, expect, it} from 'vitest';
import english from '../../messages/en.json';
import {linkedFiles, linkedPages} from '#lib/navigation.ts';
import {links} from '#lib/site.ts';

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

  it.each(messages)('%s is shown somewhere', key => {
    expect(source).toMatch(new RegExp(`['"]${key.replaceAll('.', '\\.')}['"]`));
  });

  it.each(messages)('%s has typeset apostrophes', (_key, message) => {
    expect(message).not.toContain("'");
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
