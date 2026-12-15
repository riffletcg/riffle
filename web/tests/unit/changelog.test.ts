import {readFileSync} from 'node:fs';
import {describe, expect, it} from 'vitest';
import {site} from '#lib/site.ts';
import {readChangelog, runs} from '../../src/routes/changelog/changelog.ts';

const written = `# Changelog

All notable changes. Format: [Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

### Added

- A page at \`/status\`.
- A change written
  over two lines.

### Removed

## [0.1.0] - 2026-12-10

### Fixed

- One fix.
`;

describe('the changelog page', () => {
  it('reads each version’s changes by kind, and leaves out the introduction', () => {
    expect(readChangelog(written)).toEqual([
      {
        name: 'Unreleased',
        date: undefined,
        kinds: [
          {
            kind: 'Added',
            entries: [
              [
                {text: 'A page at ', code: false},
                {text: '/status', code: true},
                {text: '.', code: false},
              ],
              [{text: 'A change written over two lines.', code: false}],
            ],
          },
        ],
      },
      {
        name: '0.1.0',
        date: '2026-12-10',
        kinds: [{kind: 'Fixed', entries: [runs('One fix.')]}],
      },
    ]);
  });

  it.each(['CHANGELOG.md', '../service/CHANGELOG.md'])(
    'reads %s, the website’s and the API’s',
    file => {
      const versions = readChangelog(readFileSync(file, 'utf8'));
      expect(versions[0].name).toBe('Unreleased');
      expect(
        versions.flatMap(version => version.kinds.map(kind => kind.kind)),
      ).toContain('Added');
    },
  );

  it('names the site’s version as its newest release, with a date', () => {
    const [, released] = readChangelog(readFileSync('CHANGELOG.md', 'utf8'));
    expect(released.name).toBe(site.version);
    expect(released.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  it('gives the notice the service gives before it retires part of the API', () => {
    const service = readFileSync(
      '../service/crates/kernel/src/deprecation.rs',
      'utf8',
    );
    const [, months] = /pub const NOTICE_MONTHS: u8 = (\d+);/.exec(service)!;
    expect(site.apiNotice).toBe(Number(months));
  });
});
