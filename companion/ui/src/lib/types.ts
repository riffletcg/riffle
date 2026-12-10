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

/** A pack of a draft that came back round to the person. */
export interface Lap {
  pack: number;
  seen_at: number;
  back_at: number;
  wheeled: number[];
  taken_by_others: number[];
}

export interface Draft extends Kept {
  event: string;
  picks: Pick[];
  laps: Lap[];
}

/** How games went with one card in the deck they began with. */
export interface CardRecord {
  card: number;
  games: Rate;
}

/** How games went after a number of mulligans. */
export interface MulliganRecord {
  mulligans: number;
  or_more: boolean;
  games: Rate;
  on_the_play: Rate;
  on_the_draw: Rate;
}

export interface Streak {
  won: boolean;
  matches: number;
}

/** One sitting: matches each begun soon after the one before. */
export interface Session {
  began: number;
  last_began: number;
  matches: Rate;
  games: number;
  longest_wins: number;
  longest_losses: number;
  streak: Streak | null;
}

export type Rarity = 'basic' | 'common' | 'uncommon' | 'rare' | 'mythic';

export interface Missing extends Named {
  copies: number;
  rarity: Rarity | null;
}

export interface Wanted {
  list: string;
  copies: number;
  missing: Missing[];
  needs: Partial<Record<Rarity, number>>;
  can_finish: boolean;
  unknown: string[];
}

/** What a client's wanted lists still take to craft. */
export interface Plan {
  client: string;
  held: Partial<Record<Rarity, number>> | null;
  lists: Wanted[];
  next: (Missing & {lists: number})[];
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

/** How the reader stands with a client's version. */
export type Standing = 'working' | 'degraded' | 'broken' | 'unverified';

export interface Client {
  client: string;
  allowed: {
    read_log: boolean;
    upload: boolean;
    live: {
      allowed: boolean;
      forbidden_events: string[];
      opponent_guess: boolean;
    };
  };
  log: string | null;
  log_named: boolean;
  state: LogState;
  detail?: string;
  client_version: string | null;
  standing: Standing | null;
  /** How many earlier logs of an unverified version are held to download. */
  held: number;
  lines: number;
  unknown: number;
  detailed_logs_off: boolean;
}

export interface Opened {
  path: string;
  what: 'settings' | 'window' | 'catalog' | 'wanted' | 'log';
  written: boolean;
}

export interface View {
  companion_version: string;
  core_version: string;
  clients: Client[];
  records: {all: WinRecord; decks: DeckRecord[]};
  cards: CardRecord[];
  mulligans: MulliganRecord[];
  sessions: Session[];
  matches: Match[];
  drafts: Draft[];
  ranks: Rank[];
  counters: Counters | null;
  collection: Collection | null;
  crafting: Plan[];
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

/** A guess at the rest of the opponent's deck from earlier opponents. */
export interface Guess {
  alike: number;
  cards: (Named & {opponents: number})[];
}
