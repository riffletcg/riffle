/**
 * The service's stream overlays, for the browser tests: the routes an owner
 * manages their overlays by, and the page a broadcast tool reads one from,
 * limited by address as the service limits it. An overlay that is off, or
 * that moderation holds, reads as not found to all but its owner.
 */
import {randomBytes, randomUUID} from 'node:crypto';
import type {IncomingMessage} from 'node:http';
import {Refused} from './stand-in-groups.ts';

/** An overlay, with what it shows and the token a broadcast tool reads it with. */
interface StandInOverlay {
  overlay_id: string;
  channel: string;
  kind: string;
  sources: Record<string, unknown>;
  enabled: boolean;
  created_at: string;
  token: string;
  live: Record<string, unknown>;
  /** Whether moderation holds what it shows, which then reads as not found to all but its owner. */
  held: boolean;
}

/** An overlay as its owner sees it, without its token or what it shows. */
const ownerView = (overlay: StandInOverlay) => ({
  overlay_id: overlay.overlay_id,
  channel: overlay.channel,
  kind: overlay.kind,
  sources: overlay.sources,
  enabled: overlay.enabled,
  created_at: overlay.created_at,
});

/** The reads one address may make of overlays in a window, as the service advertises them. */
const overlayReads = {limit: 120, window: 60};

/** Every user's overlays, and the reads each address has made of them. */
export class StandInOverlays {
  // Each user's overlays, by the user's id.
  private readonly owned = new Map<string, StandInOverlay[]>();
  // Each address's reads of overlays in the current window, and when the window started.
  private readonly windows = new Map<string, {start: number; reads: number}>();

  private ownedBy(user: string): StandInOverlay[] {
    if (!this.owned.has(user)) {
      this.owned.set(user, []);
    }
    return this.owned.get(user)!;
  }

  /**
   * Gives a user an overlay on a channel that shows what is given, as the
   * app a streamer makes one in does, and returns its token.
   */
  add(
    user: string,
    channel: string,
    live: Record<string, unknown>,
    {enabled = true, held = false} = {},
  ): string {
    const token = `rfo_${randomBytes(8).toString('hex')}`;
    this.ownedBy(user).push({
      overlay_id: randomUUID(),
      channel,
      kind: String(live.kind),
      sources: {},
      enabled,
      created_at: new Date().toISOString(),
      token,
      live,
      held,
    });
    return token;
  }

  /**
   * Answers a request to a path under `/v1/overlays`: the owner's own, as the
   * user `me` names, and the page a broadcast tool reads, for anyone.
   */
  answer(
    request: IncomingMessage,
    path: string,
    sent: unknown,
    me: () => string,
  ) {
    const [, token] = /^\/live\/([\w-]+)$/.exec(path) ?? [];
    if (request.method === 'GET' && token) {
      return this.live(request, token);
    }
    const overlays = this.ownedBy(me());
    if (request.method === 'GET' && path === '/own') {
      return {json: overlays.map(ownerView)};
    }
    const [, id] = /^\/own\/([\w-]+)$/.exec(path) ?? [];
    const overlay = overlays.find(each => each.overlay_id === id);
    if (overlay && request.method === 'PUT') {
      overlay.enabled = Boolean((sent as {enabled?: unknown}).enabled);
      return {json: ownerView(overlay)};
    }
    if (overlay && request.method === 'DELETE') {
      overlays.splice(overlays.indexOf(overlay), 1);
      return {status: 204};
    }
    throw new Refused(404, 'request.not_found');
  }

  /** Answers a broadcast tool's read of an overlay, counting it against the reader's address. */
  private live(request: IncomingMessage, token: string) {
    const address = String(request.headers['cf-connecting-ip'] ?? 'local');
    const now = Date.now() / 1000;
    const window = this.windows.get(address);
    const current =
      window && now - window.start < overlayReads.window
        ? window
        : {start: now, reads: 0};
    current.reads += 1;
    this.windows.set(address, current);
    const headers = {
      'ratelimit-limit': String(overlayReads.limit),
      'ratelimit-remaining': String(
        Math.max(0, overlayReads.limit - current.reads),
      ),
      'ratelimit-reset': String(
        Math.ceil(current.start + overlayReads.window - now),
      ),
    };
    const shown = [...this.owned.values()]
      .flat()
      .find(
        overlay => overlay.token === token && overlay.enabled && !overlay.held,
      );
    if (!shown) {
      throw new Refused(404, 'request.not_found');
    }
    return {json: shown.live, headers};
  }
}
