/**
 * A unit's page: what it is, what it costs in points under each edition of
 * its game's rules, and the upgrades it may take. A unit is not a card: it
 * has no printings, and its price is its points.
 */
import {error} from '@sveltejs/kit';
import {unitGames} from '#lib/games.ts';
import {
  corrected,
  named,
  readGrouped,
  served,
  type Grouped,
} from '#lib/server/pages.ts';
import {readJson, readTable} from '#lib/server/release.ts';
import {gameOf} from '../../read.server.ts';
import type {PageServerLoadEvent} from './$types';

type Row = Record<string, unknown>;

/** An item's own points under each edition, the newest record of each. */
const pointsOf = (item: string, costs: Row[] | undefined) =>
  corrected(
    costs?.filter(
      cost => cost.context_id === item && cost.cost_type === 'points',
    ),
    cost => `${cost.edition_id}\u0000${cost.models_min}`,
  );

export async function load(event: PageServerLoadEvent) {
  const {game, item} = event.params;
  const [shown, editionRows] = await Promise.all([
    gameOf(game),
    readTable('catalog', 'rules_editions'),
  ]);
  const {data, release, row} = await readGrouped(
    'catalog',
    `items/${encodeURIComponent(item)}.json`,
    game,
    'items',
  );
  served(event, release, shown.release);
  const unit = data.units?.[0];
  if (!unit) {
    error(404);
  }
  const own = unitGames[game].units;
  const ownRow = data[own.table]?.[0] ?? {};

  // The game's editions, newest first; the one in force is the newest begun.
  const editions = corrected(
    editionRows?.rows.filter(edition => edition.game_id === game),
    edition => String(edition.edition_id),
  ).sort((a, b) => String(b.valid_from).localeCompare(String(a.valid_from)));
  const today = new Date().toISOString().slice(0, 10);
  const editionName = (id: unknown) =>
    String(editions.find(each => each.edition_id === id)?.name ?? id);

  const points = pointsOf(item, data.costs)
    .map(cost => {
      const edition = editions.find(
        each => each.edition_id === cost.edition_id,
      );
      return {
        edition: editionName(cost.edition_id),
        from: edition ? String(edition.valid_from) : '',
        amount: Number(cost.amount),
        models: Number(cost.models_min),
      };
    })
    .sort((a, b) => b.from.localeCompare(a.from));

  // The upgrades it may take under the newest edition in force that lists any.
  const options = data.options ?? [];
  const current = editions.find(
    edition =>
      String(edition.valid_from) <= today &&
      options.some(option => option.edition_id === edition.edition_id),
  );
  const offered = options.filter(
    option => option.edition_id === current?.edition_id,
  );
  const upgrades = new Map(
    await Promise.all(
      [...new Set(offered.map(option => String(option.option_id)))].map(
        async id => {
          const found = await readJson<Grouped>(
            'catalog',
            `items/${encodeURIComponent(id)}.json`,
          );
          const cost = pointsOf(id, found?.data.costs).find(
            each => each.edition_id === current?.edition_id,
          );
          return [
            id,
            {
              name: String(found?.data.items?.[0]?.name ?? id),
              points: cost ? Number(cost.amount) : undefined,
            },
          ] as const;
        },
      ),
    ),
  );
  const slots = Object.entries(
    Object.groupBy(offered, option => String(option.option_group)),
  )
    .map(([group, rows]) => ({
      group,
      slots: Number(rows![0].max),
      upgrades: rows!
        .map(option => ({
          item: String(option.option_id),
          ...upgrades.get(String(option.option_id))!,
        }))
        .sort((a, b) => a.name.localeCompare(b.name, 'en')),
    }))
    .sort((a, b) => a.group.localeCompare(b.group, 'en'));

  return {
    game: shown.name,
    notices: shown.notices,
    release: named(shown.release),
    name: String(row.name),
    faction: String(unit.faction),
    rank: unit.role ? String(unit.role) : undefined,
    keywords: (unit.keywords as string[] | null) ?? [],
    // A fact the unit does not have is left out.
    columns: Object.entries(own.columns)
      .map(([column, label]) => ({label, value: ownRow[column]}))
      .filter(({value}) => value !== null && value !== undefined),
    // What it costs under the newest edition in force.
    now: points.find(each => each.from && each.from <= today),
    points,
    edition: current && editionName(current.edition_id),
    slots,
  };
}
