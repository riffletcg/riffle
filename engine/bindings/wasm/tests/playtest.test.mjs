// The engine as the browser runs it: the WebAssembly build gives the answers the native
// build gives, byte for byte, refuses what it cannot use with the same codes, and plays
// games one decision at a time. Run `../generate` first, then `node --test tests/`.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync, readdirSync} from 'node:fs';
import {test} from 'node:test';

import * as bindings from '../pkg/riffle_engine_bindings.js';

const {initSync, record, reset, step, version} = bindings;

initSync({
  module: readFileSync(
    new URL('../pkg/riffle_engine_bindings_bg.wasm', import.meta.url),
  ),
});

const engine = new URL('../../../', import.meta.url);
/** A file's text, by its path from `engine/`. */
const text = (path) => readFileSync(new URL(path, engine), 'utf8');
const sha256 = (value) => createHash('sha256').update(value).digest('hex');

/** A game's behaviours as the repository keeps them, as `run` takes them. */
function behaviours(game) {
  const folder = `behaviours/${game}/`;
  const names = readdirSync(new URL(folder, engine)).filter(
    (name) => name.endsWith('.json') && name !== 'manifest.json',
  );
  const documents = Object.fromEntries(
    names.sort().map((name) => [name, text(folder + name)]),
  );
  return {manifest: text(folder + 'manifest.json'), documents};
}

/** A game's stand-in catalog, named as a catalog release names itself. */
function catalog(game) {
  const file = text(`contracts/fixtures/${game}.json`);
  const {names, products} = JSON.parse(file);
  const named = {
    dataset: 'catalog',
    version: 'fixture.2',
    manifest_sha256: sha256(file),
    names,
  };
  return products === undefined ? named : {...named, products};
}

/**
 * Magic's behaviours as the platform publishes them: the release manifest, naming the
 * catalog release they were built from by its digest, and each document at
 * `behaviours/<item>.json`.
 */
function published(catalog) {
  const {documents} = behaviours('mtg');
  const release = {
    manifest_version: '2.0.0',
    dataset: 'behaviours',
    version: '0.20261202.0',
    build_id: '20261202T130000Z-c0ffeec',
    created: '2026-12-02T13:00:00Z',
    built_from: [{dataset: 'catalog', version: 'fixture.2', manifest_sha256: catalog}],
    coverage: {feeds: [], excluded: [], behaviours: {mtg: {items_tested: 1.0}}},
  };
  return {
    release: JSON.stringify(release),
    documents: Object.fromEntries(
      Object.entries(documents).map(([name, text]) => ['behaviours/' + name, text]),
    ),
  };
}

const example = (name) => JSON.parse(text('contracts/examples/' + name));

/** What an example experiment reads, as `run` takes it. */
function inputs(name) {
  const definition = example(name);
  const file = (path) => text('contracts/examples/' + path);
  const inputs = {
    list: file(definition.list),
    catalog: file(definition.releases.catalog.path),
  };
  if (definition.releases.behaviours !== undefined) {
    inputs.behaviours = behaviours(definition.game);
  }
  if (definition.run.opponent !== undefined) {
    inputs.opponent = file(definition.run.opponent);
  }
  if (definition.run.recipe !== undefined) {
    inputs.format = file(definition.run.recipe);
  }
  return inputs;
}

/** Put a value at a JSON pointer, or take out what is there when the value is null. */
function put(value, pointer, given) {
  const parts = pointer.split('/').slice(1);
  const last = parts.pop();
  const parent = parts.reduce((inner, part) => inner[part], value);
  if (given !== null) {
    parent[last] = given;
  } else if (Array.isArray(parent)) {
    parent.splice(Number(last), 1);
  } else {
    delete parent[last];
  }
}

const sources = {
  file: text,
  document: (path) => JSON.parse(text(path)),
  json: (given) => JSON.stringify(resolve(given)),
  behaviours,
  catalog,
  example,
  inputs,
  published,
  reset: ([seed, setup]) => {
    const dealt = JSON.parse(reset(seed, JSON.stringify(resolve(setup))));
    assert.deepEqual(dealt.problems, []);
    return dealt.state;
  },
};

