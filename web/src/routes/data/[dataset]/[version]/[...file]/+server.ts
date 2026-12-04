import {error} from '@sveltejs/kit';
import {releaseFile, releaseHeader} from '#lib/server/release.ts';
import type {RequestHandler} from './$types';

const types: Record<string, string> = {
  json: 'application/json',
  csv: 'text/csv; charset=utf-8',
  md: 'text/markdown; charset=utf-8',
  cff: 'text/plain; charset=utf-8',
  parquet: 'application/vnd.apache.parquet',
};

/**
 * Serves one file of one version of a published dataset from the site's own
 * address: an item's or a set's JSON, a table for search on the device, or the
 * release's manifest. A version never changes, so a file may be kept for a
 * year. A withdrawn version answers 451 and names the version that replaces it.
 */
export const GET: RequestHandler = async ({params}) => {
  const {dataset, version, file} = params;
  const found = await releaseFile(dataset, version, file);
  if ('withdrawn' in found) {
    return Response.json(
      {
        type: 'urn:riffle:problem:release.withdrawn',
        title: 'The release was withdrawn.',
        status: 451,
        code: 'release.withdrawn',
        params: {
          reason: found.withdrawn.reason,
          successor: found.withdrawn.successor,
        },
      },
      {
        status: 451,
        headers: {
          'Content-Type': 'application/problem+json',
          'Cache-Control': 'no-store',
        },
      },
    );
  }
  if ('missing' in found) {
    error(404);
  }
  const extension = file.slice(file.lastIndexOf('.') + 1);
  return new Response(found.object.body, {
    headers: {
      'Content-Type': types[extension] ?? 'application/octet-stream',
      'Cache-Control': 'public, max-age=31536000, immutable',
      ETag: found.object.httpEtag,
      'Access-Control-Allow-Origin': '*',
      ...releaseHeader(found.release),
    },
  });
};
