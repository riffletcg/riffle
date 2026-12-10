/**
 * The made-up metagame dataset: two events of the made-up catalog's Magic
 * cards, with the lists their players registered, the lists' archetypes, and
 * the matches between them, laid out as the release step lays out the
 * metagame: a manifest, the events and lists as Parquet tables of the columns
 * the site reads, a CSV of the events, the aggregates the build counts over
 * spans of days (the counts as CSV, the cards as Parquet), and one JSON file
 * for each event and list. The release
 * step groups rows by event and list, so an event's file holds its matches
 * and their games, and a list's file its entries and their cards.
 */
import {writeCsv} from '../../src/lib/csv.ts';
import {nameOf, type Card} from './catalog.ts';
import {json, listed, manifest, parquet, text, type Files} from './dataset.ts';

/** A player who played at both events, by their pseudonym. */
export const player = '7c9e6679-7425-40de-944b-e07fc1f90ae7';

/** The handles the service may show, by pseudonym: the player above's, which their verified claim links to their profile. */
const handles = new Map([
  [player, {handle: 'FixtureFan', profile: 'fixturefan'}],
]);

/** A list as the service answers it, with its player's handle where one may be shown. */
const placed = ({
  list_id,
  event_id,
  kind,
  player_id,
  rank,
  wins,
  losses,
  draws,
}: ReturnType<typeof metagame>[number]['lists'][number]) => ({
  list_id,
  event_id,
  kind,
  player_id,
  handle: (player_id && handles.get(player_id)?.handle) ?? null,
  profile: (player_id && handles.get(player_id)?.profile) ?? null,
  rank,
  wins,
  losses,
  draws,
});

const burn = '4 Lightning Bolt\n4 Goblin Guide\n20 Mountain';
const elves = '4 Llanowar Elves\n20 Forest';
const control = '4 Counterspell\n20 Island';

/**
 * The events, each with its lists in the order they placed and its matches,
 * each match named by its lists' places and won by `a`, by `b`, or drawn.
 */
const events = [
  {
    event_id: 'event-fixture-open',
    name: 'Fixture Open',
    format: 'modern',
    date: '2026-11-28',
    players: 8,
    lists: [
      {archetype: 'Burn', main: burn, player},
      {
        archetype: 'Burn',
        main: '4 Lightning Bolt\n4 Goblin Guide\n4 Krenko, Mob Boss\n18 Mountain',
      },
      {archetype: 'Burn', main: '4 Lightning Bolt\n22 Mountain'},
      {archetype: 'Elves', main: elves},
      {
        archetype: 'Elves',
        main: '4 Llanowar Elves\n2 Krenko, Mob Boss\n20 Forest',
      },
      {archetype: 'Control', main: control},
      {archetype: 'Control', main: '4 Counterspell\n2 Twin\n20 Island'},
      {archetype: 'Burn', main: burn, player: null},
    ],
    // Every list met every other, and the better placed won, but for the
    // last two, who drew.
    matches: [0, 1, 2, 3, 4, 5, 6].flatMap(a =>
      [1, 2, 3, 4, 5, 6, 7]
        .filter(b => b > a)
        .map(b => [a, b, a === 6 ? 'draw' : 'a'] as const),
    ),
  },
  {
    event_id: 'event-fixture-challenge',
    name: 'Fixture Challenge',
    format: 'modern',
    date: '2026-11-14',
    players: 4,
    lists: [
      {archetype: 'Elves', main: elves},
      {archetype: 'Burn', main: burn, player},
      {archetype: 'Control', main: control},
      {archetype: 'Elves', main: '4 Llanowar Elves\n1 Sol Ring\n20 Forest'},
    ],
    matches: [
      [0, 1, 'a'],
      [0, 2, 'a'],
      [0, 3, 'b'],
      [1, 2, 'a'],
      [1, 3, 'a'],
      [2, 3, 'a'],
    ] as const,
  },
];

/** What the catalog says of a card that a deck's page shows. */
interface Facts {
  item: string;
  type_line: string | null;
  cost: string | null;
  cost_value: number | null;
}

