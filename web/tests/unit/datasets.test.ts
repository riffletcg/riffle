import {describe, expect, it, vi} from 'vitest';
import {
  jsonLd,
  schemaOrg,
  sourcesOf,
  type Attribution,
  type Published,
} from '#lib/server/datasets.ts';

vi.mock('cloudflare:workers', () => ({env: {}}));

const attribution = (
  source: string,
  text = `From ${source}.`,
): Attribution => ({
  source,
  text,
  url: `https://${source}.example/`,
  columns: [],
  used_under: `${source}'s terms`,
});

const publishedWith = (dataset: string, ...attributions: Attribution[]) =>
  ({
    release: {dataset, version: '0.20261202.0', folder: ''},
    entry: {} as Published['entry'],
    manifest: {dataset, version: '0.20261202.0', created: '', attributions},
  }) satisfies Published;

// A Croissant document as `riffle release stage` writes one (`descriptors.croissant`).
const croissant = {
  '@context': {
    '@vocab': 'https://schema.org/',
    cr: 'http://mlcommons.org/croissant/',
  },
  '@type': 'sc:Dataset',
  conformsTo: 'http://mlcommons.org/croissant/1.0',
  name: 'catalog',
  description: 'Every card. </script><script>alert(1)</script>',
  license: 'https://creativecommons.org/licenses/by/4.0/',
  url: 'https://data.riffle.gg/latest/catalog/0.20261202.0/',
  version: '0.20261202.0',
  datePublished: '2026-12-02T00:00:00Z',
  creator: [{'@type': 'sc:Person', name: 'Brandon M. Keltz'}],
  keywords: ['trading card games'],
  citeAs: 'Riffle catalog, version 0.20261202.0',
  distribution: [
    {
      '@type': 'cr:FileObject',
      '@id': 'tables/items.parquet',
      name: 'tables/items.parquet',
      contentUrl: 'tables/items.parquet',
      contentSize: '1024 B',
      encodingFormat: 'application/x-parquet',
      sha256: 'a'.repeat(64),
    },
  ],
  recordSet: [{'@type': 'cr:RecordSet', '@id': 'items', field: []}],
};

describe('the data pages', () => {
  it('list each source once, with every dataset that carries it', () => {
    const sources = sourcesOf([
      publishedWith('catalog', attribution('scryfall'), attribution('mtgjson')),
      publishedWith('market', attribution('tcgcsv'), attribution('scryfall')),
    ]);
    expect(sources.map(each => [each.source, each.datasets])).toEqual([
      ['mtgjson', ['catalog']],
      ['scryfall', ['catalog', 'market']],
      ['tcgcsv', ['market']],
    ]);
    expect(sources[1]).toMatchObject({
      text: 'From scryfall.',
      usedUnder: "scryfall's terms",
      url: 'https://scryfall.example/',
      notices: [],
    });
  });

  it('embed the schema.org core of a Croissant document, and nothing of Croissant’s own', () => {
    const core = schemaOrg(
      croissant,
      'https://riffle.gg/data/catalog/0.20261202.0/',
    );
    expect(core).toEqual({
      '@context': 'https://schema.org',
      '@type': 'Dataset',
      name: 'catalog',
      description: croissant.description,
      license: croissant.license,
      url: croissant.url,
      version: '0.20261202.0',
      datePublished: '2026-12-02T00:00:00Z',
      keywords: ['trading card games'],
      creator: [{'@type': 'Person', name: 'Brandon M. Keltz'}],
      distribution: [
        {
          '@type': 'DataDownload',
          name: 'tables/items.parquet',
          contentUrl:
            'https://riffle.gg/data/catalog/0.20261202.0/tables/items.parquet',
          contentSize: '1024 B',
          encodingFormat: 'application/x-parquet',
          sha256: 'a'.repeat(64),
        },
      ],
    });
  });

  it('write JSON-LD that no text in it can close early, and that parses back', () => {
    const written = jsonLd(schemaOrg(croissant, 'https://riffle.gg/'));
    const body = written
      .replace('<script type="application/ld+json">', '')
      .replace(/<\/script>$/, '');
    expect(body).not.toContain('<');
    expect(JSON.parse(body)).toMatchObject({
      '@type': 'Dataset',
      description: croissant.description,
    });
  });
});
