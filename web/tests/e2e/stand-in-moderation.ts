/**
 * The service's moderation, for the browser tests, answered as the service
 * answers it: a report or a block needs an account, and a report is taken
 * once from each reader; a copyright notice needs none, asks what 512(c)(3)
 * asks, holds what it names for staff, and tells its author at once; its
 * author reads it by its number and may answer it once with a counter-notice,
 * which is sent on at once while mail is on and waits for staff to send it by
 * hand while it is off; staff decide notices, mark a claimant gone to court
 * and a counter-notice sent on; three upheld notices end an author's posting;
 * and only staff read the queue, the notices, and the reports.
 */
import {randomUUID} from 'node:crypto';
import {Refused} from './stand-in-groups.ts';

const notFound = () => new Refused(404, 'request.not_found');
const malformed = (field: string) =>
  new Refused(422, 'request.field_malformed', {field});
const now = () => new Date().toISOString();
const reasons = ['spam', 'abuse', 'illegal', 'other'];

interface Report {
  report_id: string;
  reporter_id: string;
  kind: string;
  target_id: string;
  author_id: string;
  reason: string;
  text_reported: string;
  weight: number;
  upheld: boolean | null;
  created_at: string;
}

interface Entry {
  entry_id: string;
  kind: string;
  target_id: string;
  author_id: string;
  text: string;
  reason: string;
  score: number | null;
  state: string;
  created_at: string;
}

interface Takedown {
  takedown_id: string;
  kind: string;
  target_id: string;
  author_id: string | null;
  claimant_name: string;
  claimant_address: string;
  claimant_phone: string;
  claimant_email: string;
  work: string;
  signature: string;
  received_at: string;
  state: string;
  counter_name: string | null;
  counter_address: string | null;
  counter_phone: string | null;
  counter_signature: string | null;
  upheld_at: string | null;
  countered_at: string | null;
  forwarded_at: string | null;
  restore_after: string | null;
  court_action_at: string | null;
}

/** Tells a person something, as the notifications area does. */
type Tell = (
  user: string,
  kind: string,
  payload: Record<string, unknown>,
) => void;

// How many weekdays after a counter-notice its text is shown again.
const restoredAfterWeekdays = 12;

/** When a text countered now is shown again: twelve weekdays on, as the service counts them. */
function restoration(from: Date) {
  const day = new Date(from);
  for (let weekdays = 0; weekdays < restoredAfterWeekdays;) {
    day.setUTCDate(day.getUTCDate() + 1);
    if (![0, 6].includes(day.getUTCDay())) {
      weekdays += 1;
    }
  }
  return day.toISOString();
}

/** A notice as its author reads it: never the claimant's address, phone, or email. */
const authorView = (takedown: Takedown) => ({
  takedown_id: takedown.takedown_id,
  kind: takedown.kind,
  target_id: takedown.target_id,
  claimant_name: takedown.claimant_name,
  work: takedown.work,
  received_at: takedown.received_at,
  state: takedown.state,
  countered_at: takedown.countered_at,
  restore_after: takedown.restore_after,
});

/** Refuses a field that is empty, as the service bounds each one. */
function filled(sent: Sent, fields: string[]) {
  for (const field of fields) {
    if (!String(sent[field] ?? '').trim()) {
      throw malformed(field);
    }
  }
}

/** Refuses a statement that was not affirmed, naming it. */
function affirmed(sent: Sent, fields: string[]) {
  for (const field of fields) {
    if (sent[field] !== true) {
      throw new Refused(422, 'moderation.statement_unaffirmed', {field});
    }
  }
}

/** One thing shown to others, as a test makes it: its kind, its author, and its text. */
interface Shown {
  author_id: string;
  text: string;
}

/** What a request's body may hold, across these routes. */
type Sent = Record<string, unknown>;

