/**
 * What a signed-in browser saves: its keys, its local database, and sync.
 *
 * Every change is applied to the local database first, through the core, and
 * queued; sync sends the queue when the service can be reached and takes what
 * other devices saved. Private rows leave the browser only as ciphertext made
 * here: the service never sees them in the clear.
 *
 * Every call to the core, for keys and for the local database alike, goes to
 * the page's one core worker, so the core is downloaded once; only where the
 * browser has no workers does it run on the page. The master key and the
 * space's keys are held in this module's memory only, and the worker sees
 * them only for the call they are sent with. They are gone when the tab is
 * closed or reloaded, and the person unlocks again: with the recovery words,
 * the passphrase, a passkey that derives a secret, or the approval of a device
 * already unlocked.
 *
 * The local database outlasts the tab where the browser lets it: the worker
 * keeps it in the browser's own storage, which the browser lends only to a
 * dedicated worker in a secure context. Anywhere else the database is in
 * memory, so a change still queued when the tab closes is lost, and the page
 * warns before that happens. The browser lets one worker at a time open the
 * database, so a second tab waits its turn. Once a tab is unlocked, the page
 * asks the browser to keep its storage, so the browser does not clear it to
 * make room.
 */
import type {
  Answer,
  EntityDigest,
  Gains,
  Keyring,
  Notice,
  Opened,
  Operation,
  Progress,
  Pulled,
  Record as Row,
} from 'riffle-core';
import {askCore, workers, type Core, type CoreFunction} from './core.ts';
import {passkeySecret} from './passkeys.ts';
import {failed, readProblem, type Problem} from './problems.ts';
import {readableSet} from './sharing.ts';
import {sha256} from './sha256.ts';
import {site} from './site.ts';

/** The account as a device needs it. */
export interface Account {
  user_id: string;
  space_id: string;
  has_keys: boolean;
}

interface StoredKeys {
  key_id: string;
  wrapped_by_recovery: string;
  recovery_wrapped_by_master: string;
  public_key: string;
  wrapped_by_passphrase?: string | null;
  kdf_params?: Parameters<Core['unlock_by_passphrase']>[3] | null;
  /** The master key as each passkey that derives a secret wraps it, by the passkey's id. */
  passkey_wraps?: Record<string, {key_id: string; wrapped_by_prf: string}>;
}

interface SpaceKey {
  key_id: string;
  wrapped_by_master: string;
  retired_at?: string | null;
}

/** The local database's name in the core's store. */
const database = 'riffle-space.db';

/** A new device's request for the master key, as the service holds it. */
export interface DeviceApproval {
  request_id: string;
  new_device_public_key: string;
  sealed_master_key?: string | null;
  state: string;
  created_at: string;
  expires_at: string;
}

let unlocked:
  | {account: Account; keyring: Keyring; master: string; keyId: string}
  | undefined;

/** Whether the local database outlasts the tab, once the core that keeps it has started. */
let local: Promise<boolean> | undefined;

// The lock a tab holds while its worker has the local database open.
const databaseLock = 'riffle-db';

let heardWaiting: (waiting: boolean) => void = () => {};

/** Calls back with whether this tab is waiting for another tab to let go of the local database. */
export function heedWaiting(heard: (waiting: boolean) => void) {
  heardWaiting = heard;
}

/** Says whether another tab of this browser holds the local database. */
async function heldElsewhere(): Promise<boolean> {
  const {held = []} = (await navigator.locks?.query()) ?? {};
  return held.some(lock => lock.name === databaseLock);
}

/**
 * Waits until no other tab holds the local database, then holds it for as
 * long as this page lives. Closing the page stops its worker and lets the
 * next tab in.
 */
async function takeTurn() {
  if (!navigator.locks) {
    return;
  }
  const busy = await heldElsewhere();
  heardWaiting(busy);
  await new Promise<void>(taken => {
    void navigator.locks.request(databaseLock, () => {
      taken();
      return new Promise(() => {});
    });
  });
  heardWaiting(false);
}

/**
 * Starts the core that keeps the local database, once: in the worker, once
 * this tab's turn has come, or on this page where the browser has no workers.
 * Before any other call, the core is asked to keep the database in the
 * browser's own storage, and answers whether it can; where it cannot, the
 * database stays in memory.
 */
