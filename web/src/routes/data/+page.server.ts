import {published, sourcesOf} from '#lib/server/datasets.ts';
import {degraded, served} from '#lib/server/pages.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * Lists the dataset releases being served, each with when it was published
 * and how large it is, and every source their manifests name.
 */
export async function load(event: PageServerLoadEvent) {
  // A bucket that cannot be read is said as nothing published, and never kept.
  const releases = await published().catch(() => {
    degraded(event);
    return [];
  });
  served(event, ...releases.map(each => each.release));
  return {
    releases: releases.map(({release, entry}) => ({
      dataset: release.dataset,
      version: release.version,
      created: new Date(entry.created),
      bytes: entry.bytes,
    })),
    sources: sourcesOf(releases),
  };
}
