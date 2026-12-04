/**
 * What the program gives the pages, as its library writes it.
 *
 * A card is the client's own number for it. A time is in milliseconds since
 * the start of 1970 in UTC. The files under `tests/fixtures/` are written by
 * the library's tests, and the pages' tests read them through these types.
 */

/** A share of matches or games won, with what it takes to read it. */
export interface Rate {
  wins: number;
  n: number;
  unit: 'matches' | 'games';
  value: number | null;
  interval_low: number | null;
  interval_high: number | null;
  level: number;
  method: string;
  method_version: string;
}

export interface WinRecord {
  matches: Rate;
  on_the_play: Rate;
  on_the_draw: Rate;
}

export interface CardCount {
  card: number;
  count: number;
}

export interface DeckRecord extends WinRecord {
  deck: string;
  main: CardCount[];
  last_played: number | null;
}

/** Where something read from a log came from. */
export interface Kept {
  client: string;
  seen_at: number;
  core_version: string;
  client_version?: string;
}

export interface Game {
  number: number;
  on_the_play?: boolean;
  won?: boolean;
  turns?: number;
  mulligans: number;
  opponent_cards?: number[];
}

export interface Match extends Kept {
  match_id: string;
  event?: string;
  started_at?: number;
  won?: boolean;
  games: Game[];
}

export interface Pick {
  pack: number;
  pick: number;
  shown?: number[];
  picked: number[];
}

export interface Draft extends Kept {
  event: string;
  picks: Pick[];
}

export interface Rank extends Kept {
  ladder: string;
  class?: string;
  level?: number;
  step?: number;
}

export interface Counters extends Kept {
  counters: {counter: string; value: number}[];
}

export interface SetCompletion {
  set: string;
  cards: number;
  owned: number;
  copies: number;
  copies_owned: number;
}

export interface Collection {
  seen_at: number;
  cards: number;
  copies: number;
  sets: SetCompletion[];
  catalog_release: string | null;
  catalog_cards: number | null;
}

export type LogState =
  | 'not_allowed'
  | 'no_usual_place'
  | 'missing'
  | 'too_large'
  | 'unreadable'
  | 'following';

export interface Client {
  client: string;
  allowed: {
    read_log: boolean;
    upload: boolean;
    live: {allowed: boolean; forbidden_events: string[]};
  };
  log: string | null;
  log_named: boolean;
  state: LogState;
  detail?: string;
  client_version: string | null;
  lines: number;
  unknown: number;
  detailed_logs_off: boolean;
}

export interface Opened {
  path: string;
  what: 'settings' | 'database' | 'catalog' | 'log';
  written: boolean;
}

export interface View {
  companion_version: string;
  core_version: string;
  clients: Client[];
  records: {all: WinRecord; decks: DeckRecord[]};
  matches: Match[];
  drafts: Draft[];
  ranks: Rank[];
  counters: Counters | null;
  collection: Collection | null;
  names: Record<string, string>;
  sharing: {chosen: boolean; signed_in: boolean; waiting: number};
  tournament_mode: boolean;
  paths: Opened[];
}

export interface Named {
  card: number;
  name: string | null;
}

export interface DeckLine extends Named {
  copies: number;
  seen_by_now: number | null;
}

export type Overlay =
  | {state: 'forbidden' | 'tournament_mode' | 'forbidden_event' | 'idle'}
  | {
      state: 'game';
      game: number;
      turn: number | null;
      on_the_play: boolean | null;
      cards_seen: number;
      deck: DeckLine[];
      opponent: Named[];
    }
  | {
      state: 'draft';
      pack: number;
      pick: number;
      shown: Named[];
      taken: Named[];
    };
