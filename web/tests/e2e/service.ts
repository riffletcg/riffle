/**
 * A stand-in for the service, for the browser tests. It admits a request as
 * the service does and hands it to the stand-in for its area, each in a file
 * beside this one: accounts (`stand-in-accounts.ts`), overlays
 * (`stand-in-overlays.ts`), search (`stand-in-search.ts`), sync
 * (`stand-in-sync.ts`), profiles, groups, events, and trades
 * (`stand-in-groups.ts`), moderation (`stand-in-moderation.ts`),
 * notifications (`stand-in-notifications.ts`), and profiles, following,
 * likes, comments, shared lists, and public search (`stand-in-social.ts`).
 * A player's lists and a product's price history it answers from the
 * release's fixtures, and the model provider from what a test names.
 *
 * It listens where the site's server looks for the service when it is not
 * told where the service is.
 */
import {randomUUID} from 'node:crypto';
import {
  createServer,
  type IncomingMessage,
  type ServerResponse,
} from 'node:http';
import {servers} from '../../playwright.config.ts';
import {history} from '../fixtures/market.ts';
import {eventLists, playerLists} from '../fixtures/metagame.ts';
import {versions} from '../fixtures/release.ts';
import {StandInAccounts} from './stand-in-accounts.ts';
import {
  Refused,
  StandInGroups,
  type Profile,
  type Send,
} from './stand-in-groups.ts';
import {StandInModeration} from './stand-in-moderation.ts';
import {StandInNotifications} from './stand-in-notifications.ts';
import {StandInOverlays} from './stand-in-overlays.ts';
import {standInSearch} from './stand-in-search.ts';
import {StandInSocial, type NewList} from './stand-in-social.ts';
import {StandInSpaces} from './stand-in-sync.ts';

const listensAt = {host: '127.0.0.1', port: 8790};
const accountsRoutes = '/v1/accounts';

/** A problem document's title, which no page may show. */
export const title = 'Words of the service that no page shows';

/** One request the stand-in received. */
export interface Seen {
  method: string;
  path: string;
  headers: IncomingMessage['headers'];
  body: Record<string, unknown>;
}

/** What an area's stand-in answers a request with. */
interface Answered {
  status?: number;
  cookies?: string[];
  json?: unknown;
  problem?: boolean;
  /** Starts a stream of server-sent events, and returns how to stop it. */
  stream?: (send: Send) => () => void;
  headers?: Record<string, string>;
}

/** Reads a request's body as JSON. */
async function body(
  request: IncomingMessage,
): Promise<Record<string, unknown>> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) {
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString() || '{}');
}

/** Refuses what the service refuses before any route: no client named, or another site's request. */
function admit(request: IncomingMessage) {
  const {headers, method} = request;
  for (const header of ['user-agent', 'accept']) {
    if (!headers[header]) {
      throw new Refused(400, 'request.headers_required', {header});
    }
  }
  const site = headers['sec-fetch-site'];
  const own = site
    ? ['same-origin', 'none'].includes(String(site))
    : headers.origin === servers.released;
  if (!['GET', 'HEAD'].includes(method!) && !own) {
    throw new Refused(403, 'request.cross_origin');
  }
}

