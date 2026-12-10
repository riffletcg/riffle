/**
 * What an account lets others reach: each kind of data a person may share
 * for Riffle's statistics, the private sets an outside app's grant makes
 * readable by the service, and the scopes a token or an app may hold.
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

// The consent an outside app's grant records for each private set it makes
// readable by the service.
const readablePurpose = 'server_readable:';

/** The private set a consent makes readable by the service, if it is such a consent. */
export const readableSet = (purpose: string) =>
  purpose.startsWith(readablePurpose)
    ? purpose.slice(readablePurpose.length)
    : undefined;

/** The consent that makes one private set readable by the service. */
export const readablePurposeOf = (set: string) => `${readablePurpose}${set}`;

/**
 * The private sets the account page can make readable by the service, each
 * switch with the words it shows and the sets it covers. A list is shared by
 * link only once the service can read it and its versions. The words of a
 * switch that sends what it covers to a model's provider name the provider,
 * and it cannot be turned on while there is none.
 */
export const readableSwitches = {
  lists: {
    words: 'account.readable.lists.explain',
    sets: ['lists', 'list_versions'],
  },
  suggestions: {
    words: 'account.readable.suggestions.explain',
    sets: ['lists_for_models'],
    provider: true,
  },
} as const satisfies Record<
  string,
  {words: MessageKey; sets: readonly string[]; provider?: true}
>;

/** Says whether a switch sends what it covers to a model's provider, which its words name. */
export const namesProvider = (name: ReadableSwitch) =>
  'provider' in readableSwitches[name];

export type ReadableSwitch = keyof typeof readableSwitches;

/** Says whether a value names one of the account page's readable switches. */
export function isReadableSwitch(name: unknown): name is ReadableSwitch {
  return typeof name === 'string' && Object.hasOwn(readableSwitches, name);
}

/**
 * The service's areas a token or an outside app may reach, each by reading,
 * or by reading and changing. The accounts area is reached only by a
 * session, so it is not among them.
 */
export const scopeAreas = [
  'catalog',
  'search',
  'metagame',
  'market',
  'lists',
  'collection',
  'play',
  'events',
  'trading',
  'social',
  'notifications',
  'moderation',
  'overlays',
  'store',
  'models',
] as const;

/** How far a token may reach into one area. */
export const reaches = ['none', 'read', 'write'] as const;
export type Reach = (typeof reaches)[number];

/** The scopes that reach an area so far: reading, and changing with it. */
export function scopesFor(area: string, reach: Reach): string[] {
  return {
    none: [],
    read: [`${area}:read`],
    write: [`${area}:read`, `${area}:write`],
  }[reach];
}

/** How far some scopes reach into each area they name, in the order the areas come. */
export function reachOf(
  scopes: string[],
): Array<{area: string; reach: string}> {
  const rights = new Map<string, Set<string>>();
  for (const scope of scopes) {
    const [area, right = ''] = scope.split(':');
    rights.set(area, (rights.get(area) ?? new Set()).add(right));
  }
  return [...rights].map(([area, held]) => ({
    area,
    reach: held.has('write') ? (held.has('read') ? 'write' : 'change') : 'read',
  }));
}

/**
 * Names what an app's tokens are for, by the path of the resource they were
 * issued for: the agent-tool server, or the API.
 */
export const resourceName = (resource: string) =>
  URL.canParse(resource) && new URL(resource).pathname === '/mcp'
    ? 'agents'
    : 'api';
