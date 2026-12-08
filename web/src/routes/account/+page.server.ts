import {fail} from '@sveltejs/kit';
import type {Profile} from '#lib/people.ts';
import type {Problem} from '#lib/problems.ts';
import type {Account, DeviceApproval} from '#lib/saved.ts';
import {
  answered,
  ask,
  signedOut,
  type Answer,
  type Call,
  type Caller,
  type Consent,
  type Me,
  type Overlay,
  type Passkey,
  type Session,
} from '#lib/server/service.ts';
import {
  wordsVersion,
  type AccessEntry,
  type Grant,
  type HandleClaim,
  type HandleSource,
  type Logged,
  type SecurityEvent,
  type Token,
} from '#lib/server/account.ts';
import {
  isReadableSwitch,
  isShared,
  namesProvider,
  purposeOf,
  readablePurposeOf,
  readableSet,
  readableSwitches,
  reaches,
  resourceName,
  scopeAreas,
  scopesFor,
  sharing,
  type Reach,
  type ReadableSwitch,
  type Shared,
} from '#lib/sharing.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** The parts of the page a form is in, where its refusal is shown. */
type Part =
  | 'account'
  | 'passkeys'
  | 'sessions'
  | 'overlays'
  | 'sharing'
  | 'tokens'
  | 'apps'
  | 'handles'
  | 'unlocking'
  | 'data';

// What a form that names no kind of sharing is refused with, as the service refuses it.
const unknownKind = {code: 'accounts.purpose_unknown', params: {}};

// A token that reaches nothing is refused here, before the service is asked.
const unscoped = {code: 'site.token_unscoped', params: {}};

// How many entries of each log a page shows.
const logPage = 20;

/** The page of a log the address asks for: the newest, or the one a link to older entries names. */
function logAddress(path: string, url: URL, name: string) {
  const query = new URLSearchParams({page_size: String(logPage)});
  const token = url.searchParams.get(name);
  if (token) {
    query.set('page_token', token);
  }
  return `${path}?${query}`;
}

/** What the service answered each question, once it refused none of them. */
const everyAnswer = <T extends readonly Answer<unknown>[]>(answers: T) =>
  answers.map(answered) as {
    [K in keyof T]: T[K] extends Answer<infer U> ? U : never;
  };

const when = (at: string | null | undefined) => (at ? new Date(at) : undefined);

/** The company a model's requests are sent to, which a consent for it names, or nothing while there is none. */
async function providerOf(caller: Caller) {
  const answer = await ask<{provider: string | null}>(caller, '/provider', {
    area: 'models',
  });
  return ('data' in answer && answer.data.provider) || undefined;
}

