import type {RequestEvent} from '@sveltejs/kit';
import {loadCore} from '#lib/server/core.ts';
import {askLoaded, type Calculator} from './calculators.ts';

/**
 * Answers what a calculator's address asks, or its first example, on the
 * server, so the page shows an answer with JavaScript off. An answer depends
 * only on the address and the site's build, so a cache may keep it.
 */
export async function answered<I, A>(
  calculator: Calculator<I, A>,
  {url, setHeaders}: Pick<RequestEvent, 'url' | 'setHeaders'>,
) {
  const asked = calculator.read(url.searchParams);
  const answer = await calculator.work(askLoaded(await loadCore()), asked);
  setHeaders({'Cache-Control': 'public, max-age=3600'});
  return {form: calculator.write(asked), answer};
}
