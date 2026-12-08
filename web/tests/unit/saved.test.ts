import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {refusal, serviceAnswering, type Answer} from './browser.ts';

// Keys and the local database are both the page's one core worker's, here a
// fake, so a page with workers never loads the core itself.
vi.mock('riffle-core', () => {
  throw new Error('the core is loaded only in the worker');
});

/** What the fake worker's core answers each sync call with, as a test sets it. */
let local: Record<string, (...args: unknown[]) => unknown>;
/** Each call the worker was sent, by name. */
let called: string[];

/** A dedicated worker that answers each call with the fake core's result. */
class FakeWorker {
  onmessage?: (event: {data: unknown}) => void;
  onerror?: () => void;
  postMessage({id, name, args}: {id: number; name: string; args: unknown[]}) {
    called.push(name);
    void Promise.resolve().then(() =>
      this.onmessage?.({data: {id, result: local[name](...args)}}),
    );
  }
}

const progress = (state = 'idle', more: object = {}) => ({
  state,
  applied: 0,
  queued: 0,
  notices: 0,
  ...more,
});

const account = {user_id: 'u', space_id: 'p', has_keys: true};

// What the service answers a tab that unlocks: its keys, its space's keys, and its consents.
const unlocking = (given: Answer): Answer[] => [
  {json: {key_id: 'k', wrapped_by_recovery: 'w'}},
  {json: [{key_id: 's', wrapped_by_master: 'm'}]},
  given,
];

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal('Worker', FakeWorker);
  vi.stubGlobal('navigator', {});
  called = [];
  local = {
    unlock_by_recovery: () => ({opened: 'master'}),
    unwrap_space_key: () => ({opened: 'space key'}),
    sync_keep_in_browser: () => progress(),
    sync_begin: () => progress(),
    sync_status: () => progress(),
    sync_rows: () => ({rows: []}),
    sync_outgoing: () => ({changes: []}),
    sync_checkpoint: () => progress(),
    sync_verify: () => ({matches: true}),
    sync_sign_out: () => progress(),
  };
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Loads the module afresh, unlocked with the recovery words, with the service's later answers after unlocking's. */
async function unlocked(...answers: Answer[]) {
  return unlockedWith({json: []}, ...answers);
}

/** As unlocked, with the account's consents as the service answers them. */
async function unlockedWith(given: Answer, ...answers: Answer[]) {
  const saved = await import('#lib/saved.ts');
  const sent = serviceAnswering(...unlocking(given), ...answers);
  expect(await saved.unlock(account, 'recovery', 'words')).toBeUndefined();
  return {saved, sent};
}

const pulled = {json: {kind: 'changes', number: 0, changes: []}};
const digests = {json: {entities: []}};

describe('unlocking', () => {
  it('opens the keys in the worker, and the database once the tab may', async () => {
    await unlocked();
    expect(called).toEqual([
      'unlock_by_recovery',
      'unwrap_space_key',
      'sync_keep_in_browser',
      'sync_begin',
    ]);
  });
});

