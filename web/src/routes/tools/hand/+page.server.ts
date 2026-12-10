import {answered} from '../answer.server.ts';
import {hand} from '../calculators.ts';
import type {PageServerLoadEvent} from './$types';

export const load = (event: PageServerLoadEvent) => answered(hand, event);
