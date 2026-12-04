/** The names of the people a page shows, as the service lets the reader see them. */
import type {Name, Names} from '../people.ts';
import {ask, type Caller} from './service.ts';

// The most ids the service names in one request.
const perRequest = 100;

/**
 * Asks the service for the names of the people with these account ids. The
 * service leaves out anyone whose profile the reader may not see, and a page
 * names them by their id instead; so does a page whose request is refused.
 */
export async function namesOf(
  caller: Caller,
  ids: Iterable<string | null | undefined>,
): Promise<Names> {
  const asked = [...new Set([...ids].filter(id => id))] as string[];
  const batches = [];
  for (let at = 0; at < asked.length; at += perRequest) {
    batches.push(asked.slice(at, at + perRequest));
  }
  const answers = await Promise.all(
    batches.map(batch =>
      ask<Name[]>(caller, `/names?ids=${batch.join(',')}`, {area: 'social'}),
    ),
  );
  const names = answers.flatMap(answer =>
    'data' in answer ? answer.data : [],
  );
  return Object.fromEntries(names.map(name => [name.user_id, name]));
}
