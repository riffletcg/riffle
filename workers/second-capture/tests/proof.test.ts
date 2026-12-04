import {expect, test} from 'vitest';

import {objects} from '../proof/measure.ts';

test('the objects a tail prints one after another are read as they complete', () => {
  const first = JSON.stringify({outcome: 'ok', logs: [{message: ['a } b']}]});
  const second = JSON.stringify({said: 'a "quoted" {brace', n: {deep: 1}});
  const [whole, rest] = objects(`${first}\n${second.slice(0, 20)}`);
  expect(whole).toEqual([JSON.parse(first)]);
  const [more, left] = objects(rest + second.slice(20) + '\n');
  expect([more, left.trim()]).toEqual([[JSON.parse(second)], '']);
});
