/**
 * The service's accounts routes, for the browser tests, with the steps a
 * reader takes to sign in and to make and unlock their keys.
 *
 * It sends no email: a test opens the link an email would have carried, and
 * the token in that link says what the link is for. `rfl_known_<name>` signs
 * in to an account that exists, `rfl_new_<name>` makes one,
 * `rfl_stale_<name>` signs in to a session too old for a change that needs a
 * recent sign-in, and any other token was never sent. A token may end in
 * `-<number>`, so a test can sign the same account in again with a link not
 * yet used. A passkey signs in afresh, as the service's re-authentication
 * asks.
 *
 * Two outside apps are registered, each sent back to the site's own home
 * page: `app`, which Riffle has not checked, and `checked`, which it has.
 *
 * A handle is claimed at any source, and verified only at `melee`, whose
 * profile page holds the claim's code when the handle begins `proven`. The
 * sources a claim can be checked at are `melee` and `topdeck`, except for an
 * account whose name begins `early`, which reads them as the service answers
 * before it serves a players release. While the service has no mail
 * provider, it refuses to send any email.
 */
import {randomBytes, randomUUID} from 'node:crypto';
import type {IncomingMessage} from 'node:http';
import {expect, type Browser, type Page} from '@playwright/test';
import {servers} from '../../playwright.config.ts';
import {Refused} from './stand-in-groups.ts';

const minimumAge = 13;

/** The sources a claim can be checked at, as the service lists them from its players release. */
const handleSources = [
  {
    source: 'melee',
    title: 'Melee',
    games: ['mtg', 'fab'],
    profile_url: 'https://melee.example/players/{handle}',
  },
  {
    source: 'topdeck',
    title: 'TopDeck',
    games: ['mtg'],
    profile_url: 'https://topdeck.example/profile/{handle}',
  },
];

/** The binder every link is asked for with, which only the asking browser holds. */
const binder = 'rfb_browser';

const cookieRules = 'Path=/; Secure; HttpOnly; SameSite=Lax';
const cookie = (name: string, value: string, seconds: number) =>
  `__Host-riffle_${name}=${value}; Max-Age=${seconds}; ${cookieRules}`;

interface Account {
  email: string;
  user_id: string;
  /** The wrapped keys a device stored, and the space's keys. */
  keys?: Record<string, unknown>;
  spaceKeys: Array<Record<string, unknown>>;
  /** The master key as each passkey's secret wraps it, by the passkey's id. */
  wraps: Record<string, unknown>;
  tokens: Array<Record<string, unknown>>;
  grants: Array<Record<string, unknown>>;
  claims: Claim[];
  /** Each time someone other than the account reached its data, newest first. */
  access: Array<{
    entry_id: number;
    actor: string;
    actor_id: string;
    action: string;
    at: string;
  }>;
  events: Array<{event_id: number; kind: string; at: string; detail: object}>;
  passkeys: Array<{
    credential_id: string;
    name: string;
    created_at: string;
    last_used_at: null;
  }>;
  /** The sessions of the account's other browsers. */
  elsewhere: Set<string>;
  consents: Consent[];
  /** Set once staff closed the account. */
  closure?: {closed_at: string; reason: string; export_until: string};
}

// What a closed account may still do: read itself, export, erase, and sign out.
const whileClosed = [
  'GET /v1/accounts/me',
  'POST /v1/accounts/export',
  'POST /v1/accounts/erasure',
  'GET /v1/accounts/session',
  'DELETE /v1/accounts/session',
];

// How long a closed account may still export its data.
const closedExportDays = 30;

/** A new device's request for the master key. */
interface Approval {
  request_id: string;
  user_id: string;
  new_device_public_key: string;
  sealed_master_key: string | null;
  state: string;
  created_at: string;
  expires_at: string;
}

/** The outside apps, by their ids, and where each is sent back to. */
const apps = {
  app: {client_id: 'app', name: 'Deck Helper', uri: null, verified: false},
  checked: {
    client_id: 'checked',
    name: 'Table Timer',
    uri: null,
    verified: true,
  },
};
const appReturn = `${servers.released}/`;

