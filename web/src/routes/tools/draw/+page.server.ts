import {answered} from '../answer.server.ts';
import {draw} from '../calculators.ts';
import type {PageServerLoadEvent} from './$types';

export const load = (event: PageServerLoadEvent) => answered(draw, event);
