import {describe, expect, it, vi} from 'vitest';
import {readCsv} from '#lib/csv.ts';
import {
  currentHits,
  rulesOf,
} from '../../src/routes/[game=game]/rules/rules.server.ts';
import {
  questionParts,
  search,
  sectionParts,
  type SearchText,
} from '../../src/routes/[game=game]/rules/rules.ts';
import {rulesFiles} from '../fixtures/rules.ts';
import {core} from './core.ts';

vi.mock('cloudflare:workers', () => ({env: {}}));

const files = rulesFiles();
const table = (name: string) =>
  readCsv(new TextDecoder().decode(files.get(`${name}.csv`)));
const read = {
  documents: table('documents'),
  document_sections: table('document_sections'),
  glossary_terms: table('glossary_terms'),
  rules_editions: table('rules_editions'),
  rules_questions: table('rules_questions'),
};
const searchText: SearchText = async (q, texts) => core.search_text(q, texts);
const mtg = rulesOf('mtg', read);

/** The sections of the newest documents a search finds, by their numbers. */
async function found(q: string) {
  const answer = await search(searchText, currentHits(mtg), sectionParts, q);
  return answer.entries.map(hit => hit.section);
}

describe('a game’s rules', () => {
  it('are each document’s versions, the newest first', () => {
    expect(
      mtg.documents.map(({current, earlier}) => [
        current.id,
        earlier.map(version => version.id),
      ]),
    ).toEqual([
      ['mtg-cr-2026-11', ['mtg-cr-2026-08']],
      ['mtg-tournament-2026', []],
    ]);
    expect(rulesOf('fab', read).documents).toHaveLength(1);
  });

  it('keep each document’s sections in its own numbering', () => {
    const numbers = mtg.sections
      .filter(section => section.document === 'mtg-cr-2026-11')
      .map(section => section.section);
    expect(numbers).toEqual(['1', '2', '10']);
  });

  it('keep each document’s sections where it puts them, and show none that is empty', () => {
    const reordered = rulesOf('mtg', {
      ...read,
      document_sections: read.document_sections.map(row =>
        row.section === '10' ? {...row, position: '0'} : row,
      ),
    });
    const numbers = reordered.sections
      .filter(section => section.document === 'mtg-cr-2026-11')
      .map(section => section.section);
    expect(numbers).toEqual(['10', '1', '2']);
  });

  it('have the terms each glossary defines, with the section that defines each', () => {
    expect(
      mtg.glossary.filter(term => term.document === 'mtg-cr-2026-11'),
    ).toEqual([
      expect.objectContaining({term: 'Glimmerstep', section: '10'}),
      expect.objectContaining({term: 'Teapot', section: '1'}),
      expect.objectContaining({term: 'Saucer', section: undefined}),
    ]);
  });

  it('hold no text of a document whose text the release may not hold', () => {
    const late = mtg.sections.find(section => section.section === '3.1');
    expect(late).toMatchObject({heading: 'Late arrivals', text: undefined});
  });

  it('are searched in the newest version of each document', async () => {
    expect(await found('teapot')).toEqual(['1']);
    expect(await found('Not a permanent')).toEqual([]);
  });

  it('are searched by every word, folded as the core folds names', async () => {
    expect(await found('GLIMMERSTÉP library')).toEqual(['10']);
    expect(await found('glimmerstep graveyard')).toEqual([]);
    expect(await found('late arrivals')).toEqual(['3.1']);
    expect(await found('10')).toEqual(['10']);
  });

  it('list no more than they are asked to, and count them all', async () => {
    const answer = await search(
      searchText,
      currentHits(mtg),
      sectionParts,
      'made-up',
      1,
    );
    expect(answer).toMatchObject({total: 3, entries: [{section: '1'}]});
  });

  it('have questions, searched by their answers too', async () => {
    const answer = await search(
      searchText,
      mtg.questions,
      questionParts,
      'top of the library',
    );
    expect(answer.entries.map(question => question.id)).toEqual(['mtg-q-2']);
  });
});
