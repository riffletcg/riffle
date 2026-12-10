import {answered} from '../answer.server.ts';
import {mana} from '../calculators.ts';
import type {PageServerLoadEvent} from './$types';

export const load = (event: PageServerLoadEvent) => answered(mana, event);
