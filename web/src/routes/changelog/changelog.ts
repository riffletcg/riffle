/**
 * Reads a changelog kept as Keep a Changelog writes one: a heading for each
 * version, newest first, a heading for each kind of change under it, and a
 * list item for each change. What comes before the first version is the
 * file's own introduction, and is left out.
 */

/** A run of an entry's text: plain words, or code, which the file writes between backticks. */
export interface Run {
  text: string;
  code: boolean;
}

/** One version's changes, by kind, such as Added or Fixed. */
export interface Version {
  /** The version, or `Unreleased`. */
  name: string;
  /** The day it was released, as `YYYY-MM-DD`, where the file gives one. */
  date?: string;
  kinds: Array<{kind: string; entries: Run[][]}>;
}

const versionHeading = /^## \[([^\]]+)\](?: - (\d{4}-\d{2}-\d{2}))?/;
const kindHeading = /^### (.+)/;
const item = /^- (.*)/;

/** Splits an entry's text into its plain and code runs. */
export const runs = (text: string): Run[] =>
  text
    .split('`')
    .map((part, at) => ({text: part, code: at % 2 === 1}))
    .filter(run => run.text);

/** Reads a changelog's versions, in the file's order. */
export function readChangelog(markdown: string): Version[] {
  const versions: Version[] = [];
  // An entry's text, as lines, until the next entry or heading closes it.
  let open: string[] | undefined;
  const close = () => {
    if (open) {
      versions
        .at(-1)!
        .kinds.at(-1)!
        .entries.push(runs(open.join(' ')));
      open = undefined;
    }
  };
  for (const line of markdown.split('\n')) {
    const version = versionHeading.exec(line);
    const kind = kindHeading.exec(line);
    const entry = item.exec(line);
    if (version) {
      close();
      versions.push({name: version[1], date: version[2], kinds: []});
    } else if (kind && versions.length) {
      close();
      versions.at(-1)!.kinds.push({kind: kind[1].trim(), entries: []});
    } else if (entry && versions.at(-1)?.kinds.length) {
      close();
      open = [entry[1].trim()];
    } else if (open && line.trim()) {
      open.push(line.trim());
    } else {
      close();
    }
  }
  close();
  return versions.map(each => ({
    ...each,
    kinds: each.kinds.filter(kind => kind.entries.length),
  }));
}
