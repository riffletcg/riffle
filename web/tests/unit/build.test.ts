import {execFileSync} from 'node:child_process';
import {readdirSync, readFileSync} from 'node:fs';
import ts from 'typescript';
import {beforeAll, describe, expect, it} from 'vitest';
import {links, site} from '#lib/site.ts';

const built = '.svelte-kit/cloudflare';

// What a built file may name. Anything else fails the test.
const allowed = [
  // Riffle's own addresses: the site and its service.
  site.origin,
  site.api,
  // The addresses a page links to. A reader goes there only by choosing to.
  ...Object.values(links),
  // The names of markup languages, which are labels and are never fetched.
  'http://www.w3.org/1999/xhtml',
  'http://www.w3.org/2000/svg',
  'http://www.w3.org/1998/Math/MathML',
  'http://www.w3.org/1999/xlink',
  // The sitemap protocol's namespace, which names the format.
  // JSON-LD's vocabulary, which names the terms a dataset is described in.
  'https://schema.org',
  'http://www.sitemaps.org/schemas/sitemap/0.9',
  // The framework's stand-in base for reading a redirect's address. `.invalid`
  // is reserved (RFC 2606), so it can never be fetched.
  'https://sveltekit-redirect.invalid',
  // Where the framework's error messages send a developer to read more.
  'https://svelte.dev/',
  'https://standardschema.dev/',
].map(address => new URL(address));

function isAllowed(address: string): boolean {
  if (!URL.canParse(address)) {
    return false;
  }
  const {origin, pathname} = new URL(address);
  return allowed.some(
    entry => origin === entry.origin && pathname.startsWith(entry.pathname),
  );
}

/** Returns the text of a script's strings, leaving out its comments. */
function strings(code: string): string {
  const found: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isStringLiteralLike(node) || ts.isTemplateLiteralToken(node)) {
      found.push(node.text);
    }
    ts.forEachChild(node, visit);
  };
  visit(ts.createSourceFile('built.js', code, ts.ScriptTarget.Latest));
  return found.join('\n');
}

/** Returns the addresses a text names, with or without a scheme. */
function addresses(text: string): string[] {
  const named = text.matchAll(
    /(?:\b(?:https?|wss?):|(?<![\w:/.]))\/\/[\w-]+(?:\.[\w-]+)+[^\s"'`<>\\),]*/g,
  );
  return [...named].map(([address]) =>
    address.startsWith('//') ? `https:${address}` : address,
  );
}

// A source map is a record of the code for a debugger, and is never run.
const text = /\.(css|html|js|json|svg|txt)$|\/_headers$/;
// Other people's licences are quoted whole, and some name their authors' pages.
const quoted = /\/licences\.txt$/;

function files(): string[] {
  // A route may be named like a file, as `rules/sections.json` is; only files are read.
  return readdirSync(built, {recursive: true, withFileTypes: true})
    .filter(entry => entry.isFile())
    .map(entry => `${entry.parentPath}/${entry.name}`)
    .filter(file => text.test(file) && !quoted.test(file));
}

describe('the built site', () => {
  beforeAll(() => {
    // The test runner's own variables are kept out, so that this is the build
    // a release makes and not a build for tests.
    execFileSync('node_modules/.bin/vite', ['build'], {
      env: {PATH: process.env.PATH},
      stdio: 'pipe',
    });
  }, 120_000);

  it('has the pages’ files and the Worker', () => {
    expect(files().length).toBeGreaterThan(20);
    expect(files()).toContain(`${built}/client/_headers`);
    expect(files()).toContain(`${built}/worker/index.js`);
  });

  it('carries the licence of every package built into it', () => {
    const licences = readFileSync(`${built}/client/licences.txt`, 'utf8');
    // Scripts, the typeface, and crates compiled into the WebAssembly.
    for (const name of [
      'svelte',
      '@sveltejs/kit',
      'intl-messageformat',
      '@fontsource-variable/inter',
      'wasm-bindgen',
      'serde',
      'sqlite-wasm-rs',
    ]) {
      expect(licences).toMatch(new RegExp(`^${name} [\\d.]+ \\(.+\\)$`, 'm'));
    }
    expect(licences).toContain('Permission is hereby granted');
    expect(licences).toContain('SIL OPEN FONT LICENSE');
    expect(licences).toContain('Apache License');
  });

  it('names a security contact good for a month at least, and a year at most', () => {
    const contact = readFileSync(
      `${built}/client/.well-known/security.txt`,
      'utf8',
    );
    const expires = Date.parse(/^Expires: (.+)$/m.exec(contact)?.[1] ?? '');
    const days = (expires - Date.now()) / 86_400_000;
    expect(days, 'days until security.txt expires').toBeGreaterThan(30);
    // RFC 9116 asks for less than a year.
    expect(days, 'days until security.txt expires').toBeLessThan(366);
  });

  it('names no address besides Riffle’s own and the ones its pages link to', () => {
    const strangers = files().flatMap(file => {
      const content = readFileSync(file, 'utf8');
      return addresses(file.endsWith('.js') ? strings(content) : content)
        .filter(address => !isAllowed(address))
        .map(address => `${file}: ${address}`);
    });
    expect(strangers).toEqual([]);
  });

  it('would fail this test if a file named another site', () => {
    expect(
      addresses(
        strings(
          'const a = "https://cdn.example.com/a.js", b = `//fonts.example.net/b`;',
        ),
      ).filter(address => !isAllowed(address)),
    ).toEqual(['https://cdn.example.com/a.js', 'https://fonts.example.net/b']);
    expect(isAllowed(`${site.origin}.example.com/`)).toBe(false);
  });
});
