/** The rules engine's WebAssembly, loaded under Node for the tests, as the page's worker loads it. */
import {readFileSync} from 'node:fs';
import * as engine from 'riffle-engine';

engine.initSync({
  module: readFileSync(
    new URL(
      '../../../engine/bindings/wasm/pkg/riffle_engine_bindings_bg.wasm',
      import.meta.url,
    ),
  ),
});

export {engine};
