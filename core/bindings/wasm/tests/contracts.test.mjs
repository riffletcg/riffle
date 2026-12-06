// Run the contract vectors through the WebAssembly binding.

import assert from "node:assert/strict";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";

import * as core from "../pkg/riffle_core.js";

const contracts = new URL("../../../contracts/", import.meta.url);
const sealedRows = new URL("../../../../target/contracts/sealed/", import.meta.url);
core.initSync({ module: readFileSync(new URL("../pkg/riffle_core_bg.wasm", import.meta.url)) });

const read = (path) => readFileSync(new URL(path, contracts), "utf8");
const readJson = (path) => JSON.parse(read(path));
const lines = (text) => text.split("\n").filter((line) => line !== "");

function readVectors(path) {
  const vectors = lines(read(path)).map((line) => JSON.parse(line));
  assert.notEqual(vectors.length, 0, `no vectors were found in ${path}`);
  return vectors;
}

// A result's JSON as the vectors hold it, which is without its stamp.
function withoutStamp(written) {
  const { stamp, ...result } = JSON.parse(written);
  assert.equal(stamp.core_version, core.version());
  return result;
}

// The results are also written as the core's own JSON, one line each, to the file named by
// RIFFLE_CONTRACT_OUT, to be compared byte for byte with the Rust run's.
test("list text is read as the vectors say", () => {
  const written = [];
  for (const vector of readVectors("list-text/vectors.jsonl")) {
    written.push(core.list_text_to_json(core.parse_list(vector.game, vector.input)));
    assert.deepEqual(withoutStamp(written.at(-1)), vector.expected, vector.name);
  }
  if (process.env.RIFFLE_CONTRACT_OUT) {
    writeFileSync(process.env.RIFFLE_CONTRACT_OUT, written.map((line) => line + "\n").join(""));
  }
});

test("data crosses as plain objects", () => {
  const list = core.parse_list("mtg", "4 Lightning Bolt (STA) 42 *F*\n0 Island");
  const [entry] = list.entries;
  assert.deepEqual(
    [entry.count, entry.name, entry.set_code, entry.finish],
    [4, "Lightning Bolt", "STA", "foil"],
  );
  const [problem] = list.problems;
  assert.deepEqual([problem.code, problem.severity], ["list.zero_count", "warning"]);
  assert.deepEqual(problem.params, { name: "Island" });
});

test("a boolean crosses as one", () => {
  const item = { columns: { game_id: "mtg", item_id: "lotus", name: "Black Lotus", reserved: true } };
  const printing = {
    columns: { game_id: "mtg", item_id: "lotus", product_id: "lotus-lea-232", full_art: false },
  };
  const [row] = core.search_dataset("mtg", undefined, [item], [printing], []).rows;
  assert.deepEqual([row.fields.reserved, row.fields.full_art], [true, false]);
});

test("an object that is not the record a function takes is an error to catch", () => {
  assert.throws(() => core.list_text_to_json({ game: "mtg" }));
});

test("cards are recognised as the vectors say", () => {
  const index = readFileSync(new URL("recognition/fixture.index", contracts));
  const info = core.load_index("contract", index);
  assert.deepEqual([info.entries, info.problems], [7, undefined]);
  for (const vector of readVectors("recognition/vectors.jsonl")) {
    const scan = core.recognize("contract", vector.fingerprint, vector.signals, vector.settings);
    assert.deepEqual(withoutStamp(core.scan_to_json(scan)), vector.expected, vector.name);
  }
  assert.ok(core.unload_index("contract"));
});

test("a count crosses as a number, and a count that is not one is an error to catch", () => {
  const share = core.wilson(3, 10);
  assert.deepEqual([share.successes, share.n, share.value], [3, 10, 0.3]);
  assert.throws(() => core.wilson(1.5, 10));
});

test("outside a worker the browser's storage is refused, and the database stays in memory", async () => {
  const kept = await core.sync_keep_in_browser();
  assert.deepEqual(kept.problems.map((problem) => problem.code), ["store.unavailable"]);
});