/** An argument of a case, made from what cases.json writes. */
function resolve(given) {
  if (Array.isArray(given)) {
    return given.map(resolve);
  }
  if (given === null || typeof given !== 'object') {
    return given;
  }
  const names = Object.keys(given).filter((name) => name !== 'set');
  const source = sources[names[0]];
  if (names.length !== 1 || source === undefined) {
    return Object.fromEntries(
      Object.entries(given).map(([name, value]) => [name, resolve(value)]),
    );
  }
  const made = source(given[names[0]]);
  for (const [pointer, value] of Object.entries(given.set ?? {})) {
    put(made, pointer, resolve(value));
  }
  return made;
}

/** The value at a JSON pointer, or undefined when there is none. */
const at = (value, pointer) =>
  pointer
    .split('/')
    .slice(1)
    .reduce((inner, part) => inner?.[part], value);

/** Run each case of a file, check its answer, and give each answer's SHA-256. */
function checked(file, cases) {
  return JSON.parse(text(file))[cases].map((written) => {
    const answer = bindings[written.call](...written.args.map(resolve));
    const read = JSON.parse(answer);
    for (const [pointer, expected] of Object.entries(written.expect)) {
      assert.deepEqual(at(read, pointer), expected, `${written.name} ${pointer}`);
    }
    // A record names the platform it was made on, so only the part a call names is held
    // to its digest.
    const part = written.sha256_of === undefined ? answer : at(read, written.sha256_of);
    return sha256(part);
  });
}

test('every refusal gives the code the native build gives', () => {
  checked('bindings/tests/cases.json', 'cases');
});

test('the golden calls give the native build\'s answers, byte for byte', () => {
  const golden = JSON.parse(text('bindings/tests/golden.json')).calls;
  const digests = checked('bindings/tests/golden.json', 'calls');
  golden.forEach((call, index) =>
    assert.equal(digests[index], call.sha256, `${call.name} differs`),
  );
});

test('version answers in the envelope with each game\'s policies and what it plays', () => {
  const read = JSON.parse(version());
  assert.deepEqual(read.problems, []);
  assert.deepEqual(read.games, ['mtg', 'fab']);
  const names = (policies) => policies.map((policy) => policy.name);
  assert.deepEqual(names(read.policies), ['random', 'search', 'ismcts', 'curve', 'strike']);
  assert.deepEqual(names(read.seats.fab), ['random', 'search', 'ismcts', 'strike']);
  assert.deepEqual(read.played.mtg.outcomes, ['damage', 'cast', 'lands']);
  assert.equal(read.played.fab.hand, 'intellect');
  assert.equal(read.played.fab.zones.exile, 'banished');
  const sections = (game) => read.played[game].sections.map((section) => section.name);
  assert.deepEqual(sections('mtg'), ['commander', 'sideboard', 'companion']);
  assert.deepEqual(sections('fab'), ['hero', 'weapons', 'equipment', 'inventory']);
  assert.equal(read.played.mtg.sections[0].most, 2);
  const curve = read.policies.find((policy) => policy.name === 'curve');
  assert.deepEqual(curve.defaults, { keep: [[2, 5], [2, 5], [1, 5]] });
  assert.deepEqual(read.policies.find((policy) => policy.name === 'search').defaults, {});
});

test('a game of Flesh and Blood is played one decision at a time and recorded', () => {
  const deck = [
    {item_id: 'brisk-recruit', count: 1},
    {item_id: 'training-blade', count: 1},
    {item_id: 'ember-strike-red', count: 20},
    {item_id: 'ember-strike-blue', count: 20},
  ];
  const setup = {
    game: 'fab',
    seats: [
      {deck, plays: {policy: 'person'}},
      {deck, plays: {policy: 'strike'}},
    ],
    behaviours: deck.map(({item_id}) =>
      JSON.parse(text(`behaviours/fab/${item_id}.json`)),
    ),
    turns: 6,
  };
  let observed = JSON.parse(reset(9, JSON.stringify(setup)));
  while (!observed.over) {
    observed = JSON.parse(step(JSON.stringify(observed.state), 0));
    assert.deepEqual(observed.problems, []);
  }
  const built = (manifest_sha256) => ({dataset: 'catalog', version: 'fixture.2', manifest_sha256});
  const context = {
    name: 'A game of Flesh and Blood',
    description: 'Played to its end.',
    releases: {catalog: built('a'.repeat(64)), behaviours: built('b'.repeat(64))},
    started: 1,
    ended: 2,
  };
  const recorded = JSON.parse(record(JSON.stringify(observed.state), JSON.stringify(context)));
  assert.deepEqual(recorded.problems, []);
  assert.equal(JSON.parse(recorded.files['game.json']).game, 'fab');
});
