/**
 * The service's half of sync for one space, for the browser tests, as the
 * core's sync contract (`core/contracts/sync/README.md`) and the service's
 * routes describe it. It checks what a device sent, orders changes, checks
 * versions and ids, and never reads a payload: a row in the clear is refused,
 * as the service refuses one from a person who has not let it read them.
 */
import {createHash} from 'node:crypto';
import type {AcceptedChange, Answer, Change} from 'riffle-core';

/** The kinds of row the service keeps, and whether each is written once and never changed. */
const entities: Record<string, boolean> = {
  folders: false,
  lists: false,
  list_versions: true,
  holdings: false,
  locations: false,
  binders: false,
  binder_holdings: false,
  ledger_accounts: false,
  ledger_transactions: true,
  price_alerts: false,
};

/** The most changes one request may send, and the largest payload one may carry. */
const mostChanges = 100;
const mostPayload = 1 << 20;

/** A whole request refused, with its code and the values its message takes. */
export class Malformed {
  readonly code: string;
  readonly params: Record<string, unknown>;

  constructor(code: string, params: Record<string, unknown>) {
    this.code = code;
    this.params = params;
  }
}

interface Held {
  entity: string;
  row_id: string;
  version: number;
  number: number;
  operation: string;
  key_id?: string;
  payload?: string;
  deleted: boolean;
}

export class StandInSync {
  private readonly space: string;
  private number = 0;
  /** Whether the space's account was erased. */
  erased = false;
  private readonly rows = new Map<string, Held>();
  private readonly log: AcceptedChange[] = [];
  private readonly answered = new Map<string, Answer>();
  private readonly consumed = new Set<string>();

  /** Numbers to send each watching device as changes are accepted. */
  private readonly watchers = new Set<(number: number) => void>();

  constructor(space: string) {
    this.space = space;
  }

  /** Calls back with the number the space reaches each time a change is accepted, until stopped. */
  watch(heard: (number: number) => void): () => void {
    this.watchers.add(heard);
    return () => this.watchers.delete(heard);
  }

  /** Answers each change in the order sent, once the whole request is in the contract's form. */
  receive({changes}: {changes: Change[]}): {answers: Answer[]} {
    if (this.erased) {
      return {
        answers: changes.map(change => ({
          change_id: change.change_id,
          kind: 'erased',
        })),
      };
    }
    this.check(changes);
    const answers = changes.map(change => this.answer(change));
    for (const heard of this.watchers) {
      heard(this.number);
    }
    return {answers};
  }

  /** Refuses a request that is not in the contract's form, before any of it is applied. */
  private check(changes: Change[]) {
    const malformed = (field: string, params = {}) =>
      new Malformed('sync.change_malformed', {field, ...params});
    if (changes.length > mostChanges) {
      throw malformed('changes', {most: mostChanges});
    }
    for (const change of changes) {
      if (!(change.entity in entities)) {
        throw new Malformed('sync.entity_unknown', {entity: change.entity});
      }
      const wrong: Array<[string, boolean]> = [
        ['space_id', change.space_id !== this.space],
        ['change_id', !change.change_id || change.change_id.length > 64],
        ['row_id', !change.row_id || change.row_id.length > 200],
        ['operation', !change.operation || change.operation.length > 40],
        [
          'base_version',
          entities[change.entity] && change.base_version !== undefined,
        ],
        ['protocol_version', change.protocol_version > 1],
        ['payload', (change.payload?.length ?? 0) > mostPayload],
        [
          'payload',
          change.operation !== 'delete' && change.payload === undefined,
        ],
      ];
      const found = wrong.find(([, is]) => is);
      if (found) {
        throw malformed(found[0]);
      }
    }
  }

  private answer(change: Change): Answer {
    const already = this.answered.get(change.change_id);
    if (already) {
      return already;
    }
    const key = `${change.entity}/${change.row_id}`;
    const held = this.rows.get(key);
    const refuse = (code: string): Answer => ({
      change_id: change.change_id,
      kind: 'refused',
      code,
    });
    if (change.consumes?.some(lot => this.consumed.has(lot))) {
      return refuse('sync.lot_consumed');
    }
    if (held?.deleted) {
      return {change_id: change.change_id, kind: 'gone'};
    }
    if (entities[change.entity] && held) {
      return refuse('sync.row_exists');
    }
    if (!change.key_id && change.operation !== 'delete') {
      return refuse('sync.not_readable');
    }
    const creating = entities[change.entity] || change.operation === 'create';
    if (!held && !creating) {
      return {change_id: change.change_id, kind: 'gone'};
    }
    if (held && held.version !== (change.base_version ?? 0)) {
      return {
        change_id: change.change_id,
        kind: 'stale',
        version: held.version,
        number: held.number,
        key_id: held.key_id,
        payload: held.payload,
      };
    }
    this.number += 1;
    const row: Held = {
      entity: change.entity,
      row_id: change.row_id,
      version: (held?.version ?? 0) + 1,
      number: this.number,
      operation: change.operation,
      key_id: change.key_id,
      payload: change.payload,
      deleted: change.operation === 'delete',
    };
    this.rows.set(key, row);
    for (const lot of change.consumes ?? []) {
      this.consumed.add(lot);
    }
    this.log.push(this.accepted(row));
    const answer: Answer = {
      change_id: change.change_id,
      kind: 'accepted',
      number: row.number,
      version: row.version,
    };
    this.answered.set(change.change_id, answer);
    return answer;
  }

  private accepted(row: Held): AcceptedChange {
    return {
      number: row.number,
      entity: row.entity,
      row_id: row.row_id,
      version: row.version,
      operation: row.operation,
      key_id: row.key_id,
      payload: row.payload,
      protocol_version: 1,
    };
  }

  /** What a device lacks after a checkpoint, or the whole space when it asks again from nothing. */
  pull(after: number, snapshot: boolean) {
    if (this.erased) {
      return {kind: 'erased', number: 0, changes: []};
    }
    if (snapshot) {
      return {
        kind: 'snapshot',
        number: this.number,
        changes: [...this.rows.values()]
          .filter(row => !row.deleted)
          .sort((a, b) => a.number - b.number)
          .map(row => this.accepted(row)),
      };
    }
    return {
      kind: 'changes',
      number: this.number,
      changes: this.log.filter(change => change.number > after),
    };
  }

  /** The digests of what the space holds now, as the contract defines them. */
  digests() {
    const byEntity = new Map<string, Held[]>();
    for (const row of this.rows.values()) {
      if (!row.deleted) {
        byEntity.set(row.entity, [...(byEntity.get(row.entity) ?? []), row]);
      }
    }
    return {
      number: this.number,
      entities: [...byEntity].map(([entity, rows]) => {
        const hash = createHash('sha256');
        for (const row of rows.sort((a, b) =>
          Buffer.compare(Buffer.from(a.row_id), Buffer.from(b.row_id)),
        )) {
          hash.update(`${row.row_id}\t${row.version}\n`);
        }
        return {entity, count: rows.length, digest: hash.digest('hex')};
      }),
    };
  }
}