function localCore(): Promise<boolean> {
  local ??= (async () => {
    if (workers) {
      await takeTurn();
    }
    const keeping = await askCore('sync_keep_in_browser');
    return !keeping.problems?.length;
  })();
  return local;
}

/** Calls one of the core's functions on the local database, once this tab may open it. */
async function ask<K extends CoreFunction>(
  name: K,
  ...args: Parameters<Core[K]>
) {
  await localCore();
  return askCore(name, ...args);
}

/** A request of the site's own, as a page's script makes it. */
async function call<T>(
  path: string,
  init: {method?: string; body?: unknown} = {},
): Promise<{data: T} | {problem: Problem}> {
  try {
    const response = await fetch(path, {
      method: init.method ?? 'GET',
      headers: {
        Accept: 'application/json, application/problem+json',
        ...(init.body === undefined
          ? {}
          : {'Content-Type': 'application/json'}),
      },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
    });
    if (!response.ok) {
      const problem = await readProblem(response);
      // The session has ended, so nothing of the person's stays behind it.
      if (problem.code === 'request.sign_in_required') {
        await forgetDevice();
      }
      return {problem};
    }
    return {
      data: response.status === 204 ? (undefined as T) : await response.json(),
    };
  } catch {
    return {problem: failed};
  }
}

/** The first problem a core result carried, as a problem the site can word. */
function coreProblem(result: {
  problems?: Array<{code: string; params?: object}>;
}) {
  const [problem] = result.problems ?? [];
  return problem && {code: problem.code, params: {...problem.params}};
}

/** Says whether this tab holds the keys. */
export function isUnlocked(account: Account): boolean {
  return unlocked?.account.user_id === account.user_id;
}

/** Sends the private sets the owner now makes readable as they are, from this tab's next sync on. */
export function keepReadable(sets: string[]) {
  if (unlocked) {
    unlocked.keyring.readable = sets;
  }
}

async function openSpace(account: Account, master: string, keyId: string) {
  const [answer, consents] = await Promise.all([
    call<SpaceKey[]>(`/v1/accounts/spaces/${account.space_id}/keys`),
    call<Array<{purpose: string; revoked_at: string | null}>>(
      '/v1/accounts/consents',
    ),
  ]);
  if ('problem' in answer) {
    return answer.problem;
  }
  if ('problem' in consents) {
    return consents.problem;
  }
  const keys = [];
  for (const key of answer.data) {
    const opened = await askCore(
      'unwrap_space_key',
      account.space_id,
      key.key_id,
      master,
      key.wrapped_by_master,
    );
    if (!opened.opened) {
      return coreProblem(opened) ?? failed;
    }
    keys.push({key_id: key.key_id, key: opened.opened});
  }
  const current = answer.data.find(key => !key.retired_at) ?? answer.data[0];
  if (!current) {
    return failed;
  }
  const begun = await ask('sync_begin', database, account.space_id);
  if (begun.problems?.length) {
    return coreProblem(begun);
  }
  // The private sets the owner made readable go to the service as they are; the rest are sealed.
  const readable = consents.data.flatMap(consent =>
    consent.revoked_at ? [] : (readableSet(consent.purpose) ?? []),
  );
  unlocked = {
    account,
    keyring: {current: current.key_id, keys, readable},
    master,
    keyId,
  };
  parted = undefined;
  // The browser may clear a site's storage to make room unless asked to keep it.
  void navigator.storage?.persist?.();
  return undefined;
}

/** Opens the space with the master key a way of unlocking gave, or says why it could not. */
async function openWith(
  account: Account,
  keyId: string,
  opened: Pick<Opened, 'opened'> & Parameters<typeof coreProblem>[0],
) {
  return opened.opened
    ? openSpace(account, opened.opened, keyId)
    : (coreProblem(opened) ?? failed);
}

/**
 * Makes the account's keys, the first time any device saves anything, and
 * returns the recovery words to show the person once.
 */
