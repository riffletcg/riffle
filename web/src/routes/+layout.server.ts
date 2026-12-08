import {servedReleases} from '#lib/server/release.ts';
import type {LayoutServerLoad} from './$types';

export const load: LayoutServerLoad = async ({locals}) => ({
  locale: locals.locale,
  stale: (await servedReleases()).stale,
});
