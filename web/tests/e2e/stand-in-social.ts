/**
 * The service's profiles, following, likes, and comments, the lists people
 * share with others, and the search of what they made public, for the
 * browser tests, answered as the service answers them.
 *
 * A profile is seen by anyone when it is public and shown, by its owner
 * always, and never by someone who blocked its owner; only its owner ever
 * sees one moderation holds or hid. A list is read by anyone when it is
 * public, by whoever holds a link to it when it is shared by link or with
 * anyone, by its owner always, and by no one else while moderation holds it.
 * Its owner makes a link to it once the service can read it, from what the
 * owner's devices synced readable. Search engines may index a profile unless
 * its owner says otherwise, and a public list as its owner's profile says.
 * A profile or a comment from an author whose upheld copyright notices ended
 * their posting is refused.
 * A search matches what is public by every word it is given, as the service's
 * index does: a profile by its handle, name, and words, a list by its name,
 * game, format, kind, and the names of its cards. Each hit names its owner's
 * handle while their profile is public, and a list's hit has the index's own
 * id, not the id moderation knows the list by. Neither the public lists nor
 * the search show anyone the reader blocked, and the public lists may be
 * asked for one owner's. Comments and public content each have the switch
 * the service has, and are refused while it is off, profiles included.
 */
import {randomBytes, randomUUID} from 'node:crypto';
import {Refused, type Profile} from './stand-in-groups.ts';

const notFound = () => new Refused(404, 'request.not_found');
const malformed = (field: string) =>
  new Refused(422, 'request.field_malformed', {field});
const now = () => new Date().toISOString();
const avatars = [
  'plain',
  'sun',
  'moon',
  'leaf',
  'wave',
  'flame',
  'stone',
  'star',
];
const profileKind = 'social.profile';

/** What a profile holds beyond the name the groups' stand-in keeps of it. */
interface More {
  bio: string;
  avatar: string;
  /** Whether search engines may index the profile and the person's public lists. */
  search_indexing: boolean;
  state: string;
  created_at: string;
}

interface Comment {
  comment_id: string;
  author_id: string;
  kind: string;
  target_id: string;
  body: string;
  state: string;
  created_at: string;
}

/** A list a test shares, as its owner's device would have synced it readable. */
export interface NewList {
  name: string;
  game: string;
  format?: string;
  kind?: string;
  visibility: 'private' | 'link' | 'group' | 'public';
  /** The list's text: a count and a name on each line, and `Sideboard:` to start the sideboard. */
  text: string;
  /** Whether moderation holds it. */
  held?: boolean;
}

interface List extends NewList {
  space_id: string;
  list_id: string;
  shown_id: string;
  /** The search index's id for the list, which the service makes from its space and its id. */
  indexed_id: string;
  version_id: string;
  updated_at: string;
  tokens: string[];
}

/**
 * Reads one of a person's own lists as the service holds it: undefined when
 * it holds no such list, and null when it cannot read it.
 */
type OwnList = (space: string, list_id: string) => NewList | null | undefined;

/** Says whether a reader may see a thing of another area, such as an event, to like it or comment on it. */
type SeesOther = (
  viewer: string | undefined,
  kind: string,
  id: string,
) => boolean;

/** A comment as its readers see it, without what it is on. */
const commentView = (comment: Comment) => ({
  comment_id: comment.comment_id,
  author_id: comment.author_id,
  body: comment.body,
  state: comment.state,
  created_at: comment.created_at,
});

/** What a request's body may hold, across these routes. */
type Sent = Record<string, unknown>;

/** A page of rows, from the position a token names, as the service pages them. */
function paged<T>(rows: T[], url: URL) {
  const size = Number(url.searchParams.get('page_size') ?? 50);
  const from = Number(url.searchParams.get('page_token') ?? 0);
  const next = from + size < rows.length ? String(from + size) : undefined;
  return {items: rows.slice(from, from + size), next_page_token: next};
}

/** A version's lines, as the service reads them from its text. */
function entriesOf(text: string) {
  let section = 'main';
  return text.split('\n').flatMap((line, at) => {
    if (/^sideboard:$/i.test(line.trim())) {
      section = 'sideboard';
    }
    const [, count, name] = /^(\d+)\s+(.+)$/.exec(line.trim()) ?? [];
    return count
      ? [{line: at + 1, count: Number(count), name, section, item_id: null}]
      : [];
  });
}

