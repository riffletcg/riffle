/** The notices the service lists for a reader, and how the site words each kind. */
import {resolve} from '$app/paths';
import type {MessageKey, Values} from '#lib/i18n.ts';
import {t} from '#lib/words.ts';
import {kindWords, noticeHref} from '../report/moderated.ts';

/** One notice in the reader's list. */
export interface Notice {
  delivery_id: number;
  kind: string;
  payload: Record<string, unknown>;
  created_at: string;
  read_at?: string | null;
}

/** A channel the reader asked to be told by, besides the list. */
export interface Subscription {
  subscription_id: string;
  kind: string;
  channel: 'email' | 'push' | 'webhook';
  endpoint?: string | null;
  /** For a new webhook only, once: what its deliveries are signed with. */
  secret?: string | null;
  created_at: string;
}

interface NoticeKind {
  /** What a reader asks to be told of, such as trades offered to them. */
  name: MessageKey;
  /** One notice, filled with the notice's values. */
  words: MessageKey;
  /** The page the notice is about. */
  page?: (payload: Record<string, unknown>) => string;
}

/** Each kind of notice the service sends. */
export const noticeKinds = {
  'trading.offered': {
    name: 'notifications.name.tradeOffered',
    words: 'notifications.kind.tradeOffered',
    page: () => resolve('/trades'),
  },
  'trading.answered': {
    name: 'notifications.name.tradeAnswered',
    words: 'notifications.kind.tradeAnswered',
    page: () => resolve('/trades'),
  },
  'events.judge_called': {
    name: 'notifications.name.judgeCalled',
    words: 'notifications.kind.judgeCalled',
    page: payload =>
      resolve('/events/[event]', {event: String(payload.event_id)}),
  },
  'lists.collaborator_added': {
    name: 'notifications.name.collaboratorAdded',
    words: 'notifications.kind.collaboratorAdded',
    page: () => resolve('/lists'),
  },
  'lists.suggested': {
    name: 'notifications.name.suggested',
    words: 'notifications.kind.suggested',
    page: () => resolve('/lists'),
  },
  'market.alert_met': {
    name: 'notifications.name.alertMet',
    words: 'notifications.kind.alertMet',
  },
  'play.invited': {
    name: 'notifications.name.invited',
    words: 'notifications.kind.invited',
  },
  'social.followed': {
    name: 'notifications.name.followed',
    words: 'notifications.kind.followed',
  },
  'accounts.handle_taken': {
    name: 'notifications.name.handleTaken',
    words: 'notifications.kind.handleTaken',
    page: () => `${resolve('/account')}#handles`,
  },
  'moderation.decision': {
    name: 'notifications.name.decision',
    words: 'notifications.kind.decision',
    page: () => resolve('/report/policy'),
  },
  'moderation.copyright_notice': {
    name: 'notifications.name.copyrightNotice',
    words: 'notifications.kind.copyrightNotice',
    page: payload => noticeHref(String(payload.takedown_id)),
  },
  'moderation.copyright_court': {
    name: 'notifications.name.copyrightCourt',
    words: 'notifications.kind.copyrightCourt',
    page: payload => noticeHref(String(payload.takedown_id)),
  },
} satisfies Record<string, NoticeKind>;

const kindOf = (kind: string): NoticeKind | undefined =>
  Object.hasOwn(noticeKinds, kind)
    ? noticeKinds[kind as keyof typeof noticeKinds]
    : undefined;

/** Names a kind a reader asks to be told of; `*` is every kind. */
export const kindName = (kind: string) =>
  t(
    kind === '*'
      ? 'notifications.name.every'
      : (kindOf(kind)?.name ?? 'notifications.name.other'),
  );

/**
 * Says what a notice is about, in the words for its kind, filled with its own
 * values that are text or numbers. A notice from moderation also names the
 * kind of thing it is about.
 */
export function noticeText(notice: Notice): string {
  const kind = kindOf(notice.kind);
  if (!kind) {
    return t('notifications.kind.other');
  }
  const values: Values = {};
  for (const [name, value] of Object.entries(notice.payload)) {
    if (typeof value === 'string' || typeof value === 'number') {
      values[name] = value;
    }
  }
  if (notice.kind.startsWith('moderation.')) {
    values.thing = t(kindWords(String(notice.payload.kind)));
  }
  return t(kind.words, values);
}

/** The page a notice is about, when the site has one. */
export const noticePage = (notice: Notice) =>
  kindOf(notice.kind)?.page?.(notice.payload);
