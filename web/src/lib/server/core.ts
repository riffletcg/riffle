/**
 * The shared core on the site's server.
 *
 * A Worker may not compile WebAssembly from bytes it was handed, so the core's
 * module is imported compiled: the build hands it to the Worker beside the
 * Worker's code. It is imported when a page first needs it, and not when the
 * server's code is read, because the build reads that code under Node, which
 * would take the module for one of its own.
 */
import * as core from 'riffle-core';
import type {Core} from '../core.ts';

let loading: Promise<Core> | undefined;

/** Loads the core, once, and returns its functions. */
export function loadCore(): Promise<Core> {
  loading ??= import('riffle-core/pkg/riffle_core_bg.wasm?module').then(
    ({default: module}) => {
      core.initSync({module});
      return core;
    },
  );
  return loading;
}
