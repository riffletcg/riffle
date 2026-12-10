/**
 * A made-up bucket of published datasets, for the tests.
 *
 * Each dataset is made in a file of its own beside this one, and laid out as
 * the release step lays one out: a manifest, Parquet tables, a CSV beside each
 * flat table, and one JSON file of every table's rows for each item, set,
 * event, and list. The values are written for the tests and are not a record
 * of any game.
 */
import {behavioursFiles} from './behaviours.ts';
import {catalogFiles, cards} from './catalog.ts';
import {day, json} from './dataset.ts';
import {marketFiles} from './market.ts';
import {metagameFiles} from './metagame.ts';
import {recognitionFiles} from './recognition.ts';
import {rulesFiles} from './rules.ts';
import {searchFiles} from './search.ts';

/** The versions the bucket holds. */
export const versions = {
  catalog: '0.20261202.0',
  withdrawn: '0.20261130.0',
  market: '0.20261202.0',
  search: '0.20261202.0',
  metagame: '0.20261202.0',
  recognition: '0.20261202.0',
  behaviours: '0.20261202.0',
};

/** Returns every object of the bucket, by its key. */
export function bucketObjects(): Map<string, Uint8Array> {
  const all = cards();
  const catalog = new Map([
    ...catalogFiles(versions.catalog, all),
    ...rulesFiles(),
  ]);
  const datasets = {
    catalog,
    market: marketFiles(versions.market, all),
    search: searchFiles(versions.search, all),
    metagame: metagameFiles(versions.metagame, all),
    recognition: recognitionFiles(versions.recognition),
    // The engine's behaviours, published by the release step for this catalog release.
    behaviours: behavioursFiles(versions.behaviours, all, {
      version: versions.catalog,
      manifest: catalog.get('manifest.json')!,
    }),
  };
  const published = Object.keys(datasets) as Array<keyof typeof datasets>;
  const objects = new Map<string, Uint8Array>();
  for (const dataset of published) {
    for (const [path, body] of datasets[dataset]) {
      objects.set(`latest/${dataset}/${versions[dataset]}/${path}`, body);
    }
  }

  const entry = (dataset: string, version: string) => ({
    version,
    channel: 'latest',
    created: day,
    bytes: 0,
    manifest_url: `latest/${dataset}/${version}/manifest.json`,
    manifest_sha256: '0'.repeat(64),
  });
  objects.set(
    'index.json',
    json({
      index_version: '1.0.0',
      updated: day,
      serial: 7,
      expires: '2099-01-01T00:00:00Z',
      current: Object.fromEntries(
        published.map(dataset => [dataset, {latest: versions[dataset]}]),
      ),
      datasets: {
        ...Object.fromEntries(
          published.map(dataset => [
            dataset,
            [entry(dataset, versions[dataset])],
          ]),
        ),
        // The catalog also lists a release that was withdrawn for this one.
        catalog: [
          entry('catalog', versions.catalog),
          {
            ...entry('catalog', versions.withdrawn),
            withdrawn: '2026-12-01T00:00:00Z',
            reason: 'Written for the tests.',
            successor: versions.catalog,
          },
        ],
      },
    }),
  );
  return objects;
}
