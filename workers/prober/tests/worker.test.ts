import {type Miniflare, Response} from 'miniflare';
import {afterEach, expect, test} from 'vitest';

import {type Outside, start} from '../../testing/runtime.ts';

/** The health address prober/wrangler.jsonc names. */
const HEALTH = 'https://api.riffle.gg/v1/health';
const CHECK = 'https://monitor.example.com/ping/a-secret-id';
const SET = {CHECK_URL: CHECK, ANSWER_SECONDS: 0.2};

let worker: Miniflare;

afterEach(async () => {
  await worker.dispose();
});

/** Run the prober once, and return how the run ended and what it asked. */
async function probe(
  bindings: Record<string, string | number>,
  outside: Outside,
): Promise<[string, string[]]> {
  const asked: string[] = [];
  worker = await start(
    'prober',
    request => {
      asked.push(request.url);
      return outside(request);
    },
    bindings,
  );
  const run = await (await worker.getWorker()).scheduled({});
  return [run.outcome, asked];
}

test('a good answer from the service is told to the monitor, once', async () => {
  expect(await probe(SET, () => new Response('ok'))).toEqual([
    'ok',
    [HEALTH, CHECK],
  ]);
});

test('the service is asked as a client it accepts: named, with a contact, for JSON', async () => {
  const sent: Record<string, Record<string, string>> = {};
  await probe(SET, request => {
    sent[request.url] = Object.fromEntries(request.headers);
    return new Response('ok');
  });
  const agent = 'riffle-prober (+https://github.com/riffletcg/riffle)';
  expect(sent[HEALTH]).toMatchObject({
    accept: 'application/json',
    'user-agent': agent,
  });
  expect(sent[CHECK]).toMatchObject({'user-agent': agent});
});

test('an answer that is not a good one is not told, so the monitor hears nothing', async () => {
  const unwell = () => new Response('down', {status: 503});
  expect(await probe(SET, unwell)).toEqual(['ok', [HEALTH]]);
});

test('a service that sends the prober elsewhere is not well', async () => {
  const moved = () =>
    new Response(null, {status: 302, headers: {Location: `${HEALTH}/2`}});
  expect(await probe(SET, moved)).toEqual(['ok', [HEALTH]]);
});

test('a service that does not answer in time is not well', async () => {
  const silent = () => new Promise<Response>(() => {});
  expect(await probe(SET, silent)).toEqual(['ok', [HEALTH]]);
});

test('with no check set, nothing is asked', async () => {
  expect(await probe({}, () => new Response('ok'))).toEqual(['ok', []]);
});

test('a monitor that refuses the telling ends the run with an error', async () => {
  const refuses: Outside = request =>
    new Response('', {status: request.url === CHECK ? 404 : 200});
  expect(await probe(SET, refuses)).toEqual(['exception', [HEALTH, CHECK]]);
});
