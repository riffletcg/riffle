import {version} from '../../package.json';

/** Facts about the site that more than one module needs. */
export const site = {
  /** Where the site is served. */
  origin: 'https://riffle.gg',
  /** Where the service answers. */
  api: 'https://api.riffle.gg',
  /**
   * The least notice, in months, the API gives before a part of it is
   * retired: the service's `NOTICE_MONTHS`, which a unit test holds this to.
   */
  apiNotice: 12,
  /** The version of the site, which is also its release tag. */
  version,
  tag: `web/v${version}`,
} as const;

const repository = 'https://github.com/riffletcg/riffle';

/**
 * Where people write to Riffle. `support` is for the people who use it:
 * privacy requests, complaints, accessibility barriers, account help, and
 * conduct reports. `legal` is for rights holders, authorities, and legal
 * requests. Every page names them from here, as the `support` and `legal`
 * links and the `supportAddress` and `legalAddress` values.
 */
export const mailboxes = {
  support: 'support@riffle.gg',
  legal: 'legal@riffle.gg',
} as const;

/**
 * Every address outside Riffle that the site's own words link to.
 *
 * No page loads anything from them. The build test fails when a built file
 * names any other outside address. The data pages also link to the addresses
 * a release's manifest names, for its sources and its licence, as it names
 * them.
 */
export const links = {
  repository,
  licenceText: `${repository}/blob/main/LICENSE`,
  /** Where anyone reports a bug or a mistake in the data, in public. */
  issues: `${repository}/issues`,
  /** Where a security weakness is reported in private, as SECURITY.md says. */
  security: `${repository}/security/advisories/new`,
  support: `mailto:${mailboxes.support}`,
  legal: `mailto:${mailboxes.legal}`,
  fanContentPolicy: 'https://company.wizards.com/en/legal/fancontentpolicy',
  wcag: 'https://www.w3.org/TR/WCAG22/',
  scryfall: 'https://scryfall.com/',
  mtgjson: 'https://mtgjson.com/',
  tcgcsv: 'https://tcgcsv.com/',
  cardmarket: 'https://www.cardmarket.com/',
  goatbots: 'https://www.goatbots.com/',
  // The changelog page names the formats it is written in.
  keepAChangelog: 'https://keepachangelog.com/',
  semanticVersioning: 'https://semver.org/',
} as const;
