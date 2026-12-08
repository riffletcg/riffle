/**
 * The shared core, compiled to WebAssembly. The same core answers in the apps
 * and in the service, so a result here is the result there.
 *
 * A page asks the core through one dedicated worker, which downloads the core
 * once and keeps its work, such as a search over a whole game, off the page so
 * the page stays responsive. The worker loads the core with `loadCore`. A page
 * asks one of the core's own functions with `askCore`, which loads the core on
 * the page only where the browser has no workers, and only when it first asks;
 * it asks the calls of the modules that keep their state in the worker, such as
 * a game's search index, with `askWorker`.
 */
import wasm from 'riffle-core/pkg/riffle_core_bg.wasm?url';
import type {deviceCalls} from './catalog.ts';
import type {collectionCalls} from './collection.ts';
import type {listCalls} from './lists.ts';
import type {fieldCalls} from './statistics.ts';
import {sendTo, type Call} from './worker.ts';

export type Core = typeof import('riffle-core');

/** The names of the core's own functions, leaving out its classes, such as `SearchIndex`. */
export type CoreFunction = {
  [K in keyof Core]: Core[K] extends (...args: never[]) => unknown ? K : never;
}[keyof Core];

let loading: Promise<Core> | undefined;

/** Loads the core where this script runs, once, and returns its functions. */
export function loadCore(): Promise<Core> {
  // The core's script is fetched only here, so a page that asks the worker never downloads it.
  loading ??= import('riffle-core').then(async core => {
    await core.default({module_or_path: wasm});
    return core;
  });
  return loading;
}

/** Calls one of the core's functions by its name, as a worker is asked to. */
export async function callCore(
  name: string,
  args: unknown[],
): Promise<unknown> {
  const core = await loadCore();
  return (core[name as keyof Core] as (...args: unknown[]) => unknown)(...args);
}

/** Whether this browser can run the core in a worker; a server never does. */
export const workers = typeof Worker !== 'undefined';

let worker: Call | undefined;

/**
 * The page's one core worker, started the first time it is asked for. Every
 * caller on the page shares it, the signed-in browser's local database
 * included, so the core is downloaded once.
 */
export function coreWorker(): Call {
  worker ??= sendTo(
    new Worker(new URL('./core.worker.ts', import.meta.url), {type: 'module'}),
  );
  return worker;
}

/**
 * Asks one of the core's own functions by name: in the page's one worker
 * where the browser has workers, and on the page where it has none.
 */
export function askCore<K extends CoreFunction>(
  name: K,
  ...args: Parameters<Core[K]>
): Promise<Awaited<ReturnType<Core[K]>>> {
  return (workers ? coreWorker() : callCore)(name, args) as Promise<
    Awaited<ReturnType<Core[K]>>
  >;
}

// The calls of the modules that keep their work in the worker.
type DeviceCalls = typeof deviceCalls &
  typeof collectionCalls &
  typeof listCalls &
  typeof fieldCalls;
type Name = keyof DeviceCalls;
type Asked = {
  [K in Name]: DeviceCalls[K] extends (...args: infer A) => infer R
    ? (...args: A) => Promise<Awaited<R>>
    : never;
};

/** Asks the core's worker one of the calls of the modules that keep their work there, by name. */
export function askWorker<K extends Name>(
  name: K,
  ...args: Parameters<Asked[K]>
): ReturnType<Asked[K]> {
  return coreWorker()(name, args) as ReturnType<Asked[K]>;
}
