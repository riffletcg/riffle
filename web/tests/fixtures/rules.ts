/**
 * Made-up rules for the catalog release: documents, their sections, their
 * glossaries' terms, editions of the rules, and rules questions, laid out as
 * the release step lays out a flat table, a CSV file each. The editions table holds the unit game's
 * editions too (`units.ts`). Every word is written for the tests; none is any
 * game's rules text.
 */
import {writeCsv} from '../../src/lib/csv.ts';
import {text, type Files} from './dataset.ts';
import {unitEditions} from './units.ts';

const updated = '2026-12-02T00:00:00Z';

export const documents = [
  {
    document_id: 'mtg-cr-2026-11',
    game_id: 'mtg',
    kind: 'comprehensive_rules',
    title: 'Comprehensive Rules',
    version: '2026-11-14',
    edition_id: 'mtg-core-2026-11',
    published_at: '2026-11-07',
    effective_from: '2026-11-14',
    url: 'https://rules.example/mtg/comprehensive-2026-11.txt',
    capture_sha256: 'a'.repeat(64),
    text_released: 'true',
    source: 'fixture',
    updated_at: updated,
  },
  {
    document_id: 'mtg-cr-2026-08',
    game_id: 'mtg',
    kind: 'comprehensive_rules',
    title: 'Comprehensive Rules',
    version: '2026-08-01',
    edition_id: '',
    published_at: '2026-07-25',
    effective_from: '2026-08-01',
    url: 'https://rules.example/mtg/comprehensive-2026-08.txt',
    capture_sha256: 'b'.repeat(64),
    text_released: 'true',
    source: 'fixture',
    updated_at: updated,
  },
  {
    document_id: 'mtg-tournament-2026',
    game_id: 'mtg',
    kind: 'tournament_rules',
    title: 'Tournament Rules',
    version: '2026-09-20',
    edition_id: '',
    published_at: '2026-09-20',
    effective_from: '',
    url: 'https://rules.example/mtg/tournament-2026.pdf',
    capture_sha256: 'c'.repeat(64),
    text_released: 'false',
    source: 'fixture',
    updated_at: updated,
  },
  {
    document_id: 'fab-cr-2026',
    game_id: 'fab',
    kind: 'comprehensive_rules',
    title: 'Comprehensive Rules',
    version: '2.4',
    edition_id: '',
    published_at: '2026-10-01',
    effective_from: '2026-10-10',
    url: 'https://rules.example/fab/comprehensive-2.4.pdf',
    capture_sha256: 'd'.repeat(64),
    text_released: 'true',
    source: 'fixture',
    updated_at: updated,
  },
];

const section = (
  document_id: string,
  game_id: string,
  number: string,
  position: number,
  heading: string,
  words = '',
  spoken = '',
) => ({
  document_id,
  section: number,
  game_id,
  heading,
  text: words,
  spoken_text: spoken,
  position: String(position),
  updated_at: updated,
});

export const sections = [
  section(
    'mtg-cr-2026-11',
    'mtg',
    '1',
    1,
    'Teapots',
    'A made-up rule for the tests: a teapot on the table is a permanent with no colour.',
  ),
  section(
    'mtg-cr-2026-11',
    'mtg',
    '10',
    4,
    'Glimmerstep',
    'A made-up keyword for the tests: a card with glimmerstep may be cast from the top of its owner’s library.',
  ),
  section(
    'mtg-cr-2026-11',
    'mtg',
    '2',
    2,
    'Biscuits',
    'A made-up rule for the tests: pay {T} to draw a biscuit.',
    'A made-up rule for the tests: pay tap to draw a biscuit.',
  ),
  section(
    'mtg-cr-2026-08',
    'mtg',
    '1',
    1,
    'Teapots',
    'The older made-up rule for the tests: a teapot is not a permanent.',
  ),
  // A section with neither a heading nor text, which is not shown.
  section('mtg-cr-2026-11', 'mtg', '2.1', 3, ''),
  // The release holds no text of a document whose text it may not hold.
  section('mtg-tournament-2026', 'mtg', '3.1', 1, 'Late arrivals'),
  section(
    'fab-cr-2026',
    'fab',
    '1.0.1',
    1,
    'Kettles',
    'A made-up rule for the tests: a kettle is boiled at the start of the action phase.',
  ),
];

const term = (
  document_id: string,
  game_id: string,
  name: string,
  number: string,
  words: string,
) => ({
  document_id,
  term: name,
  game_id,
  section: number,
  text: words,
  updated_at: updated,
});

/** The terms each document's glossary defines, with the section that defines each. */
export const glossary = [
  term(
    'mtg-cr-2026-11',
    'mtg',
    'Glimmerstep',
    '10',
    'A made-up keyword: its card may be cast from the top of its owner’s library.',
  ),
  term(
    'mtg-cr-2026-11',
    'mtg',
    'Teapot',
    '1',
    'A made-up permanent with no colour. See rule 1.',
  ),
  // A term whose defining section was not found.
  term(
    'mtg-cr-2026-11',
    'mtg',
    'Saucer',
    '',
    'A made-up place a teapot is set down on.',
  ),
  term(
    'mtg-cr-2026-08',
    'mtg',
    'Teapot',
    '1',
    'The older made-up definition, which is no longer shown.',
  ),
  term(
    'fab-cr-2026',
    'fab',
    'Kettle',
    '1.0.1',
    'A made-up object boiled at the start of the action phase.',
  ),
];

export const editions = [
  {
    edition_id: 'mtg-core-2026-11',
    game_id: 'mtg',
    kind: 'core_rules',
    name: 'Made-up rules update, November 2026',
    valid_from: '2026-11-14',
    valid_to: '',
    valid_from_basis: 'announced',
    document_id: 'mtg-cr-2026-11',
    recorded_at: updated,
    updated_at: updated,
  },
];

export const questions = [
  {
    question_id: 'mtg-q-1',
    game_id: 'mtg',
    question: 'Can a teapot be sacrificed?',
    answer: 'In these made-up rules, yes: it is a permanent.',
    source_kind: 'rules_document',
    source_ref: 'mtg-cr-2026-11 1',
    edition_id: 'mtg-core-2026-11',
    valid_from: '2026-11-14',
    valid_to: '',
    updated_at: updated,
  },
  {
    question_id: 'mtg-q-2',
    game_id: 'mtg',
    question: 'Does glimmerstep work from the graveyard?',
    answer: 'No, made-up glimmerstep reads only the top of the library.',
    source_kind: 'ruling',
    source_ref: 'made-up ruling 7',
    edition_id: '',
    valid_from: '2026-08-01',
    valid_to: '2026-11-13',
    updated_at: updated,
  },
];

const csv = (rows: Array<Record<string, string>>) =>
  text(writeCsv(Object.keys(rows[0]), rows));

/** The rules tables of the catalog release, each a CSV file. */
export function rulesFiles(): Files {
  return new Map([
    ['documents.csv', csv(documents)],
    ['document_sections.csv', csv(sections)],
    ['glossary_terms.csv', csv(glossary)],
    ['rules_editions.csv', csv([...editions, ...unitEditions])],
    ['rules_questions.csv', csv(questions)],
  ]);
}
