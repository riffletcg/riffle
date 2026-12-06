import {createHash} from 'node:crypto';
import {describe, expect, it} from 'vitest';
import type {Problem} from '#lib/problems.ts';
import {
  behavioursOf,
  catalogOf,
  deck,
  definition,
  documentsOf,
  given,
  grouped,
  kindOf,
  refusalOf,
  replay,
  runInputs,
  type Answer,
  type Coverage,
  type Engine,
  type Estimate,
  type Observation,
  type Played,
  type Ran,
  type Releases,
  type State,
} from '#lib/playtest.ts';
import {engine} from '../fixtures/engine.ts';
import {untested, versions} from '../fixtures/release.ts';
import {bucket, bucketJson, fixtureSearch} from './core.ts';

const search = await fixtureSearch('mtg');
const fab = await fixtureSearch('fab');
const behaviours = `latest/behaviours/${versions.behaviours}/`;
const catalogManifest = bucket.get(
  `latest/catalog/${versions.catalog}/manifest.json`,
)!;

/** The releases as the page reads them, with the behaviour of each item asked about. */
function releases(items: string[]): Releases {
  return {
    catalog: {
      dataset: 'catalog',
      version: versions.catalog,
      manifest_sha256: createHash('sha256')
        .update(catalogManifest)
        .digest('hex'),
    },
    behaviours: {
      version: versions.behaviours,
      manifest: new TextDecoder().decode(
        bucket.get(`${behaviours}manifest.json`),
      ),
    },
    documents: new Map(
      items.map(item => {
        const file = bucket.get(`${behaviours}behaviours/${item}.json`);
        return [item, file ? new TextDecoder().decode(file) : null];
      }),
    ),
  };
}

const ask: Engine['ask'] = async (name, ...args) =>
  JSON.parse(
    (engine[name as 'step'] as (...args: unknown[]) => string)(...args),
  );

const burn = '4 Lightning Bolt\n4 Llanowar Elves\n16 Mountain\n16 Forest';
const burnItems = ['lightning-bolt', untested, 'mountain', 'forest'];

function coverage(
  list: string,
  items: string[],
  read = releases(items),
  game: Played = 'mtg',
) {
  return JSON.parse(
    engine.coverage(
      list,
      catalogOf(read.catalog, game === 'mtg' ? search : fab),
      JSON.stringify(behavioursOf(read, game)),
    ),
  ) as Answer<Coverage>;
}

describe('the made-up bucket', () => {
  it('holds a behaviours release built from its current catalog release', () => {
    const read = releases(burnItems);
    expect(bucketJson(`${behaviours}manifest.json`).built_from).toEqual([
      read.catalog,
    ]);
    expect(
      documentsOf(read).find(document => document.item_id === untested)?.status,
    ).toBe('executes');
  });
});

describe('coverage', () => {
  it('names each card the engine cannot play, and why', () => {
    const covered = coverage(`${burn}\n4 Goblin Guide\n1 Not A Card`, [
      ...burnItems,
      'goblin-guide',
    ]);
    expect(given(covered, 'cards')).toBe(true);
    const {cards, playable, lowest} = covered as Coverage;
    expect(cards.map(card => [card.name, card.item_id, card.status])).toEqual([
      ['Lightning Bolt', 'lightning-bolt', 'tested'],
      ['Llanowar Elves', untested, 'executes'],
      ['Mountain', 'mountain', 'tested'],
      ['Forest', 'forest', 'tested'],
      ['Goblin Guide', 'goblin-guide', null],
      ['Not A Card', null, null],
    ]);
    expect(playable).toBe(false);
    expect(lowest).toBe(null);
  });

  it('refuses a behaviours release built from another catalog release', () => {
    const read = releases(burnItems);
    read.catalog = {...read.catalog, manifest_sha256: '0'.repeat(64)};
    const refused = coverage(burn, burnItems, read);
    expect(refused.problems).toEqual([
      expect.objectContaining({code: 'engine.release_mismatch'}),
    ]);
  });
});

