import {execFileSync} from 'node:child_process';
import {readdirSync, readFileSync, writeFileSync} from 'node:fs';
import {dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import adapter from '@sveltejs/adapter-cloudflare';
import {sveltekit} from '@sveltejs/kit/vite';
import {defineConfig, type Plugin, type Rolldown} from 'vite';
import {engineVersion} from './engine-version.ts';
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

/** A package built into the site: its name, version, and licence, and its licence files' texts. */
interface Notice {
  title: string;
  texts: string[];
}

/** Returns the texts of a package's licence and notice files. */
function licenceTexts(folder: string): string[] {
  return readdirSync(folder, {withFileTypes: true})
    .filter(
      entry =>
        entry.isFile() &&
        /^(licen[cs]e|copying|copyright|notice)/i.test(entry.name),
    )
    .map(entry => entry.name)
    .sort()
    .map(file =>
      readFileSync(`${folder}/${file}`, 'utf8').replaceAll('\r\n', '\n').trim(),
    );
}

/** Returns the npm packages whose code or files a bundle carries. */
function packageNotices(bundle: Rolldown.OutputBundle): Notice[] {
  const sources = Object.values(bundle).flatMap(file =>
    file.type === 'chunk' ? file.moduleIds : file.originalFileNames,
  );
  const folders = new Set(
    sources.flatMap(
      id => /^.*\/node_modules\/(?:@[^/]+\/)?[^/]+/.exec(id) ?? [],
    ),
  );
  return [...folders].map(folder => {
    const {name, version, license} = JSON.parse(
      readFileSync(`${folder}/package.json`, 'utf8'),
    );
    return {
      title: `${name} ${version} (${license})`,
      texts: licenceTexts(folder),
    };
  });
}

/** What Cargo says of a crate. */
interface Crate {
  name: string;
  version: string;
  license: string | null;
  // Where the crate came from; Riffle's own crates have none.
  source: string | null;
  manifest_path: string;
}

/**
 * Returns the downloaded Rust crates a bundle's WebAssembly carries.
 *
 * wasm-bindgen names a module after its crate's library, as in
 * `riffle_core_bg.wasm`. Cargo lists what that crate compiles in, built for
 * the browser with its `wasm` feature as the bindings' generate scripts build
 * it, and where each crate's files are. Riffle's own crates are left out:
 * they are the site's own code, under the site's own licence.
 */
function crateNotices(bundle: Rolldown.OutputBundle): Notice[] {
  const crates = new Set(
    Object.keys(bundle).flatMap(file => {
      const library = /(\w+)_bg[.-][\w-]+\.wasm$/.exec(file)?.[1];
      return library ? [library.replaceAll('_', '-')] : [];
    }),
  );
  const cargo = (...args: string[]) =>
    execFileSync('cargo', [...args, '--locked'], {
      cwd: fileURLToPath(new URL('..', import.meta.url)),
      encoding: 'utf8',
      maxBuffer: 1 << 28,
    });
  const built = new Set(
    [...crates].flatMap(crate =>
      cargo(
        'tree',
        ...['--package', crate, '--features', 'wasm'],
        ...['--target', 'wasm32-unknown-unknown', '--edges', 'normal'],
        ...['--prefix', 'none', '--format', '{p}'],
      )
        .split('\n')
        .map(line => line.split(' ', 2).join(' ')),
    ),
  );
  if (built.size === 0) {
    return [];
  }
  const {packages} = JSON.parse(cargo('metadata', '--format-version', '1')) as {
    packages: Crate[];
  };
  return packages
    .filter(
      crate => crate.source && built.has(`${crate.name} v${crate.version}`),
    )
    .map(crate => ({
      title: `${crate.name} ${crate.version} (${crate.license})`,
      texts: licenceTexts(dirname(crate.manifest_path)),
    }));
}

/**
 * Returns the notices as one text.
 *
 * Many packages carry the same licence file word for word, so each text is
 * written once, after the name of every package that carries it. A package
 * with no licence file is named alone.
 */
function noticesFile(notices: Notice[]): string {
  const covered = new Map<string, string[]>();
  for (const {title, texts} of notices) {
    for (const text of texts.length ? texts : ['']) {
      covered.set(text, [...(covered.get(text) ?? []), title]);
    }
  }
  const sections = [...covered].map(([text, titles]) =>
    [titles.sort().join('\n'), text].filter(Boolean).join('\n\n'),
  );
  return sections.sort().join('\n\n\n') + '\n';
}

/**
 * Writes the licences of the packages built into the site beside its files.
 *
 * Their licences ask that the notice travels with every copy of the code, and
 * a reader's browser is given a copy: of the npm packages' scripts and files,
 * such as the typeface, and of the Rust crates compiled into the WebAssembly.
 * The list is read from what the build bundled, so it cannot fall behind the
 * dependencies.
 */
function bundledLicences(): Plugin {
  return {
    name: 'riffle:bundled-licences',
    apply: 'build',
    generateBundle(_options, bundle) {
      // The service worker is built after the pages into the same folder, and
      // carries no package the pages do not; its notices would replace theirs.
      if ('service-worker.js' in bundle) {
        return;
      }
      this.emitFile({
        type: 'asset',
        fileName: 'licences.txt',
        source: noticesFile([
          ...packageNotices(bundle),
          ...crateNotices(bundle),
        ]),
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

// A language's words, in a file for each area of the site, as `messages/en/cards.json`.
const words = /[\\/]messages[\\/]([^\\/]+)[\\/][^\\/]+\.json$/;

export default defineConfig({
  // The core's worker is a module, as the pages' own scripts are.
  worker: {format: 'es'},
  build: {
    rolldownOptions: {
      output: {
        // A page reads every area's words in its language at once, so each
        // language's words are built into one file.
        codeSplitting: {
          groups: [
            {
              debugName: 'words',
              test: words,
              name: id => `words-${words.exec(id)?.[1]}`,
            },
          ],
        },
      },
    },
  },
  plugins: [
    staticFileHeaders(),
    bundledLicences(),
    compiledWasm(),
    engineVersion(),
    sveltekit({
      adapter: adapter(),
      compilerOptions: {runes: true},
      csp: {mode: 'hash', directives: contentSecurityPolicy},
      // The worker shows pushes, so it is registered only when a reader turns them on.
      serviceWorker: {register: false},
    }),
  ],
});
