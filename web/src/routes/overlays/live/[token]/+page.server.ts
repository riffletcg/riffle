import {readProblem} from '#lib/problems.ts';
import type {Grouped} from '#lib/server/pages.ts';
import {readJson} from '#lib/server/release.ts';
import {
  callService,
  type DraftView,
  type Live,
  type SharedList,
} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

// How long to wait between reads when the service does not say how often it may be asked.
const unadvertised = 60;

/**
 * The seconds until the overlay is read again: what is left of the service's
 * rate-limit window, shared among the reads it still allows.
 */
function nextRead(headers: Headers): number {
  const reset = Number(headers.get('ratelimit-reset') ?? NaN);
  const remaining = Number(headers.get('ratelimit-remaining') ?? NaN);
  if (!Number.isFinite(reset) || !Number.isFinite(remaining)) {
    return unadvertised;
  }
  return Math.max(1, Math.ceil(reset / Math.max(1, remaining)));
}

/** A list's lines, by section in the order the list gives them. */
function listShown(list: SharedList) {
  const sections = new Map<string, Array<{count: number; name: string}>>();
  for (const entry of list.version?.entries ?? []) {
    if (!sections.has(entry.section)) {
      sections.set(entry.section, []);
    }
    sections.get(entry.section)!.push({count: entry.count, name: entry.name});
  }
  return {
    kind: 'list' as const,
    name: list.name,
    game: list.game,
    updated: new Date(list.updated_at),
    sections: [...sections].map(([section, entries]) => ({section, entries})),
  };
}

/** An item's name in the served catalog release, or its id where the release has none. */
async function nameOf(item: string): Promise<string> {
  const found = await readJson<Grouped>(
    'catalog',
    `items/${encodeURIComponent(item)}.json`,
  );
  return String(found?.data.items?.[0]?.name ?? item);
}

/** A draft seat's pack and pool, by the cards' names. */
async function draftShown(draft: DraftView) {
  const [pack, pool] = await Promise.all(
    [draft.pack ?? [], draft.pool].map(items => Promise.all(items.map(nameOf))),
  );
  return {
    kind: 'draft' as const,
    round: draft.round ?? undefined,
    pick: draft.pick ?? undefined,
    done: draft.done,
    pack,
    pool,
  };
}

/**
 * Reads what a stream overlay shows now, for a broadcast tool that holds its
 * token, and when to read it again. An overlay that is off, deleted, or shows
 * a list that is not shown to others reads as nothing to show.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const response = await callService(
    event,
    `/live/${encodeURIComponent(event.params.token)}`,
    {area: 'overlays'},
  );
  const refresh = nextRead(response.headers);
  if (!response.ok) {
    const problem =
      response.status === 404 ? undefined : await readProblem(response);
    return {bare: true, refresh, shown: undefined, problem};
  }
  const live = (await response.json()) as Live;
  return {
    bare: true,
    refresh,
    shown:
      live.kind === 'list'
        ? listShown(live.list)
        : await draftShown(live.draft),
    problem: undefined,
  };
}
