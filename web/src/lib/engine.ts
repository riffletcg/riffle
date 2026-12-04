/**
 * The rules engine, compiled to WebAssembly, as the playtest page's worker
 * loads it. Only that worker imports this module, so no other page downloads
 * the engine. Every function takes and gives JSON text.
 */
import init, * as engine from 'riffle-engine';
import wasm from 'riffle-engine/pkg/riffle_engine_bindings_bg.wasm?url';

let loading: Promise<unknown> | undefined;

/** Calls one of the engine's functions by its name, loading the engine the first time. */
export async function callEngine(
  name: string,
  args: unknown[],
): Promise<unknown> {
  loading ??= init({module_or_path: wasm});
  await loading;
  return (
    engine[name as keyof typeof engine] as (...args: unknown[]) => unknown
  )(...args);
}