/**
 * Reads the account and everything about it the page shows: its passkeys,
 * sessions, what it shares, stream overlays, tokens, outside apps, the
 * handles it claimed and the sources a claim can be checked at, new devices
 * waiting for approval, a page of each log, and the handle of its profile
 * when it has one. A signed-out browser has no account to show, and an
 * account staff closed shows only why, and until when it may be exported.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const {url} = event;
  const [answers, own, provider, sources] = await Promise.all([
    Promise.all([
      ask<Me & Account>(event, '/me'),
      ask<Passkey[]>(event, '/passkeys'),
      ask<Session[]>(event, '/sessions'),
      ask<Consent[]>(event, '/consents'),
      ask<Overlay[]>(event, '/own', {area: 'overlays'}),
      ask<Token[]>(event, '/tokens'),
      ask<Grant[]>(event, '/grants'),
      ask<HandleClaim[]>(event, '/handles'),
      ask<DeviceApproval[]>(event, '/device-approvals'),
      ask<Logged<AccessEntry>>(event, logAddress('/access-log', url, 'access')),
      ask<Logged<SecurityEvent>>(
        event,
        logAddress('/security-events', url, 'events'),
      ),
    ]),
    ask<Profile>(event, '/profile', {area: 'social'}),
    providerOf(event),
    ask<HandleSource[]>(event, '/handles/sources'),
  ]);
  if (answers.some(signedOut)) {
    return {account: undefined};
  }
  // A closed account reads only itself: why it was closed, and until when it may export.
  const {closure, email} = answered(answers[0]);
  if (closure) {
    return {
      account: undefined,
      closed: {
        email,
        reason: closure.reason,
        at: new Date(closure.closed_at),
        until: new Date(closure.export_until),
      },
    };
  }
  const [
    me,
    passkeys,
    sessions,
    consents,
    overlays,
    tokens,
    grants,
    claims,
    approvals,
    access,
    events,
  ] = everyAnswer(answers);
  const given = consents.filter(consent => !consent.revoked_at);
  // An export a form asked for without a script comes back here with the reason it was refused.
  const exportRefused = url.searchParams.get('refused');
  const tokenNames = new Map(tokens.map(token => [token.token_id, token.name]));
  const readable = given.flatMap(consent => {
    const set = readableSet(consent.purpose);
    return set ? [{set, since: new Date(consent.granted_at)}] : [];
  });
  return {
    account: {
      email: me.email,
      handle: 'data' in own ? own.data.handle : undefined,
      user: {user_id: me.user_id, space_id: me.space_id, has_keys: me.has_keys},
      passkeys: passkeys.map(passkey => ({
        id: passkey.credential_id,
        name: passkey.name,
        created: new Date(passkey.created_at),
        used: when(passkey.last_used_at),
      })),
      sessions: sessions.map(session => ({
        id: session.session_id,
        current: session.current,
        method: session.method,
        browser: session.user_agent,
        network: session.ip_prefix ?? undefined,
        created: new Date(session.created_at),
        seen: new Date(session.last_seen_at),
      })),
      sharing: Object.keys(sharing).map(kind => {
        const consent = given.find(
          each => each.purpose === purposeOf(kind as Shared),
        );
        return {
          kind: kind as Shared,
          since: when(consent?.granted_at),
        };
      }),
      overlays: overlays.map(overlay => ({
        id: overlay.overlay_id,
        channel: overlay.channel,
        kind: overlay.kind,
        on: overlay.enabled,
        created: new Date(overlay.created_at),
      })),
      tokens: tokens.map(token => ({
        id: token.token_id,
        name: token.name,
        scopes: token.scopes,
        created: new Date(token.created_at),
        expires: new Date(token.expires_at),
        used: when(token.last_used_at),
        revoked: when(token.revoked_at),
      })),
      apps: grants.map(grant => ({
        id: grant.grant_id,
        name: grant.client_name ?? undefined,
        uri: grant.client_uri ?? undefined,
        verified: grant.client_verified,
        client: grant.client_id,
        resource: resourceName(grant.resource),
        scopes: grant.scopes,
        created: new Date(grant.created_at),
        used: when(grant.last_used_at),
        revoked: when(grant.revoked_at),
      })),
      claims: claims.map(claim => ({
        id: claim.claim_id,
        source: claim.source,
        handle: claim.handle,
        proof: claim.proof,
        verified: claim.state === 'verified',
        claimed: new Date(claim.claimed_at),
      })),
      // Before the service serves a players release, no source can be
      // checked, and a claim, which hides the handle, names its source in
      // words.
      sources: 'data' in sources ? sources.data : undefined,
      readable,
      switches: Object.entries(readableSwitches).map(([name, {sets}]) => ({
        name: name as ReadableSwitch,
        on: sets.every(set => readable.some(shown => shown.set === set)),
      })),
      provider,
      approvals: approvals.map(approval => ({
        ...approval,
        asked: new Date(approval.created_at),
      })),
      access: {
        entries: access.items.map(entry => ({
          id: entry.entry_id,
          actor: entry.actor,
          token: tokenNames.get(entry.actor_id),
          action: entry.action,
          at: new Date(entry.at),
        })),
        older: access.next_page_token ?? undefined,
      },
      events: {
        entries: events.items.map(happened => ({
          id: happened.event_id,
          kind: happened.kind,
          method: String(happened.detail.method ?? ''),
          network: happened.ip_prefix ?? undefined,
          at: new Date(happened.at),
        })),
        older: events.next_page_token ?? undefined,
      },
      exportRefused: exportRefused
        ? ({code: exportRefused, params: {}} as Problem)
        : undefined,
    },
  };
}

/** Refuses a form, with the reason shown in the part of the page the form is in. */
const refuse = (at: Part, status: number, problem: Problem) =>
  fail(status, {at, problem});