/** A handle in the one form the service stores and compares it in. */
const folded = (handle: string) =>
  handle.trim().normalize('NFKC').toLowerCase();

export class StandInSocial {
  /** Whether comments are open, as the service's `social.comments` switch says. */
  commentsOn = true;
  /** Whether public content is open, as the service's `lists.public_content` switch says. */
  publicContentOn = true;
  private readonly more = new Map<string, More>();
  private readonly follows = new Set<string>();
  private readonly likes = new Set<string>();
  private readonly comments: Comment[] = [];
  private readonly lists: List[] = [];
  private readonly profiles: Map<string, Profile>;
  private readonly blocks: Map<string, Set<string>>;
  private readonly ownList: OwnList;
  private readonly seesOther: SeesOther;
  private readonly postingEnded: (author: string) => boolean;
  private readonly closed: (user: string) => boolean;

  /**
   * Shares the profiles and the blocks the groups' stand-in keeps, reads a
   * person's own lists as the sync stand-in holds them, asks the other
   * areas who may see their things, asks moderation whether upheld
   * copyright notices have ended an author's posting, and asks the accounts
   * whether staff closed one, which hides its profile from everyone else.
   */
  constructor(
    profiles: Map<string, Profile>,
    blocks: Map<string, Set<string>>,
    ownList: OwnList = () => undefined,
    seesOther: SeesOther = () => false,
    postingEnded: (author: string) => boolean = () => false,
    closed: (user: string) => boolean = () => false,
  ) {
    this.profiles = profiles;
    this.blocks = blocks;
    this.ownList = ownList;
    this.seesOther = seesOther;
    this.postingEnded = postingEnded;
    this.closed = closed;
  }

  /** Refuses text others would read from an author whose upheld notices ended their posting. */
  private posting(author: string) {
    if (this.postingEnded(author)) {
      throw new Refused(403, 'moderation.posting_ended');
    }
  }

  /** Says whether a path is one of these routes. */
  static answers(path: string) {
    return /^\/v1\/(social\/(profiles?|follows|following|followers|likes|comments)|lists\/(public|linked|spaces|own)|search\/public)(\/|$)/.test(
      path,
    );
  }

  /** Has moderation hold or hide a person's profile, or show it again. */
  moderate(user: string, state: 'shown' | 'held' | 'hidden') {
    this.moreOf(user).state = state;
  }

  /** Shares a list of a person's, as their device would, and returns its ids. */
  share(owner: string, list: NewList, list_id: string = randomUUID()) {
    const kept = this.lists.find(
      each => each.space_id === owner && each.list_id === list_id,
    );
    const shared = {
      ...list,
      version_id: randomUUID(),
      updated_at: now(),
    };
    if (kept) {
      Object.assign(kept, shared);
    } else {
      this.lists.unshift({
        ...shared,
        space_id: owner,
        list_id,
        shown_id: randomUUID(),
        indexed_id: randomUUID(),
        tokens: [],
      });
    }
    return {space: owner, list: list_id};
  }

  /** Makes a secret link to a list, as its owner does, and returns its token. */
  link(list: string) {
    const token = `rfl_list_${randomBytes(16).toString('hex')}`;
    this.lists.find(each => each.list_id === list)!.tokens.push(token);
    return token;
  }

  /**
   * Makes a secret link to one of the signed-in person's lists, or stops
   * every link to it. Only a list the service can read, shared by link or
   * with anyone, can have one.
   */
  private ownLinks(method: string, owner: string, list_id: string) {
    if (method === 'DELETE') {
      const kept = this.lists.find(
        each => each.space_id === owner && each.list_id === list_id,
      );
      if (kept) {
        this.unlink(list_id);
      }
      return {status: 204};
    }
    const list = this.ownList(owner, list_id);
    if (list === undefined) {
      throw notFound();
    }
    if (!list || !['link', 'public'].includes(list.visibility)) {
      throw new Refused(409, 'lists.not_shareable');
    }
    this.share(owner, list, list_id);
    const token = this.link(list_id);
    return {status: 201, json: {token, path: `/v1/lists/linked/${token}`}};
  }

