/** The signed-in account, as a page that saves needs it. */
import type {Account} from '../saved.ts';
import {release} from './release.ts';
import {answered, ask, signedOut, type Caller} from './service.ts';

/**
 * Reads the account a browser is signed in to, or nothing when it is signed
 * out, with the search release a page that saves matches cards against.
 * Nothing here is kept by a cache.
 */
export async function savingPage(
  event: Caller & {setHeaders(headers: Record<string, string>): void},
) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const [me, search] = await Promise.all([
    ask<Account>(event, '/me'),
    release('search'),
  ]);
  const account =
    'data' in me
      ? {
          user_id: me.data.user_id,
          space_id: me.data.space_id,
          has_keys: me.data.has_keys,
        }
      : undefined;
  return {account, search: search?.version};
}

/**
 * Reads the account a browser is signed in to, or nothing when it is signed
 * out. Nothing here is kept by a cache.
 */
export async function signedInAs(
  event: Caller & {setHeaders(headers: Record<string, string>): void},
): Promise<Account | undefined> {
  event.setHeaders({'Cache-Control': 'no-store'});
  const me = await ask<Account>(event, '/me');
  return signedOut(me) ? undefined : answered(me);
}