export class StandInModeration {
  readonly reports: Report[] = [];
  readonly queue: Entry[] = [];
  readonly takedowns: Takedown[] = [];
  /** The accounts with staff rights, by id. */
  readonly staff = new Set<string>();
  /** What has been shown to others, by kind and id, so a report can name its author. */
  private readonly shown = new Map<string, Shown>();
  /** Whom each account has blocked, by its id, shared with the profiles' stand-in. */
  private readonly blocks: Map<string, Set<string>>;

  /**
   * @param blocks Whom each account has blocked, shared with the profiles' stand-in.
   * @param tell Tells an author of a notice about their text.
   * @param mail Whether the service has a mail provider, without which a counter-notice waits for staff.
   */
  constructor(
    blocks: Map<string, Set<string>>,
    private readonly tell: Tell = () => {},
    private readonly mail = {on: true},
  ) {
    this.blocks = blocks;
  }

  /** Says whether an author's upheld notices, three or more, have ended their posting. */
  postingEnded(author: string) {
    const upheld = this.takedowns.filter(
      each =>
        each.author_id === author &&
        each.upheld_at !== null &&
        each.state !== 'restored',
    );
    return upheld.length >= 3;
  }

  /** Shows a text to others, as another area would, and returns its id. */
  show(kind: string, author_id: string, text: string) {
    const id = randomUUID();
    this.shown.set(`${kind} ${id}`, {author_id, text});
    return id;
  }

  /** Answers a route under `/v1/moderation`; `me` refuses a request signed in as no one. */
  answer(me: () => string, method: string, url: URL, sent: Sent) {
    const route = `${method} ${url.pathname.slice('/v1/moderation'.length)}`;
    if (route === 'POST /takedowns') {
      return {status: 202, json: this.notice(sent)};
    }
    if (route === 'GET /wait') {
      return {json: this.wait()};
    }
    const user = me();
    if (route === 'POST /reports') {
      this.report(user, sent);
      return {status: 202, json: null};
    }
    if (route === 'GET /blocks') {
      return {json: {items: [...(this.blocks.get(user) ?? [])].sort()}};
    }
    const [, verb, blocked] =
      /^(PUT|DELETE) \/blocks\/([\w-]+)$/.exec(route) ?? [];
    if (blocked) {
      this.block(user, blocked, verb === 'PUT');
      return {status: 204};
    }
    const [, read] = /^GET \/takedowns\/([\w-]+)$/.exec(route) ?? [];
    if (read) {
      return {json: authorView(this.authored(user, read))};
    }
    const [, countered] =
      /^POST \/takedowns\/([\w-]+)\/counter-notice$/.exec(route) ?? [];
    if (countered) {
      return {status: 202, json: this.counter(user, countered, sent)};
    }
    if (route.includes(' /staff/')) {
      return this.asStaff(user, route, url, sent);
    }
    throw notFound();
  }

  /** How long the oldest held text has waited, and the seven days a person takes at most. */
  private wait() {
    const held = this.queue
      .filter(entry => entry.state === 'pending')
      .map(entry => Date.parse(entry.created_at));
    return {
      oldest_seconds: held.length
        ? Math.floor((Date.now() - Math.min(...held)) / 1000)
        : null,
      objective_seconds: 7 * 86_400,
    };
  }

  private target(sent: Sent) {
    const shown = this.shown.get(`${sent.kind} ${sent.target_id}`);
    if (!shown) {
      throw notFound();
    }
    return shown;
  }

  private report(user: string, sent: Sent) {
    if (!reasons.includes(String(sent.reason))) {
      throw malformed('reason');
    }
    const shown = this.target(sent);
    if (shown.author_id === user) {
      throw new Refused(422, 'moderation.own_text');
    }
    const again = this.reports.some(
      report =>
        report.reporter_id === user &&
        report.kind === sent.kind &&
        report.target_id === sent.target_id,
    );
    if (again) {
      throw new Refused(409, 'moderation.reported');
    }
    const report = {
      report_id: randomUUID(),
      reporter_id: user,
      kind: String(sent.kind),
      target_id: String(sent.target_id),
      author_id: shown.author_id,
      reason: String(sent.reason),
      text_reported: shown.text,
      weight: 1,
      upheld: null,
      created_at: now(),
    };
    this.reports.push(report);
    this.hold(report, 'reports');
  }