/** A handle an account claimed, as the service keeps it. */
interface Claim {
  claim_id: string;
  source: string;
  handle: string;
  proof: string;
  state: 'hidden' | 'verified';
  claimed_at: string;
  verified_at: string | null;
}

/** Reads a handle's claim from a body, as the service checks it. */
function claimOf(sent: Partial<Sent>) {
  const source = String(sent.source ?? '');
  const handle = String(sent.handle ?? '');
  if (!/^[a-z0-9_-]{1,40}$/.test(source)) {
    throw new Refused(422, 'request.field_malformed', {field: 'source'});
  }
  if (!handle || handle.length > 100 || handle.includes('\n')) {
    throw new Refused(422, 'request.field_malformed', {field: 'handle'});
  }
  return {source, handle};
}

interface Consent {
  consent_id: string;
  purpose: string;
  text_version: string;
  granted_at: string;
  revoked_at: string | null;
}

/** The purposes a person may agree to here: sharing one kind of data at a time with Riffle. */
const purposes = ['lists', 'collection', 'match_results', 'opened_packs'].map(
  kind => `share_with_riffle:${kind}`,
);

interface Session {
  id: string;
  account: Account;
  userAgent: string;
  /** Whether the sign-in is recent enough to add a passkey. */
  fresh: boolean;
}

/** What a request's body may hold, across the accounts routes. */
interface Sent {
  email: string;
  approved: boolean;
  client_id: string;
  redirect_uri: string;
  scope: string;
  resource: string;
  state: string;
  scopes: string[];
  new_device_public_key: string;
  sealed_master_key: string;
  purpose: string;
  text_version: string;
  token: string;
  source: string;
  handle: string;
  reason?: string;
  age?: number;
  ceremony: string;
  name: string;
  credential: {
    id: string;
    rawId: string;
    type: string;
    response: {clientDataJSON: string};
  };
}

const cookies = (request: IncomingMessage) =>
  new Map(
    (request.headers.cookie ?? '')
      .split(';')
      .map(pair => pair.trim().split('=') as [string, string]),
  );

/** The accounts, their sessions, and the links and passkeys they sign in with. */
export class StandInAccounts {
  private readonly usedLinks = new Set<string>();
  private readonly sessions = new Map<string, Session>();
  private readonly challenges = new Map<string, string>();
  private readonly credentials = new Map<string, Account>();
  // An account is kept by its name, so a second sign-in finds what the first saved.
  private readonly accounts = new Map<string, Account>();
  private readonly approvals = new Map<string, Approval>();
  private eventNumber = 0;

  /**
   * @param erased Called with the user id of each account its owner erases.
   * @param staff The user ids of the accounts with staff rights.
   * @param mail Whether the service has a mail provider, without which it sends no email.
   * @param models The company a model's requests are sent to, without which lists cannot be read for one.
   */
  constructor(
    private readonly erased: (user_id: string) => void = () => {},
    private readonly staff: ReadonlySet<string> = new Set(),
    private readonly mail = {on: true},
    private readonly models: {provider: string | null} = {provider: null},
  ) {}

  /** The account of a name, made the first time the name is used. */
  accountOf(name: string): Account {
    if (!this.accounts.has(name)) {
      this.accounts.set(name, {
        email: `${name}@example.com`,
        user_id: randomUUID(),
        spaceKeys: [],
        wraps: {},
        tokens: [],
        grants: [],
        claims: [],
        access: [],
        events: [],
        passkeys: [],
        elsewhere: new Set([randomUUID()]),
        consents: [],
      });
    }
    return this.accounts.get(name)!;
  }

  private byId(user_id: string): Account | undefined {
    return [...this.accounts.values()].find(each => each.user_id === user_id);
  }

  /** Says whether staff closed the account of a user id, which hides it from everyone else. */
  closed(user_id: string): boolean {
    return Boolean(this.byId(user_id)?.closure);
  }

