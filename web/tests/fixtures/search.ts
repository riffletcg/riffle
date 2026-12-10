/**
 * The made-up search dataset, built from the made-up catalog's cards: a
 * manifest and the three Parquet tables a device downloads.
 */
import {nameOf, type Card} from './catalog.ts';
import {
  json,
  listed,
  manifest,
  parquet,
  readCore,
  type Files,
} from './dataset.ts';

/** The search dataset's three tables, as a device downloads them. */
function searchTables(all: Card[]) {
  const items = all.map(({game, row}) => {
    const f = row.fields;
    return {
      item_id: row.id,
      game_id: game,
      component: 'card',
      collectible: true,
      name: nameOf(row),
      text: f.text ?? null,
      type: f.type ?? null,
      cost: f.cost ?? null,
      mana_cost: f.mana_cost ?? null,
      mana_value: f.mana_value ?? null,
      power: f.power ?? null,
      toughness: f.toughness ?? null,
      colors: f.colors ?? null,
      color_identity: f.color_identity ?? null,
      legalities: f.legalities ?? null,
      tags: f.tags ?? [],
      pitch: f.pitch ?? null,
      classes: f.classes ?? null,
    };
  });
  const printings = all.flatMap(({game, row, printings}) => {
    const f = row.fields;
    const shown = printings.length
      ? printings.map(p => ({
          product_id: p.product_id,
          set: p.set_id.slice(4),
          number: p.number,
          // Flesh and Blood prints its card id as the number.
          card_id: game === 'fab' ? p.number : null,
          edition: (p.extra.edition as string | undefined) ?? null,
          art_variation:
            p.extra.art_variation && p.extra.art_variation !== 'none'
              ? (p.extra.art_variation as string)
              : null,
        }))
      : [
          {
            product_id: `${row.id}-only`,
            set: null,
            number: '1',
            card_id: null,
            edition: null,
            art_variation: null,
          },
        ];
    return shown.map(p => ({
      ...p,
      item_id: row.id,
      game_id: game,
      lang: f.lang ?? 'en',
      frame: f.frame ?? null,
      border: f.border ?? null,
      promo: f.promo ?? null,
      rarity: f.rarity ?? null,
      finishes: f.finishes ?? ['nonfoil'],
      art_tags: f.art_tags ?? [],
      date: f.date ?? null,
      prices: f.prices ?? null,
    }));
  });
  // Every name an item goes by besides its own, with the words that tell two
  // items of one name apart.
  const names = (['mtg', 'fab'] as const).flatMap(game =>
    (readCore(`fixtures/${game}.json`).names as Array<Record<string, string>>)
      .filter(
        row =>
          row.name !==
            nameOf(all.find(card => card.row.id === row.item_id)!.row) ||
          row.qualifier,
      )
      .map(row => ({
        ...row,
        lang: 'en',
        folded: row.name.toLowerCase(),
        from: 'face',
        game_id: game,
        qualifier: row.qualifier ?? null,
      })),
  );
  return {
    search_items: parquet(
      [
        {name: 'item_id', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'component', kind: 'string'},
        {name: 'collectible', kind: 'bool'},
        {name: 'name', kind: 'string'},
        {name: 'text', kind: 'string'},
        {name: 'type', kind: 'string'},
        {name: 'cost', kind: 'double'},
        {name: 'mana_cost', kind: 'string'},
        {name: 'mana_value', kind: 'double'},
        {name: 'power', kind: 'double'},
        {name: 'toughness', kind: 'double'},
        {name: 'colors', kind: 'list'},
        {name: 'color_identity', kind: 'list'},
        {name: 'legalities', kind: 'map'},
        {name: 'tags', kind: 'list'},
        {name: 'pitch', kind: 'int'},
        {name: 'classes', kind: 'list'},
      ],
      items,
    ),
    search_printings: parquet(
      [
        {name: 'product_id', kind: 'string'},
        {name: 'item_id', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'set', kind: 'string'},
        {name: 'number', kind: 'string'},
        {name: 'card_id', kind: 'string'},
        {name: 'edition', kind: 'string'},
        {name: 'art_variation', kind: 'string'},
        {name: 'frame', kind: 'string'},
        {name: 'border', kind: 'string'},
        {name: 'promo', kind: 'bool'},
        {name: 'lang', kind: 'string'},
        {name: 'rarity', kind: 'string'},
        {name: 'finishes', kind: 'list'},
        {name: 'art_tags', kind: 'list'},
        {name: 'date', kind: 'date'},
        {name: 'prices', kind: 'map'},
      ],
      printings,
    ),
    search_names: parquet(
      [
        {name: 'item_id', kind: 'string'},
        {name: 'lang', kind: 'string'},
        {name: 'name', kind: 'string'},
        {name: 'folded', kind: 'string'},
        {name: 'from', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'qualifier', kind: 'string'},
      ],
      names,
    ),
  };
}

/**
 * Returns the search dataset's files, as the release step writes them: the
 * three tables, and a manifest that lists them and names a made-up source
 * for the prices.
 */
export function searchFiles(version: string, all: Card[]): Files {
  const files: Files = new Map();
  const tables = Object.entries(searchTables(all));
  const written = manifest('search', version);
  files.set(
    'manifest.json',
    json({
      ...written,
      attributions: [
        ...written.attributions,
        {
          source: 'made-up-market',
          text: 'Prices made up for the tests.',
          columns: ['search_printings.prices'],
          used_under: 'test',
        },
      ],
      tables: listed(tables),
    }),
  );
  for (const [table, body] of tables) {
    files.set(`${table}.parquet`, body);
  }
  return files;
}
