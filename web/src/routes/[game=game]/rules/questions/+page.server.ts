import {readRules, searched} from '../rules.server.ts';
import {questionParts} from '../rules.ts';
import type {PageServerLoadEvent} from './$types';

/** Lists a game's rules questions, newest first, and searches them for the address's `q`. */
export async function load(event: PageServerLoadEvent) {
  const {rules, release} = await readRules(event, event.params.game);
  return {
    release,
    questions: rules.questions,
    ...(await searched(event.url, rules.questions, questionParts)),
  };
}