function metagame(facts: Map<string, Facts>) {
  let made = 0;
  const rows = events.map(({lists, matches, ...event}) => {
    const ids = lists.map(() => `list-${(made += 1)}`);
    const record = (at: number) => {
      const outcomes = matches.flatMap(([a, b, result]) =>
        a === at
          ? [result]
          : b === at
            ? [result === 'draw' ? result : result === 'a' ? 'b' : 'a']
            : [],
      );
      return {
        wins: outcomes.filter(each => each === 'a').length,
        losses: outcomes.filter(each => each === 'b').length,
        draws: outcomes.filter(each => each === 'draw').length,
      };
    };
    return {
      event: {
        ...event,
        source: 'fixture',
        kind: 'tournament',
        url: `https://example.com/${event.event_id}`,
        capture_sha256: '0'.repeat(64),
        game_id: 'mtg',
      },
      lists: lists.map((list, at) => ({
        list_id: ids[at],
        event_id: event.event_id,
        kind: 'deck',
        player_id:
          list.player === undefined ? `player-${ids[at]}` : list.player,
        rank: at + 1,
        ...record(at),
        game_id: 'mtg',
      })),
      archetypes: lists.map((list, at) => ({
        list_id: ids[at],
        event_id: event.event_id,
        archetype: list.archetype,
        method: 'fixture',
        method_version: '1',
        game_id: 'mtg',
      })),
      entries: lists.flatMap((list, at) =>
        list.main.split('\n').map((line, number) => {
          const [, qty, name] = /^(\d+) (.+)$/.exec(line)!;
          return {
            list_id: ids[at],
            section: 'main',
            line: number + 1,
            name,
            qty: Number(qty),
            item_id: facts.get(name)?.item ?? null,
            game_id: 'mtg',
          };
        }),
      ),
      matches: matches.map(([a, b, result], at) => ({
        match_id: `${event.event_id}-match-${at + 1}`,
        event_id: event.event_id,
        round: null,
        list_a: ids[a],
        list_b: ids[b],
        result,
        game_id: 'mtg',
      })),
      // A decided match's one game, which its winner played first.
      match_games: matches.flatMap(([, , result], at) =>
        result === 'draw'
          ? []
          : [
              {
                match_id: `${event.event_id}-match-${at + 1}`,
                event_id: event.event_id,
                game_no: 1,
                on_play: result,
                winner: result,
                game_id: 'mtg',
              },
            ],
      ),
    };
  });
  return rows;
}

/**
 * Returns what the service answers for a player's lists in a release, newest
 * event first, or nothing when it holds none of theirs.
 */
export function playerLists(version: string, game: string, id: string) {
  const lists = metagame(new Map())
    .flatMap(each => each.lists)
    .filter(list => list.game_id === game && list.player_id === id)
    .map(placed);
  return lists.length
    ? {
        release: `metagame/${version}`,
        player_id: id,
        handle: handles.get(id)?.handle ?? null,
        profile: handles.get(id)?.profile ?? null,
        lists,
      }
    : undefined;
}

/**
 * Returns what the service answers for an event's lists in a release, best
 * placed first, or nothing when it holds no such event.
 */
export function eventLists(version: string, game: string, id: string) {
  const found = metagame(new Map()).find(
    each => each.event.event_id === id && each.event.game_id === game,
  );
  return found
    ? {
        release: `metagame/${version}`,
        event: found.event,
        lists: found.lists.map(placed),
      }
    : undefined;
}

/** The spans the build counts over, in days back from the newest event; 0 is every event. */
const spans = [30, 90, 365, 0];

/** A row of an aggregate, keyed by its span and what it counts. */
type Row = Record<string, string | number | undefined>;

/** Returns the row kept under a key, made first if there is none. */
function keptRow(rows: Map<string, Row>, key: unknown[], made: () => Row) {
  const at = key.join('\n');
  if (!rows.has(at)) {
    rows.set(at, made());
  }
  return rows.get(at)!;
}

/** Adds to one of a row's counts. */
const add = (row: Row, column: string, more = 1) => {
  row[column] = Number(row[column]) + more;
};

/**
 * Counts what the build's aggregates count, over each span of days back
 * from the newest event: each archetype's lists, players, and best finish,
 * its matches against each archetype from its own side, and the copies of
 * each card its lists play.
 */
