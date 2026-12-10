/**
 * The shared core in the page's one dedicated worker. It answers the core's
 * own functions by name, the searches `catalog.ts` answers over a game's
 * search dataset, which it downloads and keeps here, and the matching and
 * naming of cards `collection.ts` and `lists.ts` answer over the same
 * datasets, and the expected win rates the metagame page weighs over matches
 * it resamples once and keeps here. It is also where the browser lends the
 * core storage that outlasts the page, so a signed-in browser's local
 * database survives a reload.
 */
import {deviceCalls} from './catalog.ts';
import {collectionCalls} from './collection.ts';
import {callCore} from './core.ts';
import {listCalls} from './lists.ts';
import {fieldCalls} from './statistics.ts';
import {answerCalls} from './worker.ts';

const calls = {
  ...deviceCalls,
  ...collectionCalls,
  ...listCalls,
  ...fieldCalls,
};

answerCalls((name, args) =>
  Object.hasOwn(calls, name)
    ? (
        calls[name as keyof typeof calls] as (
          ...args: unknown[]
        ) => Promise<unknown>
      )(...args)
    : callCore(name, args),
);