export async function makeKeys(
  account: Account,
): Promise<{words: string} | {problem: Problem}> {
  const made = await askCore('new_account', account.user_id);
  if (!made.keys || !made.master_key || !made.recovery_words) {
    return {problem: coreProblem(made) ?? failed};
  }
  const stored = await call('/v1/accounts/keys', {
    method: 'PUT',
    body: made.keys,
  });
  if ('problem' in stored) {
    return stored;
  }
  const space = await askCore(
    'new_space_key',
    account.space_id,
    made.master_key,
  );
  if (!space.key || !space.wrapped_by_master) {
    return {problem: coreProblem(space) ?? failed};
  }
  const added = await call(`/v1/accounts/spaces/${account.space_id}/keys`, {
    method: 'POST',
    body: {
      key_id: space.key.key_id,
      wrapped_by_master: space.wrapped_by_master,
    },
  });
  if ('problem' in added) {
    return added;
  }
  const opened = await openSpace(
    {...account, has_keys: true},
    made.master_key,
    made.keys.key_id,
  );
  return opened ? {problem: opened} : {words: made.recovery_words};
}

const readKeys = () => call<StoredKeys>('/v1/accounts/keys');

/** The ways this account's keys can be unlocked besides the recovery words. */
export interface Unlocks {
  /** The passkeys that derive a secret the master key is wrapped by, by id. */
  passkeys: string[];
  passphrase: boolean;
}

/** Reads which ways of unlocking the account has set up. */
export async function unlocks(): Promise<Unlocks | {problem: Problem}> {
  const answer = await readKeys();
  if ('problem' in answer) {
    return answer;
  }
  const keys = answer.data;
  return {
    passkeys: Object.keys(keys.passkey_wraps ?? {}),
    passphrase: Boolean(keys.wrapped_by_passphrase && keys.kdf_params),
  };
}

/** Unlocks this tab with the recovery words or the passphrase. */
export async function unlock(
  account: Account,
  how: 'recovery' | 'passphrase',
  secret: string,
): Promise<Problem | undefined> {
  const answer = await readKeys();
  if ('problem' in answer) {
    return answer.problem;
  }
  const keys = answer.data;
  const opened =
    how === 'recovery'
      ? await askCore(
          'unlock_by_recovery',
          account.user_id,
          keys.key_id,
          keys.wrapped_by_recovery,
          secret,
        )
      : keys.wrapped_by_passphrase && keys.kdf_params
        ? await askCore(
            'unlock_by_passphrase',
            account.user_id,
            keys.key_id,
            keys.wrapped_by_passphrase,
            keys.kdf_params,
            secret,
          )
        : {problems: [{code: 'site.no_passphrase', params: {}}]};
  return openWith(account, keys.key_id, opened);
}

/** Unlocks this tab with a passkey whose secret wraps the master key. */
export async function unlockByPasskey(
  account: Account,
): Promise<Problem | undefined> {
  const answer = await readKeys();
  if ('problem' in answer) {
    return answer.problem;
  }
  const wraps = answer.data.passkey_wraps ?? {};
  const given = await passkeySecret(Object.keys(wraps));
  if ('problem' in given) {
    return given.problem;
  }
  const wrap = wraps[given.credential];
  if (!wrap) {
    return {code: 'site.passkey_no_prf', params: {}};
  }
  const opened = await askCore(
    'unlock_by_prf',
    account.user_id,
    wrap.key_id,
    wrap.wrapped_by_prf,
    given.secret,
    given.credential,
  );
  return openWith(account, wrap.key_id, opened);
}

/**
 * The code a device shows for a request to be approved, so the person can
 * tell on the approving device that the request is the one in front of them.
 * It is eight digits from the SHA-256 of the new device's public key.
 */
export async function deviceCode(publicKey: string): Promise<string> {
  const digits = String(
    parseInt((await sha256(publicKey)).slice(0, 8), 16) % 100_000_000,
  ).padStart(8, '0');
  return `${digits.slice(0, 4)} ${digits.slice(4)}`;
}

// How often a device waiting for approval asks whether it has been answered.
const askEvery = 3000;

/** Waits a while, or until the wait is called off. */
const pause = (signal: AbortSignal) =>
  new Promise((resolve, reject) => {
    const timer = setTimeout(resolve, askEvery);
    signal.addEventListener(
      'abort',
      () => {
        clearTimeout(timer);
        reject(signal.reason);
      },
      {once: true},
    );
  });

