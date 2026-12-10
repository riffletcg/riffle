import {resolve} from '$app/paths';
import type {ResolvedPathname} from '$app/types';
import type {StaticRoute} from './navigation.ts';

/**
 * Returns the address of a page whose address takes no parameter.
 *
 * `resolve` matches its arguments to one route at a time, and TypeScript stops
 * matching a union of routes to them past 25 routes, which the site has passed.
 */
export const resolveStatic = resolve as (
  route: StaticRoute,
) => ResolvedPathname;