describe('an experiment', () => {
  const goldfish = (partial: boolean) => ({
    kind: 'goldfish' as const,
    game: 'mtg' as const,
    games: 200,
    seed: 7,
    turns: 6,
    partial,
    damage: 6,
    lands: 3,
  });
  const run = (
    partial: boolean,
    read = releases(burnItems),
    named = read.catalog,
  ) =>
    JSON.parse(
      engine.run(
        definition(goldfish(partial), named),
        runInputs('mtg', read, search, burnItems, burn),
      ),
    ) as Answer<Ran>;
  const nameOf = (item: string) => search.itemNames.get(item) ?? item;

  it('is refused when a card is below tested and partial coverage was not asked for, naming the card', () => {
    const [refused] = run(false).problems as Problem[];
    expect(refused.code).toBe('engine.run_refused');
    expect(refusalOf(refused, nameOf)).toEqual({
      code: 'run.coverage_below',
      params: {required_status: 'tested', items: 'Llanowar Elves', count: 1},
    });
  });

  it('is refused when the catalog handed over is not the release the experiment names', () => {
    const read = releases(burnItems);
    const [refused] = run(true, read, {
      ...read.catalog,
      version: '0.20261201.0',
    }).problems as Problem[];
    expect(refusalOf(refused, nameOf).code).toBe('run.catalog_mismatch');
  });

  it('is refused with words for the release its behaviours were built from', () => {
    const read = releases(burnItems);
    const manifest = JSON.parse(read.behaviours.manifest);
    manifest.built_from[0].manifest_sha256 = '0'.repeat(64);
    read.behaviours.manifest = JSON.stringify(manifest);
    const [refused] = run(true, read).problems as Problem[];
    expect(refusalOf(refused, nameOf)).toEqual({
      code: 'run.release_mismatch',
      params: {built_from: versions.catalog, catalog: versions.catalog},
    });
  });

  it('is refused for a card with no behaviour, by its name', () => {
    const read = releases(burnItems);
    read.documents.set(untested, null);
    const [refused] = run(true, read).problems as Problem[];
    expect(refusalOf(refused, nameOf)).toEqual({
      code: 'run.items_without_behaviour',
      params: {items: 'Llanowar Elves', count: 1},
    });
  });

  it('names a definition it cannot run by the reason', () => {
    const [refused] = JSON.parse(
      engine.run(
        definition({...goldfish(true), games: 0}, releases(burnItems).catalog),
        runInputs('mtg', releases(burnItems), search, burnItems, burn),
      ),
    ).problems as Problem[];
    expect(refused.code).toBe('engine.definition_invalid');
    expect(refusalOf(refused, nameOf)).toEqual({
      code: 'definition.games_invalid',
      params: {games: 0, most: 4294967295},
    });
  });

  it('runs with partial coverage, names the real catalog release and the card below tested, and gives every estimate an interval', () => {
    const read = releases(burnItems);
    const ran = run(true, read) as Ran;
    expect(ran.experiment.releases.catalog).toEqual(read.catalog);
    expect(ran.experiment.releases.behaviours.version).toBe(
      versions.behaviours,
    );
    expect(ran.experiment.coverage.items_below).toEqual([
      expect.objectContaining({item_id: untested}),
    ]);
    expect(ran.experiment.exact_checks.passed).toBe(true);
    for (const estimate of ran.estimates.filter(e => e.n > 1)) {
      expect(estimate.interval_low).not.toBeNull();
      expect(estimate.interval_high).not.toBeNull();
    }
    expect(
      grouped(ran.estimates).map(group => [group.statistic, group.subject]),
    ).toEqual([
      ['outcome_by_turn', 'damage>=6'],
      ['outcome_mean_turn', ''],
      ['outcome_by_turn', 'lands>=3'],
      ['kept_by_look', 'lands'],
    ]);
  });

  it('puts a matchup’s wins and draws in one chart', () => {
    const estimate = (statistic: string, subject: string) =>
      ({statistic, subject, method: 'wilson'}) as Estimate;
    const groups = grouped([
      estimate('won', 'list'),
      estimate('won', 'opponent'),
      estimate('drawn', 'either'),
      {...estimate('mean_turns', 'either'), method: 'percentile-bootstrap'},
    ]);
    expect(
      groups.map(group => [group.statistic, group.estimates.length]),
    ).toEqual([
      ['won', 3],
      ['mean_turns', 1],
    ]);
  });
});

