import {loadCore} from '#lib/server/core.ts';
import type {MetagamePlayer} from '#lib/server/metagame.ts';
import {formatNamer, named, servedToReader} from '#lib/server/pages.ts';
import {readTable} from '#lib/server/release.ts';
import {answered, ask} from '#lib/server/service.ts';
import {winRate} from '#lib/statistics.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * One player's lists under their pseudonym, with their handle where it may
 * be shown, from the service, which alone knows whether a player asked to be
 * hidden; and their match record.
 */
export async function load(event: PageServerLoadEvent) {
  const {game, player} = event.params;
  const [answer, events, formatName, core] = await Promise.all([
    ask<MetagamePlayer>(
      event,
      `/games/${encodeURIComponent(game)}/players/${encodeURIComponent(player)}`,
      {area: 'metagame'},
    ),
    readTable('metagame', 'events'),
    formatNamer(game),
    loadCore(),
  ]);
  const found = answered(answer);
  servedToReader(event, events?.release);
  const held = new Map(events?.rows.map(row => [row.event_id, row]));

  const lists = found.lists.map(list => {
    const played = held.get(list.event_id);
    return {
      id: list.list_id,
      event: list.event_id,
      name: played?.name,
      date: played?.date,
      format: played && formatName(played.format),
      rank: list.rank ?? undefined,
      wins: list.wins ?? undefined,
      losses: list.losses ?? undefined,
      draws: list.draws ?? undefined,
    };
  });
  // Only the lists whose results are known count toward the record.
  const record = lists
    .filter(list => list.wins !== undefined && list.losses !== undefined)
    .reduce(
      (sum, list) => ({
        wins: sum.wins + list.wins!,
        losses: sum.losses + list.losses!,
        draws: sum.draws + (list.draws ?? 0),
      }),
      {wins: 0, losses: 0, draws: 0},
    );

  return {
    releases: events ? [named(events.release)] : [],
    pseudonym: found.player_id,
    handle: found.handle ?? undefined,
    profile: found.profile ?? undefined,
    lists,
    events: new Set(lists.map(list => list.event)).size,
    record,
    estimate: winRate(core, record),
  };
}
