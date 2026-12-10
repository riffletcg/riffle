import {expect, test} from 'vitest';

import {
  type Feed,
  address,
  allowed,
  compact,
  folder,
  heartbeat,
  retryAt,
  slot,
  stamp,
} from '../src/plan.ts';

const NOON = new Date('2026-12-02T12:00:00Z');
const HOUR = 3_600_000;

function feed(more: Partial<Feed> = {}): Feed {
  return {
    source: 'cardkingdom',
    feed: 'pricelist',
    url: 'https://api.example.com/pricelist',
    accept: 'application/json',
    hosts: ['api.example.com'],
    checked: '2026-12-01T23:00:00Z',
    not_before: null,
    due_by: '2026-12-02T11:00:00Z',
    every_seconds: 12 * 3600,
    via: null,
    ...more,
  };
}

function after(hours: number): Date {
  return new Date(NOON.getTime() + hours * HOUR);
}

test('a feed the collector has not missed yet has no slot', () => {
  expect(slot(feed({due_by: '2026-12-02T12:00:01Z'}), NOON)).toBeNull();
});

test('a missed feed is in the slot that began when it was missed, then in the ones after it', () => {
  expect(slot(feed(), NOON)).toEqual(new Date('2026-12-02T11:00:00Z'));
  expect(slot(feed(), after(10.9))).toEqual(new Date('2026-12-02T11:00:00Z'));
  expect(slot(feed(), after(11))).toEqual(new Date('2026-12-02T23:00:00Z'));
  expect(slot(feed(), after(40))).toEqual(new Date('2026-12-03T23:00:00Z'));
});

test('a feed its source asked to be left alone has no slot until then', () => {
  const waits = feed({not_before: '2026-12-02T13:00:00Z'});
  expect(slot(waits, NOON)).toBeNull();
  expect(slot(waits, after(1))).toEqual(new Date('2026-12-02T11:00:00Z'));
});

test('a feed with no span between its slots is never asked', () => {
  expect(slot(feed({every_seconds: 0}), NOON)).toBeNull();
});

test('a feed whose times cannot be read has no slot, so it cannot stop the others', () => {
  expect(slot(feed({due_by: 'not a time'}), NOON)).toBeNull();
  expect(slot(feed({not_before: 'not a time'}), NOON)).toBeNull();
});

test('a time is written as the collector writes it, and compactly in a key', () => {
  expect(stamp(NOON)).toBe('2026-12-02T12:00:00Z');
  expect(stamp(new Date(NOON.getTime() + 250))).toBe(
    '2026-12-02T12:00:00.250Z',
  );
  expect(compact(new Date(NOON.getTime() + 250))).toBe('20261202T120000Z');
});

test('a key escapes everything in a name that a path could misread', () => {
  expect(folder('captures', 'scryfall', 'bulk/default_cards', NOON)).toBe(
    'captures/scryfall/bulk%2Fdefault_cards/20261202T120000Z/',
  );
  expect(folder('misses', 'a', "it's (a) *!", NOON)).toBe(
    'misses/a/it%27s%20%28a%29%20%2A%21/20261202T120000Z/',
  );
});

test('only an https address on a host the source names may be asked', () => {
  const hosts = ['api.example.com'];
  expect(allowed('https://api.example.com/a?b=1', hosts)).toBe(true);
  expect(allowed('http://api.example.com/a', hosts)).toBe(false);
  expect(allowed('https://example.com/a', hosts)).toBe(false);
  expect(allowed('https://api.example.com.evil.test/a', hosts)).toBe(false);
  expect(allowed('not an address', hosts)).toBe(false);
});

test('an address is found in the first entry that matches, under the first key it has', () => {
  const via = {
    feed: 'bulk-data',
    url: 'https://api.example.com/bulk-data',
    accept: 'application/json',
    list: 'data',
    where: {type: 'default_cards'},
    keys: ['jsonl_download_uri', 'download_uri'],
  };
  const listed = {
    data: [
      null,
      {type: 'oracle_cards', download_uri: 'https://data.example.com/o'},
      {type: 'default_cards', download_uri: 'https://data.example.com/d'},
    ],
  };
  expect(address(via, listed)).toBe('https://data.example.com/d');
  listed.data.push({
    type: 'default_cards',
    download_uri: 'https://data.example.com/later',
  });
  expect(address(via, listed)).toBe('https://data.example.com/d');
  expect(address(via, {data: [{type: 'default_cards', download_uri: 7}]})).toBe(
    null,
  );
  expect(address(via, {data: 'not a list'})).toBeNull();
  expect(address(via, null)).toBeNull();
});

test('a failed feed waits twice as long after each try, and never more than half its slot', () => {
  const minutes = (tries: number, more: Partial<Feed> = {}) =>
    (retryAt(NOON, tries, feed(more), null).getTime() - NOON.getTime()) /
    60_000;
  expect([1, 2, 3, 4].map(tries => minutes(tries))).toEqual([5, 10, 20, 40]);
  expect(minutes(12)).toBe(360);
  expect(minutes(3, {every_seconds: 1200})).toBe(10);
});

test('a source that says when to come back is not asked sooner', () => {
  expect(retryAt(NOON, 1, feed(), '1800')).toEqual(after(0.5));
  expect(retryAt(NOON, 1, feed(), 'Wed, 02 Dec 2026 14:00:00 GMT')).toEqual(
    after(2),
  );
  expect(retryAt(NOON, 1, feed(), '60')).toEqual(after(5 / 60));
  expect(retryAt(NOON, 1, feed(), 'soon')).toEqual(after(5 / 60));
});

test('a heartbeat of a version this code does not know is refused', () => {
  const held = {version: 1, written: stamp(NOON), user_agent: 'r', feeds: []};
  expect(heartbeat(JSON.stringify(held))).toEqual(held);
  expect(() => heartbeat(JSON.stringify({...held, version: 2}))).toThrow(
    'not one of version 1',
  );
});
