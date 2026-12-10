import {error} from '@sveltejs/kit';
import {shownGames} from '#lib/games.ts';
import {named, served} from '#lib/server/pages.ts';
import {
  kinds,
  pagesOf,
  sitemapAddress,
  sitemapIndex,
  split,
  xml,
  type Kind,
} from '../sitemaps/sitemaps.server.ts';
import type {RequestHandler} from './$types';

/** Names each part of the sitemap of every game's pages of each kind. */
export const GET: RequestHandler = async event => {
  const read = await Promise.all(
    (Object.keys(kinds) as Kind[]).map(async kind => ({
      kind,
      ...(await pagesOf(kind)),
    })),
  );
  const sitemaps = shownGames.flatMap(game =>
    read.flatMap(({kind, pages}) =>
      split(pages.get(game) ?? []).map((_v, at) =>
        sitemapAddress(game, kind, at + 1),
      ),
    ),
  );
  if (!sitemaps.length) {
    error(503);
  }
  const releases = read.flatMap(({release}) => (release ? [release] : []));
  served(event, ...new Map(releases.map(each => [named(each), each])).values());
  return xml(sitemapIndex(sitemaps));
};
