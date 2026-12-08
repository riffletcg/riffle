import {createHash} from 'node:crypto';
import {describe, expect, it} from 'vitest';
import {
  behavioursOf,
  catalogOf,
  deck,
  definition,
  documentsOf,
  runInputs,
  searches,
} from '#lib/playtest/definition.ts';
import {
  fetchDocuments,
  pairReleases,
  readReleases,
  type Published,
} from '#lib/playtest/releases.ts';
import {grouped, refusalOf} from '#lib/playtest/results.ts';
import {
  engine as described,
  given,
  kindOf,
  type Answer,
  type Coverage,
  type Estimate,
  type Observation,
  type Played,
  type Ran,
  type Releases,
  type State,
  zoneOf,
} from '#lib/playtest/types.ts';
import {replay, savedGame, type Engine} from '#lib/playtest/worker.ts';
import type {Problem} from '#lib/problems.ts';
import {engine} from '../fixtures/engine.ts';
import {untested} from '../fixtures/behaviours.ts';
import {versions} from '../fixtures/release.ts';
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
  JSON.parse((engine[name] as (...args: unknown[]) => string)(...args));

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

describe('the releases a playtest reads', () => {
  const index = bucketJson('index.json');
  const older = '0.20261201.0';
  const olderManifest = new TextEncoder().encode('{"version": "older"}\n');
  const digest = (bytes: Uint8Array) =>
    createHash('sha256').update(bytes).digest('hex');

  /** The bucket as the server reads it, with some objects changed and some served versions named. */
  function published(
    changed: Record<string, Uint8Array | undefined> = {},
    served: Record<string, string> = {},
  ): Published {
    const objects = new Map(bucket);
    for (const [key, body] of Object.entries(changed)) {
      if (body) {
        objects.set(key, body);
      } else {
        objects.delete(key);
      }
    }
    const behaviourVersions = [
      versions.behaviours,
      ...Object.keys(changed).flatMap(key =>
        key.startsWith('latest/behaviours/') ? [key.split('/')[2]] : [],
      ),
    ];
    return {
      served: async dataset =>
        served[dataset] ?? index.current[dataset]?.latest,
      versions: async dataset =>
        dataset === 'behaviours' ? [...new Set(behaviourVersions)] : [],
      manifest: async (dataset, version) =>
        objects.get(`latest/${dataset}/${version}/manifest.json`)?.slice()
          .buffer,
    };
  }

  /** A behaviours release's manifest, built from a catalog release by its version and digest. */
  function builtFrom(version: string, manifest_sha256: string) {
    const manifest = bucketJson(`${behaviours}manifest.json`);
    manifest.built_from = [{dataset: 'catalog', version, manifest_sha256}];
    return new TextEncoder().encode(JSON.stringify(manifest));
  }

  it('pairs the served catalog release with the behaviours built from it, keeping what the engine reads of the manifest', async () => {
    const {releases: paired, problem} = await pairReleases(published());
    expect(problem).toBeUndefined();
    expect(paired!.catalog).toEqual(releases([]).catalog);
    expect(paired!.behaviours.version).toBe(versions.behaviours);
    const kept = JSON.parse(paired!.behaviours.manifest);
    expect(Object.keys(kept).sort()).toEqual([
      'build_id',
      'built_from',
      'channel',
      'coverage',
      'created',
      'dataset',
      'version',
    ]);
    expect(Object.keys(kept.coverage.behaviours)).toEqual(['mtg', 'fab']);
  });

  it('prefers an older behaviours release built from the served catalog release to a newer one that is not', async () => {
    const newer = '0.20261203.0';
    const {releases: paired} = await pairReleases(
      published(
        {
          [`latest/behaviours/${newer}/manifest.json`]: builtFrom(
            older,
            digest(olderManifest),
          ),
        },
        {behaviours: newer},
      ),
    );
    expect(paired!.behaviours.version).toBe(versions.behaviours);
  });

  it('pairs the served behaviours with the catalog release they were built from, when none is built from the served one', async () => {
    const {releases: paired} = await pairReleases(
      published({
        [`latest/catalog/${older}/manifest.json`]: olderManifest,
        [`${behaviours}manifest.json`]: builtFrom(older, digest(olderManifest)),
      }),
    );
    expect(paired!.catalog).toEqual({
      dataset: 'catalog',
      version: older,
      manifest_sha256: digest(olderManifest),
    });
  });

  it('refuses behaviours whose catalog release is not the one published under its version', async () => {
    const pairing = await pairReleases(
      published({
        [`latest/catalog/${older}/manifest.json`]: olderManifest,
        [`${behaviours}manifest.json`]: builtFrom(older, '0'.repeat(64)),
      }),
    );
    expect(pairing).toEqual({
      problem: {code: 'site.releases_unpaired', params: {}},
    });
  });

  it.each([
    ['the behaviours', `${behaviours}manifest.json`],
    ['the catalog', `latest/catalog/${versions.catalog}/manifest.json`],
  ])(
    'says the releases cannot be read when %s answers 404 for its manifest',
    async (_case, key) => {
      expect(await pairReleases(published({[key]: undefined}))).toEqual({
        problem: {code: 'site.releases_unreadable', params: {}},
      });
    },
  );

  it('pairs nothing when no behaviours release is published', async () => {
    const none = {...published(), served: async () => undefined};
    expect(await pairReleases(none)).toEqual({});
  });

  it('fetches each behaviour once, an item with no document having none, and throws when one cannot be read', async () => {
    const read = readReleases((await pairReleases(published())).releases!);
    const asked: string[] = [];
    const fetched = (async (url: string) => {
      asked.push(url);
      const file = bucket.get(`latest${url.slice('/data'.length)}`);
      return file
        ? new Response(file.slice())
        : new Response(null, {status: 404});
    }) as typeof fetch;
    await fetchDocuments(
      read,
      [...burnItems, 'goblin-guide', 'forest'],
      fetched,
    );
    await fetchDocuments(read, ['forest'], fetched);
    expect(asked).toHaveLength(5);
    expect(read.documents.get('goblin-guide')).toBeNull();
    expect(JSON.parse(read.documents.get('forest')!).item_id).toBe('forest');
    const failing = (async () =>
      new Response(null, {status: 500})) as typeof fetch;
    await expect(fetchDocuments(read, ['sol-ring'], failing)).rejects.toThrow(
      '500',
    );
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

  it('refuses a behaviours release built from another catalog release, naming both', () => {
    const read = releases(burnItems);
    read.catalog = {...read.catalog, manifest_sha256: '0'.repeat(64)};
    const [refused] = coverage(burn, burnItems, read).problems;
    expect(refused.code).toBe('engine.coverage_refused');
    expect(refusalOf(refused, item => item, 'mtg')).toEqual({
      code: 'run.release_mismatch',
      params: {built_from: versions.catalog, catalog: versions.catalog},
    });
  });

  it('says what a run would refuse a list for, whatever its cards, and what the core found in its lines', () => {
    const empty = coverage('', []) as Coverage;
    expect(empty.playable).toBe(false);
    expect(empty.refusals).toEqual([{code: 'run.list_empty', params: {}}]);
    const unknown = coverage('1 Not A Card', []) as Coverage;
    expect(unknown.list_problems).toEqual([
      expect.objectContaining({
        code: 'list.name_unknown',
        params: {name: 'Not A Card'},
      }),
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

  it('runs a goldfish with the game’s own pilot, which keeps hands by the engine’s default table', () => {
    const defined = definition(goldfish(true), releases(burnItems).catalog);
    expect(JSON.parse(defined).run.policy).toEqual({
      name: 'curve',
      version: '2',
    });
    const curve = described.policies.find(policy => policy.name === 'curve');
    expect(curve?.defaults.keep).toEqual(expect.any(Array));
  });

  it('is refused when a card is below tested and partial coverage was not asked for, naming the card', () => {
    const [refused] = run(false).problems as Problem[];
    expect(refused.code).toBe('engine.run_refused');
    expect(refusalOf(refused, nameOf, 'mtg')).toEqual({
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
    expect(refusalOf(refused, nameOf, 'mtg').code).toBe('run.catalog_mismatch');
  });

  it('is refused with words for the release its behaviours were built from', () => {
    const read = releases(burnItems);
    const manifest = JSON.parse(read.behaviours.manifest);
    manifest.built_from[0].manifest_sha256 = '0'.repeat(64);
    read.behaviours.manifest = JSON.stringify(manifest);
    const [refused] = run(true, read).problems as Problem[];
    expect(refusalOf(refused, nameOf, 'mtg')).toEqual({
      code: 'run.release_mismatch',
      params: {built_from: versions.catalog, catalog: versions.catalog},
    });
  });

  it('is refused for a card with no behaviour, by its name', () => {
    const read = releases(burnItems);
    read.documents.set(untested, null);
    const [refused] = run(true, read).problems as Problem[];
    expect(refusalOf(refused, nameOf, 'mtg')).toEqual({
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
    expect(refusalOf(refused, nameOf, 'mtg')).toEqual({
      code: 'definition.games_invalid',
      params: {games: 0, most: 4294967295},
    });
  });

  it('tells a list with commanders the game does not allow the most it may name', () => {
    const reason = {
      code: 'run.commanders_invalid',
      params: {list: 'opponent', commanders: 3},
    };
    const refused = {code: 'engine.run_refused', params: {reason}};
    expect(refusalOf(refused, nameOf, 'mtg')).toEqual({
      code: 'run.commanders_invalid',
      params: {list: 'opponent', commanders: 3, most: 2},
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

  it('runs a matchup between two players that search ahead', () => {
    const read = releases(['lightning-bolt', 'mountain']);
    const list = '4 Lightning Bolt\n16 Mountain';
    const pilot = (name: string) => ({name, version: '1', playouts: 2});
    const ran = JSON.parse(
      engine.run(
        definition(
          {
            kind: 'matchup',
            game: 'mtg',
            games: 4,
            seed: 1,
            turns: 4,
            partial: false,
            pilots: [pilot('search'), pilot('ismcts')],
          },
          read.catalog,
        ),
        runInputs(
          'mtg',
          read,
          search,
          ['lightning-bolt', 'mountain'],
          list,
          list,
        ),
      ),
    ) as Answer<Ran>;
    expect(given(ran, 'estimates')).toBe(true);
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

describe('a saved game', () => {
  it.each([
    ['is not JSON', '{'],
    ['has no table', '{"seed": 1}'],
    ['is not an object', 'null'],
  ])('is refused when the file %s', (_case, text) => {
    expect(savedGame(text)).toBeUndefined();
  });
});

describe('a game', () => {
  const read = releases(burnItems);
  const covered = coverage(burn, burnItems) as Coverage;
  const table: State['table'] = {
    seats: [{deck: deck(covered, 'mtg'), plays: {policy: 'person'}}],
    behaviours: documentsOf(read),
    turns: 3,
    goldfish: true,
  };

  async function played(choices: number) {
    let observed = (await ask(
      'reset',
      11,
      JSON.stringify(table),
    )) as Observation;
    for (let made = 0; made < choices && !observed.over; made++) {
      const last = observed.asking!.options.length - 1;
      observed = (await ask(
        'step',
        JSON.stringify(observed.state),
        observed.asking!.asked === 'mulligan' ? 0 : last,
      )) as Observation;
    }
    return observed;
  }

  it('shows the person their own hand, and the zones the players share', async () => {
    const {view} = await played(0);
    const [you] = view.players;
    expect(zoneOf(you.zones, 'hand')?.cards).toHaveLength(7);
    const cards = table.seats[0].deck.reduce(
      (sum, card) => sum + card.count,
      0,
    );
    expect(zoneOf(you.zones, 'library')).toMatchObject({count: cards - 7});
    expect(zoneOf(you.zones, 'library')?.cards).toBeUndefined();
    expect(view.zones.map(zone => zone.zone).sort()).toEqual([
      'battlefield',
      'command',
      'exile',
      'stack',
    ]);
  });

  it('hides the opponent’s hand, and shows how many cards it holds', async () => {
    const dealt = (await ask(
      'reset',
      11,
      JSON.stringify({
        ...table,
        seats: [
          ...table.seats,
          {deck: table.seats[0].deck, plays: {policy: 'random'}},
        ],
        goldfish: false,
      }),
    )) as Observation;
    // Once the person keeps their hand, the opponent has chosen theirs.
    const kept = (await ask(
      'step',
      JSON.stringify(dealt.state),
      0,
    )) as Observation;
    const hand = zoneOf(kept.view.players[1].zones, 'hand');
    expect(hand?.count).toBeGreaterThan(0);
    expect(hand?.cards).toBeUndefined();
  });

  it.each(['random', 'search', 'ismcts'])(
    'is played against a list that %s plays',
    async policy => {
      const opposed = await ask(
        'reset',
        11,
        JSON.stringify({
          ...table,
          seats: [
            ...table.seats,
            {
              deck: deck(covered, 'mtg'),
              plays: {policy, ...(searches(policy) ? {playouts: 2} : {})},
            },
          ],
          goldfish: false,
        }),
      );
      expect(given(opposed, 'state')).toBe(true);
    },
  );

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

  it('is refused without exactly one hero, whatever its cards', () => {
    const heroless = coverage(
      list.split('\n').slice(2).join('\n'),
      items,
      read,
      'fab',
    ) as Coverage;
    expect(heroless.playable).toBe(false);
    expect(heroless.refusals).toEqual([
      {code: 'run.heroes_invalid', params: {heroes: 0}},
    ]);
  });

  it('is covered by the made-up release, its hero and weapon among the cards a seat is dealt', () => {
    expect(covered.playable).toBe(true);
    expect(covered.lowest).toBe('tested');
    expect(deck(covered, 'fab').slice(0, 2)).toEqual([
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
        {deck: deck(covered, 'fab'), plays: {policy: 'person'}},
        {deck: deck(covered, 'fab'), plays: {policy: 'random'}},
      ],
      behaviours: documentsOf(read),
      turns: 6,
      goldfish: false,
    };
    let observed = (await ask(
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
      seen.arsenal ||= (zoneOf(you.zones, 'arsenal')?.cards ?? []).length > 0;
      observed = (await ask(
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
