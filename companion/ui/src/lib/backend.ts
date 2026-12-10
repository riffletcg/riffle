/** The program behind the pages: the only thing they ever talk to. */
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import type {Guess, Overlay, View} from './types.ts';

export const view = () => invoke<View>('view');
export const overlay = () => invoke<Overlay>('overlay');
export const guess = () => invoke<Guess | null>('guess');

/** The logs of a client version not yet checked, held to download. */
export const heldLog = (client: string) => invoke<string>('held_log', {client});

export const setTournamentMode = (on: boolean) =>
  invoke<void>('set_tournament_mode', {on});

/** Names the path of a client's log, or goes back to the usual place for it. */
export const setLog = (client: string, path: string | null) =>
  invoke<void>('set_log', {client, path});

/**
 * Keeps something up to date: reads it now, and again whenever the program
 * says what it shows may have changed.
 */
export function follow<T>(
  read: () => Promise<T>,
  shown: (value: T) => void,
  failed: (reason: string) => void,
): void {
  const refresh = () => read().then(shown, reason => failed(String(reason)));
  void listen('changed', refresh);
  void refresh();
}