/** A request this device made for a device already unlocked to send it the master key. */
export interface Asked {
  /** The code the approving device shows beside the request. */
  code: string;
  /** Waits for the answer, unlocks this tab when it is an approval, and says why not otherwise. */
  answer: (signal: AbortSignal) => Promise<Problem | undefined>;
}

/**
 * Asks for a device already unlocked to send this one the master key. The
 * key is sealed to a key pair made here, whose secret half never leaves
 * this tab.
 */
export async function askAnotherDevice(
  account: Account,
): Promise<Asked | {problem: Problem}> {
  const device = await askCore('new_device_keys');
  if (!device.public_key || !device.secret_key) {
    return {problem: coreProblem(device) ?? failed};
  }
  const keys = await readKeys();
  if ('problem' in keys) {
    return keys;
  }
  const asked = await call<DeviceApproval>('/v1/accounts/device-approvals', {
    method: 'POST',
    body: {new_device_public_key: device.public_key},
  });
  if ('problem' in asked) {
    return asked;
  }
  const {request_id} = asked.data;
  const secretKey = device.secret_key;
  return {
    code: await deviceCode(device.public_key),
    answer: async signal => {
      for (;;) {
        await pause(signal);
        const read = await call<DeviceApproval>(
          `/v1/accounts/device-approvals/${request_id}`,
        );
        if ('problem' in read) {
          return read.problem;
        }
        const {state, sealed_master_key} = read.data;
        if (state === 'approved' && sealed_master_key) {
          const opened = await askCore(
            'unlock_by_approval',
            account.user_id,
            request_id,
            sealed_master_key,
            secretKey,
          );
          return openWith(account, keys.data.key_id, opened);
        }
        if (state !== 'pending') {
          return {code: `site.approval_${state}`, params: {}};
        }
      }
    },
  };
}

/** The master key of an unlocked tab, or the problem that this tab is locked. */
function holding() {
  return unlocked ?? {problem: {code: 'site.locked', params: {}} as Problem};
}

/** Sends a new device the master key, sealed so only that device can open it. */
export async function approveDevice(
  request: DeviceApproval,
): Promise<Problem | undefined> {
  const held = holding();
  if ('problem' in held) {
    return held.problem;
  }
  const sealed = await askCore(
    'approve_device',
    held.account.user_id,
    request.request_id,
    held.master,
    request.new_device_public_key,
  );
  if (!sealed.sealed) {
    return coreProblem(sealed) ?? failed;
  }
  const sent = await call(
    `/v1/accounts/device-approvals/${request.request_id}/approve`,
    {method: 'POST', body: {sealed_master_key: sealed.sealed}},
  );
  return 'problem' in sent ? sent.problem : undefined;
}

/** Lets a passkey the person chooses unlock the master key on a new device from now on. */
export async function unlockWithPasskeyToo(
  credentials: string[],
): Promise<Problem | undefined> {
  const held = holding();
  if ('problem' in held) {
    return held.problem;
  }
  const given = await passkeySecret(credentials);
  if ('problem' in given) {
    return given.problem;
  }
  const wrapped = await askCore(
    'wrap_by_prf',
    held.account.user_id,
    held.keyId,
    held.master,
    given.secret,
    given.credential,
  );
  if (!wrapped.sealed) {
    return coreProblem(wrapped) ?? failed;
  }
  const stored = await call(
    `/v1/accounts/keys/passkeys/${encodeURIComponent(given.credential)}`,
    {
      method: 'PUT',
      body: {key_id: held.keyId, wrapped_by_prf: wrapped.sealed},
    },
  );
  return 'problem' in stored ? stored.problem : undefined;
}