  /** The private sets the account of a user id has made readable by the service. */
  readableBy(user_id: string): Set<string> {
    const account = this.byId(user_id);
    return new Set(
      (account?.consents ?? []).flatMap(consent => {
        const [, set] = /^server_readable:(.+)$/.exec(consent.purpose) ?? [];
        return set && !consent.revoked_at ? [set] : [];
      }),
    );
  }

  /** Writes down that someone other than an account's owner reached its data, as the access log keeps it. */
  logAccess(user_id: string, actor: string, actor_id: string, action: string) {
    const account = this.byId(user_id);
    account?.access.unshift({
      entry_id: ++this.eventNumber,
      actor,
      actor_id,
      action,
      at: new Date().toISOString(),
    });
  }

  /** Refuses what a closed account may no longer do, as the service does before any route. */
  refuseClosed(request: IncomingMessage, pathname: string) {
    const secret = cookies(request).get('__Host-riffle_session') ?? '';
    const closed = this.sessions.get(secret)?.account.closure;
    if (closed && !whileClosed.includes(`${request.method} ${pathname}`)) {
      throw new Refused(403, 'accounts.closed');
    }
  }

  /** Answers staff's routes for one account: reading it, and closing it. */
  private asStaff(
    request: IncomingMessage,
    user: string,
    close: boolean,
    sent: {reason?: string},
  ) {
    if (!this.staff.has(this.userOf(request))) {
      throw new Refused(403, 'request.forbidden');
    }
    const account = this.byId(user);
    if (!account) {
      throw new Refused(404, 'request.not_found');
    }
    if (!close) {
      return {
        json: {
          user_id: user,
          created_at: '2026-11-01T12:00:00Z',
          trust_level: 1,
          staff: this.staff.has(user),
          deleted_at: null,
        },
      };
    }
    if (!sent.reason?.trim()) {
      throw new Refused(422, 'request.field_malformed', {field: 'reason'});
    }
    if (account.closure) {
      throw new Refused(409, 'accounts.already_closed');
    }
    const closed = new Date();
    const until = new Date(closed);
    until.setUTCDate(until.getUTCDate() + closedExportDays);
    account.closure = {
      closed_at: closed.toISOString(),
      reason: sent.reason.trim(),
      export_until: until.toISOString(),
    };
    return {json: account.closure};
  }

  /** Refuses an email while the service has no mail provider. */
  private mailed() {
    if (!this.mail.on) {
      throw new Refused(503, 'mail.off');
    }
  }

  /** The id of the user a request is signed in as; a request signed in as no one is refused. */
  userOf(request: IncomingMessage): string {
    return this.session(request)[1].account.user_id;
  }

  /** Writes down something that happened to how an account signs in. */
  private record(account: Account, kind: string, detail: object = {}) {
    account.events.unshift({
      event_id: ++this.eventNumber,
      kind,
      at: new Date().toISOString(),
      detail,
    });
  }

  /** Refuses what needs a recent sign-in, for a session whose sign-in is not. */
  private fresh(request: IncomingMessage) {
    const [, session] = this.session(request);
    if (!session.fresh) {
      throw new Refused(403, 'request.reauthentication_required');
    }
    return session.account;
  }

  private signIn(
    account: Account,
    request: IncomingMessage,
    fresh = true,
    method = 'email_link',
  ) {
    // A sign-in ends the session the request came with.
    this.sessions.delete(cookies(request).get('__Host-riffle_session') ?? '');
    this.record(account, 'signed_in', {method});
    const secret = `rfs_${randomBytes(8).toString('hex')}`;
    const session = {
      id: randomUUID(),
      account,
      userAgent: request.headers['user-agent']!,
      fresh,
    };
    this.sessions.set(secret, session);
    return {
      cookies: [cookie('link', '', 0), cookie('session', secret, 3600)],
      json: {user_id: randomUUID(), session_id: session.id},
    };
  }

  private session(request: IncomingMessage): [string, Session] {
    const secret = cookies(request).get('__Host-riffle_session') ?? '';
    const found = this.sessions.get(secret);
    if (!found) {
      throw new Refused(401, 'request.sign_in_required');
    }
    return [secret, found];
  }

