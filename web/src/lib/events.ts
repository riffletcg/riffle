/** Events a group holds, as the pages show them. */
import type {MessageKey} from './i18n.ts';

/** The kinds of event a group can hold, each with its words. */
export const eventKinds: Record<string, MessageKey> = {
  tournament: 'events.kind.tournament',
  league: 'events.kind.league',
  cube_night: 'events.kind.cube_night',
  pod: 'events.kind.pod',
};

/** Where an event stands, in words. */
export const eventStates: Record<string, MessageKey> = {
  open: 'events.state.open',
  running: 'events.state.running',
  done: 'events.state.done',
};

/** An event a group holds, as its members see it. */
export interface GroupEvent {
  event_id: string;
  organiser_id: string;
  group_id: string;
  game_id: string;
  format: string;
  kind: string;
  name: string;
  starts_at: string;
  state: 'open' | 'running' | 'done';
  moderation: string;
  registered: number;
  /** The reader's own registration, if they registered. */
  registration?: Registration | null;
}

/**
 * Someone registered for an event, with the list they submitted, as the
 * organiser checks it and as the person sees their own.
 */
export interface Registration {
  user_id: string;
  registered_at: string;
  list_id?: string | null;
  list_version?: string | null;
  list_text?: string | null;
  submitted_at?: string | null;
  locked_at?: string | null;
}

/** One table of a round: two players, or one with a bye, and its result once recorded. */
export interface RoundTable {
  round: number;
  table_no: number;
  first_id?: string | null;
  second_id?: string | null;
  first_wins?: number | null;
  second_wins?: number | null;
  draws?: number | null;
}

/** A player's place in an event. */
export interface Standing {
  user_id: string;
  points: number;
  wins: number;
  losses: number;
  draws: number;
}

/** A judge called to a table, and how the organiser resolved it. */
export interface JudgeCall {
  call_id: string;
  caller_id: string;
  round: number;
  table_no: number;
  called_at: string;
  resolved_at?: string | null;
  resolution?: string | null;
}