/** Sets the passphrase that unlocks the master key, or replaces the one set before. */
export async function setPassphrase(
  passphrase: string,
): Promise<Problem | undefined> {
  const held = holding();
  if ('problem' in held) {
    return held.problem;
  }
  const answer = await readKeys();
  if ('problem' in answer) {
    return answer.problem;
  }
  const wrapped = await askCore(
    'wrap_by_passphrase',
    held.account.user_id,
    held.keyId,
    held.master,
    passphrase,
  );
  if (!wrapped.sealed || !wrapped.kdf_params) {
    return coreProblem(wrapped) ?? failed;
  }
  // The stored keys go back as they were, with the passphrase's wrap beside them.
  const keys = answer.data;
  const stored = await call('/v1/accounts/keys', {
    method: 'PUT',
    body: {
      key_id: keys.key_id,
      wrapped_by_recovery: keys.wrapped_by_recovery,
      recovery_wrapped_by_master: keys.recovery_wrapped_by_master,
      public_key: keys.public_key,
      wrapped_by_passphrase: wrapped.sealed,
      kdf_params: wrapped.kdf_params,
    },
  });
  return 'problem' in stored ? stored.problem : undefined;
}

/**
 * Forgets the keys and removes the local database, as signing out does, so no
 * copy of the person's rows outlives the session. Where another tab holds the
 * database, this tab leaves it to that one, which finds the session ended the
 * next time it syncs, rather than wait for it to close.
 */
export async function forgetDevice() {
  unlocked = undefined;
  if (local || !(await heldElsewhere())) {
    await ask('sync_sign_out', database);
  }
}

/** One change a person made, as a page hands it to be applied. */
export interface Change {
  entity: string;
  operation: string;
  fields: object;
  row_id?: string;
}

const operationOf = ({
  entity,
  operation,
  fields,
  row_id,
}: Change): Operation => ({
  entity,
  operation,
  fields: JSON.stringify(fields),
  ...(row_id ? {row_id} : {}),
});

/** Applies one change on this device and queues it for the service. */
export async function apply(
  entity: string,
  operation: string,
  fields: object,
  row_id?: string,
): Promise<Problem | undefined> {
  const change = {entity, operation, fields, row_id};
  return coreProblem(await ask('sync_apply', database, operationOf(change)));
}

/**
 * Applies changes on this device as one transaction, and queues them for the
 * service: all of them, or none when one cannot be applied.
 */
export async function applyAll(
  changes: Change[],
): Promise<Problem | undefined> {
  const applied = await ask(
    'sync_apply_all',
    database,
    changes.map(operationOf),
  );
  return coreProblem(applied);
}

/** One row as the device shows it, with its contents read. */
export interface Shown<T> extends Omit<Row, 'record'> {
  record: T;
}

/** The rows of one kind the device holds. */
export async function rows<T>(entity: string): Promise<Shown<T>[]> {
  return ((await ask('sync_rows', database, entity)).rows ?? []).map(row => ({
    ...row,
    record: JSON.parse(row.record) as T,
  }));
}

/**
 * The gains and losses of the collection, as the core works them out from
 * every transaction of the local database's ledger, each with the card sold.
 */
export const collectionGains = (): Promise<Gains> =>
  ask('collection_gains', database);

/**
 * The local database's name, once this tab may open it, for the core's
 * worker to work on it with a game's search dataset, as an import does.
 */
export async function localDatabase(): Promise<string> {
  await localCore();
  return database;
}

/** What sync left for the person to see, such as a value another device replaced. */
export async function notices(): Promise<Notice[]> {
  return (await ask('sync_notices', database)).notices ?? [];
}

/** Forgets a notice the person has read. */
export async function dismiss(notice: number) {
  await ask('sync_dismiss', database, notice);
}

/** Where this device stands: what waits to be sent, and whether the last sync reached the service. */
export interface Standing {
  state: Progress['state'];
  /** How many things the person did wait to be sent: one for each, however many rows it changed. */
  queued: number;
  notices: number;
  reached: boolean;
  /** Whether the local database outlasts the tab, or is lost when it closes. */
  kept: boolean;
  /** The queue as a file for the person to keep, when the device and the service disagreed. */
  unsent?: string;
  /** Why the service refused the last sync, when it answered with a reason. */
  refused?: Problem;
}

// The sync running now, and the one asked for while it runs.
let running: Promise<Standing> | undefined;
let next: Promise<Standing> | undefined;
// What the sync that locked this tab said, because the session ended or the
// account was erased, which every later sync says until the tab is unlocked.
let parted: Standing | undefined;

/**
 * Syncs, one sync at a time. A sync asked for while one runs starts when that
 * one ends, and everyone who asks meanwhile shares it, so each answer comes
 * from a sync begun after it was asked for, and the last to end is the last
 * asked for.
 */
