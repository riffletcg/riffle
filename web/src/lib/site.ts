import {version} from '../../package.json';

/** Facts about the site that more than one module needs. */
export const site = {
  /** Where the site is served. */
  origin: 'https://riffletcg.gg',
  /** The version of the site, which is also its release tag. */
  version,
  tag: `web/v${version}`,
} as const;

const repository = 'https://github.com/riffletcg/riffle';

/**
 * Every address outside Riffle that a page links to.
 *
 * A page may only ever link to these: no page loads anything from them. The
 * build test fails when a built file names any other outside address.
 */
export const links = {
  repository,
  licenceText: `${repository}/blob/main/LICENSE`,
  /** How a reader, a rights holder, or anyone else reaches Riffle. */
  contact: `${repository}/issues`,
  fanContentPolicy: 'https://company.wizards.com/en/legal/fancontentpolicy',
  wcag: 'https://www.w3.org/TR/WCAG22/',
  scryfall: 'https://scryfall.com/',
  mtgjson: 'https://mtgjson.com/',
  tcgcsv: 'https://tcgcsv.com/',
  cardmarket: 'https://www.cardmarket.com/',
  goatbots: 'https://www.goatbots.com/',
} as const;