  /** Puts a text before staff, once while it waits. */
  private hold(
    {kind, target_id}: {kind: string; target_id: string},
    reason: string,
  ) {
    const waiting = this.queue.some(
      entry =>
        entry.kind === kind &&
        entry.target_id === target_id &&
        entry.state === 'pending',
    );
    if (!waiting) {
      const {author_id, text} = this.shown.get(`${kind} ${target_id}`)!;
      this.queue.push({
        entry_id: randomUUID(),
        kind,
        target_id,
        author_id,
        text,
        reason,
        score: null,
        state: 'pending',
        created_at: now(),
      });
    }
  }

  private block(user: string, blocked: string, on: boolean) {
    if (blocked === user) {
      throw new Refused(422, 'moderation.own_text');
    }
    const all = this.blocks.get(user) ?? new Set();
    if (on) {
      all.add(blocked);
    } else {
      all.delete(blocked);
    }
    this.blocks.set(user, all);
  }

  /** Takes a copyright notice, holds what it names, and tells its author. */
  notice(sent: Sent) {
    filled(sent, [
      'work',
      'claimant_name',
      'claimant_address',
      'claimant_phone',
      'claimant_email',
    ]);
    if (!String(sent.claimant_email).includes('@')) {
      throw malformed('claimant_email');
    }
    affirmed(sent, ['good_faith', 'accurate']);
    filled(sent, ['signature']);
    const shown = this.target(sent);
    const takedown: Takedown = {
      takedown_id: randomUUID(),
      kind: String(sent.kind),
      target_id: String(sent.target_id),
      author_id: shown.author_id,
      claimant_name: String(sent.claimant_name),
      claimant_address: String(sent.claimant_address),
      claimant_phone: String(sent.claimant_phone),
      claimant_email: String(sent.claimant_email),
      work: String(sent.work),
      signature: String(sent.signature),
      received_at: now(),
      state: 'received',
      counter_name: null,
      counter_address: null,
      counter_phone: null,
      counter_signature: null,
      upheld_at: null,
      countered_at: null,
      forwarded_at: null,
      restore_after: null,
      court_action_at: null,
    };
    this.takedowns.push(takedown);
    this.hold(takedown, 'takedown');
    this.tell(shown.author_id, 'moderation.copyright_notice', {
      takedown_id: takedown.takedown_id,
      kind: takedown.kind,
      target_id: takedown.target_id,
      claimant_name: takedown.claimant_name,
      work: takedown.work,
    });
    return {takedown_id: takedown.takedown_id};
  }

  /** A notice about the reader's own text; any other is not found. */
  private authored(user: string, id: string) {
    const takedown = this.takedowns.find(
      each => each.takedown_id === id && each.author_id === user,
    );
    if (!takedown) {
      throw notFound();
    }
    return takedown;
  }

  private counter(user: string, id: string, sent: Sent) {
    filled(sent, ['name', 'address', 'phone']);
    affirmed(sent, ['mistake', 'consent']);
    filled(sent, ['signature']);
    const takedown = this.authored(user, id);
    if (!['received', 'upheld'].includes(takedown.state)) {
      throw notFound();
    }
    const at = new Date();
    Object.assign(takedown, {
      state: 'countered',
      counter_name: String(sent.name),
      counter_address: String(sent.address),
      counter_phone: String(sent.phone),
      counter_signature: String(sent.signature),
      countered_at: at.toISOString(),
      restore_after: restoration(at),
      forwarded_at: this.mail.on ? at.toISOString() : null,
    });
    return authorView(takedown);
  }