  private startCeremony(publicKey: Record<string, unknown>) {
    const ceremony = `rfc_${randomBytes(8).toString('hex')}`;
    const challenge = randomBytes(32).toString('base64url');
    this.challenges.set(ceremony, challenge);
    return {
      json: {
        ceremony,
        options: {publicKey: {challenge, timeout: 60_000, ...publicKey}},
      },
    };
  }

  /** Checks that the browser answered this ceremony's challenge from the site. */
  private finishCeremony(sent: Sent, type: string) {
    const challenge = this.challenges.get(sent.ceremony);
    this.challenges.delete(sent.ceremony);
    const answered = JSON.parse(
      Buffer.from(
        sent.credential.response.clientDataJSON,
        'base64url',
      ).toString(),
    );
    const matches =
      sent.credential.type === 'public-key' &&
      sent.credential.id === sent.credential.rawId &&
      answered.type === type &&
      answered.challenge === challenge &&
      answered.origin === servers.released;
    if (!matches) {
      throw new Refused(422, 'accounts.ceremony_invalid');
    }
    return sent.credential.id;
  }

  /**
   * Reads an app's request as the service checks it: the app and its address
   * first, whose faults are the site's to show; the rest go back to the app.
   */
  private authorization(request: IncomingMessage, sent?: Partial<Sent>) {
    const asked =
      sent ??
      Object.fromEntries(
        new URL(request.url!, 'http://localhost').searchParams,
      );
    const id = String(asked.client_id);
    if (!Object.hasOwn(apps, id)) {
      throw new Refused(400, 'accounts.oauth_client_unknown');
    }
    const app = apps[id as keyof typeof apps];
    if (asked.redirect_uri !== undefined && asked.redirect_uri !== appReturn) {
      throw new Refused(400, 'accounts.oauth_redirect_unregistered');
    }
    const scopes = String(asked.scope ?? '')
      .split(' ')
      .filter(Boolean)
      .sort();
    if (!scopes.length) {
      throw new Refused(400, 'accounts.oauth_request_refused', {
        error: 'invalid_scope',
        redirect_to: `${appReturn}?error=invalid_scope&state=${asked.state}`,
      });
    }
    return {
      client: app,
      redirect_uri: appReturn,
      resource: asked.resource ?? 'http://localhost:8790/v1',
      scopes: scopes.map(scope => {
        const [area, right] = scope.split(':');
        return {
          scope,
          area,
          right,
          readable: scope === 'collection:read' ? ['holdings', 'binders'] : [],
        };
      }),
      granted: false,
    };
  }

  /** Reads a new device's request, or answers it from a device that holds the master key. */
  private answerApproval(
    request: IncomingMessage,
    id: string,
    answer: string | undefined,
    sent: Sent,
  ) {
    const {account} = this.session(request)[1];
    const approval = this.approvals.get(id);
    if (!approval || approval.user_id !== account.user_id) {
      throw new Refused(404, 'request.not_found');
    }
    if (answer === 'approve') {
      this.fresh(request);
      approval.sealed_master_key = sent.sealed_master_key;
      approval.state = 'approved';
      this.record(account, 'device_approved');
    } else if (answer === 'refuse') {
      approval.state = 'refused';
      this.record(account, 'device_refused');
    }
    return {json: approval};
  }

  /**
   * Verifies one of the reader's claims, as the service does by reading the
   * handle's profile page at the source, or drops it.
   */
  private answerClaim(
    request: IncomingMessage,
    id: string,
    verifying: boolean,
  ) {
    const {account} = this.session(request)[1];
    const claim = account.claims.find(each => each.claim_id === id);
    if (!claim) {
      throw new Refused(404, 'request.not_found');
    }
    if (!verifying) {
      account.claims = account.claims.filter(each => each !== claim);
      return {status: 204};
    }
    if (claim.state !== 'verified') {
      if (claim.source !== 'melee') {
        throw new Refused(503, 'accounts.handle_unverifiable');
      }
      if (!claim.handle.startsWith('proven')) {
        throw new Refused(409, 'accounts.handle_proof_missing');
      }
      claim.state = 'verified';
      claim.verified_at = new Date().toISOString();
    }
    return {json: claim};
  }

