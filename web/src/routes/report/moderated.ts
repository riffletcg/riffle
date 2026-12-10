/** What people show each other that can be reported, and how the service's moderation names it. */
import {resolve} from '$app/paths';
import type {MessageKey} from '#lib/i18n.ts';

/** Each kind of shown text the service moderates, and the words that name one. */
export const kinds = {
  'lists.list': 'moderation.kind.list',
  'lists.custom_item': 'moderation.kind.customItem',
  'lists.suggestion': 'moderation.kind.suggestion',
  'social.profile': 'moderation.kind.profile',
  'social.comment': 'moderation.kind.comment',
  'social.group': 'moderation.kind.group',
  'social.gauntlet': 'moderation.kind.gauntlet',
  'events.event': 'moderation.kind.event',
  'events.list': 'moderation.kind.eventList',
  'events.ruling': 'moderation.kind.ruling',
  'trading.trade': 'moderation.kind.trade',
  'store.page': 'moderation.kind.storePage',
} as const satisfies Record<string, MessageKey>;

export type Kind = keyof typeof kinds;

export const isKind = (kind: string): kind is Kind =>
  Object.hasOwn(kinds, kind);

/** Names a kind of shown text; one the site has no words for is named as a thing. */
export const kindWords = (kind: string): MessageKey =>
  isKind(kind) ? kinds[kind] : 'moderation.kind.other';

/** Why a reader reports something, as the service names each reason. */
export const reasons = {
  spam: 'moderation.reason.spam',
  abuse: 'moderation.reason.abuse',
  illegal: 'moderation.reason.illegal',
  other: 'moderation.reason.other',
} as const satisfies Record<string, MessageKey>;

const uuid = /^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$/i;

/** Says whether a value is an id as the service writes one. */
export const isId = (value: unknown): value is string =>
  typeof value === 'string' && uuid.test(value);

/** One thing shown to others, by its kind and its id. */
export interface Target {
  kind: Kind;
  id: string;
}

/** Reads the thing an address names, or nothing when it names none the service moderates. */
export function targetOf(query: URLSearchParams): Target | undefined {
  const kind = query.get('kind') ?? '';
  const id = query.get('id') ?? '';
  return isKind(kind) && isId(id) ? {kind, id} : undefined;
}

/** The query that names a thing to the report and copyright pages. */
const named = ({kind, id}: Target, author?: string) =>
  new URLSearchParams({kind, id, ...(author ? {author} : {})});

/**
 * The address of the page that reports one thing, for a Report link beside
 * it. With its author's account id the page also offers to block them.
 */
export const reportHref = (target: Target, author?: string) =>
  `${resolve('/report')}?${named(target, author)}`;

/** The address of the page that sends a copyright notice about one thing. */
export const copyrightHref = (target?: Target) =>
  resolve('/report/copyright') + (target ? `?${named(target)}` : '');

/**
 * The query that asks the service for the page a token names, or the first,
 * with any other fields the route reads.
 */
export function pageQuery(
  token: string | null,
  fields: Record<string, string> = {},
): string {
  const query = new URLSearchParams({
    ...fields,
    ...(token ? {page_token: token} : {}),
  });
  return query.size ? `?${query}` : '';
}

/** A text held for a person to decide on, as staff read it. */
export interface QueueEntry {
  entry_id: string;
  kind: string;
  target_id: string;
  author_id: string;
  text: string;
  reason: 'first_texts' | 'check' | 'reports' | 'takedown';
  score?: number | null;
  state: string;
  created_at: string;
}

/** Where a copyright notice stands, as the service names it. */
export type NoticeState =
  'received' | 'upheld' | 'rejected' | 'countered' | 'in_court' | 'restored';

/** The words for each state of a copyright notice, for its author and for staff. */
export const noticeStates: Record<NoticeState, MessageKey> = {
  received: 'notice.state.received',
  upheld: 'notice.state.upheld',
  rejected: 'notice.state.rejected',
  countered: 'notice.state.countered',
  in_court: 'notice.state.inCourt',
  restored: 'notice.state.restored',
};

/** The states in which the author of what a notice names may answer it. */
export const answerable: readonly NoticeState[] = ['received', 'upheld'];

/** A copyright notice about the reader's own text, as its author reads it. */
export interface AuthorTakedown {
  takedown_id: string;
  kind: string;
  target_id: string;
  claimant_name: string;
  work: string;
  received_at: string;
  state: NoticeState;
  countered_at?: string | null;
  restore_after?: string | null;
}

/** A copyright notice, as staff read it: everything the claimant and the author sent. */
export interface TakedownView extends AuthorTakedown {
  author_id?: string | null;
  claimant_address: string;
  claimant_phone: string;
  claimant_email: string;
  signature: string;
  counter_name?: string | null;
  counter_address?: string | null;
  counter_phone?: string | null;
  counter_signature?: string | null;
  upheld_at?: string | null;
  forwarded_at?: string | null;
  court_action_at?: string | null;
}

/** The address of the page where an author reads a notice about their text, and answers it. */
export const noticeHref = (notice: string) =>
  `${resolve('/report/counter')}?${new URLSearchParams({notice})}`;

/** One report, as staff read it. */
export interface ReportView {
  report_id: string;
  reporter_id?: string | null;
  author_id: string;
  reason: string;
  text_reported: string;
  weight: number;
  upheld?: boolean | null;
  created_at: string;
}