describe('a game', () => {
  const read = releases(burnItems);
  const covered = coverage(burn, burnItems) as Coverage;
  const table: State['table'] = {
    seats: [{deck: deck(covered), plays: {policy: 'person'}}],
    behaviours: documentsOf(read),
    turns: 3,
    goldfish: true,
  };

  async function played(choices: number) {
    let observed = (await ask<Observation>(
      'reset',
      11,
      JSON.stringify(table),
    )) as Observation;
    for (let made = 0; made < choices && !observed.over; made++) {
      const last = observed.asking!.options.length - 1;
      observed = (await ask<Observation>(
        'step',
        JSON.stringify(observed.state),
        observed.asking!.asked === 'mulligan' ? 0 : last,
      )) as Observation;
    }
    return observed;
  }

  it('shows the person only their own hand', async () => {
    const {view} = await played(0);
    expect(view.players[0].cards).not.toBeNull();
    expect(view.players.slice(1).every(player => player.cards === null)).toBe(
      true,
    );
  });

  it('replays from its downloaded log to the same place, with each choice named', async () => {
    const saved = (await played(12)).state;
    const again = await replay(JSON.parse(JSON.stringify(saved)), ask);
    expect(given(again, 'observed')).toBe(true);
    const {observed, decided} = again as {
      observed: Observation;
      decided: unknown[];
    };
    expect(observed.state).toEqual(saved);
    expect(decided.length).toBeGreaterThan(0);
  });

  it('refuses a log that does not replay as it was saved', async () => {
    const ended = await played(1000);
    expect(ended.over).toBe(true);
    const changed = {...ended.state, log: [...ended.state.log, 0]};
    expect((await replay(changed, ask)).problems).toEqual([
      {code: 'site.replay_differs', params: {}},
    ]);
  });
});

describe('Flesh and Blood', () => {
  const list = [
    'Hero: Bravo, Showstopper',
    'Weapons: Anothos',
    '',
    '6 Crippling Crush (red)',
    '6 Enlightened Strike (red)',
    '6 Snatch (red)',
    '6 Leg Tap (red)',
    '6 Sink Below (red)',
    '6 Sink Below (blue)',
  ].join('\n');
  const items = [
    'bravo',
    'anothos',
    'crippling-crush-red',
    'enlightened-strike-red',
    'snatch-red',
    'leg-tap-red',
    'sink-below-red',
    'sink-below-blue',
  ];
  const read = releases(items);
  const covered = coverage(list, items, read, 'fab') as Coverage;

  it('is covered by the made-up release, its hero and weapon among the cards a seat is dealt', () => {
    expect(covered.playable).toBe(true);
    expect(covered.lowest).toBe('tested');
    expect(deck(covered).slice(0, 2)).toEqual([
      {item_id: 'bravo', count: 1},
      {item_id: 'anothos', count: 1},
    ]);
  });

  it('runs a goldfish with its own pilot, and asks nothing about lands', () => {
    const experiment = {
      kind: 'goldfish' as const,
      game: 'fab' as const,
      games: 50,
      seed: 3,
      turns: 6,
      partial: false,
      damage: 10,
    };
    const defined = definition(experiment, read.catalog);
    expect(JSON.parse(defined).run.policy).toEqual({
      name: 'strike',
      version: '1',
    });
    const ran = JSON.parse(
      engine.run(defined, runInputs('fab', read, fab, items, list)),
    ) as Ran;
    expect(
      grouped(ran.estimates).map(group => [group.statistic, group.subject]),
    ).toEqual([
      ['outcome_by_turn', 'damage>=10'],
      ['outcome_mean_turn', ''],
    ]);
  });

  it('asks the person to pitch, to defend, and to fill the arsenal, and shows their action points and arsenal', async () => {
    const table: State['table'] = {
      game: 'fab',
      seats: [
        {deck: deck(covered), plays: {policy: 'person'}},
        {deck: deck(covered), plays: {policy: 'random'}},
      ],
      behaviours: documentsOf(read),
      turns: 6,
      goldfish: false,
    };
    let observed = (await ask<Observation>(
      'reset',
      5,
      JSON.stringify(table),
    )) as Observation;
    const asked = new Set<string>();
    const seen = {actions: false, arsenal: false};
    while (!observed.over) {
      asked.add(kindOf(observed.asking!.asked));
      const you = observed.view.players[observed.view.seat];
      seen.actions ||= (you.actions ?? 0) > 0;
      seen.arsenal ||= (you.arsenal_cards ?? []).length > 0;
      observed = (await ask<Observation>(
        'step',
        JSON.stringify(observed.state),
        observed.asking!.options.length - 1,
      )) as Observation;
    }
    expect([...asked]).toEqual(
      expect.arrayContaining(['pitch', 'defend', 'arsenal']),
    );
    expect(seen).toEqual({actions: true, arsenal: true});
  });
});
