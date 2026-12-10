import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  ownedOf,
  resolvedOf,
  sectionsOf,
  type SharedVersion,
} from '#lib/components/social/lists.ts';
import {namedIn, person} from '#lib/people.ts';
import {
  blockedBy,
  follows,
  namesOf,
  query,
  readLists,
} from '#lib/server/people.ts';
import {refusal, requestFrom, serviceAnswering} from './browser.ts';

vi.mock('cloudflare:workers', () => ({env: {}}));
vi.mock('$app/state', () => import('./page.ts'));

afterEach(() => {
  vi.unstubAllGlobals();
});

const ann = '0193a7b2-4c5d-7e8f-9a0b-1c2d3e4f5a6b';
const bob = '0193a7b2-4c5d-7e8f-9a0b-1c2d3e4f5a6c';
const names = {[ann]: {user_id: ann, handle: 'ann', display_name: 'Ann'}};

describe('a person, as a page names them', () => {
  it('is the reader as you, in or out of a sentence', () => {
    expect(person(ann, ann, names)).toBe('people.you');
    expect(person(ann, ann, names, 'inside')).toBe('people.youInside');
  });

  it('is named by their profile when the reader may see it, and by their id when not', () => {
    expect(person(ann, bob, names)).toBe(
      'people.named {"name":"Ann","handle":"ann"}',
    );
    expect(person(bob, ann, names)).toBe('people.member {"id":"0193a7b2"}');
    expect(person(null, ann, names)).toBe('people.nobody');
  });

  it('is named from the title a search found their profile by', () => {
    expect(namedIn('ann.k Ann of the Isles')).toEqual({
      handle: 'ann.k',
      display_name: 'Ann of the Isles',
    });
  });
});

const version: SharedVersion = {
  version_id: 'v1',
  text: '4 Lightning Bolt\n2 Sol Ring\n\nSideboard:\n3 Lightning Bolt\nMaybeboard:\n1 Shock',
  entries: [
    {
      line: 1,
      count: 4,
      name: 'Lightning Bolt',
      section: 'main',
      item_id: 'bolt',
    },
    {line: 2, count: 2, name: 'Sol Ring', section: 'main', item_id: 'ring'},
    {
      line: 5,
      count: 3,
      name: 'Lightning Bolt',
      section: 'sideboard',
      item_id: 'bolt',
    },
    {line: 7, count: 1, name: 'Shock', section: 'maybeboard', item_id: null},
  ],
};

describe('a shared list’s version', () => {
  it('is shown by section in the order the list gives them', () => {
    expect(
      sectionsOf(version).map(({section, entries}) => [
        section,
        entries.map(entry => entry.line),
      ]),
    ).toEqual([
      ['main', [1, 2]],
      ['sideboard', [5]],
      ['maybeboard', [7]],
    ]);
    expect(sectionsOf(null)).toEqual([]);
  });

  it('is read as the core’s entries, each with the line it came from', () => {
    const [bolt, , , shock] = resolvedOf(version);
    expect(bolt).toEqual({
      entry: {
        line: 1,
        count: 4,
        name: 'Lightning Bolt',
        section: 'main',
        input: '4 Lightning Bolt',
      },
      item_id: 'bolt',
    });
    expect(shock.item_id).toBeUndefined();
  });

  it('counts the played copies a collection holds, each copy once', () => {
    const owned = new Map([
      ['bolt', 5],
      ['ring', 2],
    ]);
    expect(ownedOf(version, owned)).toEqual({owned: 7, total: 9});
    expect(ownedOf(version, new Map())).toEqual({owned: 0, total: 9});
  });
});

describe('what the service is asked about people', () => {
  it('is a query of only the fields that are set', () => {
    expect(query({q: 'burn', page_token: null, game: ''})).toBe('?q=burn');
    expect(query({})).toBe('');
  });

  it('names people a hundred at a time, and no one when refused', async () => {
    const ids = Array.from(
      {length: 101},
      (_v, at) => `0193a7b2-4c5d-7e8f-9a0b-${String(at).padStart(12, '0')}`,
    );
    const sent = serviceAnswering(
      {json: [names[ann]]},
      refusal(401, 'request.sign_in_required'),
    );
    const {event} = requestFrom('/lists/public');
    expect(await namesOf(event, [...ids, null, ids[0]])).toEqual(names);
    expect(
      sent.map(
        request =>
          new URL(request.url).searchParams.get('ids')!.split(',').length,
      ),
    ).toEqual([100, 1]);
  });

  it('reads every page of whom the reader blocked', async () => {
    const sent = serviceAnswering(
      {json: {items: [ann], next_page_token: 'two'}},
      {json: {items: [bob]}},
    );
    const {event} = requestFrom('/lists/public');
    expect(await blockedBy(event)).toEqual(new Set([ann, bob]));
    expect(new URL(sent[1].url).searchParams.get('page_token')).toBe('two');
  });

  it('blocks no one for a reader signed out', async () => {
    serviceAnswering(refusal(401, 'request.sign_in_required'));
    const {event} = requestFrom('/lists/public');
    expect(await blockedBy(event)).toEqual(new Set());
  });

  it('stops reading whom the reader follows once the person is found', async () => {
    const sent = serviceAnswering(
      {json: {items: [{user_id: bob}], next_page_token: 'two'}},
      {json: {items: [{user_id: ann}], next_page_token: 'three'}},
    );
    const {event} = requestFrom('/people/ann');
    expect(await follows(event, ann)).toBe(true);
    expect(sent).toHaveLength(2);
  });

  it('reads lists, leaving out those refused and those of someone blocked', async () => {
    const list = {space_id: ann, list_id: 'burn', name: 'Burn'};
    const sent = serviceAnswering(
      {json: list},
      refusal(404, 'request.not_found'),
    );
    const {event} = requestFrom('/lists/public');
    const read = await readLists(
      event,
      [
        {space: ann, list: 'burn'},
        {space: ann, list: 'gone'},
        {space: bob, list: 'hidden'},
      ],
      new Set([bob]),
    );
    expect(read).toEqual([list]);
    expect(sent.map(request => new URL(request.url).pathname)).toEqual([
      `/v1/lists/spaces/${ann}/lists/burn`,
      `/v1/lists/spaces/${ann}/lists/gone`,
    ]);
  });
});
