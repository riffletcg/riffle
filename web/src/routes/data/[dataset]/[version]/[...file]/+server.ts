import type {StoredRange} from 'cloudflare:workers';
import {problemResponse} from '#lib/problems.ts';
import {releaseFile, releaseHeader} from '#lib/server/release.ts';
import type {RequestHandler} from './$types';

const types: Record<string, string> = {
  json: 'application/json',
  csv: 'text/csv; charset=utf-8',
  md: 'text/markdown; charset=utf-8',
  cff: 'text/plain; charset=utf-8',
  parquet: 'application/vnd.apache.parquet',
};

// Any site may read the published files, and a script on it may read the
// headers a reader of parts needs.
const shared = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Expose-Headers':
    'Accept-Ranges, Content-Range, ETag, X-Riffle-Release',
};

/** Writes the part of an object that was read as a `Content-Range`. */
function contentRange({offset, length, suffix}: StoredRange, size: number) {
  const first = suffix === undefined ? (offset ?? 0) : size - suffix;
  const last = Math.min(first + (suffix ?? length ?? size), size) - 1;
  return `bytes ${first}-${last}/${size}`;
}

/**
 * Serves one file of one version of a published dataset from the site's own
 * address: an item's or a set's JSON, a table for search on the device, or the
 * release's manifest. A version never changes, so a file may be kept for a
 * year, and a reader may ask for any part of it, as a Parquet reader does. A
 * withdrawn version answers 451 and names the version that replaces it; a
 * file that is not there answers 404. Both are problem documents.
 */
export const GET: RequestHandler = async ({params, request}) => {
  const {dataset, version, file} = params;
  const found = await releaseFile(dataset, version, file, request.headers);
  if ('withdrawn' in found) {
    const {reason, successor} = found.withdrawn;
    return problemResponse(
      451,
      {code: 'release.withdrawn', params: {reason, successor}},
      'The release was withdrawn.',
      shared,
    );
  }
  if ('missing' in found) {
    return problemResponse(
      404,
      {code: 'request.not_found', params: {}},
      'The release has no such file.',
      shared,
    );
  }
  if ('unsatisfiable' in found) {
    return problemResponse(
      416,
      {code: 'request.range_unsatisfiable', params: {}},
      'The file has no such part.',
      {...shared, 'Content-Range': `bytes */${found.unsatisfiable.size}`},
    );
  }
  const {object, release} = found;
  const extension = file.slice(file.lastIndexOf('.') + 1);
  const headers = new Headers({
    'Content-Type': types[extension] ?? 'application/octet-stream',
    'Cache-Control': 'public, max-age=31536000, immutable',
    'Accept-Ranges': 'bytes',
    ETag: object.httpEtag,
    ...shared,
    ...releaseHeader(release),
  });
  if (!('body' in object)) {
    return new Response(null, {status: 304, headers});
  }
  if (object.range && request.headers.has('range')) {
    headers.set('Content-Range', contentRange(object.range, object.size));
    return new Response(object.body, {status: 206, headers});
  }
  return new Response(object.body, {headers});
};
