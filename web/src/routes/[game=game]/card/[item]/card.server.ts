/**
 * What a card's page is built from: the item's file in the catalog release,
 * its prices in the market release, and its history from the service. The
 * card's page shows its newest printing; each printing's page is the same
 * page, showing that printing.
 */
import {error, type RequestEvent} from '@sveltejs/kit';
import type {Offer} from '#lib/components/prices/Prices.svelte';
import {games, type Game} from '#lib/games.ts';
import {convertible, firstDay, lowestSell, series} from '#lib/prices.ts';
import {
  grades,
  history,
  itemMarket,
  rates,
  vendors,
} from '#lib/server/market.ts';
import {byNumber} from '#lib/order.ts';
import {
  corrected,
  degraded,
  formatNamer,
  named,
  readGrouped,
  served,
  setsOf,
  type Grouped,
} from '#lib/server/pages.ts';
import {readJson, readTable} from '#lib/server/release.ts';

type Row = Record<string, unknown>;

/** A column of text, or nothing when the card has none. */
const text = (value: unknown) => (value ? String(value) : undefined);

/** Rows a later capture has not retired. */
const held = (rows: Row[] | undefined) =>
  (rows ?? []).filter(row => !row.retired_at);

/** The name of each item the release holds a file for, of those asked. */
async function namesOf(items: string[]) {
  const read = await Promise.all(
    items.map(item =>
      readJson<Grouped>('catalog', `items/${encodeURIComponent(item)}.json`),
    ),
  );
  return new Map(
    read.flatMap(found => {
      const row = found?.data.items?.[0];
      return row ? [[String(row.item_id), String(row.name)]] : [];
    }),
  );
}

