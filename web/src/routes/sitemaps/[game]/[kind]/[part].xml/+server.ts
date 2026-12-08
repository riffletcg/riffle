import {error} from '@sveltejs/kit';
import {isShown} from '#lib/games.ts';
import {served} from '#lib/server/pages.ts';
import {isKind, pagesOf, split, urlset, xml} from '../../../sitemaps.server.ts';
import type {RequestHandler} from './$types';

/** Names one part of a game's pages of one kind. */
export const GET: RequestHandler = async event => {
  const {game, kind, part} = event.params;
  if (!isShown(game) || !isKind(kind) || !/^[1-9]\d*$/.test(part)) {
    error(404);
  }
  const {pages, release} = await pagesOf(kind);
  const addresses = split(pages.get(game) ?? [])[Number(part) - 1];
  if (!addresses) {
    error(404);
  }
  served(event, release);
  return xml(urlset(addresses));
};
