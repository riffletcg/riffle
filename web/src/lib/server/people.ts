/**
 * The people a page shows and what they share, as the service lets the
 * reader see them, and what a reader does about another's: following, liking,
 * and commenting.
 */
import {fail, type RequestEvent} from '@sveltejs/kit';
import type {Shared} from '../components/social/lists.ts';
import {listedAsChosen} from '../headers.ts';
import type {Comment, Likes, Name, Names} from '../people.ts';
import type {Problem} from '../problems.ts';
import {savingPage} from './account.ts';
import {vendors} from './market.ts';
import {release} from './release.ts';
import {
  act,
  ask,
  every,
  type Answer,
  type Caller,
  type Page,
} from './service.ts';

// The most ids the service names in one request.
const perRequest = 100;

/** The query a service's route is asked with, from the fields that are set. */
export function query(fields: Record<string, string | null | undefined>) {
  const set = Object.entries(fields).filter(
    (field): field is [string, string] => Boolean(field[1]),
  );
  return set.length ? `?${new URLSearchParams(set)}` : '';
}

/**
 * Asks the service the names of the people with these account ids. The
 * service leaves out anyone whose profile the reader may not see, and a page
 * names them by their id instead; so does a page whose request is refused, as
 * one from a reader signed out is.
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

/**
 * Everyone the reader has blocked, whom no page shows them; no one for a
 * reader signed out.
 */
export async function blockedBy(caller: Caller): Promise<Set<string>> {
  const blocked = await every<string>(caller, '/blocks', 'moderation');
  return new Set('data' in blocked ? blocked.data : []);
}

/** Says whether the reader follows a person. */
export async function follows(caller: Caller, user: string): Promise<boolean> {
  const followed = await every<{user_id: string}>(
    caller,
    '/following',
    'social',
    each => each.user_id === user,
  );
  return (
    'data' in followed && followed.data.some(each => each.user_id === user)
  );
}

/**
 * What others make of a thing a page shows: how many like it and whether
 * the reader does, and a page of the comments on it, leaving out those of
 * anyone the reader blocked, or why the service would not give them.
 */
export async function reactionsTo(
  caller: Caller,
  kind: string,
  id: string,
  blocked: Set<string>,
  commentsFrom: string | null,
) {
  const [likes, comments] = await Promise.all([
    ask<Likes>(caller, `/likes/${kind}/${encodeURIComponent(id)}`, {
      area: 'social',
    }),
    ask<Page<Comment>>(
      caller,
      `/comments${query({kind, target_id: id, page_token: commentsFrom})}`,
      {area: 'social'},
    ),
  ]);
  return {
    likes: 'data' in likes ? likes.data : undefined,
    comments:
      'data' in comments
        ? comments.data.items.filter(each => !blocked.has(each.author_id))
        : [],
    moreComments:
      'data' in comments
        ? (comments.data.next_page_token ?? undefined)
        : undefined,
    commentsRefused: 'problem' in comments ? comments.problem : undefined,
  };
}

/**
 * Reads lists by their owner's space and their id, each with its latest
 * version, leaving out any the reader may not read or whose owner they
 * blocked.
 */
export async function readLists(
  caller: Caller,
  lists: Array<{space: string; list: string}>,
  blocked: Set<string>,
): Promise<Shared[]> {
  const answers = await Promise.all(
    lists
      .filter(({space}) => !blocked.has(space))
      .map(({space, list}) =>
        ask<Shared>(
          caller,
          `/spaces/${encodeURIComponent(space)}/lists/${encodeURIComponent(list)}`,
          {area: 'lists'},
        ),
      ),
  );
  return answers.flatMap(answer => ('data' in answer ? [answer.data] : []));
}

/** A refusal a page shows: anything but a plain not found, which the page words itself. */
export const shownRefusal = (answer: {status: number; problem: Problem}) =>
  answer.problem.code === 'request.not_found' ? undefined : answer.problem;

/**
 * What a page that shows one shared list needs: the list unless the service
 * refused it or the reader blocked its owner, its owner's name, the account
 * and the search release that compare it with the reader's collection, and
 * the market release and vendors that price what the reader lacks, and
 * whether search engines may list it: only a public list whose owner did not
 * ask them not to.
 */
export async function sharedListPage(
  event: Caller & Pick<RequestEvent, 'setHeaders' | 'locals'>,
  answer: Answer<Shared>,
) {
  const [saving, blocked, market, sellers] = await Promise.all([
    savingPage(event),
    blockedBy(event),
    release('market'),
    vendors(),
  ]);
  const shown =
    'data' in answer && !blocked.has(answer.data.space_id)
      ? answer.data
      : undefined;
  return {
    ...saving,
    list: shown,
    indexed: listedAsChosen(event.locals, shown?.search_indexing ?? false),
    problem: 'problem' in answer ? shownRefusal(answer) : undefined,
    names: shown ? await namesOf(event, [shown.space_id]) : {},
    market: market?.version,
    vendors: Object.fromEntries(sellers),
  };
}

/** Reads a form's fields as text. */
async function fieldsOf(request: Request) {
  const form = await request.formData();
  return (name: string) => String(form.get(name) ?? '');
}

/**
 * What a reader does about something another person shows: likes it or
 * stops, comments on it, and deletes their own comment. Each form names the
 * thing by its kind and its id, so any page that shows one takes these.
 */
export const socialActions = {
  like: async (event: RequestEvent) => {
    const field = await fieldsOf(event.request);
    const {refused} = await act(
      event,
      `/likes/${encodeURIComponent(field('kind'))}/${encodeURIComponent(field('id'))}`,
      {method: 'PUT', area: 'social'},
    );
    return refused ?? {liked: true};
  },

  unlike: async (event: RequestEvent) => {
    const field = await fieldsOf(event.request);
    const {refused} = await act(
      event,
      `/likes/${encodeURIComponent(field('kind'))}/${encodeURIComponent(field('id'))}`,
      {method: 'DELETE', area: 'social'},
    );
    return refused ?? {unliked: true};
  },

  comment: async (event: RequestEvent) => {
    const field = await fieldsOf(event.request);
    const body = field('body').trim();
    if (!body) {
      return fail(422, {
        problem: {code: 'request.field_malformed', params: {field: 'body'}},
      });
    }
    const {refused, data} = await act<{state: string}>(event, '/comments', {
      method: 'POST',
      area: 'social',
      body: {kind: field('kind'), target_id: field('id'), body},
    });
    return refused ?? {commented: data!.state};
  },

  uncomment: async (event: RequestEvent) => {
    const field = await fieldsOf(event.request);
    const {refused} = await act(
      event,
      `/comments/${encodeURIComponent(field('comment'))}`,
      {method: 'DELETE', area: 'social'},
    );
    return refused ?? {uncommented: true};
  },
};
