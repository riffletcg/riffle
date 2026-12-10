import {readdirSync, readFileSync} from 'node:fs';
import {parse} from 'svelte/compiler';
import {describe, expect, it} from 'vitest';

// The attributes whose text a reader sees or hears.
const spoken = new Set([
  'alt',
  'aria-description',
  'aria-label',
  'aria-placeholder',
  'aria-roledescription',
  'aria-valuetext',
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
  expression?: Expression;
}

interface Expression {
  type: string;
  value?: unknown;
  operator?: string;
  left?: Expression;
  right?: Expression;
  consequent?: Expression;
  alternate?: Expression;
  quasis?: Array<{value: {cooked: string}}>;
  expressions?: Expression[];
}

/**
 * Returns the strings an expression shows as they are written. A string it
 * hands to a call, such as a message's key, is not shown, and is left out.
 */
function shownStrings(node: Expression | undefined): string[] {
  switch (node?.type) {
    case 'Literal':
      return typeof node.value === 'string' ? [node.value] : [];
    case 'TemplateLiteral':
      return [
        ...node.quasis!.map(quasi => quasi.value.cooked),
        ...node.expressions!.flatMap(shownStrings),
      ];
    case 'ConditionalExpression':
      return [node.consequent, node.alternate].flatMap(shownStrings);
    case 'LogicalExpression':
      return [node.left, node.right].flatMap(shownStrings);
    case 'BinaryExpression':
      return node.operator === '+'
        ? [node.left, node.right].flatMap(shownStrings)
        : [];
    default:
      return [];
  }
}

/** Returns the words written straight into a component's markup. */
function writtenWords(node: unknown): string[] {
  if (Array.isArray(node)) {
    return node.flatMap(writtenWords);
  }
  if (typeof node !== 'object' || node === null) {
    return [];
  }
  const {type, name, data, value, attributes, expression, ...rest} =
    node as Node;
  switch (type) {
    case 'Text':
      return data && letters.test(data) ? [data.trim()] : [];
    case 'ExpressionTag':
    case 'HtmlTag':
      return shownStrings(expression)
        .filter(text => letters.test(text))
        .map(text => text.trim());
    case 'Attribute':
      return spoken.has(name ?? '') ? writtenWords(value) : [];
    case 'Component':
      // What a component is handed is a value for its script, not markup.
      return writtenWords(rest);
    default:
      return writtenWords([
        value,
        attributes,
        expression,
        ...Object.values(rest),
      ]);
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
      [
        '<Card title="card.title">',
        '<p>Hello</p>',
        "<p>{open ? 'Close' : t('menu.open')}</p>",
        '<img alt="A picture" src="/picture.png" />',
        "<button aria-label={`Page ${number}`} class={wide ? 'wide' : ''}>",
        "{count ?? 'None'}",
        '</button>',
        '</Card>',
      ].join(''),
      {modern: true},
    );
    expect(writtenWords(fragment)).toEqual([
      'Hello',
      'Close',
      'A picture',
      'Page',
      'None',
    ]);
  });
});
