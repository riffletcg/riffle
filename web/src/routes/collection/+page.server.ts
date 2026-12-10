import {savingPage} from '#lib/server/account.ts';
import {vendors} from '#lib/server/market.ts';
import {release} from '#lib/server/release.ts';
import type {PageServerLoadEvent} from './$types';

/** The account, and the market release lots are valued from with its vendors' markets. */
export async function load(event: PageServerLoadEvent) {
  const [saving, market, sellers] = await Promise.all([
    savingPage(event),
    release('market'),
    vendors(),
  ]);
  return {
    ...saving,
    market: market?.version,
    vendors: Object.fromEntries(sellers),
  };
}
