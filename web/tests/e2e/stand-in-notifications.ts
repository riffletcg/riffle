/**
 * The service's notifications, for the browser tests, answered as a service
 * with no push carrier answers them: each reader's notices newest first,
 * each marked read once; channels by email, while the service has a mail
 * provider, or by webhook, each asked for once, a webhook's secret given only
 * when it is added; and no push key and no live stream.
 */
import {randomBytes, randomUUID} from 'node:crypto';
import {Refused} from './stand-in-groups.ts';

const notFound = () => new Refused(404, 'request.not_found');
const now = () => new Date().toISOString();

interface Notice {
  delivery_id: number;
  kind: string;
  payload: Record<string, unknown>;
  created_at: string;
  read_at: string | null;
}

interface Subscription {
  subscription_id: string;
  user_id: string;
  kind: string;
  channel: string;
  endpoint: string | null;
  created_at: string;
}

/** A subscription as its owner reads it, without whose it is. */
const shown = (subscription: Subscription): Partial<Subscription> => {
  const read: Partial<Subscription> = {...subscription};
  delete read.user_id;
  return read;
};

/** What a request's body may hold, across these routes. */
type Sent = Record<string, unknown>;

export class StandInNotifications {
  private readonly notices = new Map<string, Notice[]>();
  private readonly subscriptions: Subscription[] = [];
  private delivered = 0;

  /** @param mail Whether the service has a mail provider, without which it tells no one by email. */
  constructor(private readonly mail = {on: true}) {}

  /** Tells a user something, as another area does. */
  notify(user: string, kind: string, payload: Record<string, unknown> = {}) {
    const listed = this.notices.get(user) ?? [];
    listed.unshift({
      delivery_id: ++this.delivered,
      kind,
      payload,
      created_at: now(),
      read_at: null,
    });
    this.notices.set(user, listed);
  }

  /** Answers a route under `/v1/notifications` for a signed-in user. */
  answer(me: string, method: string, url: URL, sent: Sent) {
    const route = `${method} ${url.pathname.slice('/v1/notifications'.length)}`;
    if (route === 'GET ') {
      const size = Number(url.searchParams.get('page_size') ?? 50);
      const listed = this.notices.get(me) ?? [];
      return {
        json: {
          items: listed.slice(0, size),
          next_page_token: listed.length > size ? 'more' : null,
        },
      };
    }
    const [, read] = /^POST \/(\d+)\/read$/.exec(route) ?? [];
    if (read) {
      const notice = this.notices
        .get(me)
        ?.find(each => each.delivery_id === Number(read));
      if (!notice) {
        throw notFound();
      }
      notice.read_at ??= now();
      return {status: 204};
    }
    if (route === 'GET /subscriptions') {
      return {
        json: this.subscriptions.filter(each => each.user_id === me).map(shown),
      };
    }
    if (route === 'POST /subscriptions') {
      return {status: 201, json: this.subscribe(me, sent)};
    }
    const [, stopped] = /^DELETE \/subscriptions\/([\w-]+)$/.exec(route) ?? [];
    if (stopped) {
      const at = this.subscriptions.findIndex(
        each => each.subscription_id === stopped && each.user_id === me,
      );
      if (at < 0) {
        throw notFound();
      }
      this.subscriptions.splice(at, 1);
      return {status: 204};
    }
    if (route === 'GET /push/key') {
      throw new Refused(503, 'notifications.push_unavailable');
    }
    if (route === 'GET /stream') {
      throw new Refused(503, 'notifications.stream_unavailable');
    }
    throw notFound();
  }

  private subscribe(me: string, sent: Sent) {
    const channel = String(sent.channel);
    const endpoint = sent.endpoint ? String(sent.endpoint) : null;
    const malformed = (field: string) =>
      new Refused(422, 'request.field_malformed', {field});
    if (channel === 'push' || (channel === 'email' && !this.mail.on)) {
      throw new Refused(422, 'notifications.channel_unavailable');
    }
    if (channel === 'email' ? endpoint : !endpoint?.startsWith('https://')) {
      throw malformed('endpoint');
    }
    if (!['email', 'webhook'].includes(channel)) {
      throw malformed('channel');
    }
    const kind = String(sent.kind);
    const again = this.subscriptions.some(
      each =>
        each.user_id === me &&
        each.kind === kind &&
        each.channel === channel &&
        each.endpoint === endpoint,
    );
    if (again) {
      throw new Refused(409, 'notifications.subscribed');
    }
    const added = {
      subscription_id: randomUUID(),
      user_id: me,
      kind,
      channel,
      endpoint,
      created_at: now(),
    };
    this.subscriptions.push(added);
    return {
      ...shown(added),
      secret:
        channel === 'webhook' ? `whs_${randomBytes(8).toString('hex')}` : null,
    };
  }
}
