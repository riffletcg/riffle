import {json} from '@sveltejs/kit';
import {currentHits, readRules} from '../rules.server.ts';
import type {RequestHandler} from './$types';

/**
 * Lists the sections of each of a game's documents as it stands now, each
 * with its document's title, for a search on the device. The list changes
 * only with the catalog release, which names it.
 */
export const GET: RequestHandler = async event => {
  const {rules, release} = await readRules(event, event.params.game);
  return json({release, sections: currentHits(rules)});
};
