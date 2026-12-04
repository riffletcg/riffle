/**
 * Sharing with Riffle's database: each kind of data a person may share for
 * Riffle's statistics, turned on by a consent of its own.
 */
import type {MessageKey} from './i18n.ts';

/** The kinds of data a person may share, each with the words that say what it holds. */
export const sharing = {
  lists: 'account.sharing.lists',
  collection: 'account.sharing.collection',
  match_results: 'account.sharing.match_results',
  opened_packs: 'account.sharing.opened_packs',
} as const satisfies Record<string, MessageKey>;

export type Shared = keyof typeof sharing;

/** Says whether a value names a kind of data that may be shared. */
export function isShared(kind: unknown): kind is Shared {
  return typeof kind === 'string' && Object.hasOwn(sharing, kind);
}

/** The consent that shares one kind of data. */
export const purposeOf = (kind: Shared) => `share_with_riffle:${kind}`;
