// The engine as the browser runs it: the WebAssembly build gives the golden answers the
// native build gives, byte for byte, and plays a goldfish game one decision at a time.
// Run `../generate` first, then `node --test tests/`.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync, readdirSync} from 'node:fs';
import {test} from 'node:test';

import {
  coverage,
  initSync,
  reset,
  run,
  step,
  version,
} from '../pkg/riffle_engine_bindings.js';

initSync({
  module: readFileSync(
    new URL('../pkg/riffle_engine_bindings_bg.wasm', import.meta.url),
  ),
});

const engine = new URL('../../../', import.meta.url);
const text = (path) => readFileSync(new URL(path, engine), 'utf8');
const sha256 = (value) => createHash('sha256').update(value).digest('hex');
const golden = JSON.parse(text('bindings/tests/golden.json'));

function behaviours() {
  const folder = 'behaviours/mtg/';
  const names = readdirSync(new URL(folder, engine)).filter(
    (name) => name.endsWith('.json') && name !== 'manifest.json',
  );
  const documents = Object.fromEntries(
    names.map((name) => [name, text(folder + name)]),
  );
  return {manifest: text(folder + 'manifest.json'), documents};
}

/** An example's definition with a number of games of its own, and its inputs. */
function example(name, games) {
  const definition = JSON.parse(text('contracts/examples/' + name));
  definition.games = games;
  const inputs = {
    list: text('contracts/examples/' + definition.list),
    catalog: text('contracts/examples/' + definition.releases.catalog.path),
    behaviours: behaviours(),
  };
  return [JSON.stringify(definition), JSON.stringify(inputs)];
}

test('the golden experiments give the native build\'s answers, byte for byte', () => {
  for (const [name, kind, games] of [
    ['goldfish.json', 'goldfish', 2000],
    ['draws.json', 'draws', 100000],
  ]) {
    const answer = run(...example(name, games));
    assert.deepEqual(JSON.parse(answer).problems, []);
    assert.equal(JSON.parse(answer).experiment.exact_checks.passed, true);
    assert.equal(sha256(answer), golden[kind], `the ${kind} answer differs`);
  }
});

test('a run reads a published release for a catalog release named as coverage names it', () => {
  const digest = 'c'.repeat(64);
  const [definition, given] = example('goldfish.json', 200);
  const inputs = JSON.parse(given);
  const catalog = {
    ...JSON.parse(inputs.catalog),
    dataset: 'catalog',
    version: 'fixture.2',
    manifest_sha256: digest,
  };
  const release = {
    manifest_version: '2.0.0',
    dataset: 'behaviours',
    version: '0.20261202.0',
    build_id: '20261202T130000Z-c0ffeec',
    built_from: [
      {dataset: 'catalog', version: 'fixture.2', manifest_sha256: digest},
    ],
  };
  const documents = Object.fromEntries(
    Object.entries(inputs.behaviours.documents).map(([name, text]) => [
      'behaviours/' + name,
      text,
    ]),
  );
  inputs.catalog = JSON.stringify(catalog);
  inputs.behaviours = {release: JSON.stringify(release), documents};
  const read = JSON.parse(run(definition, JSON.stringify(inputs)));
  assert.deepEqual(read.problems, []);
  assert.equal(read.experiment.releases.catalog.manifest_sha256, digest);
  assert.equal(read.experiment.releases.behaviours.version, '0.20261202.0');

  inputs.catalog = JSON.stringify({...catalog, version: 'fixture.3'});
  const [refused] = JSON.parse(run(definition, JSON.stringify(inputs))).problems;
  assert.equal(refused.code, 'engine.run_refused');
  assert.equal(refused.params.reason.code, 'run.catalog_mismatch');
});

test('coverage names what cannot be played and refuses another catalog', () => {
  const file = text('contracts/fixtures/mtg.json');
  const fixture = JSON.parse(file);
  const catalog = {
    dataset: 'catalog',
    version: 'fixture.2',
    manifest_sha256: sha256(file),
    names: fixture.names,
    products: fixture.products,
  };
  const manifest = text('behaviours/mtg/manifest.json');
  const list = '4 Lightning Bolt\n20 Mountain\n2 Storm Crow\n';
  const read = JSON.parse(coverage(list, JSON.stringify(catalog), manifest));
  assert.equal(read.cards[0].status, 'tested');
  assert.equal(read.cards[2].item_id, null);
  assert.equal(read.playable, false);
  const other = {...catalog, manifest_sha256: '0'.repeat(64)};
  const refused = JSON.parse(coverage(list, JSON.stringify(other), manifest));
  assert.equal(refused.problems[0].code, 'engine.release_mismatch');

  const {documents} = behaviours();
  const release = {
    dataset: 'behaviours',
    version: '0.20261202.0',
    build_id: '20261202T130000Z-c0ffeec',
    built_from: [
      {dataset: 'catalog', version: 'fixture.2', manifest_sha256: sha256(file)},
    ],
  };
  const published = JSON.stringify({
    release: JSON.stringify(release),
    documents: Object.fromEntries(
      Object.entries(documents).map(([name, text]) => ['behaviours/' + name, text]),
    ),
  });
  const again = JSON.parse(coverage(list, JSON.stringify(catalog), published));
  assert.deepEqual(again.cards, read.cards);
});

test('a goldfish game is played one decision at a time', () => {
  const documents = ['mountain', 'lightning-bolt'].map((item) =>
    JSON.parse(text(`behaviours/mtg/${item}.json`)),
  );
  const setup = JSON.stringify({
    seats: [
      {
        deck: [
          {item_id: 'mountain', count: 20},
          {item_id: 'lightning-bolt', count: 20},
        ],
        plays: {policy: 'person'},
      },
    ],
    behaviours: documents,
    turns: 4,
    goldfish: true,
  });
  let observed = JSON.parse(reset(9, setup));
  assert.equal(observed.asking.asked, 'mulligan');
  const wrong = JSON.parse(step(JSON.stringify(observed.state), 7));
  assert.equal(wrong.problems[0].code, 'engine.action_invalid');
  while (!observed.over) {
    const last = observed.asking.options.length - 1;
    const action = observed.asking.asked === 'mulligan' ? 0 : last;
    observed = JSON.parse(step(JSON.stringify(observed.state), action));
    assert.deepEqual(observed.problems, []);
  }
  assert.ok(observed.log.length > 4);
  assert.equal(JSON.parse(version()).policies[1].name, 'search');
});