/**
 * Asks the service to change something for a form in a part of the page, and
 * gives the reason, in that part, when it refuses.
 */
async function change<T = undefined>(
  caller: Caller,
  at: Part,
  path: string,
  call: Omit<Call, 'body'> & {body?: unknown},
) {
  const answer = await ask<T>(caller, path, call);
  return 'problem' in answer
    ? {refused: refuse(at, answer.status, answer.problem), data: undefined}
    : {refused: undefined, data: answer.data};
}

/**
 * Asks the service to end something, and gives the reason if it does not.
 * What is already gone is as the person asked, so the status the service
 * answers then is no refusal. The page is read again afterwards, and shows
 * what is left.
 */
async function end(
  caller: Caller,
  at: Part,
  path: string,
  gone: number,
  area?: Call['area'],
) {
  const answer = await ask(caller, path, {method: 'DELETE', area});
  if ('problem' in answer && answer.status !== gone) {
    return refuse(at, answer.status, answer.problem);
  }
}

/** One field of a form, as text. */
async function field(request: Request, name: string) {
  return String((await request.formData()).get(name) ?? '');
}

/** A part of a path to the service, from one field of a form. */
async function named(request: Request, name: string) {
  return encodeURIComponent(await field(request, name));
}

/** The kind of data a form names, if it names one. */
async function kindIn(request: Request) {
  const kind = (await request.formData()).get('kind');
  return isShared(kind) ? kind : undefined;
}

/** The overlay a form names, as a part of a path to the service. */
async function overlayIn(request: Request) {
  const form = await request.formData();
  return {
    path: `/own/${encodeURIComponent(String(form.get('overlay')))}`,
    on: form.get('on') === 'true',
  };
}

/** The scopes a token's form asks for: how far it reaches into each area. */
function scopesIn(form: FormData) {
  return scopeAreas.flatMap(area => {
    const reach = form.get(`reach-${area}`);
    return reaches.includes(reach as Reach)
      ? scopesFor(area, reach as Reach)
      : [];
  });
}

