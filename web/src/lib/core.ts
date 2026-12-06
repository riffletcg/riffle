/**
 * The shared core, compiled to WebAssembly, loaded once by the pages that use
 * it: search on the device, the list editor, the collection, and photo import.
 * The same core answers in the apps and in the service, so a result here is
 * the result there.
 */
import init, * as core from 'riffle-core';
import wasm from 'riffle-core/pkg/riffle_core_bg.wasm?url';

export type Core = typeof core;

let loading: Promise<Core> | undefined;

/** Loads the core, once, and returns its functions. */
export function loadCore(): Promise<Core> {
  loading ??= init({module_or_path: wasm}).then(() => core);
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
