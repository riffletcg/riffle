import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  pageQuery,
  reportHref,
  targetOf,
} from '../../src/routes/report/moderated.ts';
import {GET as unread} from '../../src/routes/notifications/unread/+server.ts';
import {requestFrom, serviceAnswering} from './browser.ts';

vi.mock('$app/paths', () => ({resolve: (path: string) => path}));
vi.mock('cloudflare:workers', () => ({env: {}}));

afterEach(() => {
  vi.unstubAllGlobals();
});

const id = '0193a7b2-4c5d-7e8f-9a0b-1c2d3e4f5a6b';

describe('what a report names', () => {
  it('is a kind the service moderates and an id', () => {
    const query = (fields: Record<string, string>) =>
      targetOf(new URLSearchParams(fields));
    expect(query({kind: 'lists.list', id})).toEqual({kind: 'lists.list', id});
    expect(query({kind: 'lists.everything', id})).toBeUndefined();
    expect(query({kind: 'lists.list', id: 'list-1'})).toBeUndefined();
    expect(query({})).toBeUndefined();
  });

  it('is carried by the Report link, with the author to block when known', () => {
    expect(reportHref({kind: 'social.comment', id})).toBe(
      `/report?kind=social.comment&id=${id}`,
    );
    expect(reportHref({kind: 'social.comment', id}, id)).toBe(
      `/report?kind=social.comment&id=${id}&author=${id}`,
    );
  });
});

describe('a page of a list the service gives', () => {
  it('is asked for by its token, with the route’s other fields', () => {
    expect(pageQuery(null)).toBe('');
    expect(pageQuery('abc')).toBe('?page_token=abc');
    expect(pageQuery('abc', {page_size: '50'})).toBe(
      '?page_size=50&page_token=abc',
    );
  });
});

describe('the count of unread notifications', () => {
  const signedIn = '__Host-riffle_session=rfs_a';
  const notices = (read: boolean[]) =>
    read.map((done, at) => ({
      delivery_id: at,
      kind: 'trading.offered',
      payload: {},
      created_at: '2026-12-07T00:00:00Z',
      read_at: done ? '2026-12-07T01:00:00Z' : null,
    }));

  async function count(cookie?: string) {
    const {event} = requestFrom('/notifications/unread', {cookie});
    return (await unread(event)).json();
  }

  it('asks the service nothing for a signed-out browser', async () => {
    const sent = serviceAnswering();
    expect(await count()).toEqual({signedIn: false});
    expect(sent).toEqual([]);
  });

  it('counts the newest hundred notices that are unread', async () => {
    const sent = serviceAnswering({
      json: {items: notices([false, true, false])},
    });
    expect(await count(signedIn)).toEqual({
      signedIn: true,
      unread: 2,
      more: false,
    });
    expect(new URL(sent[0].url).search).toBe('?page_size=100');
  });

  it('says there are more when all hundred are unread and more follow', async () => {
    serviceAnswering({
      json: {
        items: notices(Array(100).fill(false)),
        next_page_token: 'next',
      },
    });
    expect(await count(signedIn)).toEqual({
      signedIn: true,
      unread: 100,
      more: true,
    });
  });

  it('shows no count when the service refuses', async () => {
    serviceAnswering({status: 401});
    expect(await count(signedIn)).toEqual({signedIn: false});
  });
});
