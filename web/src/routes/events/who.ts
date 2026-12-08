/** People on an event's page, as its own rows and the names the reader may see name them. */
import type {Player, Who} from '#lib/events.ts';
import {person, type Names} from '#lib/people.ts';
import {t} from '#lib/words.ts';

/**
 * Names the people of an event's page: a player with no account by the name
 * the organiser entered them under, a deleted player as such, and anyone else
 * as `person` does with the page's names.
 */
export function eventPeople(
  players: Iterable<Player>,
  me: string,
  names: Names,
): Who {
  const own = new Map<string, string>();
  for (const player of players) {
    if (player.deleted) {
      own.set(player.user_id, t('events.deletedPlayer'));
    } else if (player.player_name) {
      own.set(
        player.user_id,
        t('events.enteredPlayer', {name: player.player_name}),
      );
    }
  }
  return (id, place) => (id && own.get(id)) || person(id, me, names, place);
}
