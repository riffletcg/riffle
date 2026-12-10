import {answered} from '../answer.server.ts';
import {mulligans} from '../calculators.ts';
import type {PageServerLoadEvent} from './$types';

export const load = (event: PageServerLoadEvent) => answered(mulligans, event);