/** Reads a card's page, showing the printing asked for or else the newest. */
export async function loadCard(
  event: Pick<RequestEvent, 'setHeaders' | 'request' | 'cookies' | 'url'> & {
    params: {game: Game; item: string};
  },
  wanted?: string,
) {
  const {game, item} = event.params;
  const shown = games[game];
  const market = await itemMarket(item);
  const {data, release, row} = await readGrouped(
    'catalog',
    `items/${encodeURIComponent(item)}.json`,
    game,
    'items',
  );
  served(event, release, market?.release);
  const prices = market?.prices ?? [];
  const [sets, formatName, sellers, scale, rated, tags, related] =
    await Promise.all([
      setsOf(game),
      formatNamer(game),
      vendors(),
      grades(),
      rates(),
      readTable('catalog', 'tags'),
      namesOf([
        ...new Set(held(data.relations).map(each => String(each.related_id))),
      ]),
    ]);

  // A printing's lowest price in each currency any of the card's printings is sold in.
  const currencies = [
    ...new Set(
      prices.filter(price => price.kind === 'sell').map(p => p.currency),
    ),
  ].sort();
  const own = new Map(
    (data[shown.printings.table] ?? []).map(extra => [extra.product_id, extra]),
  );
  const cardColumns = data[shown.cards.table]?.[0] ?? {};
  const printings = (data.printings ?? [])
    .map(printing => {
      const set = sets.get(String(printing.set_id));
      const product_id = String(printing.product_id);
      return {
        product_id,
        set_id: set ? String(printing.set_id) : undefined,
        set: set?.code,
        set_name: set?.name,
        released: set?.released_at ?? '',
        number: String(printing.collector_number),
        lang: printing.lang,
        rarity: printing.rarity,
        finishes: printing.finishes,
        own: Object.keys(shown.printings.columns).map(
          column => own.get(printing.product_id)?.[column],
        ),
        lowest: currencies.map(currency =>
          lowestSell(prices, {product_id, currency}),
        ),
      };
    })
    // The newest printing comes first, as a reader looking for a copy expects.
    .sort(
      (a, b) =>
        b.released.localeCompare(a.released) ||
        String(a.set).localeCompare(String(b.set)) ||
        byNumber(a.number, b.number),
    );
  const printing = wanted
    ? printings.find(each => each.product_id === wanted)
    : printings[0];
  if (wanted && !printing) {
    error(404);
  }
  const product = printing?.product_id;
  const since = firstDay(event.url.searchParams.get('since'));
  const points = product
    ? await history(event, game, product, since)
    : undefined;
  // A page shown without the history the service did not give is never kept.
  if (product && !points) {
    degraded(event);
  }

  const offers = new Map<string, Offer>();
  for (const price of prices.filter(each => each.product_id === product)) {
    const key = [
      price.vendor,
      price.finish,
      price.lang,
      price.condition_scale,
      price.condition,
      price.currency,
    ].join('\u0000');
    const grade = scale.get(`${price.condition_scale}/${price.condition}`);
    const offer: Offer = offers.get(key) ?? {
      vendor: sellers.get(price.vendor)?.name ?? price.vendor,
      market: sellers.get(price.vendor)?.market ?? '',
      finish: price.finish,
      lang: price.lang,
      condition: grade?.label ?? price.condition,
      rank: grade?.rank ?? 0,
      currency: price.currency,
      date: price.date,
    };
    if (price.kind === 'sell' || price.kind === 'buy') {
      offer[price.kind] = Number(price.price);
    }
    offers.set(key, offer);
  }

  const tagNames = new Map(
    (tags?.rows ?? []).map(tag => [`${tag.tag}/${tag.source}`, tag.name]),
  );
  const askedCurrency = event.url.searchParams.get('currency') ?? '';
  const options = convertible(rated);

  return {
    release: named(release),
    market: market && named(market.release),
    name: String(row.name),
    item: String(row.item_id),
    faces: (data.faces ?? []).map(face => ({
      name: String(face.name),
      type: text(face.type_line),
      text: text(face.rules_text),
      cost: text(face.cost),
      spoken: text(face.spoken_text),
    })),
    // A fact the card does not have, such as a weapon's intellect, is left out.
    columns: Object.entries(shown.cards.columns)
      .map(([column, label]) => ({label, value: cardColumns[column]}))
      .filter(
        ({value}) => value !== null && value !== undefined && value !== '',
      ),
    legalities: (data.legalities ?? [])
      .map(legality => ({
        format: formatName(String(legality.format)),
        market: String(legality.market),
        status: String(legality.status),
      }))
      .sort(
        (a, b) =>
          a.format.localeCompare(b.format) || a.market.localeCompare(b.market),
      ),
    // Only a format whose status has changed has a history worth reading.
    legalityHistory: Object.values(
      Object.groupBy(
        corrected(data.legality_history, each =>
          [each.format, each.market, each.valid_from].join('\u0000'),
        ),
        each => `${each.format}\u0000${each.market}`,
      ),
    )
      .filter(rows => rows!.length > 1)
      .map(rows => ({
        format: formatName(String(rows![0].format)),
        market: String(rows![0].market),
        changes: rows!
          .map(each => ({
            status: String(each.status),
            from: String(each.valid_from),
            to: text(each.valid_to),
            basis: String(each.valid_from_basis),
          }))
          .sort((a, b) => b.from.localeCompare(a.from)),
      }))
      .sort((a, b) => a.format.localeCompare(b.format)),
    // The wordings a card no longer has; the one it has now is its text above.
    textHistory: corrected(data.text_history, each =>
      [each.face, each.valid_from].join('\u0000'),
    )
      .filter(each => each.valid_to)
      .map(each => ({
        face: Number(each.face),
        name: String(each.name),
        type: text(each.type_line),
        text: text(each.rules_text),
        from: String(each.valid_from),
        to: String(each.valid_to),
        basis: String(each.valid_from_basis),
      }))
      .sort((a, b) => a.face - b.face || b.from.localeCompare(a.from)),
    translations: Object.values(
      Object.groupBy(
        held(data.item_translations),
        each => `${each.lang}\u0000${each.source}`,
      ),
    )
      .map(faces => ({
        lang: String(faces![0].lang),
        official: Boolean(faces![0].official),
        name: faces!
          .toSorted((a, b) => Number(a.face) - Number(b.face))
          .map(face => String(face.name))
          .join(' // '),
      }))
      .sort((a, b) => a.lang.localeCompare(b.lang)),
    tags: [
      ...new Set(
        held(data.item_tags).map(
          each =>
            tagNames.get(`${each.tag}/${each.source}`) ?? String(each.tag),
        ),
      ),
    ].sort(),
    related: held(data.relations)
      .map(each => ({
        item: String(each.related_id),
        name: related.get(String(each.related_id)),
        relation: String(each.relation),
      }))
      .filter(each => each.name !== undefined),
    printings,
    printing: printing && {
      ...printing,
      notes: (data.authenticity_notes ?? [])
        .filter(note => note.product_id === product)
        .sort((a, b) => Number(a.note) - Number(b.note))
        .map(note => ({kind: String(note.kind), text: String(note.text)})),
    },
    currencies,
    offers: [...offers.values()].sort(
      (a, b) =>
        a.vendor.localeCompare(b.vendor) ||
        a.finish.localeCompare(b.finish) ||
        a.rank - b.rank ||
        a.lang.localeCompare(b.lang),
    ),
    graded: (market?.graded ?? [])
      .filter(each => each.product_id === product)
      .map(each => ({
        vendor: sellers.get(each.vendor)?.name ?? each.vendor,
        grader: each.grader,
        grade: each.grade,
        finish: each.finish,
        kind: each.kind,
        amount: Number(each.price),
        currency: each.currency,
        date: each.date,
      })),
    craft: (market?.craft ?? [])
      .filter(each => each.product_id === product)
      .map(({finish, currency, cost, valid_from}) => ({
        finish,
        currency,
        cost,
        valid_from,
      })),
    // Every source a price on the page is from, each credited once.
    sources: [
      ...new Set(
        [...prices, ...(market?.graded ?? [])].map(each => each.source),
      ),
    ].sort(),
    rates: rated,
    currency: options.includes(askedCurrency) ? askedCurrency : undefined,
    convertible: options,
    since,
    history:
      points &&
      series(points).map(line => ({
        ...line,
        vendor: sellers.get(line.vendor)?.name ?? line.vendor,
      })),
    rulings: (data.rulings ?? []).map(ruling => ({
      date: String(ruling.published_at),
      text: String(ruling.text),
    })),
  };
}

/** A card's page, as the loader reads it. */
export type CardPage = Awaited<ReturnType<typeof loadCard>>;
