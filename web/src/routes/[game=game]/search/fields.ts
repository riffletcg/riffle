/**
 * The fields each game's searches can name, as the core's query contract
 * publishes them. A test in the core holds the published list equal to the
 * parser's own, so the site lists exactly what the parser reads.
 */
import published from '../../../../../core/contracts/query/fields.json';

/** One field of the search language: the names it is written by, the column it reads, and how it compares. */
export interface Field {
  names: string[];
  column: string;
  kind:
    | 'text'
    | 'keyword'
    | 'number'
    | 'ordered'
    | 'colors'
    | 'legality'
    | 'price'
    | 'date'
    | 'flag';
  /** An ordered field's values, lowest first, each with its spellings; a colours field's letters, each with its name; a legality field's statuses; a flag field's word. */
  values?: Array<string | string[]>;
  /** For a colours field: whether `:` means "no others than these". */
  within?: boolean;
  /** For a price field: its currency. */
  currency?: string;
}

/** Every field a game's searches can name, its own first. */
export function fieldsOf(game: string): Field[] {
  return (published as Record<string, Field[]>)[game] ?? [];
}

/** The currencies a game's prices can be searched and shown in, in the order the core lists them: US dollars first. */
export function currenciesOf(game: string): string[] {
  return fieldsOf(game).flatMap(field =>
    field.kind === 'price' && field.currency ? [field.currency] : [],
  );
}
