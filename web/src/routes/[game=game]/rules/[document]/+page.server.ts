import {error} from '@sveltejs/kit';
import {readRules, searched} from '../rules.server.ts';
import {sectionParts} from '../rules.ts';
import type {PageServerLoadEvent} from './$types';

/** Reads one version of a game's document, and searches its sections for the address's `q`. */
export async function load(event: PageServerLoadEvent) {
  const {game, document: id} = event.params;
  const {rules, release} = await readRules(event, game);
  const titled = rules.documents.find(
    ({current, earlier}) =>
      current.id === id || earlier.some(version => version.id === id),
  );
  if (!titled) {
    error(404);
  }
  const {current, earlier} = titled;
  const sections = rules.sections.filter(section => section.document === id);
  return {
    release,
    document: [current, ...earlier].find(version => version.id === id)!,
    // A reader of an earlier version is pointed to the newest.
    newest: current.id === id ? undefined : current,
    sections,
    ...(await searched(event.url, sections, sectionParts)),
  };
}
