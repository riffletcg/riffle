import type {PageRouteId} from '$app/types';
import type {MessageKey} from './i18n.ts';

/** A page whose address takes no parameter. */
export type StaticRoute = Exclude<PageRouteId, `${string}[${string}`>;

export interface NavigationLink {
  path: StaticRoute;
  label: MessageKey;
}

/** An area of the site, with the sentence that says what it holds. */
export interface Area extends NavigationLink {
  description: MessageKey;
}

/** The areas of the site, in the order the header lists them. A new area is added here. */
export const areas: Area[] = [
  {path: '/cards', label: 'nav.cards', description: 'cards.description'},
  {path: '/lists', label: 'nav.lists', description: 'lists.description'},
  {
    path: '/collection',
    label: 'nav.collection',
    description: 'collection.description',
  },
  {path: '/events', label: 'nav.events', description: 'events.description'},
  {path: '/trades', label: 'nav.trades', description: 'trades.description'},
  {path: '/data', label: 'nav.data', description: 'data.description'},
  {
    path: '/promises',
    label: 'nav.promises',
    description: 'promises.description',
  },
];

/** The pages about the site itself, in the order the footer lists them. */
export const about: NavigationLink[] = [
  {path: '/privacy', label: 'nav.privacy'},
  {path: '/terms', label: 'nav.terms'},
  {path: '/notices', label: 'nav.notices'},
  {path: '/licence', label: 'nav.licence'},
  {path: '/accessibility', label: 'nav.accessibility'},
];

/** The pages a message's words can link to, by the tag that names each one. */
export const linkedPages = {
  home: '/',
  promises: '/promises',
  notices: '/notices',
  licence: '/licence',
  signIn: '/sign-in',
  account: '/account',
  lists: '/lists',
} satisfies Record<string, StaticRoute>;

/** The files a message's words can link to, by the tag that names each one. */
export const linkedFiles = {
  // Written by the build: the licences of the packages built into the site.
  bundledLicences: '/licences.txt',
};
