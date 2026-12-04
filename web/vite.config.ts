import {readdirSync, readFileSync, writeFileSync} from 'node:fs';
import adapter from '@sveltejs/adapter-cloudflare';
import {sveltekit} from '@sveltejs/kit/vite';
import {defineConfig, type Plugin} from 'vite';
import {contentSecurityPolicy, headersFile} from './src/lib/headers.ts';

/**
 * Writes the static files' headers before each build.
 *
 * Cloudflare serves a static file without running the Worker, so the file's
 * headers cannot come from the server hook. The adapter copies `_headers`
 * beside the built files, and Cloudflare reads it there.
 */
function staticFileHeaders(): Plugin {
  return {
    name: 'riffle:static-file-headers',
    apply: 'build',
    buildStart() {
      writeFileSync('_headers', headersFile());
    },
  };
}

/**
 * Writes the licences of the packages built into the site beside its files.
 *
 * Their licences ask that the notice travels with every copy of the code, and
 * a reader's browser is given a copy. The list is read from what the build
 * bundled, so it cannot fall behind the dependencies.
 */
function bundledLicences(): Plugin {
  return {
    name: 'riffle:bundled-licences',
    apply: 'build',
    generateBundle(_options, bundle) {
      const modules = Object.values(bundle).flatMap(file =>
        file.type === 'chunk' ? file.moduleIds : [],
      );
      const folders = new Set(
        modules.flatMap(
          id => /^.*\/node_modules\/(?:@[^/]+\/)?[^/]+/.exec(id) ?? [],
        ),
      );
      const notices = [...folders].sort().map(folder => {
        const {name, version, license} = JSON.parse(
          readFileSync(`${folder}/package.json`, 'utf8'),
        );
        const file = readdirSync(folder).find(file =>
          /^licen[cs]e/i.test(file),
        );
        const text = file
          ? readFileSync(`${folder}/${file}`, 'utf8').trim()
          : '';
        return `${name} ${version} (${license})\n\n${text}`;
      });
      this.emitFile({
        type: 'asset',
        fileName: 'licences.txt',
        source: notices.join('\n\n\n') + '\n',
      });
    },
  };
}

/**
 * Compiles a `.wasm?module` import while the development server runs.
 *
 * The build hands such a module to the Worker as it is, since a Worker may not
 * compile WebAssembly itself. The development server renders pages under
 * Node, which may, so here the import is compiled where it is read.
 */
function compiledWasm(): Plugin {
  return {
    name: 'riffle:compiled-wasm',
    apply: 'serve',
    enforce: 'pre',
    load(id) {
      if (id.endsWith('.wasm?module')) {
        const file = JSON.stringify(id.slice(0, -'?module'.length));
        return [
          "import {readFileSync} from 'node:fs';",
          `export default new WebAssembly.Module(readFileSync(${file}));`,
        ].join('\n');
      }
      return undefined;
    },
  };
}

export default defineConfig({
  // The core's worker is a module, as the pages' own scripts are.
  worker: {format: 'es'},
  plugins: [
    staticFileHeaders(),
    bundledLicences(),
    compiledWasm(),
    sveltekit({
      adapter: adapter(),
      compilerOptions: {runes: true},
      csp: {mode: 'nonce', directives: contentSecurityPolicy},
    }),
  ],
});
