import {readIndex} from '#lib/server/release.ts';

/** Lists the datasets the bucket's index makes current, each at its newest version. */
export async function load() {
  const index = await readIndex().catch(() => undefined);
  return {
    releases: Object.entries(index?.current ?? {})
      .flatMap(([dataset, channels]) =>
        channels.latest ? [{dataset, version: channels.latest}] : [],
      )
      .sort((a, b) => a.dataset.localeCompare(b.dataset)),
  };
}