export const actions = {
  /** Ends the session this browser is signed in with. */
  signOut: event => end(event, 'account', '/session', 401),

  /** Ends one of the account's sessions, in this browser or another. */
  endSession: async event => {
    const session = await named(event.request, 'session');
    return end(event, 'sessions', `/sessions/${session}`, 404);
  },

  /** Removes one of the account's passkeys, with the copy of the master key only it unwrapped. */
  removePasskey: async event => {
    const passkey = await named(event.request, 'passkey');
    return end(event, 'passkeys', `/passkeys/${passkey}`, 404);
  },

  /** Shares one kind of data with Riffle's database, under the words the page showed. */
  share: async event => {
    const kind = await kindIn(event.request);
    if (!kind) {
      return refuse('sharing', 422, unknownKind);
    }
    const {refused} = await change(event, 'sharing', '/consents', {
      method: 'POST',
      body: {
        purpose: purposeOf(kind),
        text_version: await wordsVersion([sharing[kind]]),
      },
    });
    return refused;
  },

  /** Stops sharing one kind of data; what was not being shared is as asked. */
  stopSharing: async event => {
    const kind = await kindIn(event.request);
    if (!kind) {
      return refuse('sharing', 422, unknownKind);
    }
    const purpose = encodeURIComponent(purposeOf(kind));
    return end(event, 'sharing', `/consents/${purpose}`, 404);
  },

  /** Turns one of the account's stream overlays on or off, as the form says. */
  switchOverlay: async event => {
    const {path, on} = await overlayIn(event.request);
    const {refused} = await change(event, 'overlays', path, {
      method: 'PUT',
      body: {enabled: on},
      area: 'overlays',
    });
    return refused;
  },

  /** Deletes one of the account's stream overlays, so its address stops working. */
  deleteOverlay: async event =>
    end(
      event,
      'overlays',
      (await overlayIn(event.request)).path,
      404,
      'overlays',
    ),

  /** Makes a personal token, and shows its secret this once. */
  makeToken: async event => {
    const form = await event.request.formData();
    const scopes = scopesIn(form);
    if (!scopes.length) {
      return refuse('tokens', 422, unscoped);
    }
    const {refused, data} = await change<Token & {secret: string}>(
      event,
      'tokens',
      '/tokens',
      {
        method: 'POST',
        body: {
          name: String(form.get('name') ?? ''),
          scopes,
          expires_in_days: Number(form.get('days')) || undefined,
        },
      },
    );
    return refused ?? {made: {name: data!.name, secret: data!.secret}};
  },

  /** Revokes a personal token, which stops working at once. */
  revokeToken: async event => {
    const token = await named(event.request, 'token');
    return end(event, 'tokens', `/tokens/${token}`, 404);
  },

  /** Revokes an outside app's grant, which ends every token the app holds under it. */
  revokeGrant: async event => {
    const grant = await named(event.request, 'grant');
    return end(event, 'apps', `/grants/${grant}`, 404);
  },

  /** Makes the private sets one switch covers readable by the service, under the words the page showed. */
  readable: async event => {
    const name = (await event.request.formData()).get('switch');
    if (!isReadableSwitch(name)) {
      return refuse('apps', 422, unknownKind);
    }
    const {words, sets} = readableSwitches[name];
    const provider = namesProvider(name) ? await providerOf(event) : undefined;
    const text_version = await wordsVersion(
      [words],
      provider ? [provider] : [],
    );
    for (const set of sets) {
      const {refused} = await change(event, 'apps', '/consents', {
        method: 'POST',
        body: {purpose: readablePurposeOf(set), text_version},
      });
      if (refused) {
        return refused;
      }
    }
  },

  /** Takes back the consents that made private sets readable: one set, or every set a switch covers. */
  unreadable: async event => {
    const form = await event.request.formData();
    const name = form.get('switch');
    const sets = isReadableSwitch(name)
      ? readableSwitches[name].sets
      : [String(form.get('set') ?? '')];
    for (const set of sets) {
      const purpose = encodeURIComponent(readablePurposeOf(set));
      const refused = await end(event, 'apps', `/consents/${purpose}`, 404);
      if (refused) {
        return refused;
      }
    }
  },

  /** Claims a handle in a source's results, which hides them at once and gives the code that proves it. */
  claimHandle: async event => {
    const form = await event.request.formData();
    const {refused} = await change(event, 'handles', '/handles', {
      method: 'POST',
      body: {
        source: String(form.get('source') ?? '').trim(),
        handle: String(form.get('handle') ?? '').trim(),
      },
    });
    return refused;
  },

  /** Has the service look for a claim's code on the handle's profile at the source. */
  verifyHandle: async event => {
    const claim = await named(event.request, 'claim');
    const {refused} = await change(
      event,
      'handles',
      `/handles/${claim}/verification`,
      {method: 'POST'},
    );
    return refused ?? {handleVerified: true};
  },

  /** Gives up a claim, so the handle's results are neither hidden nor shown by it. */
  dropHandle: async event => {
    const claim = await named(event.request, 'claim');
    return end(event, 'handles', `/handles/${claim}`, 404);
  },

  /** Refuses a new device's request for the master key. */
  refuseDevice: async event => {
    const request = await named(event.request, 'request');
    const {refused} = await change(
      event,
      'unlocking',
      `/device-approvals/${request}/refuse`,
      {method: 'POST'},
    );
    return refused;
  },

  /** Asks to change the account's address; a link to the new one confirms it. */
  changeEmail: async event => {
    const email = (await field(event.request, 'email')).trim();
    const {refused} = await change(event, 'data', '/email', {
      method: 'POST',
      body: {email},
    });
    return refused ?? {emailSent: email};
  },

  /**
   * Erases the account and everything every area holds for it, once the
   * person has typed the account's address to confirm.
   */
  erase: async event => {
    const email = await field(event.request, 'email');
    const {refused} = await change(event, 'data', '/erasure', {
      method: 'POST',
      body: {email},
    });
    return refused ?? {erased: true};
  },
} satisfies Actions;