  /** Answers a request to a path under `/v1/accounts`. */
  answer(request: IncomingMessage, path: string, body: unknown) {
    const sent = body as Sent;
    const route = `${request.method} ${path.split('?')[0]}`;
    switch (route) {
      case 'POST /email-links': {
        if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(sent.email)) {
          throw new Refused(422, 'accounts.email_invalid');
        }
        if (sent.email.startsWith('busy')) {
          throw new Refused(429, 'request.rate_limited', {retry_after: 90});
        }
        this.mailed();
        return {status: 202, cookies: [cookie('link', binder, 900)], json: {}};
      }
      case 'POST /email-links/redeem': {
        const [, kind, name] =
          /^rfl_(known|new|stale)_(\w+)(?:-\d+)?$/.exec(sent.token) ?? [];
        if (!kind || this.usedLinks.has(sent.token)) {
          throw new Refused(422, 'accounts.link_invalid');
        }
        if (cookies(request).get('__Host-riffle_link') !== binder) {
          throw new Refused(403, 'accounts.link_elsewhere');
        }
        if (kind === 'new' && sent.age === undefined) {
          throw new Refused(422, 'accounts.age_required');
        }
        this.usedLinks.add(sent.token);
        if (kind === 'new' && Number(sent.age) < minimumAge) {
          throw new Refused(403, 'accounts.too_young', {
            minimum_age: minimumAge,
          });
        }
        return this.signIn(this.accountOf(name), request, kind !== 'stale');
      }
      case 'GET /me': {
        const {account} = this.session(request)[1];
        return {
          json: {
            email: account.email,
            user_id: account.user_id,
            space_id: account.user_id,
            staff: this.staff.has(account.user_id),
            has_keys: account.keys !== undefined,
            closure: account.closure ?? null,
          },
        };
      }
      case 'GET /keys': {
        const {keys} = this.session(request)[1].account;
        if (!keys) {
          throw new Refused(404, 'accounts.keys_missing');
        }
        return {
          json: {
            ...keys,
            passkey_wraps: this.session(request)[1].account.wraps,
          },
        };
      }
      case 'PUT /keys': {
        const {account} = this.session(request)[1];
        // Replacing the keys needs a recent sign-in; storing them first does not.
        if (account.keys) {
          this.fresh(request);
        }
        account.keys = body as Record<string, unknown>;
        return {status: 204};
      }
      case 'POST /export': {
        const account = this.fresh(request);
        this.record(account, 'exported');
        return {
          json: {
            format: 'riffle-export',
            version: 1,
            exported_at: new Date().toISOString(),
            user_id: account.user_id,
            areas: {accounts: {email: account.email}},
          },
        };
      }
      case 'POST /erasure': {
        const account = this.fresh(request);
        if (sent.email?.trim().toLowerCase() !== account.email) {
          throw new Refused(422, 'accounts.erasure_unconfirmed');
        }
        for (const [secret, session] of this.sessions) {
          if (session.account === account) {
            this.sessions.delete(secret);
          }
        }
        for (const [name, kept] of this.accounts) {
          if (kept === account) {
            this.accounts.delete(name);
          }
        }
        this.erased(account.user_id);
        return {status: 204};
      }
      case 'POST /email': {
        this.fresh(request);
        this.mailed();
        return {status: 202, cookies: [cookie('link', binder, 900)], json: {}};
      }
      case 'GET /tokens':
        return {json: this.session(request)[1].account.tokens};
      case 'POST /tokens': {
        const account = this.fresh(request);
        const at = new Date();
        const token = {
          token_id: randomUUID(),
          name: sent.name,
          scopes: sent.scopes,
          created_at: at.toISOString(),
          expires_at: new Date(at.getTime() + 90 * 86_400_000).toISOString(),
          last_used_at: null,
          revoked_at: null,
        };
        account.tokens.push(token);
        this.record(account, 'token_created');
        return {
          status: 201,
          json: {...token, secret: `rft_${randomBytes(8).toString('hex')}`},
        };
      }
      case 'GET /grants':
        return {json: this.session(request)[1].account.grants};
      case 'GET /device-approvals': {
        const {account} = this.session(request)[1];
        return {
          json: [...this.approvals.values()].filter(
            approval =>
              approval.user_id === account.user_id &&
              approval.state === 'pending',
          ),
        };
      }
      case 'POST /device-approvals': {
        const {account} = this.session(request)[1];
        const at = new Date();
        const approval = {
          request_id: randomUUID(),
          user_id: account.user_id,
          new_device_public_key: sent.new_device_public_key,
          sealed_master_key: null,
          state: 'pending',
          created_at: at.toISOString(),
          expires_at: new Date(at.getTime() + 600_000).toISOString(),
        };
        this.approvals.set(approval.request_id, approval);
        this.record(account, 'device_asked');
        return {status: 201, json: approval};
      }
      case 'GET /oauth/authorization': {
        this.session(request);
        return {json: this.authorization(request)};
      }
      case 'POST /oauth/authorization': {
        const account = this.session(request)[1].account;
        const {client} = this.authorization(request, sent);
        if (!sent.approved) {
          return {
            json: {
              redirect_to: `${appReturn}?error=access_denied&state=${sent.state}`,
            },
          };
        }
        this.fresh(request);
        account.grants.push({
          grant_id: randomUUID(),
          client_id: client.client_id,
          client_name: client.name,
          client_uri: client.uri,
          client_verified: client.verified,
          resource: sent.resource,
          scopes: sent.scope.split(' ').sort(),
          created_at: new Date().toISOString(),
          last_used_at: null,
          revoked_at: null,
        });
        this.record(account, 'grant_given');
        return {
          json: {
            redirect_to: `${appReturn}?code=rfgc_code&state=${sent.state}`,
          },
        };
      }
      case 'GET /passkeys':
        return {json: this.session(request)[1].account.passkeys};
      case 'GET /handles':
        return {json: this.session(request)[1].account.claims};
      case 'GET /handles/sources':
        if (this.session(request)[1].account.email.startsWith('early')) {
          throw new Refused(503, 'accounts.no_release');
        }
        return {json: handleSources};
      case 'POST /handles': {
        const {claims} = this.session(request)[1].account;
        const {source, handle} = claimOf(sent);
        const kept = claims.find(
          claim => claim.source === source && claim.handle === handle,
        );
        if (kept) {
          return {status: 201, json: kept};
        }
        const claim: Claim = {
          claim_id: randomUUID(),
          source,
          handle,
          proof: `riffle-proof_${randomBytes(8).toString('hex')}`,
          state: 'hidden',
          claimed_at: new Date().toISOString(),
          verified_at: null,
        };
        claims.push(claim);
        return {status: 201, json: claim};
      }
      case 'GET /consents':
        return {json: this.session(request)[1].account.consents};
      case 'POST /consents': {
        const {consents} = this.session(request)[1].account;
        if (
          !purposes.includes(sent.purpose) &&
          !/^server_readable:[a-z_]+$/.test(sent.purpose ?? '')
        ) {
          throw new Refused(422, 'accounts.purpose_unknown');
        }
        if (
          sent.purpose === 'server_readable:lists_for_models' &&
          !this.models.provider
        ) {
          throw new Refused(503, 'accounts.purpose_unavailable');
        }
        if (!sent.text_version?.trim()) {
          throw new Refused(422, 'request.field_malformed', {
            field: 'text_version',
          });
        }
        // Agreeing again to the same words changes nothing; to new words, it agrees anew.
        const kept = consents.find(
          consent => consent.purpose === sent.purpose && !consent.revoked_at,
        );
        if (kept && kept.text_version !== sent.text_version) {
          kept.text_version = sent.text_version;
          kept.granted_at = new Date().toISOString();
        }
        if (kept) {
          return {json: kept};
        }
        const given = {
          consent_id: randomUUID(),
          purpose: sent.purpose,
          text_version: sent.text_version,
          granted_at: new Date().toISOString(),
          revoked_at: null,
        };
        consents.push(given);
        return {json: given};
      }
      case 'GET /sessions': {
        const current = this.session(request)[1];
        const at = new Date().toISOString();
        const view = (id: string, userAgent: string) => ({
          session_id: id,
          kind: 'browser',
          method: 'email_link',
          user_agent: userAgent,
          ip_prefix: '203.0.113.0/24',
          created_at: at,
          authenticated_at: at,
          last_seen_at: at,
          expires_at: at,
          current: id === current.id,
        });
        return {
          json: [
            view(current.id, current.userAgent),
            ...[...current.account.elsewhere].map(id =>
              view(id, 'Another browser'),
            ),
          ],
        };
      }
      case 'DELETE /session': {
        this.sessions.delete(this.session(request)[0]);
        return {status: 204, cookies: [cookie('session', '', 0)]};
      }
      case 'POST /passkeys/registration/start': {
        const account = this.fresh(request);
        return this.startCeremony({
          rp: {name: 'Riffle', id: 'localhost'},
          user: {
            id: randomBytes(16).toString('base64url'),
            name: account.email,
            displayName: account.email,
          },
          pubKeyCredParams: [{type: 'public-key', alg: -7}],
          authenticatorSelection: {
            residentKey: 'required',
            requireResidentKey: true,
            userVerification: 'required',
          },
          attestation: 'none',
          // The service asks for the passkey's pseudo-random function, which unwraps the keys.
          extensions: {prf: {}},
          excludeCredentials: account.passkeys.map(passkey => ({
            type: 'public-key',
            id: passkey.credential_id,
          })),
        });
      }
      case 'POST /passkeys/registration/finish': {
        const {account} = this.session(request)[1];
        const passkey = {
          credential_id: this.finishCeremony(sent, 'webauthn.create'),
          name: sent.name,
          created_at: new Date().toISOString(),
          last_used_at: null,
        };
        account.passkeys.push(passkey);
        this.credentials.set(passkey.credential_id, account);
        return {status: 201, json: passkey};
      }
      case 'POST /passkeys/authentication/start':
        return this.startCeremony({
          rpId: 'localhost',
          allowCredentials: [],
          userVerification: 'required',
        });
      case 'POST /passkeys/authentication/finish': {
        const account = this.credentials.get(
          this.finishCeremony(sent, 'webauthn.get'),
        );
        if (!account) {
          throw new Refused(401, 'accounts.passkey_refused');
        }
        return this.signIn(account, request, true, 'passkey');
      }
    }
    const [, log] =
      /^GET \/(access-log|security-events)(?:\?.*)?$/.exec(route) ?? [];
    if (log) {
      const {account} = this.session(request)[1];
      return {
        json: {
          items: log === 'security-events' ? account.events : account.access,
          next_page_token: null,
        },
      };
    }
    const [, wrapped] = /^PUT \/keys\/passkeys\/([\w-]+)$/.exec(route) ?? [];
    if (wrapped) {
      const {account} = this.session(request)[1];
      if (
        !account.passkeys.some(passkey => passkey.credential_id === wrapped)
      ) {
        throw new Refused(404, 'request.not_found');
      }
      account.wraps[wrapped] = body;
      return {status: 204};
    }
    const [, asked, answer] =
      /^(?:GET|POST) \/device-approvals\/([\w-]+)(?:\/(approve|refuse))?$/.exec(
        route,
      ) ?? [];
    if (asked) {
      return this.answerApproval(request, asked, answer, sent);
    }
    const [, revoked, revokedId] =
      /^DELETE \/(tokens|grants)\/([\w-]+)$/.exec(route) ?? [];
    if (revoked) {
      const {account} = this.session(request)[1];
      const kept = account[revoked as 'tokens' | 'grants'].find(
        each => (each.token_id ?? each.grant_id) === revokedId,
      );
      if (kept) {
        kept.revoked_at = new Date().toISOString();
        return {status: 204};
      }
    }
    const [, keysOf] =
      /^(?:GET|POST) \/spaces\/([\w-]+)\/keys$/.exec(route) ?? [];
    if (keysOf) {
      const {account} = this.session(request)[1];
      if (keysOf !== account.user_id) {
        throw new Refused(403, 'request.forbidden');
      }
      if (request.method === 'POST') {
        const key = {
          ...(body as Record<string, unknown>),
          created_at: new Date().toISOString(),
        };
        account.spaceKeys.push(key);
        return {status: 201, json: key};
      }
      return {json: account.spaceKeys};
    }
    const [, staffRead, closing] =
      /^(?:GET|POST) \/staff\/users\/([\w-]+)(\/close)?$/.exec(route) ?? [];
    if (staffRead) {
      return this.asStaff(request, staffRead, Boolean(closing), sent);
    }
    const [, purpose] = /^DELETE \/consents\/(.+)$/.exec(route) ?? [];
    if (purpose) {
      const given = this.session(request)[1].account.consents.find(
        consent =>
          consent.purpose === decodeURIComponent(purpose) &&
          !consent.revoked_at,
      );
      if (given) {
        given.revoked_at = new Date().toISOString();
        return {status: 204};
      }
    }
    const [, claimed, verifying] =
      /^(?:POST|DELETE) \/handles\/([\w-]+)(\/verification)?$/.exec(route) ??
      [];
    if (claimed) {
      return this.answerClaim(request, claimed, Boolean(verifying));
    }
    const [, removed] = /^DELETE \/passkeys\/([\w-]+)$/.exec(route) ?? [];
    if (removed) {
      const account = this.fresh(request);
      const left = account.passkeys.filter(
        passkey => passkey.credential_id !== removed,
      );
      if (left.length < account.passkeys.length) {
        account.passkeys = left;
        delete account.wraps[removed];
        return {status: 204};
      }
    }
    const [, ended] = /^DELETE \/sessions\/([\w-]+)$/.exec(route) ?? [];
    if (ended && this.session(request)[1].account.elsewhere.delete(ended)) {
      return {status: 204};
    }
    throw new Refused(404, 'request.not_found');
  }
}