/** Starts the stand-in, and returns what it saw and how to stop it. */
export async function startService() {
  const seen: Seen[] = [];
  // A space keeps in the clear what its owner's account made readable.
  const spaces = new StandInSpaces(space => accounts.readableBy(space));
  const overlays = new StandInOverlays();
  // Each member's list a judge reads is written in the member's access log.
  const groups = new StandInGroups((player, judge, action) =>
    accounts.logAccess(player, 'judge', judge, action),
  );
  // Whether the service has a mail provider, as a test may turn off.
  const mail = {on: true};
  // The company a model's requests are sent to; none until a test names one.
  const models = {provider: null as string | null};
  const notifications = new StandInNotifications(mail);
  const moderation = new StandInModeration(
    groups.blocks,
    (user, kind, payload) => notifications.notify(user, kind, payload),
    mail,
  );
  // Erasing an account empties its space and takes it out of events too, and moderation names its staff.
  const erase = (id: string) => {
    spaces.of(id).erased = true;
    groups.erased(id);
  };
  const accounts = new StandInAccounts(erase, moderation.staff, mail, models);
  const social = new StandInSocial(
    groups.profiles,
    groups.blocks,
    (space, list) =>
      spaces.of(space).readableList(list) as NewList | null | undefined,
    (viewer, kind, id) =>
      kind === 'events.event' && groups.seesEvent(viewer, id),
    author => moderation.postingEnded(author),
    user => accounts.closed(user),
  );

  /** Hands a request to the stand-in for its area. */
  function route(
    request: IncomingMessage,
    url: URL,
    path: string,
    sent: Record<string, unknown>,
  ): Answered {
    const me = () => accounts.userOf(request);
    accounts.refuseClosed(request, url.pathname);
    if (url.pathname.startsWith(accountsRoutes)) {
      return accounts.answer(request, path, sent);
    }
    if (StandInSocial.answers(url.pathname)) {
      return social.answer(me, request.method!, url, sent);
    }
    if (/^\/v1\/(social|events|trading)(\/|$)/.test(url.pathname)) {
      return groups.answer(
        me(),
        request.method!,
        url,
        sent,
        request.headers['last-event-id'],
      );
    }
    if (url.pathname.startsWith('/v1/moderation/')) {
      return moderation.answer(me, request.method!, url, sent);
    }
    if (/^\/v1\/notifications(\/|$)/.test(url.pathname)) {
      return notifications.answer(me(), request.method!, url, sent);
    }
    if (url.pathname === '/v1/models/provider') {
      return {json: models};
    }
    const [, game] = /^\/v1\/search\/(\w+)\/items$/.exec(url.pathname) ?? [];
    if (game) {
      return standInSearch(game, url);
    }
    if (url.pathname.startsWith('/v1/overlays/')) {
      const within = url.pathname.slice('/v1/overlays'.length);
      return overlays.answer(request, within, sent, me);
    }
    if (url.pathname.startsWith('/v1/sync/')) {
      return spaces.answer(request.method!, url, sent, me);
    }
    const [, metaGame, kind, metaId] =
      /^\/v1\/metagame\/games\/(\w+)\/(players|events)\/([^/]+)$/.exec(
        url.pathname,
      ) ?? [];
    if (metaId) {
      const found = (kind === 'players' ? playerLists : eventLists)(
        versions.metagame,
        metaGame,
        decodeURIComponent(metaId),
      );
      if (!found) {
        throw new Refused(404, 'request.not_found');
      }
      return {json: found};
    }
    const [, product] =
      /^\/v1\/market\/games\/\w+\/products\/([^/]+)\/history$/.exec(
        url.pathname,
      ) ?? [];
    if (product) {
      const kind = url.searchParams.get('kind');
      const since = url.searchParams.get('since') ?? '';
      const points = (
        (history[decodeURIComponent(product) as keyof typeof history] ??
          []) as Array<{kind: string; date: string}>
      ).filter(point => (!kind || point.kind === kind) && point.date >= since);
      return {json: {release: `market/${versions.market}`, points}};
    }
    throw new Refused(404, 'request.not_found');
  }

  async function respond(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url!, 'http://localhost');
    const path = url.pathname.startsWith(accountsRoutes)
      ? request.url!.slice(accountsRoutes.length)
      : request.url!;
    const read = body(request);
    seen.push({
      method: request.method!,
      path,
      headers: request.headers,
      body: await read.catch(() => ({})),
    });
    try {
      admit(request);
      const {
        status = 200,
        cookies = [],
        json,
        problem = false,
        stream,
        headers = {},
      } = route(request, url, path, await read);
      if (stream) {
        response.writeHead(200, {'Content-Type': 'text/event-stream'});
        response.write(': watching\n\n');
        const stop = stream((name, data, id) =>
          response.write(
            `${id === undefined ? '' : `id: ${id}\n`}event: ${name}\ndata: ${data}\n\n`,
          ),
        );
        request.on('close', stop);
        return;
      }
      response.writeHead(status, {
        ...headers,
        'Content-Type': problem
          ? 'application/problem+json'
          : 'application/json',
        'Set-Cookie': cookies,
      });
      response.end(json === undefined ? undefined : JSON.stringify(json));
    } catch (thrown) {
      // A refusal is an answer; anything else is a fault in the stand-in, said so it can be found.
      if (!(thrown instanceof Refused)) {
        console.error(thrown);
      }
      const {status, code, params, errors} =
        thrown instanceof Refused ? thrown : new Refused(500, 'request.failed');
      response.writeHead(status, {'Content-Type': 'application/problem+json'});
      response.end(
        JSON.stringify({
          type: `urn:riffle:problem:${code}`,
          title,
          status,
          code,
          params,
          ...(errors ? {errors} : {}),
        }),
      );
    }
  }

  const server = createServer(respond);
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(listensAt.port, listensAt.host, resolve);
  });
  return {
    seen,
    moderation,
    notifications,
    social,
    groups,
    mail,
    models,
    /** The account id of a name, made the first time the name is used. */
    idOf: (name: string) => accounts.accountOf(name).user_id,
    /**
     * Gives the account of a name an overlay that shows what is given, as
     * the app a streamer makes one in does, and returns its token.
     */
    addOverlay: (
      name: string,
      live: Record<string, unknown>,
      options: {enabled?: boolean; held?: boolean} = {},
    ) =>
      overlays.add(
        accounts.accountOf(name).user_id,
        `${name}-channel`,
        live,
        options,
      ),
    /** Puts the accounts of some names in one group, and returns their ids in order. */
    addGroup: (name: string, members: string[]) => {
      const ids = members.map(member => accounts.accountOf(member).user_id);
      groups.groups.push({group_id: randomUUID(), name, members: ids});
      return ids;
    },
    /**
     * Holds an event for a group by its name, as the account of a name in it
     * does, and returns the event's id.
     */
    holdEvent: (organiser: string, group: string, name: string) =>
      groups.hold(accounts.accountOf(organiser).user_id, {
        group_id: groups.groups.find(each => each.name === group)!.group_id,
        name,
        game_id: 'mtg',
        format: 'modern',
        kind: 'tournament',
        starts_at: '2026-12-10T18:00:00Z',
      }).json.event_id,
    /**
     * Registers the account of a name for an event, and submits one
     * version of a list by its text, as the list editor does.
     */
    register: (name: string, event: string, text: string) => {
      const me = accounts.accountOf(name).user_id;
      const at = (path: string) =>
        new URL(`/v1/events/${event}${path}`, 'http://localhost');
      groups.answer(me, 'PUT', at('/registration'), {});
      groups.answer(me, 'PUT', at('/registration/list'), {
        list_id: randomUUID(),
        version_id: randomUUID(),
        text,
      });
    },
    /** Writes the profile of a name's account, as its owner does on the account page of an app. */
    setProfile: (name: string, profile: Profile) => {
      groups.profiles.set(accounts.accountOf(name).user_id, profile);
    },
    /** Has the account of one name block the account of another. */
    block: (name: string, blocked: string) => {
      const by = accounts.accountOf(name).user_id;
      const all = groups.blocks.get(by) ?? new Set();
      groups.blocks.set(by, all.add(accounts.accountOf(blocked).user_id));
    },
    /** Erases the account of a name, as its owner asking for erasure does. */
    erase: (name: string) => erase(accounts.accountOf(name).user_id),
    close: () =>
      new Promise<void>(resolve => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}
