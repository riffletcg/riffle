import {shownAtMost, type Hit} from '#lib/catalog.ts';
import {release} from '#lib/server/release.ts';
import {ask} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

interface Hits {
  items: Hit[];
  total: number;
  release: string;
}

/**
 * Answers a search for a browser that runs no script, by asking the service,
 * which evaluates it with the same core over the same release. A browser that
 * runs scripts searches on the device instead, with the release named here.
 */
export async function load(event: PageServerLoadEvent) {
  const {game} = event.params;
  const q = event.url.searchParams.get('q');
  const search = (await release('search'))?.version;
  event.setHeaders({'Cache-Control': 'public, max-age=300'});
  if (q === null) {
    return {q: '', search, results: undefined};
  }
  const answer = await ask<Hits>(
    event,
    `/${encodeURIComponent(game)}/items?q=${encodeURIComponent(q)}&page_size=${shownAtMost}`,
    {area: 'search'},
  );
  if ('problem' in answer) {
    return {
      q,
      search,
      results: {
        hits: [],
        total: 0,
        errors: answer.problem.errors ?? [],
        failed: !answer.problem.errors,
      },
    };
  }
  return {
    q,
    search,
    results: {
      hits: answer.data.items,
      total: answer.data.total,
      errors: [],
      failed: false,
    },
  };
}
