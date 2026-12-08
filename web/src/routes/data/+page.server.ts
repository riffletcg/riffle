import {readIndex} from '#lib/server/release.ts';

/**
 * Lists the datasets the bucket's index makes current, each at its newest
 * version, with when it was published and how large it is.
 */
export async function load() {
  const index = await readIndex().catch(() => undefined);
  return {
    releases: Object.entries(index?.current ?? {})
      .flatMap(([dataset, {latest}]) => {
        const entry = index?.datasets[dataset]?.find(
          each => each.version === latest,
        );
        return entry
          ? [
              {
                dataset,
                version: entry.version,
                created: new Date(entry.created),
                bytes: entry.bytes,
              },
            ]
          : [];
      })
      .sort((a, b) => a.dataset.localeCompare(b.dataset)),
  };
}
