import {readRules} from '../rules.server.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * Lists the terms the glossaries of a game's documents define, as each
 * document stands now, from A to Z, with what each means and the section
 * that defines it.
 */
export async function load(event: PageServerLoadEvent) {
  const {rules, release} = await readRules(event, event.params.game);
  const current = new Map(
    rules.documents.map(({current}) => [current.id, current]),
  );
  const terms = rules.glossary
    .flatMap(term => {
      const document = current.get(term.document);
      return document
        ? [{...term, document: {id: document.id, title: document.title}}]
        : [];
    })
    .sort((a, b) => a.term.localeCompare(b.term, 'en'));
  // The terms under each letter, in the order the letters come.
  const letters = new Map<string, typeof terms>();
  for (const term of terms) {
    const letter = term.term.charAt(0).toLocaleUpperCase('en');
    letters.set(letter, [...(letters.get(letter) ?? []), term]);
  }
  return {release, letters: [...letters]};
}
