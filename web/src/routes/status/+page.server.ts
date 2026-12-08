import {ask} from '#lib/server/service.ts';
import {expired, readIndex} from '#lib/server/release.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * Says how Riffle is doing now: whether the service answers its health and
 * readiness routes, as the outside prober asks them, and when each dataset
 * being served was published. The page is kept by no cache, so every reader
 * sees the state as it was asked for them.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const [health, ready, index] = await Promise.all([
    ask(event, '/health', {area: 'service'}),
    ask(event, '/ready', {area: 'service'}),
    readIndex().catch(() => undefined),
  ]);
  const up = (answer: typeof health) => !('problem' in answer);
  return {
    checked: new Date(),
    service: up(ready) ? 'working' : up(health) ? 'unready' : 'unreachable',
    data: index
      ? {
          stale: expired(index),
          expires: new Date(index.expires),
          releases: Object.entries(index.current)
            .flatMap(([dataset, {latest} = {}]) =>
              (index.datasets[dataset] ?? [])
                .filter(entry => entry.version === latest)
                .map(entry => ({dataset, created: new Date(entry.created)})),
            )
            .sort((a, b) => a.dataset.localeCompare(b.dataset)),
        }
      : undefined,
  } as const;
}
