import {fieldsOf} from '../fields.ts';
import type {PageServerLoadEvent} from './$types';

/** Lists the fields a game's searches can name, which change only with the site's build. */
export function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'public, max-age=3600'});
  return {fields: fieldsOf(event.params.game)};
}