test("printed text is read as the vectors say", () => {
  for (const vector of readVectors("recognition/printed-text.jsonl")) {
    assert.deepStrictEqual(core.read_printed(vector.game, vector.lines), vector.expected, vector.name);
  }
});

test("an index built here is the fixture byte for byte", () => {
  const { spec, entries } = readJson("recognition/index.json");
  const built = core.build_index(spec, entries);
  assert.equal(built.problems, undefined);
  const fixture = readFileSync(new URL("recognition/fixture.index", contracts));
  assert.deepEqual(built.bytes, [...fixture]);
});

// Open what a vector seals, through the function it names. The order of each function's
// arguments is the order of its parameters.
const parameters = {
  unlock_by_recovery: ["user_id", "key_id", "wrapped", "words"],
  recovery_words: ["user_id", "key_id", "master_key", "recovery_wrapped_by_master"],
  unlock_by_prf: ["user_id", "key_id", "wrapped", "prf_output", "credential_id"],
  unlock_by_passphrase: ["user_id", "key_id", "wrapped", "kdf_params", "passphrase"],
  unlock_by_approval: ["user_id", "request_id", "approval", "device_secret_key"],
  unwrap_space_key: ["space_id", "key_id", "master_key", "wrapped"],
  decrypt_row: ["keys", "key_id", "space_id", "row_id", "version", "ciphertext"],
};

function open(vector) {
  const given = parameters[vector.function].map((name) => vector.arguments[name]);
  return core[vector.function](...given);
}

test("what was sealed opens as the vectors say", () => {
  for (const vector of readVectors("crypto/vectors.jsonl")) {
    const { stamp, ...opened } = open(vector);
    assert.deepEqual(opened, vector.expected, vector.name);
  }
});

// Make an account's keys here and seal each of them, as vectors any binding can open.
function sealedHere() {
  const [user, space, row, request] = ["user", "space", "row", "request"].map(
    (part) => `${part}, made by wasm`,
  );
  const account = core.new_account(user);
  const { master_key: master, keys } = account;
  const ofAccount = { user_id: user, key_id: keys.key_id };

  const prf = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
  const passphrase = "a passphrase, made by wasm";
  const byPrf = core.wrap_by_prf(user, keys.key_id, master, prf, "credential");
  const byPassphrase = core.wrap_by_passphrase(user, keys.key_id, master, passphrase);
  const device = core.new_device_keys();
  const approval = core.approve_device(user, request, master, device.public_key);
  const made = core.new_space_key(space, master);
  const contents = '{"sealed_by":"wasm"}';
  const sealedRow = core.encrypt_row(made.key, space, row, 3, contents);

  const sealed = [
    [
      "unlock_by_recovery",
      { ...ofAccount, wrapped: keys.wrapped_by_recovery, words: account.recovery_words },
      master,
    ],
    [
      "unlock_by_prf",
      { ...ofAccount, wrapped: byPrf.sealed, prf_output: prf, credential_id: "credential" },
      master,
    ],
    [
      "unlock_by_passphrase",
      { ...ofAccount, wrapped: byPassphrase.sealed, kdf_params: byPassphrase.kdf_params, passphrase },
      master,
    ],
    [
      "unlock_by_approval",
      {
        user_id: user,
        request_id: request,
        approval: approval.sealed,
        device_secret_key: device.secret_key,
      },
      master,
    ],
    [
      "unwrap_space_key",
      {
        space_id: space,
        key_id: made.key.key_id,
        master_key: master,
        wrapped: made.wrapped_by_master,
      },
      made.key.key,
    ],
    [
      "decrypt_row",
      {
        keys: [made.key],
        key_id: made.key.key_id,
        space_id: space,
        row_id: row,
        version: 3,
        ciphertext: sealedRow.sealed,
      },
      contents,
    ],
  ];
  return sealed.map(([name, given, opened]) => ({
    function: name,
    arguments: given,
    expected: { opened },
  }));
}