  private asStaff(user: string, route: string, url: URL, sent: Sent) {
    if (!this.staff.has(user)) {
      throw new Refused(403, 'request.forbidden');
    }
    if (route === 'GET /staff/queue') {
      return {
        json: {items: this.queue.filter(entry => entry.state === 'pending')},
      };
    }
    if (route === 'GET /staff/takedowns') {
      const open = ['received', 'countered', 'in_court'];
      return {
        json: {items: this.takedowns.filter(each => open.includes(each.state))},
      };
    }
    if (route === 'GET /staff/reports') {
      const kind = url.searchParams.get('kind');
      const target = url.searchParams.get('target_id');
      return {
        json: {
          items: this.reports.filter(
            report => report.kind === kind && report.target_id === target,
          ),
        },
      };
    }
    const [, entry] =
      /^POST \/staff\/queue\/([\w-]+)\/decide$/.exec(route) ?? [];
    if (entry) {
      return {json: this.decide(entry, sent.decision === 'remove')};
    }
    const [, notice, step] =
      /^POST \/staff\/takedowns\/([\w-]+)\/(decide|court-action|forwarded)$/.exec(
        route,
      ) ?? [];
    if (notice) {
      const takedown = this.takedowns.find(each => each.takedown_id === notice);
      if (!takedown) {
        throw notFound();
      }
      return {json: this.settle(takedown, step, sent.upheld === true)};
    }
    throw notFound();
  }

  /**
   * Decides a notice, as the service takes each decision in each state: upheld,
   * its text stays hidden and counts against its author; rejected, it is shown
   * again. Or marks a countered notice's claimant gone to court, which keeps
   * its text hidden, or its counter-notice sent on by hand.
   */
  private settle(takedown: Takedown, step: string, upheld: boolean) {
    const at = now();
    const open = ['received', 'countered', 'in_court'];
    if (step === 'court-action' && takedown.state === 'countered') {
      Object.assign(takedown, {
        state: 'in_court',
        court_action_at: at,
        restore_after: null,
      });
      this.tell(takedown.author_id!, 'moderation.copyright_court', {
        takedown_id: takedown.takedown_id,
        kind: takedown.kind,
        target_id: takedown.target_id,
      });
    } else if (
      step === 'forwarded' &&
      takedown.countered_at &&
      !takedown.forwarded_at
    ) {
      takedown.forwarded_at = at;
    } else if (
      step === 'decide' &&
      upheld &&
      !takedown.upheld_at &&
      open.includes(takedown.state)
    ) {
      takedown.upheld_at = at;
      takedown.state =
        takedown.state === 'received' ? 'upheld' : takedown.state;
      this.settleHeld(takedown, true);
    } else if (
      step === 'decide' &&
      !upheld &&
      [...open, 'upheld'].includes(takedown.state)
    ) {
      Object.assign(takedown, {
        state: 'rejected',
        upheld_at: null,
        restore_after: null,
      });
      this.settleHeld(takedown, false);
    } else {
      throw notFound();
    }
    return takedown;
  }

  /** Settles the held text a notice names, and tells its author. */
  private settleHeld(takedown: Takedown, hidden: boolean) {
    const held = this.queue.find(
      each =>
        each.kind === takedown.kind &&
        each.target_id === takedown.target_id &&
        each.state === 'pending',
    );
    if (held) {
      this.decide(held.entry_id, hidden);
    }
    this.tell(takedown.author_id!, 'moderation.decision', {
      kind: takedown.kind,
      target_id: takedown.target_id,
      decision: hidden ? 'hidden' : 'approved',
    });
  }

  /** Settles a held text and the reports on it. */
  private decide(id: string, removed: boolean) {
    const entry = this.queue.find(
      each => each.entry_id === id && each.state === 'pending',
    );
    if (!entry) {
      throw notFound();
    }
    entry.state = removed ? 'removed' : 'approved';
    for (const report of this.reports) {
      if (report.kind === entry.kind && report.target_id === entry.target_id) {
        report.upheld = removed;
      }
    }
    return entry;
  }
}
