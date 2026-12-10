/**
 * The made-up behaviours release, laid out as the release step publishes the
 * engine's: a manifest naming the catalog release it was built from, and one
 * document for each item, the engine's own for Magic and made-up ones for
 * Flesh and Blood.
 */
import {createHash} from 'node:crypto';
import {readdirSync, readFileSync} from 'node:fs';
import {nameOf, type Card} from './catalog.ts';
import {json, list, manifest, type Fields, type Files} from './dataset.ts';

const engineBehaviours = new URL(
  '../../../engine/behaviours/mtg/',
  import.meta.url,
);

/** The version of the behaviour language the engine's own behaviours are written in. */
const languageVersion: string = JSON.parse(
  readFileSync(new URL('manifest.json', engineBehaviours), 'utf8'),
).language_version;

/** The item whose behaviour the made-up release says executes but is not tested. */
export const untested = 'llanowar-elves';

/**
 * The engine's behaviours for the made-up catalog's Magic cards, each keyed
 * by the item of the same name, as the engine's release script keys them.
 * One is marked as not yet tested, so a list holding it is below the status
 * an experiment asks for.
 */
function behaviourDocuments(all: Card[]) {
  const items = new Map(
    all
      .filter(card => card.game === 'mtg')
      .map(card => [nameOf(card.row), card.row.id]),
  );
  return readdirSync(engineBehaviours)
    .filter(file => file.endsWith('.json') && file !== 'manifest.json')
    .map(file =>
      JSON.parse(readFileSync(new URL(file, engineBehaviours), 'utf8')),
    )
    .filter(document => items.has(document.behaviour.name))
    .map(document => {
      const item_id = items.get(document.behaviour.name)!;
      return {
        ...document,
        item_id,
        status: item_id === untested ? 'executes' : document.status,
      };
    });
}

/** What a made-up Flesh and Blood behaviour of each type adds to its type line. */
const fabNumbers: Record<string, Fields> = {
  hero: {life: 20, intellect: 4},
  action: {cost: '{1}', power: 4, defense: 3},
  'defense reaction': {cost: '{0}', defense: 3},
};

/**
 * Made-up behaviours for the made-up catalog's Flesh and Blood cards, which
 * the engine's own do not name: each written from its row's type line and
 * pitch, with numbers made up for its type.
 */
function fabBehaviourDocuments(all: Card[]) {
  return all
    .filter(card => card.game === 'fab')
    .map(({row}) => {
      const f = row.fields;
      const [line, after = ''] = String(f.type).split(' — ');
      const classes = list(f.classes) as string[];
      const type = line
        .toLowerCase()
        .split(' ')
        .filter(word => !classes.includes(word))
        .join(' ');
      const subtypes = after
        .toLowerCase()
        .split(' ')
        .map(word => word.replace(/[()]/g, ''))
        .filter(Boolean);
      const weapon =
        type === 'weapon'
          ? {
              power: subtypes.includes('2h') ? 4 : 2,
              abilities: [
                {
                  kind: 'activated',
                  cost: {mana: '{2}'},
                  effects: [{attack: {}}],
                  sorcery: true,
                  once_per_turn: true,
                },
              ],
            }
          : {};
      return {
        language_version: languageVersion,
        item_id: row.id,
        source: 'hand-written',
        status: 'tested',
        behaviour: {
          name: f.name,
          supertypes: classes,
          types: [type],
          ...(subtypes.length ? {subtypes} : {}),
          ...fabNumbers[type],
          ...weapon,
          ...(f.pitch === undefined ? {} : {pitch: f.pitch}),
        },
      };
    });
}

/**
 * Returns the behaviours release's files, as the release step writes them,
 * built from a catalog release, which is named by its version and its
 * manifest's bytes. One release holds every game's behaviours, and its
 * coverage names each game with the share of its items at each status.
 */
export function behavioursFiles(
  version: string,
  all: Card[],
  catalog: {version: string; manifest: Uint8Array},
): Files {
  const documents = {
    mtg: behaviourDocuments(all),
    fab: fabBehaviourDocuments(all),
  };
  const share = (game: keyof typeof documents, status: string) =>
    documents[game].filter(document => document.status === status).length /
    documents[game].length;
  const files: Files = new Map();
  files.set(
    'manifest.json',
    json({
      ...manifest('behaviours', version),
      build_id: '20261202T000000Z-0000000',
      built_from: [
        {
          dataset: 'catalog',
          version: catalog.version,
          manifest_sha256: createHash('sha256')
            .update(catalog.manifest)
            .digest('hex'),
        },
      ],
      coverage: {
        feeds: [],
        excluded: [],
        behaviours: Object.fromEntries(
          (['mtg', 'fab'] as const).map(game => [
            game,
            {
              items_parsed: 1,
              items_executes: 1 - share(game, 'written'),
              items_tested: share(game, 'tested'),
            },
          ]),
        ),
      },
    }),
  );
  for (const document of [...documents.mtg, ...documents.fab]) {
    files.set(`behaviours/${document.item_id}.json`, json(document));
  }
  return files;
}
