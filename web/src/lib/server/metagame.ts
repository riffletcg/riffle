/** What the service answers for the metagame: lists as they placed, by event and by player. */
import {ask, type Caller} from './service.ts';

/** A list as it placed at an event, as the service names it. */
export interface Placed {
  list_id: string;
  event_id: string;
  kind: string;
  player_id?: string | null;
  /** The player's handle at the source, where it may be shown. */
  handle?: string | null;
  /** The handle of the Riffle profile the shown handle links to. */
  profile?: string | null;
  rank?: number | null;
  wins?: number | null;
  losses?: number | null;
  draws?: number | null;
}

/** A player's lists, newest event first, as the service answers them. */
export interface MetagamePlayer {
  release: string;
  player_id: string;
  handle?: string | null;
  profile?: string | null;
  lists: Placed[];
}

/** A player's handle, and the profile it links to, where the service shows one. */
export type Shown = Pick<Placed, 'handle' | 'profile'>;

/**
 * The handles of an event's players that may be shown, by list. Only the
 * service knows them, since a claim or staff can hide one at once; where it
 * cannot be read, none is shown.
 */
export async function handlesOf(
  caller: Caller,
  game: string,
  event: string,
): Promise<Map<string, Shown>> {
  const answer = await ask<{lists: Placed[]}>(
    caller,
    `/games/${encodeURIComponent(game)}/events/${encodeURIComponent(event)}`,
    {area: 'metagame'},
  );
  return new Map(
    'data' in answer
      ? answer.data.lists.flatMap(({list_id, handle, profile}) =>
          handle ? [[list_id, {handle, profile}]] : [],
        )
      : [],
  );
}
