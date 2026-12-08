import {currentHits, readRules, searched} from './rules.server.ts';
import {listedAtMost, sectionParts} from './rules.ts';
import type {PageServerLoadEvent} from './$types';

/** Lists a game's rules documents and editions, and searches their sections for the address's `q`. */
export async function load(event: PageServerLoadEvent) {
  const {rules, release} = await readRules(event, event.params.game);
  const search = await searched(
    event.url,
    currentHits(rules),
    sectionParts,
    listedAtMost,
  );
  return {
    release,
    documents: rules.documents,
    editions: rules.editions,
    questions: rules.questions.length,
    ...search,
  };
}
