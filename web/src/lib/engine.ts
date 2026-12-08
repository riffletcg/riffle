/**
 * The rules engine, compiled to WebAssembly, as the playtest page's worker
 * loads it. Only that worker imports this module, so no other page downloads
 * the engine. Every function takes and gives JSON text.
 */
import init, {coverage, reset, run, step, version} from 'riffle-engine';
import wasm from 'riffle-engine/pkg/riffle_engine_bindings_bg.wasm?url';

/** The engine's functions the page calls, by their names. */
export const functions = {coverage, reset, run, step, version};
export type Functions = typeof functions;

let loading: Promise<unknown> | undefined;

/** Calls one of the engine's functions by its name, loading the engine the first time. */
export async function callEngine(
  name: string,
  args: unknown[],
): Promise<string> {
  if (!Object.hasOwn(functions, name)) {
    throw new Error(`The engine has no function called ${name}.`);
  }
  loading ??= init({module_or_path: wasm});
  await loading;
  // A call arrives from the page as a message, so its arguments are known only by its name.
  const call = functions[name as keyof Functions] as (
    ...args: unknown[]
  ) => string;
  return call(...args);
}
