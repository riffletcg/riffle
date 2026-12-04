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
 * Names a person: the reader as "you", anyone else by the name on their
 * profile when the reader may see it, and by the start of their account's id
 * when not. No one, such as the empty seat of a bye or an erased player, is
 * said as such.
 */
export function person(
  id: string | null | undefined,
  me: string,
  names: Names,
): string {
  if (!id) {
    return t('people.nobody');
  }
  if (id === me) {
    return t('people.you');
  }
  const named = names[id];
  return named
    ? t('people.named', {name: named.display_name, handle: named.handle})
    : t('people.member', {id: id.slice(0, 8)});
}
