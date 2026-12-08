import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import type {Plugin} from 'vite';

/** The module a page reads the rules engine's description of itself from. */
const name = 'virtual:riffle-engine-version';

/**
 * Serves the rules engine's `version()` as a module, read from its
 * WebAssembly as the site is built: the games it plays, what each plays, and
 * the policies and pilots that can play a seat. A page knows them without
 * downloading the engine, and the site keeps no list of the games of its own.
 */
export function engineVersion(): Plugin {
  const resolved = `\0${name}`;
  const wasm = fileURLToPath(
    new URL(
      '../engine/bindings/wasm/pkg/riffle_engine_bindings_bg.wasm',
      import.meta.url,
    ),
  );
  return {
    name: 'riffle:engine-version',
    resolveId: id => (id === name ? resolved : undefined),
    async load(id) {
      if (id !== resolved) {
        return undefined;
      }
      this.addWatchFile(wasm);
      const engine = await import('riffle-engine');
      engine.initSync({module: readFileSync(wasm)});
      return `export default ${engine.version()};`;
    },
  };
}
