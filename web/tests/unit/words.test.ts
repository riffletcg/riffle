import {readdirSync, readFileSync} from 'node:fs';
import {parse} from 'svelte/compiler';
import {describe, expect, it} from 'vitest';

// The attributes whose text a reader sees or hears.
const spoken = new Set([
  'alt',
  'aria-description',
  'aria-label',
  'label',
  'placeholder',
  'title',
]);

const letters = /\p{L}/u;

interface Node {
  type?: string;
  name?: string;
  data?: string;
  value?: unknown;
  attributes?: unknown;
}

/** Returns the words written straight into a component's markup. */
function writtenWords(node: unknown): string[] {
  if (Array.isArray(node)) {
    return node.flatMap(writtenWords);
  }
  if (typeof node !== 'object' || node === null) {
    return [];
  }
  const {type, name, data, value, attributes, ...rest} = node as Node;
  switch (type) {
    case 'Text':
      return data && letters.test(data) ? [data.trim()] : [];
    case 'Attribute':
      return spoken.has(name ?? '') ? writtenWords(value) : [];
    case 'Component':
      // What a component is handed is a value for its script, not markup.
      return writtenWords(rest);
    default:
      return writtenWords([value, attributes, ...Object.values(rest)]);
  }
}

const components = readdirSync('src', {recursive: true, encoding: 'utf8'})
  .filter(file => file.endsWith('.svelte'))
  .map(file => `src/${file}`);

describe('the words a reader sees', () => {
  it.each(components)('in %s all come from the language files', file => {
    const {fragment} = parse(readFileSync(file, 'utf8'), {modern: true});
    expect(writtenWords(fragment)).toEqual([]);
  });

  it('are found by this test when a component writes its own', () => {
    const {fragment} = parse(
      '<Card title="card.title"><p>Hello</p><img alt="A picture" src="/picture.png" /></Card>',
      {modern: true},
    );
    expect(writtenWords(fragment)).toEqual(['Hello', 'A picture']);
  });
});
