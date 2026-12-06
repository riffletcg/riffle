import {describe, expect, it} from 'vitest';
import english from '../../messages/en.json';
import {failed, problemWords, readProblem} from '#lib/problems.ts';
import {answer, refusal} from './browser.ts';

describe('a refusal the service sends', () => {
  it('is read as its code and the values of its message', async () => {
    const sent = answer(refusal(429, 'request.rate_limited', {retry_after: 7}));
    expect(await readProblem(sent)).toEqual({
      code: 'request.rate_limited',
      params: {retry_after: 7},
    });
  });

  it('has no values when the service gives none', async () => {
    const sent = answer(refusal(403, 'accounts.link_elsewhere'));
    expect(await readProblem(sent)).toEqual({
      code: 'accounts.link_elsewhere',
      params: {},
    });
  });

  it.each([
    ['is not a problem document', new Response('<h1>Bad gateway</h1>')],
    [
      'is a problem document that is not JSON',
      new Response('{', {
        headers: {'Content-Type': 'application/problem+json'},
      }),
    ],
    [
      'is a problem document with no code',
      new Response('{"title": "No"}', {
        headers: {'Content-Type': 'application/problem+json'},
      }),
    ],
  ])('is read as a failure when the answer %s', async (_case, sent) => {
    expect(await readProblem(sent)).toEqual(failed);
  });
});

describe('the words for a refusal', () => {
  const codes = Object.keys(english)
    .filter(key => key.startsWith('problem.'))
    .map(key => key.slice('problem.'.length));

  it.each(codes)('are the site’s own for %s', code => {
    expect(problemWords({code, params: {}}).id).toBe(`problem.${code}`);
  });

  it('are those of a failure for a code the site has no words for', () => {
    expect(problemWords({code: 'accounts.unheard_of', params: {}}).id).toBe(
      'problem.request.failed',
    );
  });

  it.each([
    [1, 1],
    [60, 1],
    [61, 2],
    [900, 15],
  ])('say a wait of %i seconds as %i minutes', (seconds, minutes) => {
    const problem = {
      code: 'request.rate_limited',
      params: {retry_after: seconds},
    };
    expect(problemWords(problem).values.minutes).toBe(minutes);
  });

  it('take only the values a message can show', () => {
    const problem = {
      code: 'accounts.too_young',
      params: {minimum_age: 13, nested: {a: 1}, missing: null},
    };
    expect(problemWords(problem).values).toEqual({minimum_age: 13, minutes: 1});
  });
});
