import {type Miniflare, Response} from 'miniflare';
import {afterEach, expect, test} from 'vitest';

import {type Outside, start} from '../../testing/runtime.ts';

const HEALTH = 'https://service.example.com/health';
const CHECK = 'https://monitor.example.com/ping/a-secret-id';
const SET = {HEALTH_URL: HEALTH, CHECK_URL: CHECK, ANSWER_SECONDS: 0.2};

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

test('with no health address or no check set, nothing is asked', async () => {
  const good = () => new Response('ok');
  expect(await probe({}, good)).toEqual(['ok', []]);
  await worker.dispose();
  expect(await probe({HEALTH_URL: HEALTH}, good)).toEqual(['ok', []]);
  await worker.dispose();
  expect(await probe({CHECK_URL: CHECK}, good)).toEqual(['ok', []]);
});

test('a monitor that refuses the telling ends the run with an error', async () => {
  const refuses: Outside = request =>
    new Response('', {status: request.url === CHECK ? 404 : 200});
  expect(await probe(SET, refuses)).toEqual(['exception', [HEALTH, CHECK]]);
});