/** Asks for a sign-in link, as a reader does on the sign-in page. */
export async function askForLink(page: Page, email = 'reader@example.com') {
  await page.goto('/sign-in');
  await page.getByLabel('Email address').fill(email);
  await page.getByRole('button', {name: 'Email me a link'}).click();
}

/** Opens the link an email would have carried, in the browser that asked for it. */
export async function openLink(page: Page, token: string) {
  await askForLink(page);
  // The browser holds the link's binder only once the service has answered.
  await expect(
    page.getByRole('heading', {name: 'Check your email'}),
  ).toBeVisible();
  await page.goto(`/sign-in/link?token=${token}`);
}

/**
 * Signs in with an emailed link. A browser that runs scripts goes on to the
 * account by itself, and any other follows the page's link there.
 */
export async function signIn(page: Page, token: string, scripts = true) {
  await openLink(page, token);
  await page.getByRole('button', {name: 'Sign in'}).click();
  if (!scripts) {
    await page.getByRole('link', {name: 'Go to your account'}).click();
  }
  await expect(page).toHaveURL('/account');
}

/**
 * Opens a browser of its own for one person, signed in, in UTC unless another
 * time zone is given, and returns its page.
 */
export async function personAt(
  browser: Browser,
  name: string,
  scripts = true,
  timezoneId = 'UTC',
) {
  const context = await browser.newContext({
    baseURL: servers.released,
    javaScriptEnabled: scripts,
    timezoneId,
  });
  const page = await context.newPage();
  await signIn(page, `rfl_known_${name}`, scripts);
  return page;
}

/** Makes a signed-in account's keys on a page that saves, and returns the recovery words shown once. */
export async function makeKeys(page: Page) {
  await page.getByRole('button', {name: 'Make my keys'}).click();
  const words = await page.locator('.words').textContent();
  await page.getByLabel('I have written the words down.').check();
  await page.getByRole('button', {name: 'Continue'}).click();
  return words!.trim();
}

/** Unlocks a page that saves with the recovery words. */
export async function unlockWith(page: Page, words: string) {
  await page.getByLabel('Recovery words', {exact: true}).last().fill(words);
  await page.getByRole('button', {name: 'Unlock'}).click();
}