  /** Stops every link to a list from working, as its owner does. */
  unlink(list: string) {
    this.lists.find(each => each.list_id === list)!.tokens = [];
  }

  /** Answers one of these routes, for the reader `me` names, who may be signed out. */
  answer(me: () => string, method: string, url: URL, sent: Sent) {
    const viewer = (() => {
      try {
        return me();
      } catch {
        return undefined;
      }
    })();
    const signedIn = () => me();
    const route = `${method} ${url.pathname}`;
    const [, handle] =
      /^GET \/v1\/social\/profiles\/([^/]+)$/.exec(route) ?? [];
    if (handle) {
      this.publicContent();
      return {json: this.profileByHandle(viewer, decodeURIComponent(handle))};
    }
    if (route === 'GET /v1/social/profile') {
      return {json: this.view(signedIn())};
    }
    if (route === 'PUT /v1/social/profile') {
      return {json: this.write(signedIn(), sent)};
    }
    const [, follow, followed] =
      /^(PUT|DELETE) \/v1\/social\/follows\/([\w-]+)$/.exec(route) ?? [];
    if (follow) {
      return this.follow(signedIn(), follow, followed);
    }
    const [, side] =
      /^GET \/v1\/social\/(following|followers)$/.exec(route) ?? [];
    if (side) {
      return {json: this.followsOf(signedIn(), side, url)};
    }
    const [, likeMethod, kind, target] =
      /^(GET|PUT|DELETE) \/v1\/social\/likes\/([\w.]+)\/([\w-]+)$/.exec(
        route,
      ) ?? [];
    if (likeMethod) {
      return this.like(
        likeMethod,
        likeMethod === 'GET' ? viewer : signedIn(),
        kind,
        target,
      );
    }
    if (url.pathname.startsWith('/v1/social/comments')) {
      return this.comment(method, url, sent, viewer, signedIn);
    }
    const [, linked] =
      /^(?:POST|DELETE) \/v1\/lists\/own\/([\w-]+)\/links$/.exec(route) ?? [];
    if (linked) {
      return this.ownLinks(method, signedIn(), linked);
    }
    return this.shared(route, url, viewer);
  }

  private moreOf(user: string): More {
    if (!this.more.has(user)) {
      this.more.set(user, {
        bio: '',
        avatar: 'plain',
        search_indexing: true,
        state: 'shown',
        created_at: now(),
      });
    }
    return this.more.get(user)!;
  }

  /** A person's profile, as anyone may see it. */
  private view(user: string) {
    const profile = this.profiles.get(user);
    if (!profile) {
      throw notFound();
    }
    return {user_id: user, ...profile, ...this.moreOf(user)};
  }

  /** Says whether a viewer may see a person's profile. */
  private sees(viewer: string | undefined, user: string) {
    const profile = this.profiles.get(user);
    if (!profile || (viewer && this.blocks.get(viewer)?.has(user))) {
      return false;
    }
    return (
      viewer === user ||
      (profile.public &&
        this.moreOf(user).state === 'shown' &&
        !this.closed(user))
    );
  }

  private profileByHandle(viewer: string | undefined, handle: string) {
    const user = [...this.profiles].find(
      ([, profile]) => profile.handle === folded(handle),
    )?.[0];
    if (!user || !this.sees(viewer, user)) {
      throw notFound();
    }
    return this.view(user);
  }

  private write(user: string, sent: Sent) {
    this.posting(user);
    const handle = folded(String(sent.handle ?? ''));
    if (!/^[\p{L}\p{N}_.-]{3,30}$/u.test(handle)) {
      throw new Refused(422, 'social.handle_invalid');
    }
    const taken = [...this.profiles].some(
      ([owner, profile]) => owner !== user && profile.handle === handle,
    );
    if (taken) {
      throw new Refused(409, 'social.handle_taken');
    }
    const name = String(sent.display_name ?? '').trim();
    if (!name || name.length > 60) {
      throw malformed('display_name');
    }
    const avatar = String(sent.avatar || 'plain');
    if (!avatars.includes(avatar)) {
      throw malformed('avatar');
    }
    this.profiles.set(user, {
      handle,
      display_name: name,
      public: Boolean(sent.public),
    });
    const more = this.moreOf(user);
    more.bio = String(sent.bio ?? '').trim();
    more.avatar = avatar;
    more.search_indexing = sent.search_indexing !== false;
    // The check holds words that ask to be held, as the service's check holds what it doubts.
    more.state =
      more.state === 'hidden'
        ? 'hidden'
        : /hold me/i.test(`${name}\n${more.bio}`)
          ? 'held'
          : 'shown';
    return this.view(user);
  }

