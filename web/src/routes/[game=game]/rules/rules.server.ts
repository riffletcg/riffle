import {error, type RequestEvent} from '@sveltejs/kit';
import {loadCore} from '#lib/server/core.ts';
import {byNumber} from '#lib/order.ts';
import {named, served} from '#lib/server/pages.ts';
import {readTable, type Release} from '#lib/server/release.ts';
import {
  search,
  type Found,
  type Hit,
  type Rules,
  type Titled,
} from './rules.ts';

/** The catalog's tables the rules are read from. */
const tables = [
  'documents',
  'document_sections',
  'glossary_terms',
  'rules_editions',
  'rules_questions',
] as const;

type Table = (typeof tables)[number];

// A CSV file writes a missing value as nothing.
const given = (value: string | undefined) => value || undefined;

/** Shapes a game's rules from the release's tables, each document's newest version first. */
export function rulesOf(
  game: string,
  read: Record<Table, Array<Record<string, string>>>,
): Rules {
  const ours = (table: Table) =>
    read[table].filter(row => row.game_id === game);
  const versions = ours('documents')
    .map(row => ({
      id: row.document_id,
      kind: row.kind,
      title: row.title,
      version: row.version,
      edition: given(row.edition_id),
      published: row.published_at,
      effective: given(row.effective_from),
      url: row.url,
      released: row.text_released === 'true',
    }))
    .sort((a, b) => b.published.localeCompare(a.published));
  // A document is one title of one kind; each version of it is a document of its own.
  const titled = new Map<string, Titled>();
  for (const document of versions) {
    const key = `${document.kind} ${document.title}`;
    const known = titled.get(key);
    if (known) {
      known.earlier.push(document);
    } else {
      titled.set(key, {current: document, earlier: []});
    }
  }
  const released = new Set(
    versions.filter(each => each.released).map(each => each.id),
  );
  // Text is shown only where the release says it may be.
  const shown = (row: Record<string, string>) =>
    released.has(row.document_id) ? given(row.text) : undefined;
  // A section comes where its document puts it; a release from before
  // positions were kept orders sections by their numbers.
  const sections = ours('document_sections')
    .sort(
      (a, b) =>
        Number(a.position) - Number(b.position) ||
        byNumber(a.section, b.section),
    )
    .map(row => ({
      document: row.document_id,
      section: row.section,
      heading: row.heading,
      text: shown(row),
      spoken: given(row.spoken_text),
    }))
    // A section with neither a heading nor text has nothing to show.
    .filter(section => section.heading || section.text);
  const glossary = ours('glossary_terms').map(row => ({
    document: row.document_id,
    term: row.term,
    section: given(row.section),
    text: shown(row),
  }));
  const editions = ours('rules_editions')
    .map(row => ({
      id: row.edition_id,
      kind: row.kind,
      name: row.name,
      from: row.valid_from,
      to: given(row.valid_to),
      basis: row.valid_from_basis,
    }))
    .sort((a, b) => b.from.localeCompare(a.from));
  const questions = ours('rules_questions')
    .map(row => ({
      id: row.question_id,
      question: row.question,
      answer: row.answer,
      source: row.source_kind,
      reference: row.source_ref,
      from: row.valid_from,
      to: given(row.valid_to),
    }))
    .sort((a, b) => b.from.localeCompare(a.from));
  return {
    documents: [...titled.values()],
    sections,
    glossary,
    editions,
    questions,
  };
}

/**
 * Reads a game's rules from the served catalog release, and marks the answer
 * with that release. A release without the tables holds no rules.
 */
export async function readRules(
  event: Pick<RequestEvent, 'setHeaders'>,
  game: string,
): Promise<{rules: Rules; release: string}> {
  const read = await Promise.all(
    tables.map(table => readTable('catalog', table)),
  );
  const release: Release | undefined = read[0]?.release;
  if (!release) {
    error(503);
  }
  served(event, release);
  const rows = Object.fromEntries(
    tables.map((table, at) => [table, read[at]?.rows ?? []]),
  ) as Record<Table, Array<Record<string, string>>>;
  return {rules: rulesOf(game, rows), release: named(release)};
}

/** The sections of each document's newest version, each with the document's title. */
export function currentHits({documents, sections}: Rules): Hit[] {
  const titles = new Map(
    documents.map(({current}) => [current.id, current.title]),
  );
  return sections.flatMap(section => {
    const title = titles.get(section.document);
    return title === undefined ? [] : [{...section, title}];
  });
}

/**
 * Searches entries on the server for the `q` an address names, as the device
 * searches them, so a reader without scripts can search too.
 */
export async function searched<T>(
  url: URL,
  entries: T[],
  parts: (entry: T) => string[],
  limit?: number,
): Promise<{q: string; found?: Found<T>}> {
  const q = url.searchParams.get('q')?.trim() ?? '';
  if (!q) {
    return {q};
  }
  const core = await loadCore();
  return {
    q,
    found: await search(
      async (asked, texts) => core.search_text(asked, texts),
      entries,
      parts,
      q,
      limit,
    ),
  };
}