describe('syncing', () => {
  it('reads no database in a tab that is still locked', async () => {
    const saved = await import('#lib/saved.ts');
    expect(await saved.sync()).toMatchObject({
      state: 'idle',
      queued: 0,
      reached: false,
    });
    expect(called).not.toContain('sync_status');
  });

  it('sends what waits, takes what the service holds, and compares digests', async () => {
    let sent = false;
    local.sync_outgoing = () => ({changes: sent ? [] : [{row_id: 'r'}]});
    local.sync_settle = () => {
      sent = true;
      return progress();
    };
    const {saved, sent: requests} = await unlocked(
      {json: {answers: [{row_id: 'r'}]}},
      pulled,
      digests,
    );
    expect(await saved.sync()).toEqual({
      state: 'idle',
      queued: 0,
      notices: 0,
      reached: true,
      kept: true,
    });
    expect(requests.slice(3).map(request => request.url)).toEqual([
      'https://riffle.gg/v1/sync/p/changes',
      'https://riffle.gg/v1/sync/p/changes?after=0',
      'https://riffle.gg/v1/sync/p/digests',
    ]);
  });

  it('empties the device when the account was erased while it sent changes', async () => {
    local.sync_outgoing = () => ({changes: [{row_id: 'r'}]});
    local.sync_settle = () => progress('erased');
    local.sync_status = () => progress('erased');
    const {saved} = await unlocked({json: {answers: []}});
    expect(await saved.sync()).toMatchObject({state: 'erased', reached: true});
    expect(called).toContain('sync_sign_out');
    expect(saved.isUnlocked(account)).toBe(false);
  });

  it('empties the device when the account was erased since it last synced', async () => {
    local.sync_checkpoint = () => progress('erased');
    local.sync_status = () => progress('erased');
    const {saved} = await unlocked(pulled);
    expect(await saved.sync()).toMatchObject({state: 'erased'});
    expect(called).toContain('sync_sign_out');
  });

  it('takes a snapshot when its base is too old for the changes since', async () => {
    let snapshot = false;
    local.sync_checkpoint = () => {
      const state = snapshot ? 'idle' : 'download';
      snapshot = true;
      return progress(state);
    };
    const {saved, sent} = await unlocked(pulled, pulled, digests);
    expect(await saved.sync()).toMatchObject({reached: true});
    expect(sent.slice(3).map(request => new URL(request.url).search)).toEqual([
      '?after=0',
      '?after=0&snapshot=1',
      '',
    ]);
  });

  it('hands the person its queue as a file when the device and the service disagree', async () => {
    local.sync_verify = () => ({matches: false, unsent: 'queue.json'});
    const {saved} = await unlocked(pulled, digests, pulled);
    expect(await saved.sync()).toMatchObject({unsent: 'queue.json'});
  });

  it('sends as they are only the sets the owner made readable, from the next sync on', async () => {
    const readable: unknown[] = [];
    local.sync_outgoing = (_database, keyring) => {
      readable.push((keyring as {readable: string[]}).readable);
      return {changes: []};
    };
    const {saved} = await unlockedWith(
      {
        json: [
          {purpose: 'server_readable:lists', revoked_at: null},
          {purpose: 'server_readable:folders', revoked_at: 'then'},
          {purpose: 'share_with_riffle:lists', revoked_at: null},
        ],
      },
      pulled,
      digests,
      pulled,
      digests,
    );
    await saved.sync();
    saved.keepReadable(['lists', 'list_versions']);
    await saved.sync();
    expect(readable).toEqual([['lists'], ['lists', 'list_versions']]);
  });

  it('counts what waits by the things the person did, as the core counts them', async () => {
    local.sync_outgoing = () => ({changes: [{row_id: 'r'}]});
    local.sync_status = () => progress('send', {queued: 12, things_waiting: 6});
    const {saved} = await unlocked({status: 502});
    expect(await saved.sync()).toMatchObject({queued: 6, reached: false});
  });

  it('runs one sync at a time, and one more for everyone who asked meanwhile', async () => {
    const {saved, sent} = await unlocked(
      pulled,
      digests,
      refusal(401, 'request.sign_in_required'),
    );
    const [first, second, third] = [saved.sync(), saved.sync(), saved.sync()];
    expect(await first).toMatchObject({reached: true});
    expect(await first).not.toHaveProperty('refused');
    const later = await second;
    expect(later).toMatchObject({refused: {code: 'request.sign_in_required'}});
    expect(await third).toBe(later);
    // The session ended, and a later sync says so again.
    expect(await saved.sync()).toBe(later);
    expect(sent.slice(3).map(request => request.url)).toEqual([
      'https://riffle.gg/v1/sync/p/changes?after=0',
      'https://riffle.gg/v1/sync/p/digests',
      'https://riffle.gg/v1/sync/p/changes?after=0',
    ]);
  });

  it('keeps its queue when the service cannot be reached', async () => {
    local.sync_outgoing = () => ({changes: [{row_id: 'r'}]});
    local.sync_status = () => progress('send', {queued: 1, things_waiting: 1});
    const {saved} = await unlocked({status: 502});
    expect(await saved.sync()).toMatchObject({queued: 1, reached: false});
    expect(called).not.toContain('sync_sign_out');
  });
});

describe('applying changes', () => {
  it('applies many as one transaction', async () => {
    const operations: unknown[] = [];
    local.sync_apply_all = (_database, given) => {
      operations.push(given);
      return {row_ids: ['a', 'b']};
    };
    const {saved} = await unlocked();
    expect(
      await saved.applyAll([
        {entity: 'holdings', operation: 'create', fields: {count: 1}},
        {
          entity: 'holdings',
          operation: 'set_fields',
          fields: {count: 2},
          row_id: 'r',
        },
      ]),
    ).toBeUndefined();
    expect(operations).toEqual([
      [
        {entity: 'holdings', operation: 'create', fields: '{"count":1}'},
        {
          entity: 'holdings',
          operation: 'set_fields',
          fields: '{"count":2}',
          row_id: 'r',
        },
      ],
    ]);
  });

  it('says why when one of them cannot be applied', async () => {
    local.sync_apply_all = () => ({
      failed_at: 1,
      problems: [{code: 'sync.row_malformed', params: {}}],
    });
    const {saved} = await unlocked();
    expect(await saved.applyAll([])).toEqual({
      code: 'sync.row_malformed',
      params: {},
    });
  });
});

describe('a new device’s code', () => {
  it('is eight digits from the public key, the same on both devices', async () => {
    const {deviceCode} = await import('#lib/saved.ts');
    const code = await deviceCode('a public key');
    expect(code).toMatch(/^\d{4} \d{4}$/);
    expect(await deviceCode('a public key')).toBe(code);
    expect(await deviceCode('another key')).not.toBe(code);
  });
});
