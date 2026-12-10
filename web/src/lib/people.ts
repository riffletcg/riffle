/** People as a page names them, and what they show each other. */
import {t} from './words.ts';

/** The name a person chose to show others, as the service gives it. */
export interface Name {
  user_id: string;
  handle: string;
  display_name: string;
}

/** The names a page may show, by account id. */
export type Names = Record<string, Name>;

/** A profile, as the service lets the reader see it. */
export interface Profile extends Name {
  bio: string;
  avatar: string;
  public: boolean;
  /** Whether search engines may index the profile and its owner's public lists. */
  search_indexing: boolean;
  /** `shown`, or for its owner alone `held` while it is checked or `hidden` by a decision. */
  state: string;
  created_at: string;
}

/** The pictures a profile may show: the service's fixed set, since no one's own picture is shown. */
export const avatars = [
  'plain',
  'sun',
  'moon',
  'leaf',
  'wave',
  'flame',
  'stone',
  'star',
] as const;
export type Avatar = (typeof avatars)[number];

/** Says whether a word is one of the pictures a profile may show. */
export const isAvatar = (word: string): word is Avatar =>
  (avatars as readonly string[]).includes(word);

/** A comment on something, as the service lets the reader see it. */
export interface Comment {
  comment_id: string;
  author_id: string;
  body: string;
  /** `shown`, or for its author alone `held` or `hidden`. */
  state: string;
  created_at: string;
}

/** One person in a list of who follows whom, with when the following began. */
export interface Follow {
  user_id: string;
  created_at: string;
}

/** How many people like a thing, and whether the reader is one of them. */
export interface Likes {
  count: number;
  liked: boolean;
}

/** One thing a search of what people made public found. */
export interface PublicHit {
  /** `social.profile` or `lists.list`. */
  kind: string;
  id: string;
  user_id: string;
  /** A list's id in its owner's space, whose id is the owner's account id. */
  row_id?: string | null;
  title: string;
  /** The handle of its owner's profile, while that profile is public. */
  handle?: string | null;
}

/**
 * The handle and the name of a profile a search found. The service titles a
 * profile by its handle and then its name, and a handle has no space in it.
 */
export function namedIn(title: string): Omit<Name, 'user_id'> {
  const [handle, ...name] = title.split(' ');
  return {handle, display_name: name.join(' ')};
}

/**
 * Where a name stands: on its own or first in a sentence, or inside one,
 * where "you" takes no capital.
 */
export type Place = 'first' | 'inside';

/**
 * Names a person: the reader as "you", anyone else by the name on their
 * profile when the reader may see it, or by its handle alone when that is
 * all a page was given, and by the start of their account's id when not. No one, such as the empty seat of a bye or an erased player, is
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
  if (!named) {
    return t('people.member', {id: id.slice(0, 8)});
  }
  return named.display_name
    ? t('people.named', {name: named.display_name, handle: named.handle})
    : t('people.handle', {handle: named.handle});
}