test("what any binding sealed opens here", () => {
  mkdirSync(sealedRows, { recursive: true });
  const written = sealedHere().map((vector) => JSON.stringify(vector) + "\n");
  writeFileSync(new URL("wasm.jsonl", sealedRows), written.join(""));
  for (const file of readdirSync(sealedRows)) {
    for (const line of lines(readFileSync(new URL(file, sealedRows), "utf8"))) {
      const vector = JSON.parse(line);
      const { opened } = open(vector);
      assert.equal(opened, vector.expected.opened, `${vector.function}, sealed in ${file}`);
    }
  }
});

test("the sample Arena log is read as the contract says", () => {
  const log = readFileSync(new URL("imports/arena/sample.log", contracts));
  const written = core.game_log_to_json(core.parse_arena_log(log));
  assert.deepEqual(withoutStamp(written), readJson("imports/arena/sample.json"));
});

// Under Node the database is a name in memory, which lasts as long as the module does.
test("a round of sync goes as the contract says", () => {
  const { space_id: space, keyring, mine, theirs, expected } = readJson("sync/round.json");
  const database = "round.db";
  assert.equal(core.sync_begin(database, space).state, "idle");

  const operation = { ...mine, fields: JSON.stringify(mine.fields) };
  assert.equal(core.sync_apply(database, operation).row_id, mine.row_id);
  const [change, ...others] = core.sync_outgoing(database, keyring, "contract", 10).changes;
  assert.deepEqual(others, []);
  assert.equal(change.protocol_version, core.sync_protocol());
  const place = [change.key_id, space, change.row_id, 1];
  const sent = core.decrypt_row(keyring.keys, ...place, change.payload);
  assert.deepEqual(JSON.parse(sent.opened), mine.fields);

  const accepted = { change_id: change.change_id, kind: "accepted", number: 1, version: 1 };
  assert.equal(core.sync_settle(database, keyring, [accepted]).queued, 0);
  const [key] = keyring.keys;
  const record = JSON.stringify(theirs.record);
  const { sealed } = core.encrypt_row(key, space, theirs.row_id, 1, record);
  const row = {
    number: 2,
    entity: theirs.entity,
    row_id: theirs.row_id,
    version: 1,
    operation: theirs.operation,
    key_id: key.key_id,
    payload: sealed,
    protocol_version: core.sync_protocol(),
  };
  const progress = core.sync_checkpoint(database, keyring, { kind: "changes", number: 2, changes: [row] });
  assert.deepEqual([progress.applied, progress.problems], [2, undefined]);

  const rows = core
    .sync_rows(database, mine.entity)
    .rows.map((row) => ({ ...row, record: JSON.parse(row.record) }));
  const digests = core.sync_digests(database).entities;
  assert.deepEqual({ rows, digests }, expected);
  assert.ok(core.sync_verify(database, digests).matches);
  assert.equal(core.sync_notices(database).notices, undefined);

  assert.equal(core.sync_sign_out(database).problems, undefined);
  assert.equal(core.sync_status(database).applied, 0);
});

// Under Node each database is a name in memory, removed by signing out.
test("operations are applied all or none as the vectors say", () => {
  for (const vector of readVectors("sync/apply-all.jsonl")) {
    const database = "apply-all.db";
    core.sync_begin(database, vector.space_id);
    const operations = vector.operations.map((each) => ({ ...each, fields: JSON.stringify(each.fields) }));
    const { stamp, ...applied } = core.sync_apply_all(database, operations);
    assert.equal(stamp.core_version, core.version());
    const held = core.sync_rows(database, vector.entity).rows?.map((row) => row.id) ?? [];
    assert.deepEqual({ applied, held }, vector.expected, vector.name);
    assert.equal(core.sync_status(database).queued, held.length);
    core.sync_sign_out(database);
  }
});