export function sync(): Promise<Standing> {
  if (!running) {
    running = syncOnce().finally(() => {
      running = undefined;
    });
    return running;
  }
  next ??= running
    .catch(() => {})
    .then(() => {
      next = undefined;
      return sync();
    });
  return next;
}

/**
 * Sends what waits, takes what the service holds since the last checkpoint,
 * and compares digests. A device that cannot reach the service keeps its
 * queue and says so; one the service refuses keeps it and says why. A space
 * whose account was erased empties the device, and sync stops there. A
 * session that has ended, or an erased account, also removes the local
 * database and locks the tab, and every later sync says so again.
 */
async function syncOnce(): Promise<Standing> {
  const space = unlocked?.account.space_id;
  const keyring = unlocked?.keyring;
  const standing = async (
    reached: boolean,
    more: {unsent?: string; refused?: Problem} = {},
  ): Promise<Standing> => {
    const kept = await localCore();
    // A database is only read once this tab has opened it, which unlocking does.
    const status = keyring
      ? await ask('sync_status', database)
      : {state: 'idle' as const, things_waiting: 0, notices: 0};
    return {
      state: status.state,
      queued: status.things_waiting ?? 0,
      notices: status.notices,
      reached,
      kept,
      ...more,
    };
  };
  // A refusal with a reason reached the service; a failure did not. A
  // refusal that ended the session has locked the tab.
  const stopped = async (problem: Problem) => {
    const said =
      problem.code === failed.code
        ? await standing(false)
        : await standing(true, {refused: problem});
    if (!unlocked) {
      parted = said;
    }
    return said;
  };
  // An erased account is said so before the database is removed.
  const emptied = async () => {
    parted = await standing(true);
    await forgetDevice();
    return parted;
  };
  if (!space || !keyring) {
    return parted ?? standing(false);
  }
  const base = `/v1/sync/${space}`;
  for (;;) {
    const outgoing = await ask(
      'sync_outgoing',
      database,
      keyring,
      site.version,
      50,
    );
    const changes = outgoing.changes ?? [];
    if (!changes.length) {
      break;
    }
    const sent = await call<{answers: Answer[]}>(`${base}/changes`, {
      method: 'POST',
      body: {changes},
    });
    if ('problem' in sent) {
      return stopped(sent.problem);
    }
    const settled = await ask(
      'sync_settle',
      database,
      keyring,
      sent.data.answers,
    );
    if (settled.state === 'erased') {
      return emptied();
    }
  }
  const pull = async (snapshot: boolean): Promise<Progress | Problem> => {
    const {applied: after} = await ask('sync_status', database);
    const pulled = await call<Pulled>(
      `${base}/changes?after=${after}${snapshot ? '&snapshot=1' : ''}`,
    );
    if ('problem' in pulled) {
      return pulled.problem;
    }
    const progress = await ask(
      'sync_checkpoint',
      database,
      keyring,
      pulled.data,
    );
    return progress.state === 'download' && !snapshot ? pull(true) : progress;
  };
  const pulled = await pull(false);
  if ('code' in pulled) {
    return stopped(pulled);
  }
  if (pulled.state === 'erased') {
    return emptied();
  }
  const theirs = await call<{entities: EntityDigest[]}>(`${base}/digests`);
  if ('problem' in theirs) {
    return stopped(theirs.problem);
  }
  const verified = await ask('sync_verify', database, theirs.data.entities);
  if (!verified.matches) {
    await pull(true);
    return standing(true, {unsent: verified.unsent});
  }
  return standing(true);
}

/**
 * Calls back each time the service accepts a change in this tab's space,
 * from any device, until the returned function is called. The service sends
 * only the number the space reached; the page syncs to take what it lacks.
 */
export function watch(heard: () => void): () => void {
  const space = unlocked?.account.space_id;
  if (!space || typeof EventSource === 'undefined') {
    return () => {};
  }
  const source = new EventSource(`/v1/sync/${space}/stream`);
  source.addEventListener('number', heard);
  return () => source.close();
}

/** A new id for a row the person makes. */
export const newId = () => crypto.randomUUID();
