/** People as a page names them. */
import {t} from './words.ts';

/** The name a person chose to show others, as the service gives it. */
export interface Name {
  user_id: string;
  handle: string;
  display_name: string;
}

/** The names a page may show, by account id. */
export type Names = Record<string, Name>;

/**
 * Where a name stands: on its own or first in a sentence, or inside one,
 * where "you" takes no capital.
 */
export type Place = 'first' | 'inside';

/**
 * Names a person: the reader as "you", anyone else by the name on their
 * profile when the reader may see it, and by the start of their account's id
 * when not. No one, such as the empty seat of a bye or an erased player, is
 * said as such.
 */
export function person(
  id: string | null | undefined,
  me: string,
  names: Names,
  place: Place = 'first',
): string {
  if (!id) {
    return t('people.nobody');
  }
  if (id === me) {
    return t(place === 'first' ? 'people.you' : 'people.youInside');
  }
  const named = names[id];
  return named
    ? t('people.named', {name: named.display_name, handle: named.handle})
    : t('people.member', {id: id.slice(0, 8)});
}
