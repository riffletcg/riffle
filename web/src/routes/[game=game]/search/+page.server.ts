import type {QueryError} from 'riffle-core';
import type {Found} from '#lib/answer.ts';
import {shownAtMost} from '#lib/catalog.ts';
import type {Problem} from '#lib/problems.ts';
import {degraded, served} from '#lib/server/pages.ts';
import {readJson, release} from '#lib/server/release.ts';
import {ask} from '#lib/server/service.ts';
import {currenciesOf} from './fields.ts';
import type {PageServerLoadEvent} from './$types';

/** A page of the items the service's search matched, each as the device gives one. */
interface Hits {
  items: Found[];
  total: number;
  release: string;
  next_page_token?: string | null;
}

/** A source the search dataset names in its manifest, with the columns that came from it. */
interface Attribution {
  source: string;
  columns: string[];
}

/** The answer the page shows: the cards found, the core's reasons it could not read the search, or the service's refusal. */
export interface Served {
  hits: Found[];
  total: number;
  errors: QueryError[];
  problem?: Problem;
  /** The token that asks the service for the page after this one. */
  next?: string;
  /** The nearest name a card has, when a search for a name found nothing; the device's answer gives it. */
  suggestion?: string;
}

/** The sources the search dataset's prices come from, as its manifest names them. */
async function priceSources(): Promise<string[]> {
  const manifest = await readJson<{attributions: Attribution[]}>(
    'search',
    'manifest.json',
  );
  return (manifest?.data.attributions ?? [])
    .filter(each => each.columns.includes('search_printings.prices'))
    .map(each => each.source);
}

/**
 * Names the release a browser searches on its own device, and answers a
 * search for a page opened afresh by asking the service, which evaluates it
 * with the same core over the same release; a browser that runs no script
 * reads that answer. A browser that runs scripts and moves to another search
 * is not answered here: its device answers, so a search is answered once.
 */
export async function load(event: PageServerLoadEvent) {
  const {game} = event.params;
  const asked = event.url.searchParams;
  const q = asked.get('q') ?? '';
  const after = asked.get('after') ?? undefined;
  const currencies = currenciesOf(game);
  const currency =
    currencies.find(each => each === asked.get('currency')) ?? currencies[0];
  const searched = await release('search');
  const search = searched?.version;
  const shown = {
    q,
    after,
    currency,
    currencies,
    search,
    sources: await priceSources(),
    results: undefined as Served | undefined,
  };
  // A later page is the service's, since it names its place in the service's answer.
  const onDevice = event.isDataRequest && search !== undefined && !after;
  if (!q.trim() || onDevice) {
    served(event, searched);
    return shown;
  }
  const query = new URLSearchParams({q, page_size: String(shownAtMost)});
  if (after) {
    query.set('page_token', after);
  }
  const answer = await ask<Hits>(
    event,
    `/${encodeURIComponent(game)}/items?${query}`,
    {area: 'search'},
  );
  // The answer names the release the service searched, which may differ from
  // the one the device is given while a new release reaches both.
  event.setHeaders({
    'Cache-Control': 'public, max-age=300',
    'X-Riffle-Release':
      ('release' in answer && answer.release) ||
      (searched ? `search/${searched.version}` : ''),
  });
  if ('problem' in answer) {
    // A service that failed or could not be reached is said, but never kept.
    if (answer.status >= 500) {
      degraded(event);
    }
    const {errors, ...problem} = answer.problem;
    shown.results = errors
      ? {hits: [], total: 0, errors: errors as QueryError[]}
      : {hits: [], total: 0, errors: [], problem};
    return shown;
  }
  shown.results = {
    hits: answer.data.items,
    total: answer.data.total,
    errors: [],
    next: answer.data.next_page_token ?? undefined,
  };
  return shown;
}