  private follow(user: string, method: string, followed: string) {
    if (followed === user) {
      throw new Refused(422, 'social.own');
    }
    if (method === 'PUT') {
      if (!this.sees(user, followed)) {
        throw notFound();
      }
      this.follows.add(`${user} ${followed}`);
    } else {
      this.follows.delete(`${user} ${followed}`);
    }
    return {status: 204};
  }

  private followsOf(user: string, side: string, url: URL) {
    const rows = [...this.follows]
      .map(pair => pair.split(' '))
      .filter(([follower, followed]) =>
        side === 'following' ? follower === user : followed === user,
      )
      .map(([follower, followed]) => ({
        user_id: side === 'following' ? followed : follower,
        created_at: now(),
      }));
    return paged(rows, url);
  }

  /** Says whether a viewer may see a thing, as likes and comments ask. */
  private seesThing(viewer: string | undefined, kind: string, id: string) {
    const seen =
      kind === profileKind
        ? this.sees(viewer, id)
        : this.seesOther(viewer, kind, id);
    if (!seen) {
      throw notFound();
    }
  }

  private like(
    method: string,
    user: string | undefined,
    kind: string,
    target: string,
  ) {
    this.seesThing(user, kind, target);
    const thing = `${kind} ${target}`;
    if (method === 'GET') {
      const liked = [...this.likes].filter(each => each.endsWith(` ${thing}`));
      return {
        json: {
          count: liked.length,
          liked: liked.includes(`${user} ${thing}`),
        },
      };
    }
    if (method === 'PUT') {
      this.likes.add(`${user} ${thing}`);
    } else {
      this.likes.delete(`${user} ${thing}`);
    }
    return {status: 204};
  }

  private comment(
    method: string,
    url: URL,
    sent: Sent,
    viewer: string | undefined,
    signedIn: () => string,
  ) {
    if (!this.commentsOn) {
      throw new Refused(404, 'social.comments_off');
    }
    if (method === 'GET' && url.pathname === '/v1/social/comments') {
      const kind = url.searchParams.get('kind') ?? '';
      const target = url.searchParams.get('target_id') ?? '';
      this.seesThing(viewer, kind, target);
      const blocked = (viewer && this.blocks.get(viewer)) || new Set();
      const rows = this.comments.filter(
        each =>
          each.kind === kind &&
          each.target_id === target &&
          !blocked.has(each.author_id) &&
          (each.state === 'shown' || each.author_id === viewer),
      );
      return {json: paged(rows.map(commentView), url)};
    }
    const author = signedIn();
    if (method === 'POST' && url.pathname === '/v1/social/comments') {
      this.posting(author);
      const kind = String(sent.kind ?? '');
      const target = String(sent.target_id ?? '');
      this.seesThing(author, kind, target);
      const body = String(sent.body ?? '').trim();
      if (!body || body.length > 4000) {
        throw malformed('body');
      }
      const comment = {
        comment_id: randomUUID(),
        author_id: author,
        kind,
        target_id: target,
        body,
        state: /hold me/i.test(body) ? 'held' : 'shown',
        created_at: now(),
      };
      this.comments.push(comment);
      return {status: 201, json: commentView(comment)};
    }
    const [, id] =
      /^\/v1\/social\/comments\/([\w-]+)$/.exec(url.pathname) ?? [];
    const at = this.comments.findIndex(
      each => each.comment_id === id && each.author_id === author,
    );
    if (method !== 'DELETE' || at < 0) {
      throw notFound();
    }
    this.comments.splice(at, 1);
    return {status: 204};
  }

  /** A list as others read it, with its latest version when asked. */
  private listView(list: List, withVersion: boolean) {
    return {
      space_id: list.space_id,
      list_id: list.list_id,
      shown_id: list.shown_id,
      name: list.name,
      game: list.game,
      kind: list.kind ?? 'deck',
      format: list.format ?? null,
      visibility: list.visibility,
      group_id: null,
      updated_at: list.updated_at,
      search_indexing:
        this.isPublic(list) && this.moreOf(list.space_id).search_indexing,
      ...(withVersion
        ? {
            version: {
              version_id: list.version_id,
              text: list.text,
              saved_at: list.updated_at,
              entries: entriesOf(list.text),
            },
          }
        : {}),
    };
  }

