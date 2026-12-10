/**
 * A game's rules as the catalog release publishes them: its documents, each
 * version dated, their sections by the document's own numbering, the
 * editions of the rules, and the rules questions.
 *
 * A search runs alike on the server, for a reader without scripts, and on
 * the device, over the sections the server lists for it. The shared core
 * finds and ranks the entries: those with a part that is the search come
 * first, then those with a part that starts with it, then those holding every
 * word of it, the earliest part counting most, and entries that rank alike
 * keep their order.
 */
import type {TextEntry, TextFound} from 'riffle-core';

/** One version of one of a game's documents. */
export interface RulesDocument {
  id: string;
  kind: string;
  title: string;
  version: string;
  edition?: string;
  published: string;
  effective?: string;
  url: string;
  /** Whether the release holds the document's text, or its headings alone. */
  released: boolean;
}

export interface Section {
  document: string;
  section: string;
  heading: string;
  text?: string;
  /** The text as a screen reader should say it, where it differs. */
  spoken?: string;
}

/** A term a document's glossary defines. */
export interface Term {
  document: string;
  term: string;
  /** The section that defines the term, where one is known. */
  section?: string;
  /** What the term means, where the release may hold the document's text. */
  text?: string;
}

export interface Edition {
  id: string;
  kind: string;
  name: string;
  from: string;
  to?: string;
  basis: string;
}

export interface Question {
  id: string;
  question: string;
  answer: string;
  source: string;
  reference: string;
  from: string;
  to?: string;
}

/** A document and the versions of it before. */
export interface Titled {
  current: RulesDocument;
  earlier: RulesDocument[];
}

/** A game's rules, read from the release's tables. */
export interface Rules {
  documents: Titled[];
  sections: Section[];
  glossary: Term[];
  editions: Edition[];
  questions: Question[];
}

/** Asks the core which entries a search finds, wherever the core runs. */
export type SearchText = (
  search: string,
  entries: TextEntry[],
) => Promise<TextFound>;

/** What a search reads in a section, the part weighed most first: its number, its heading, and its text. */
export const sectionParts = (section: Section) => [
  section.section,
  section.heading,
  section.text ?? '',
];

/** What a search reads in a question: the question, then its answer. */
export const questionParts = (question: Question) => [
  question.question,
  question.answer,
];

/** What a search found: the first of the entries that match, and how many match. */
export interface Found<T> {
  q: string;
  entries: T[];
  total: number;
}

/** Finds the entries a search matches, in the core's order, the first `limit` of them. */
export async function search<T>(
  searchText: SearchText,
  entries: T[],
  parts: (entry: T) => string[],
  q: string,
  limit = entries.length,
): Promise<Found<T>> {
  const {positions} = await searchText(
    q,
    entries.map(entry => ({parts: parts(entry)})),
  );
  return {
    q,
    entries: positions.slice(0, limit).map(at => entries[at]),
    total: positions.length,
  };
}

/** The most sections a search across documents lists. */
export const listedAtMost = 50;

/** A section with the title of the document it is in, as a search across documents finds it. */
export interface Hit extends Section {
  title: string;
}

/** The id of a section's place on its document's page. */
export const anchor = (section: string) =>
  `section-${section.replaceAll(/\s/g, '-')}`;

/** A day as the release writes it, such as `2026-12-02`, for a message to write. */
export const day = (date: string) => new Date(`${date}T00:00:00Z`);
