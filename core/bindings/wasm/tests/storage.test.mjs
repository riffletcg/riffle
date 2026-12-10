// Keep the local database in the browser's storage, and sign out of it, under Node.
//
// Node has no private file system for an origin, so this file gives the core one that
// keeps every file in memory, shaped as a browser lends it to a dedicated worker. The test
// can then read every byte the core left behind. It runs in a process of its own, since the
// storage, once kept, holds every database the module opens afterwards.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as core from "../pkg/riffle_core.js";

class SyncAccessHandle {
  constructor(file) {
    this.file = file;
  }

  getSize() {
    return this.file.bytes.length;
  }

  read(into, { at = 0 } = {}) {
    const read = this.file.bytes.subarray(at, at + into.length);
    into.set(read);
    return read.length;
  }

  write(from, { at = 0 } = {}) {
    if (at + from.length > this.file.bytes.length) {
      this.truncate(at + from.length);
    }
    this.file.bytes.set(from, at);
    return from.length;
  }

  truncate(size) {
    const bytes = new Uint8Array(size);
    bytes.set(this.file.bytes.subarray(0, size));
    this.file.bytes = bytes;
  }

  flush() {}

  close() {
    this.file.held = false;
  }
}

class FileHandle {
  kind = "file";
  file = { bytes: new Uint8Array(0), held: false };

  // A file lends one handle at a time, as a browser's does.
  async createSyncAccessHandle() {
    if (this.file.held) {
      throw new DOMException("The file is held by another handle.", "NoModificationAllowedError");
    }
    this.file.held = true;
    return new SyncAccessHandle(this.file);
  }
}

class DirectoryHandle {
  kind = "directory";
  children = new Map();

  async getDirectoryHandle(name, { create = false } = {}) {
    return this.child(name, create, () => new DirectoryHandle());
  }

  async getFileHandle(name, { create = false } = {}) {
    return this.child(name, create, () => new FileHandle());
  }

  async removeEntry(name) {
    this.children.delete(name);
  }

  async *entries() {
    yield* this.children.entries();
  }

  child(name, create, make) {
    if (!this.children.has(name)) {
      if (!create) {
        throw new DOMException(`${name} is not here.`, "NotFoundError");
      }
      this.children.set(name, make());
    }
    return this.children.get(name);
  }

  // Every file below this folder, as raw bytes.
  *files() {
    for (const child of this.children.values()) {
      if (child.kind === "file") {
        yield child.file.bytes;
      } else {
        yield* child.files();
      }
    }
  }
}

const root = new DirectoryHandle();
globalThis.FileSystemFileHandle = FileHandle;
globalThis.FileSystemSyncAccessHandle = SyncAccessHandle;
globalThis.DedicatedWorkerGlobalScope = { [Symbol.hasInstance]: (scope) => scope === globalThis };
Object.defineProperty(navigator, "storage", { value: { getDirectory: async () => root } });

core.initSync({ module: readFileSync(new URL("../pkg/riffle_core_bg.wasm", import.meta.url)) });
const contracts = new URL("../../../contracts/", import.meta.url);
const round = JSON.parse(readFileSync(new URL("sync/round.json", contracts), "utf8"));

// The values of the person's that the round writes, which the storage holds as text.
const { space_id: space, mine } = round;
const values = [space, mine.row_id, ...Object.values(mine.fields)];

const leftBehind = () =>
  values.filter((value) => [...root.files()].some((bytes) => Buffer.from(bytes).includes(value)));

test("signing out leaves none of a person's values in the browser's storage", async () => {
  assert.equal((await core.sync_keep_in_browser()).problems, undefined);
  const database = "kept.db";
  assert.equal(core.sync_begin(database, space).problems, undefined);
  const operation = { ...mine, fields: JSON.stringify(mine.fields) };
  assert.equal(core.sync_apply(database, operation).problems, undefined);
  assert.deepEqual(leftBehind(), values);

  assert.equal(core.sync_sign_out(database).problems, undefined);
  assert.deepEqual(leftBehind(), []);
  const gone = core.sync_status(database).problems.map((problem) => problem.code);
  assert.deepEqual(gone, ["store.unavailable"]);
});
