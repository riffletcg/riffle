import {fail} from '@sveltejs/kit';
import {
  act,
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
import {sha256} from '#lib/sha256.ts';
import {isShared, purposeOf, sharing, type Shared} from '#lib/sharing.ts';
import english from '../../../messages/en.json';
import type {Actions, PageServerLoadEvent} from './$types';

// What a form that names no kind of sharing is refused with, as the service refuses it.
const unknownKind = {code: 'accounts.purpose_unknown', params: {}};

/**
 * Reads the account, its passkeys, its sessions, what it shares, and its
 * stream overlays, as the page shows them. A signed-out browser has no
 * account to show.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const answers = await Promise.all([
    ask<Me>(event, '/me'),
    ask<Passkey[]>(event, '/passkeys'),
    ask<Session[]>(event, '/sessions'),
    ask<Consent[]>(event, '/consents'),
    ask<Overlay[]>(event, '/own', {area: 'overlays'}),
  ]);
  if (answers.some(signedOut)) {
    return {account: undefined};
  }
  const [me, passkeys, sessions, consents, overlays] = answers as [
    Answer<Me>,
    Answer<Passkey[]>,
    Answer<Session[]>,
    Answer<Consent[]>,
    Answer<Overlay[]>,
  ];
  const given = answered(consents).filter(consent => !consent.revoked_at);
  return {
    account: {
      email: answered(me).email,
      passkeys: answered(passkeys).map(passkey => ({
        id: passkey.credential_id,
        name: passkey.name,
        created: new Date(passkey.created_at),
        used: passkey.last_used_at ? new Date(passkey.last_used_at) : undefined,
      })),
      sessions: answered(sessions).map(session => ({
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
          since: consent ? new Date(consent.granted_at) : undefined,
        };
      }),
      overlays: answered(overlays).map(overlay => ({
        id: overlay.overlay_id,
        channel: overlay.channel,
        kind: overlay.kind,
        on: overlay.enabled,
        created: new Date(overlay.created_at),
      })),
    },
  };
}

/**
 * The version of the words a person agrees to when they share a kind of
 * data: the start of the SHA-256 of the English words, which every
 * translation follows, so changed words are a new version without anyone
 * remembering to number them.
 */
async function wordsVersion(kind: Shared): Promise<string> {
  return (await sha256(english[sharing[kind]])).slice(0, 16);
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

/**
 * Asks the service to end something, and gives the reason if it does not.
 * What is already gone is as the person asked, so the status the service
 * answers then is no refusal. The page is read again afterwards, and shows
 * what is left.
 */
async function end(
  caller: Caller,
  path: string,
  gone: number,
  area?: Call['area'],
) {
  const answer = await ask(caller, path, {method: 'DELETE', area});
  if ('problem' in answer && answer.status !== gone) {
    return fail(answer.status, {problem: answer.problem});
  }
}

export const actions = {
  /** Ends the session this browser is signed in with. */
  signOut: event => end(event, '/session', 401),

  /** Ends one of the account's sessions, in this browser or another. */
  endSession: async event => {
    const session = String((await event.request.formData()).get('session'));
    return end(event, `/sessions/${encodeURIComponent(session)}`, 404);
  },

  /** Shares one kind of data with Riffle's database, under the words the page showed. */
  share: async event => {
    const kind = await kindIn(event.request);
    if (!kind) {
      return fail(422, {problem: unknownKind});
    }
    const {refused} = await act(event, '/consents', {
      method: 'POST',
      body: {purpose: purposeOf(kind), text_version: await wordsVersion(kind)},
    });
    return refused;
  },

  /** Stops sharing one kind of data; what was not being shared is as asked. */
  stopSharing: async event => {
    const kind = await kindIn(event.request);
    if (!kind) {
      return fail(422, {problem: unknownKind});
    }
    return end(event, `/consents/${encodeURIComponent(purposeOf(kind))}`, 404);
  },

  /** Turns one of the account's stream overlays on or off, as the form says. */
  switchOverlay: async event => {
    const {path, on} = await overlayIn(event.request);
    const {refused} = await act(event, path, {
      method: 'PUT',
      body: {enabled: on},
      area: 'overlays',
    });
    return refused;
  },

  /** Deletes one of the account's stream overlays, so its address stops working. */
  deleteOverlay: async event =>
    end(event, (await overlayIn(event.request)).path, 404, 'overlays'),
} satisfies Actions;