  /** Says whether someone other than a list's owner may read it as public now. */
  private isPublic = (list: List) => list.visibility === 'public' && !list.held;

  /** Refuses what people show each other while the switch for it is off. */
  private publicContent() {
    if (!this.publicContentOn) {
      throw new Refused(404, 'lists.public_content_off');
    }
  }

  /** Says whether a reader blocked a person. */
  private blocked = (viewer: string | undefined, user: string) =>
    Boolean(viewer && this.blocks.get(viewer)?.has(user));

  /** Answers the lists' and the search's routes for what people share. */
  private shared(route: string, url: URL, viewer: string | undefined) {
    this.publicContent();
    if (route === 'GET /v1/lists/public') {
      const game = url.searchParams.get('game');
      const owner = url.searchParams.get('owner');
      const rows = this.lists.filter(
        list =>
          this.isPublic(list) &&
          (!game || list.game === game) &&
          (!owner || list.space_id === owner) &&
          !this.blocked(viewer, list.space_id),
      );
      return {
        json: paged(
          rows.map(list => this.listView(list, false)),
          url,
        ),
      };
    }
    const [, space, id] =
      /^GET \/v1\/lists\/spaces\/([\w-]+)\/lists\/([\w-]+)$/.exec(route) ?? [];
    if (space) {
      const list = this.lists.find(
        each =>
          each.space_id === space &&
          each.list_id === id &&
          (each.space_id === viewer || this.isPublic(each)),
      );
      if (!list) {
        throw notFound();
      }
      return {json: this.listView(list, true)};
    }
    const [, token] = /^GET \/v1\/lists\/linked\/([\w-]+)$/.exec(route) ?? [];
    if (token) {
      const list = this.lists.find(
        each =>
          each.tokens.includes(token) &&
          ['link', 'public'].includes(each.visibility) &&
          !each.held,
      );
      if (!list) {
        throw notFound();
      }
      return {json: this.listView(list, true)};
    }
    if (route === 'GET /v1/search/public') {
      const found = this.search(url.searchParams.get('q') ?? '').filter(
        hit => !this.blocked(viewer, hit.user_id),
      );
      return {json: paged(found, url)};
    }
    throw notFound();
  }

  /** The handle of a person's profile while it is public and shown, as a search hit names its owner. */
  private handleOf(user: string) {
    const profile = this.profiles.get(user);
    return profile?.public && this.moreOf(user).state === 'shown'
      ? profile.handle
      : null;
  }

  /** What is public and matches every word, ordered by kind and id as the service's index orders it. */
  private search(text: string) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length || text.length > 500) {
      throw malformed('q');
    }
    const matches = (indexed: string) => {
      const found = new Set(indexed.toLowerCase().split(/[^\p{L}\p{N}]+/u));
      return words.every(word => found.has(word));
    };
    const people = [...this.profiles]
      .filter(([user, profile]) => {
        const more = this.moreOf(user);
        return (
          profile.public &&
          more.state === 'shown' &&
          matches(`${profile.handle} ${profile.display_name} ${more.bio}`)
        );
      })
      .map(([user, profile]) => ({
        kind: profileKind,
        id: user,
        user_id: user,
        title: `${profile.handle} ${profile.display_name}`,
        handle: profile.handle,
      }));
    const lists = this.lists
      .filter(
        list =>
          this.isPublic(list) &&
          matches(
            [
              list.name,
              list.game,
              list.format ?? '',
              list.kind ?? 'deck',
              ...entriesOf(list.text).map(entry => entry.name),
            ].join(' '),
          ),
      )
      .map(list => ({
        kind: 'lists.list',
        id: list.indexed_id,
        user_id: list.space_id,
        row_id: list.list_id,
        title: list.name,
        handle: this.handleOf(list.space_id),
      }));
    return [...lists, ...people].sort(
      (a, b) => a.kind.localeCompare(b.kind) || a.id.localeCompare(b.id),
    );
  }
}