function aggregates(meta: ReturnType<typeof metagame>) {
  const dates = meta.map(each => each.event.date).sort();
  const newest = dates.at(-1)!;
  const counts: Row[] = [];
  const matchups = new Map<string, Row>();
  const copies = new Map<string, Row>();
  const cards = new Map<string, Row>();
  for (const days of spans) {
    const since = days
      ? new Date(Date.parse(newest) - (days - 1) * 86_400_000)
          .toISOString()
          .slice(0, 10)
      : dates[0];
    const span = {
      game_id: 'mtg',
      source: 'fixture',
      format: 'modern',
      days,
      since,
      until: newest,
    };
    const held = meta.filter(each => each.event.date >= since);
    const archetypeOf = new Map(
      held.flatMap(each =>
        each.archetypes.map(row => [row.list_id, row.archetype]),
      ),
    );

    // The best list: the best place, then the most wins, then the newest event.
    const listed = held
      .flatMap(each =>
        each.lists.map(list => ({...list, date: each.event.date})),
      )
      .sort(
        (a, b) =>
          a.rank - b.rank ||
          b.wins - a.wins ||
          b.date.localeCompare(a.date) ||
          a.list_id.localeCompare(b.list_id),
      );
    for (const archetype of new Set(archetypeOf.values())) {
      const own = listed.filter(
        list => archetypeOf.get(list.list_id) === archetype,
      );
      counts.push({
        ...span,
        archetype,
        lists: own.length,
        players: new Set(own.flatMap(list => list.player_id ?? [])).size,
        best_list_id: own[0].list_id,
        best_rank: own[0].rank,
        best_wins: own[0].wins,
      });
    }

    const tally = (archetype: string, opponent: string, outcome: string) =>
      add(
        keptRow(matchups, [days, archetype, opponent], () => ({
          ...span,
          archetype,
          opponent,
          wins: 0,
          losses: 0,
          draws: 0,
        })),
        outcome,
      );
    for (const match of held.flatMap(each => each.matches)) {
      const a = archetypeOf.get(match.list_a)!;
      const b = archetypeOf.get(match.list_b)!;
      const drawn = match.result === 'draw';
      if (a === b) {
        tally(a, a, drawn ? 'draws' : 'wins');
      } else {
        tally(a, b, drawn ? 'draws' : match.result === 'a' ? 'wins' : 'losses');
        tally(b, a, drawn ? 'draws' : match.result === 'b' ? 'wins' : 'losses');
      }
    }

    // Each list's copies of a card in a section, its lines naming the card added up.
    const played = new Map<string, Row>();
    for (const entry of held.flatMap(each => each.entries)) {
      add(
        keptRow(played, [entry.list_id, entry.section, entry.name], () => ({
          archetype: archetypeOf.get(entry.list_id)!,
          section: entry.section,
          name: entry.name,
          item_id: entry.item_id ?? undefined,
          copies: 0,
        })),
        'copies',
        entry.qty,
      );
    }
    for (const card of played.values()) {
      const {archetype, section, name} = card;
      add(
        keptRow(copies, [days, archetype, section, name, card.copies], () => ({
          ...span,
          ...card,
          lists: 0,
        })),
        'lists',
      );
      const row = keptRow(cards, [days, archetype, section, name], () => ({
        ...span,
        archetype,
        section,
        name,
        item_id: card.item_id,
        lists: 0,
        copies: 0,
      }));
      add(row, 'lists');
      add(row, 'copies', Number(card.copies));
      row.mean_copies = Number(row.copies) / Number(row.lists);
    }
  }
  return {
    archetype_counts: counts,
    archetype_matchups: [...matchups.values()],
    archetype_cards: [...cards.values()],
    archetype_card_copies: [...copies.values()],
  };
}

/** Returns the metagame dataset's files, as the release step writes them. */
export function metagameFiles(version: string, all: Card[]): Files {
  const files: Files = new Map();
  const facts = new Map(
    all
      .filter(card => card.game === 'mtg')
      .map(({row}) => [
        nameOf(row),
        {
          item: row.id,
          type_line: (row.fields.type as string | undefined) ?? null,
          cost: (row.fields.mana_cost as string | null) ?? null,
          cost_value: (row.fields.mana_value as number | undefined) ?? null,
        },
      ]),
  );
  const meta = metagame(facts);
  const keyed = (id: string) => [
    {name: id, kind: 'string' as const},
    {name: 'game_id', kind: 'string' as const},
  ];
  const tables: Array<[string, Uint8Array]> = [
    [
      'events',
      parquet(
        keyed('event_id'),
        meta.map(each => each.event),
      ),
    ],
    [
      'lists',
      parquet(
        keyed('list_id'),
        meta.flatMap(each => each.lists),
      ),
    ],
  ];
  files.set(
    'manifest.json',
    json({...manifest('metagame', version), tables: listed(tables)}),
  );
  for (const [table, body] of tables) {
    files.set(`${table}.parquet`, body);
  }
  files.set(
    'events.csv',
    text(
      writeCsv(
        [
          'event_id',
          'source',
          'name',
          'format',
          'kind',
          'date',
          'players',
          'game_id',
        ],
        meta.map(each => each.event),
      ),
    ),
  );
  // The counts are small tables, written as CSV too; the cards are large in a
  // real release, which writes them as Parquet alone.
  const {archetype_cards, archetype_card_copies, ...counted} = aggregates(meta);
  for (const [table, rows] of Object.entries(counted)) {
    files.set(`${table}.csv`, text(writeCsv(Object.keys(rows[0]), rows)));
  }
  const cardColumns = (rows: Row[]) =>
    Object.keys(rows[0]).map(name => ({
      name,
      kind:
        typeof rows[0][name] === 'number'
          ? name === 'mean_copies'
            ? ('double' as const)
            : ('int' as const)
          : ('string' as const),
    }));
  for (const [table, rows] of Object.entries({
    archetype_cards,
    archetype_card_copies,
  })) {
    files.set(`${table}.parquet`, parquet(cardColumns(rows), rows));
  }
  for (const {
    event,
    lists,
    archetypes,
    entries,
    matches,
    match_games,
  } of meta) {
    files.set(
      `events/${event.event_id}.json`,
      json({events: [event], lists, archetypes, matches, match_games}),
    );
    for (const listRow of lists) {
      const id = listRow.list_id;
      const own = entries.filter(entry => entry.list_id === id);
      files.set(
        `lists/${id}.json`,
        json({
          lists: [listRow],
          entries: own,
          list_cards: own.map(({list_id, section, line, name, qty}) => {
            const {item = null, ...card} = facts.get(name) ?? {
              type_line: null,
              cost: null,
              cost_value: null,
            };
            return {
              list_id,
              section,
              line,
              name,
              qty,
              item_id: item,
              ...card,
              game_id: 'mtg',
            };
          }),
          archetypes: archetypes.filter(row => row.list_id === id),
        }),
      );
    }
  }
  return files;
}
