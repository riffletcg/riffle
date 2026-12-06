/**
 * What a signed-in browser saves: its keys, its local database, and sync.
 *
 * Every change is applied to the local database first, through the core, and
 * queued; sync sends the queue when the service can be reached and takes what
 * other devices saved. Private rows leave the browser only as ciphertext made
 * here: the service never sees them in the clear.
 *
 * The master key and the space's keys are held in this module's memory only.
 * They are gone when the tab is closed or reloaded, and the person unlocks
 * again. The local database outlasts the tab where the browser lets it: the
 * core runs in a dedicated worker and keeps the database in the browser's own
 * storage, which the browser lends only to such a worker in a secure context.
 * Anywhere else the database is in memory, so a change still queued when the
 * tab closes is lost, and the page warns before that happens. The browser lets
 * one worker at a time open the database, so a second tab waits its turn.
 */
import type {
  Answer,
  EntityDigest,
  Keyring,
  Notice,
  Progress,
  Pulled,
  Record as Row,
} from 'riffle-core';
import {callCore, loadCore, type Core} from './core.ts';
import {failed, readProblem, type Problem} from './problems.ts';
import {site} from './site.ts';
import {sendTo} from './worker.ts';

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
}

interface SpaceKey {
  key_id: string;
  wrapped_by_master: string;
  retired_at?: string | null;
}

/** The local database's name in the core's store. */
const database = 'riffle-space.db';

let unlocked: {account: Account; keyring: Keyring} | undefined;

/** Calls one of the core's functions where the local database is kept, and answers with its result. */
type Ask = <Name extends keyof Core>(
  name: Name,
  ...args: Parameters<Core[Name]>
) => Promise<Awaited<ReturnType<Core[Name]>>>;

type Send = typeof callCore;

/** The core that keeps the local database: how to call it, and whether the database outlasts the tab. */
interface Local {
  send: Send;
  kept: boolean;
}

let local: Promise<Local> | undefined;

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
 * Starts the core that keeps the local database, once: in a dedicated worker
 * where the browser has workers, once this tab's turn has come, and on this
 * page where it has none. Before any other call, the core is asked to keep
 * the database in the browser's own storage; where it cannot, the database
 * stays in memory.
 */
function localCore(): Promise<Local> {
  local ??= (async () => {
    let send: Send = callCore;
    if (typeof Worker !== 'undefined') {
      await takeTurn();
      send = sendTo(
        new Worker(new URL('./core.worker.ts', import.meta.url), {
          type: 'module',
        }),
      );
    }
    const keeping = (await send('sync_keep_in_browser', [])) as Progress;
    return {send, kept: !keeping.problems?.length};
  })();
  return local;
}

const ask = (async (name: string, ...args: unknown[]) =>
  (await localCore()).send(name, args)) as Ask;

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

async function openSpace(core: Core, account: Account, master: string) {
  const answer = await call<SpaceKey[]>(
    `/v1/accounts/spaces/${account.space_id}/keys`,
  );
  if ('problem' in answer) {
    return answer.problem;
  }
  const keys = [];
  for (const key of answer.data) {
    const opened = core.unwrap_space_key(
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
  unlocked = {account, keyring: {current: current.key_id, keys}};
  return undefined;
}

/**
 * Makes the account's keys, the first time any device saves anything, and
 * returns the recovery words to show the person once.
 */
export async function makeKeys(
  account: Account,
): Promise<{words: string} | {problem: Problem}> {
  const core = await loadCore();
  const made = core.new_account(account.user_id);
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
  const space = core.new_space_key(account.space_id, made.master_key);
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
    core,
    {...account, has_keys: true},
    made.master_key,
  );
  return opened ? {problem: opened} : {words: made.recovery_words};
}

/** Unlocks this tab with the recovery words or the passphrase. */
export async function unlock(
  account: Account,
  how: 'recovery' | 'passphrase',
  secret: string,
): Promise<Problem | undefined> {
  const core = await loadCore();
  const answer = await call<StoredKeys>('/v1/accounts/keys');
  if ('problem' in answer) {
    return answer.problem;
  }
  const keys = answer.data;
  const opened =
    how === 'recovery'
      ? core.unlock_by_recovery(
          account.user_id,
          keys.key_id,
          keys.wrapped_by_recovery,
          secret,
        )
      : keys.wrapped_by_passphrase && keys.kdf_params
        ? core.unlock_by_passphrase(
            account.user_id,
            keys.key_id,
            keys.wrapped_by_passphrase,
            keys.kdf_params,
            secret,
          )
        : {problems: [{code: 'site.no_passphrase'}]};
  if (!('opened' in opened) || !opened.opened) {
    return coreProblem(opened) ?? failed;
  }
  return openSpace(core, account, opened.opened);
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

/** Applies one change on this device and queues it for the service. */
export async function apply(
  entity: string,
  operation: string,
  fields: object,
  row_id?: string,
): Promise<Problem | undefined> {
  const applied = await ask('sync_apply', database, {
    entity,
    operation,
    fields: JSON.stringify(fields),
    ...(row_id ? {row_id} : {}),
  });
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

/**
 * Sends what waits, takes what the service holds since the last checkpoint,
 * and compares digests. A device that cannot reach the service keeps its
 * queue and says so; one the service refuses keeps it and says why. A space
 * whose account was erased empties the device, and sync stops there. A
 * session that has ended, or an erased account, also removes the local
 * database.
 */
export async function sync(): Promise<Standing> {
  const space = unlocked?.account.space_id;
  const keyring = unlocked?.keyring;
  const standing = async (
    reached: boolean,
    more: {unsent?: string; refused?: Problem} = {},
  ): Promise<Standing> => {
    const {kept} = await localCore();
    const status = await ask('sync_status', database);
    return {
      state: status.state,
      queued: status.queued,
      notices: status.notices,
      reached,
      kept,
      ...more,
    };
  };
  // A refusal with a reason reached the service; a failure did not.
  const stopped = (problem: Problem) =>
    problem.code === failed.code
      ? standing(false)
      : standing(true, {refused: problem});
  // An erased account is said so before the database is removed.
  const emptied = async () => {
    const said = await standing(true);
    await forgetDevice();
    return said;
  };
  if (!space || !keyring) {
    return standing(false);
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
