import type {PageRouteId} from '$app/types';
import type {IconName} from './components/Icon.svelte';
import type {MessageKey} from './i18n.ts';

/** A page whose address takes no parameter. */
export type StaticRoute = Exclude<PageRouteId, `${string}[${string}`>;

export interface NavigationLink {
  path: StaticRoute;
  label: MessageKey;
}

/** An area of the site, with the sentence that says what it holds and its drawing. */
export interface Area extends NavigationLink {
  description: MessageKey;
  icon: IconName;
}

/** The tools of the site, in the order the header lists them. A new area is added here. */
export const areas: Area[] = [
  {
    path: '/cards',
    label: 'nav.cards',
    description: 'cards.description',
    icon: 'cards',
  },
  {
    path: '/lists',
    label: 'nav.lists',
    description: 'lists.description',
    icon: 'lists',
  },
  {
    path: '/lists/public',
    label: 'nav.publicLists',
    description: 'social.public.description',
    icon: 'lists',
  },
  {
    path: '/collection',
    label: 'nav.collection',
    description: 'collection.description',
    icon: 'collection',
  },
  {
    path: '/events',
    label: 'nav.events',
    description: 'events.description',
    icon: 'events',
  },
  {
    path: '/trades',
    label: 'nav.trades',
    description: 'trades.description',
    icon: 'trades',
  },
  {
    path: '/tools',
    label: 'tools.title',
    description: 'tools.description',
    icon: 'chart',
  },
  {
    path: '/people',
    label: 'nav.people',
    description: 'social.people.description',
    icon: 'account',
  },
];

/** The pages about Riffle as a project, which the footer lists. */
export const project: NavigationLink[] = [
  {path: '/data', label: 'nav.data'},
  {path: '/promises', label: 'nav.promises'},
  {path: '/support', label: 'nav.support'},
  {path: '/status', label: 'nav.status'},
  {path: '/changelog', label: 'nav.changelog'},
];

/** The pages about the site itself, in the order the footer lists them. */
export const about: NavigationLink[] = [
  {path: '/privacy', label: 'nav.privacy'},
  {path: '/terms', label: 'nav.terms'},
  {path: '/notices', label: 'nav.notices'},
  {path: '/licence', label: 'nav.licence'},
  {path: '/accessibility', label: 'nav.accessibility'},
  {path: '/report/policy', label: 'policy.title'},
];

/** The pages every game has, with the words, sentence, and drawing a link to each takes. */
export const gamePages = [
  {
    route: '/[game=game]/search',
    label: 'cards.search',
    description: 'cards.search.about',
    icon: 'search',
  },
  {
    route: '/[game=game]/sets',
    label: 'cards.sets',
    description: 'cards.sets.about',
    icon: 'sets',
  },
  {
    route: '/[game=game]/metagame',
    label: 'cards.metagame',
    description: 'cards.metagame.about',
    icon: 'chart',
  },
  {
    route: '/[game=game]/photos',
    label: 'cards.photos',
    description: 'cards.photos.about',
    icon: 'photos',
  },
  {
    route: '/[game=game]/rules',
    label: 'rules.nav',
    description: 'rules.description',
    icon: 'search',
  },
] as const satisfies Array<{
  route: PageRouteId;
  label: MessageKey;
  description: MessageKey;
  icon: IconName;
}>;

export type GamePage = (typeof gamePages)[number]['route'];

/** The pages every game built from units has, as `gamePages` lists a card game's. */
export const unitGamePages = [
  {
    route: '/[game=units]/units',
    label: 'units.title',
    description: 'units.about',
    icon: 'cards',
  },
] as const satisfies Array<{
  route: PageRouteId;
  label: MessageKey;
  description: MessageKey;
  icon: IconName;
}>;

/**
 * The page of another game that matches the one being read: the same list
 * page, or the game's search when the page is about one card, set, or event.
 */
export function matchingGamePage(route: string | null): GamePage {
  return (
    gamePages.find(each => each.route === route)?.route ?? gamePages[0].route
  );
}

/** Says whether a page is the page at an address, or under it. */
const within = (link: string, pathname: string) =>
  pathname === link || pathname.startsWith(`${link}/`);

/**
 * How a link in the header relates to the page being read: it is the page,
 * it leads to the part of the site the page is in, or neither. Every game's
 * pages are part of Cards. A page under two areas, as `/lists/public` is under
 * `/lists`, is part of the nearer one alone.
 */
export function currentness(
  link: StaticRoute,
  pathname: string,
  route: string | null,
): 'page' | 'true' | undefined {
  if (pathname === link) {
    return 'page';
  }
  const inGame = link === '/cards' && route?.startsWith('/[game=');
  const nearer = areas.some(
    area =>
      area.path !== link &&
      within(link, area.path) &&
      within(area.path, pathname),
  );
  return inGame || (within(link, pathname) && !nearer) ? 'true' : undefined;
}

/** The pages a message's words can link to, by the tag that names each one. */
export const linkedPages = {
  home: '/',
  promises: '/promises',
  costs: '/costs',
  supportPage: '/support',
  notices: '/notices',
  licence: '/licence',
  signIn: '/sign-in',
  account: '/account',
  lists: '/lists',
  data: '/data',
  privacy: '/privacy',
  terms: '/terms',
  policy: '/report/policy',
  status: '/status',
  changelog: '/changelog',
} satisfies Record<string, StaticRoute>;

/** The files a message's words can link to, by the tag that names each one. */
export const linkedFiles = {
  // Written by the build: the licences of the packages built into the site.
  bundledLicences: '/licences.txt',
};
