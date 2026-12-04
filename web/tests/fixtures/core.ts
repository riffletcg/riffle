/** The core's WebAssembly, loaded under Node for the tests, as a browser loads it. */
import {readFileSync} from 'node:fs';
import * as core from 'riffle-core';

core.initSync({
  module: readFileSync(
    new URL(
      '../../../core/bindings/wasm/pkg/riffle_core_bg.wasm',
      import.meta.url,
    ),
  ),
});

export {core};
