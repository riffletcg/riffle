import {loadCard} from '../card.server.ts';
import type {PageServerLoadEvent} from './$types';

export const load = (event: PageServerLoadEvent) =>
  loadCard(event, event.params.printing);
