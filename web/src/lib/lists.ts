/**
 * The list editor's own work, around the core's: a common edit made to the
 * text in one action, a list's curve, and what changed between two versions.
 * Reading the text, matching it, and checking it against a format are the
 * core's.
 */
import type {Entry, ListText, Row} from 'riffle-core';

/** The kinds of list a person keeps. */
export const kinds = ['deck', 'army', 'cube'] as const;
export type Kind = (typeof kinds)[number];

/** Changes the count on one line of the text, removing the line at zero. */
export function recount(text: string, entry: Entry, by: number): string {
  const lines = text.split('\n');
  const at = entry.line - 1;
  const count = entry.count + by;
  lines[at] = count > 0 ? lines[at].replace(/^(\s*)\d+/, `$1${count}`) : '';
  return lines.filter((line, index) => index !== at || line !== '').join('\n');
}

/** Counts a list's cards by a numeric field of their items, such as mana value. */
export function curve(
  entries: Array<{entry: Entry; item_id?: string}>,
  items: Map<string, Row>,
  field: string,
): Array<{value: number; count: number}> {
  const counts = new Map<number, number>();
  for (const {entry, item_id} of entries) {
    const value = item_id ? items.get(item_id)?.fields[field] : undefined;
    if (typeof value === 'number') {
      counts.set(value, (counts.get(value) ?? 0) + entry.count);
    }
  }
  return [...counts]
    .sort((a, b) => a[0] - b[0])
    .map(([value, count]) => ({value, count}));
}

/** What changed from one version of a list to another, by name and section. */
export function compare(
  before: ListText,
  after: ListText,
): Array<{section: string; name: string; before: number; after: number}> {
  const counted = (list: ListText) => {
    const counts = new Map<string, number>();
    for (const entry of list.entries) {
      const key = `${entry.section}\t${entry.name}`;
      counts.set(key, (counts.get(key) ?? 0) + entry.count);
    }
    return counts;
  };
  const a = counted(before);
  const b = counted(after);
  return [...new Set([...a.keys(), ...b.keys()])]
    .filter(key => a.get(key) !== b.get(key))
    .sort()
    .map(key => {
      const [section, name] = key.split('\t');
      return {section, name, before: a.get(key) ?? 0, after: b.get(key) ?? 0};
    });
}
