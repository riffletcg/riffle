import {execFileSync} from 'node:child_process';
import {readdirSync, readFileSync} from 'node:fs';
import ts from 'typescript';
import {beforeAll, describe, expect, it} from 'vitest';
import {links, site} from '#lib/site.ts';

const built = '.svelte-kit/cloudflare';

// What a built file may name. Anything else fails the test.
const allowed = [
  // Riffle's own address.
  site.origin,
  // The addresses a page links to. A reader goes there only by choosing to.
  ...Object.values(links),
  // The names of markup languages, which are labels and are never fetched.
  'http://www.w3.org/1999/xhtml',
  'http://www.w3.org/2000/svg',
  'http://www.w3.org/1998/Math/MathML',
  'http://www.w3.org/1999/xlink',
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
  return readdirSync(built, {recursive: true, encoding: 'utf8'})
    .map(file => `${built}/${file}`)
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
    for (const name of ['svelte', '@sveltejs/kit', 'intl-messageformat']) {
      expect(licences).toMatch(new RegExp(`^${name} [\\d.]+ \\(.+\\)$`, 'm'));
    }
    expect(licences).toContain('Permission is hereby granted');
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
