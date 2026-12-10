// Run every contract vector through the WebAssembly binding.
//
// Each vector's results are written as the core writes them, compared without their stamps
// with the vector's `expected`, and written to `target/contracts/wasm/` under the contract
// file's own path, where they are compared byte for byte with the Rust run's.

import assert from "node:assert/strict";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";

import * as core from "../pkg/riffle_core.js";

const contracts = new URL("../../../contracts/", import.meta.url);
const out = new URL("../../../../target/contracts/", import.meta.url);
core.initSync({ module: readFileSync(new URL("../pkg/riffle_core_bg.wasm", import.meta.url)) });

const read = (path) => readFileSync(new URL(path, contracts), "utf8");
const readJson = (path) => JSON.parse(read(path));
const lines = (text) => text.split("\n").filter((line) => line !== "");

// A line of results as the vectors hold it, without the stamp of each result.
function unstamped(line) {
  const value = JSON.parse(line);
  for (const result of Array.isArray(value) ? value : [value]) {
    if (result.stamp) {
      assert.equal(result.stamp.core_version, core.version());
      delete result.stamp;
    }
  }
  return value;
}

// Write the lines of results a contract file gave, under the file's own path.
function record(path, written) {
  const file = new URL(`wasm/${path}`, out);
  mkdirSync(new URL(".", file), { recursive: true });
  writeFileSync(file, written.map((line) => line + "\n").join(""));
}

// The results of one vector that gives several, as one line: a JSON array.
const together = (written) => `[${written.join(",")}]`;

// The functions a vector names, each with its parameters in order and its result's name.
const functions = {
  cards_seen: [["hand", "turn", "on_the_play"], "cards_seen"],
  castable: [["population", "sources", "cost", "seen"], "castability"],
  mana_cost: [["text"], "mana_cost"],
  bootstrap: [[], "bootstrap"],
  expected_win_rate: [["archetype", "matchups", "field"], "expected_win_rate"],
  ledger_gains: [["transactions"], "gains"],
  draw: [["population", "successes", "draws", "wanted"], "odds"],
  draw_groups: [["population", "groups", "draws"], "chance"],
  draw_table: [["population", "successes", "draws"], "distribution"],
  mulligans: [["population", "wanted", "looks"], "mulligans"],
  wilson: [["successes", "n"], "proportion"],
  list_swaps: [["zones"], "swaps"],
  list_shape: [["cards"], "shape"],
  shape_distance: [["a", "b"], "distance"],
  scoring: [["game"], "game_scoring"],
  recommended_plan: [["game", "players", "draft_playoff"], "event_plan"],
  pair_round: [["players", "tables", "scoring", "seed"], "round"],
  standings: [["players", "tables", "scoring", "seed"], "standings"],
  cut_odds: [["players", "tables", "projection"], "cut_odds"],
  order_items: [["asked", "items"], "ordered"],
  fold_name: [["name"], "normalized"],
  seed_name: [["name"], "normalized"],
  normalize_handle: [["handle"], "normalized"],
  fingerprint_picture: [["method", "picture"], "photo_reading"],
  read_photo: [["name", "photo", "lines"], "photo_reading"],
  fingerprint_card: [["method", "card"], "photo_reading"],
  read_card: [["name", "card", "lines"], "photo_reading"],
  unlock_by_recovery: [["user_id", "key_id", "wrapped", "words"], "opened"],
  recovery_words: [["user_id", "key_id", "master_key", "recovery_wrapped_by_master"], "opened"],
  unlock_by_prf: [["user_id", "key_id", "wrapped", "prf_output", "credential_id"], "opened"],
  unlock_by_passphrase: [["user_id", "key_id", "wrapped", "kdf_params", "passphrase"], "opened"],
  wrap_by_passphrase: [["user_id", "key_id", "master_key", "passphrase"], "passphrase_wrap"],
  unlock_by_approval: [["user_id", "request_id", "approval", "device_secret_key"], "opened"],
  unwrap_space_key: [["space_id", "key_id", "master_key", "wrapped"], "opened"],
  decrypt_row: [["keys", "key_id", "space_id", "row_id", "version", "ciphertext"], "opened"],
  collection_csv: [["lots"], "file_text"],
  scan_trace_csv: [["scans"], "file_text"],
  printings_file: [["printings"], "file_text"],
  printing_choices: [["game"], "printing_choices"],
  read_printings: [["game", "text"], "printings"],
  read_collection: [["text", "currency"], "collection"],
  import_collection: [["database", "game", "text", "file_name", "currency", "names", "products", "release", "at"], "imported"],
  rerun_import: [["database", "import_id", "names", "products", "release", "at"], "imported"],
  settle_import_row: [["database", "import_id", "row", "item_id", "product_id", "products", "at"], "imported"],
  undo_import: [["database", "import_id", "at"], "imported"],
  preview_import: [["database", "game", "text", "currency", "names", "products", "release"], "imported"],
  count_copies: [["database", "lot_id", "quantity", "paid", "day", "at"], "booked"],
  move_copies: [["database", "lot_id", "copies", "holding", "at"], "booked"],
  collection_gains: [["database"], "gains"],
};

// The methods of a search index a vector names, each with its parameters in order and its
// result's name.
const indexMethods = {
  import_collection: [["database", "text", "file_name", "currency", "at"], "imported"],
  preview_import: [["database", "text", "currency"], "imported"],
  rerun_import: [["database", "import_id", "left_out", "at"], "imported"],
  settle_import_row: [["database", "import_id", "row", "item_id", "product_id", "at"], "imported"],
};

// Call a function with the arguments a vector gives by name, and write its result. With an
// index that has a method of the function's name, the method is called instead.
function call(name, given, index) {
  const [host, known] = index && indexMethods[name] ? [index, indexMethods] : [core, functions];
  const [parameters, result] = known[name];
  return core[`${result}_to_json`](host[name](...parameters.map((parameter) => given[parameter])));
}

// A game's fixture release, or an empty one for a game with none.
const fixtures = readdirSync(new URL("fixtures/", contracts));
const fixture = (game) => (fixtures.includes(`${game}.json`) ? readJson(`fixtures/${game}.json`) : {});

// A vector's list as read, with the identifiers a host already holds for its lines.
function listed(vector) {
  const list = core.parse_list(vector.game, vector.input);
  (vector.external_ids ?? []).forEach((id, at) => {
    list.entries[at].external_id = id ?? undefined;
  });
  return list;
}

function resolved(vector, release) {
  const { names = [], products = [] } = fixture(vector.game);
  return core.resolve_list(listed(vector), names, products, release);
}

// The release a vector is matched against, as an index of it and as the names and products
// a host gives the one-shot function. The release is the game's fixture, or the tables the
// vector gives, which an index built from them joins: the function is then given the names
// and products of the items the joined dataset names collectible, as a host gives them. The
// caller frees the index.
function release(vector) {
  if (vector.items) {
    const index = core.SearchIndex.from_tables(vector.game, "fixture", vector.items, vector.printings, vector.names);
    const dataset = index.dataset();
    const collectible = new Set(dataset.collectible);
    const names = dataset.names.filter(({ item_id }) => collectible.has(item_id));
    const products = dataset.products.filter(({ item_id }) => collectible.has(item_id));
    return { index, names, products };
  }
  const { rows = [], names = [], products = [] } = fixture(vector.game);
  return { index: new core.SearchIndex(vector.game, "fixture", rows, names, products), names, products };
}

// A vector's list resolved with the function and with an index of the same release, which
// agree.
function resolvedByIndex(vector) {
  const { index, names, products } = release(vector);
  const list = listed(vector);
  const byIndex = core.resolved_list_to_json(index.resolve_list(list));
  index.free();
  assert.equal(byIndex, core.resolved_list_to_json(core.resolve_list(list, names, products, "fixture")), vector.name);
  return byIndex;
}

// A vector's collection read from its text and matched with the function and with an index
// of the same release, which agree.
function matched(vector) {
  const { index, names, products } = release(vector);
  const collection = core.read_collection(vector.text, vector.currency);
  const byIndex = core.resolved_list_to_json(index.match_collection(collection));
  index.free();
  const once = core.match_collection(collection, vector.game, names, products, "fixture");
  assert.equal(byIndex, core.resolved_list_to_json(once), vector.name);
  return byIndex;
}

function checked(vector) {
  const document = typeof vector.format === "string" ? read(`format/examples/${vector.format}.json`) : JSON.stringify(vector.format);
  const rows = fixture(vector.game).rows ?? [];
  return core.check_to_json(core.check_list(resolved(vector, undefined), document, rows, vector.market, undefined));
}

function stacked(vector) {
  const counts = [core.start_stack(vector.steady_frames)];
  for (const frame of vector.frames) {
    const count = counts.at(-1);
    counts.push(frame.tap ? core.tap_frame(count, frame.offered) : core.see_frame(count, frame.card, frame.offered));
  }
  return together(counts.map((count) => core.stack_count_to_json(count)));
}

// Under Node each database is a name in memory, removed by signing out.
function appliedAll(vector) {
  const database = "apply-all.db";
  core.sync_begin(database, vector.space_id);
  const operation = (given) => ({ ...given, fields: JSON.stringify(given.fields) });
  const results = [core.applied_all_to_json(core.sync_apply_all(database, vector.operations.map(operation)))];
  for (const alone of vector.then ?? []) {
    results.push(core.applied_to_json(core.sync_apply(database, operation(alone))));
  }
  results.push(core.rows_to_json(core.sync_rows(database, vector.entity)));
  results.push(core.progress_to_json(core.sync_status(database)));
  core.sync_sign_out(database);
  return together(results);
}

// A vector's steps of a collection import, each after the first on the import the first
// made, and the rows of the import's kinds after. Each step is taken twice, on two
// databases: by the function and through an index of the same release, which agree. A step
// that names no release is matched against none. The function is given the release without
// the items a step leaves out, where the index is given their ids.
function imported(vector) {
  const databases = ["imports.db", "imports-index.db"];
  for (const database of databases) {
    const opened = core.scan_open(database, vector.space_id, vector.steps[0].at);
    assert.equal(opened.problems, undefined);
  }
  const { index, names, products } = release(vector);
  const nothing = new core.SearchIndex(vector.game, undefined, [], [], []);
  const written = [];
  let importId;
  for (const step of vector.steps) {
    const kept = (row) => step.release && !(step.left_out ?? []).includes(row.item_id);
    const named = { names: names.filter(kept), products: products.filter(kept), left_out: step.left_out ?? [] };
    const given = { ...vector, ...named, ...step, import_id: importId };
    const line = call(step.function, { ...given, database: databases[0] });
    const again = call(step.function, { ...given, database: databases[1] }, step.release ? index : nothing);
    assert.equal(again, line, vector.name);
    importId ??= JSON.parse(line).import_id;
    written.push(line);
  }
  index.free();
  nothing.free();
  for (const entity of ["imports", "import_rows", "ledger_transactions", "holdings"]) {
    const [once, again] = databases.map((database) => core.rows_to_json(core.sync_rows(database, entity)));
    assert.equal(again, once, `${vector.name}: ${entity}`);
    written.push(once);
  }
  databases.forEach((database) => core.sync_sign_out(database));
  return together(written);
}

// A vector's tables joined with the one-shot function and with an index of them, which agree.
function joined(vector) {
  const plain = core.search_dataset_to_json(
    core.search_dataset(vector.game, undefined, vector.items, vector.printings, vector.names),
  );
  const index = core.SearchIndex.from_tables(vector.game, undefined, vector.items, vector.printings, vector.names);
  assert.equal(core.search_dataset_to_json(index.dataset()), plain);
  index.free();
  return plain;
}

// Each game's search index, built once from its fixture for every search vector of the game,
// and freed when the vectors are done.
const searchIndexes = new Map();

function searchIndex(game) {
  if (!searchIndexes.has(game)) {
    const { rows = [], names = [], products = [] } = fixture(game);
    searchIndexes.set(game, new core.SearchIndex(game, undefined, rows, names, products));
  }
  return searchIndexes.get(game);
}

// A search vector answered with the game's index and with the one-shot search, which agree.
function searched(vector) {
  const byIndex = core.matches_to_json(searchIndex(vector.game).search(vector.query));
  const rows = fixture(vector.game).rows ?? [];
  assert.equal(byIndex, core.matches_to_json(core.search(vector.game, vector.query, rows, undefined)));
  return byIndex;
}

// A vector's items ordered with the one-shot function and with an index of them, which agree.
function ordered(vector) {
  const rows = vector.items.map(({ id }) => ({ id, fields: {} }));
  const names = vector.items.map(({ id, name }) => ({ item_id: id, name }));
  const index = new core.SearchIndex("mtg", undefined, rows, names, []);
  const byIndex = core.ordered_to_json(index.order_items(vector.asked, rows.map(({ id }) => id)));
  index.free();
  assert.equal(byIndex, call("order_items", vector));
  return byIndex;
}

// The win rate an archetype can expect against each field, from one ResampledMatchups of its
// matches, each equal to the one-shot function's: one result for one field, an array for several.
function weighed(vector) {
  const resampled = new core.ResampledMatchups(vector.archetype, vector.matchups);
  const written = (vector.fields ?? [vector.field]).map((field) => {
    const byResampled = core.expected_win_rate_to_json(resampled.expected_win_rate(field));
    assert.equal(byResampled, call("expected_win_rate", { ...vector, field }));
    return byResampled;
  });
  resampled.free();
  return vector.fields ? together(written) : written[0];
}

const mathematics = { expected_win_rate: weighed, resampled_matchups: weighed };

// A search index built from a printings file's printings, as its dataset.
function fromPrintings(vector) {
  const index = core.SearchIndex.from_printings(vector.game, undefined, vector.printings);
  const written = core.search_dataset_to_json(index.dataset());
  index.free();
  return written;
}

// Whether a vector's two printings, or two holdings, are one.
const same = (vector) => JSON.stringify(core[vector.function](vector.a, vector.b));

const scanned = {
  match_collection: matched,
  index_from_printings: fromPrintings,
  is_same_printing: same,
  is_same_holding: same,
};

const names = { fold: "fold_name", seed: "seed_name", handle: "normalize_handle" };

// Every vector file, and how each of its vectors is answered: with its line of results.
const answers = {
  "crypto/vectors.jsonl": (vector) => call(vector.function, vector.arguments),
  "format/vectors.jsonl": checked,
  "list-text/resolve.jsonl": resolvedByIndex,
  "list-text/vectors.jsonl": (vector) => core.list_text_to_json(core.parse_list(vector.game, vector.input)),
  "math/vectors.jsonl": (vector) => (mathematics[vector.function] ?? ((each) => call(each.function, each)))(vector),
  "measures/vectors.jsonl": (vector) => call(vector.function, vector),
  "messages/vectors.jsonl": (vector) => JSON.stringify(core.message(vector.problem, vector.language)),
  "names/vectors.jsonl": (vector) => call(names[vector.form], { name: vector.input, handle: vector.input }),
  // Standings and pairing read the game's own scoring, as a host does.
  "pairings/vectors.jsonl": (vector) =>
    call(vector.function, {
      ...vector,
      draft_playoff: vector.draft_playoff ?? false,
      scoring: vector.seed === undefined ? undefined : core.scoring(vector.game).scoring,
    }),
  "query/check.jsonl": (vector) => core.query_check_to_json(core.check_query(vector.game, vector.query)),
  "query/dataset.jsonl": joined,
  "query/order.jsonl": ordered,
  "query/text.jsonl": (vector) => core.text_found_to_json(core.search_text(vector.search, vector.entries)),
  "query/vectors.jsonl": searched,
  "recognition/calibration.jsonl": (vector) => core.calibration_to_json(core.calibrate(vector.probes)),
  "recognition/photos.jsonl": (vector) => {
    if (vector.card) {
      // A record's field of bytes is a list of numbers in the browser.
      const pixels = Array.from(readFileSync(new URL(`recognition/${vector.card.pixels}`, contracts)));
      return call(vector.function, { ...vector, name: vector.index, card: { ...vector.card, pixels } });
    }
    const picture = new TextEncoder().encode(vector.picture);
    return call(vector.function, { ...vector, name: vector.index, picture, photo: picture });
  },
  "recognition/printed-text.jsonl": (vector) => core.printed_to_json(core.read_printed(vector.game, vector.lines)),
  "recognition/stack.jsonl": stacked,
  "recognition/vectors.jsonl": (vector) =>
    core.scan_to_json(core.recognize("contract", vector.fingerprint, vector.signals, vector.settings)),
  "scan/imports.jsonl": imported,
  "scan/vectors.jsonl": (vector) => (scanned[vector.function] ?? ((each) => call(each.function, each)))(vector),
  "sync/apply-all.jsonl": appliedAll,
};

// The vector files in the contracts, by their paths from the folder.
const vectorFiles = () =>
  readdirSync(contracts, { recursive: true })
    .filter((path) => path.endsWith(".jsonl"))
    .map((path) => path.replaceAll("\\", "/"))
    .sort();

test("every vector file gives the results it expects", () => {
  assert.deepEqual(Object.keys(answers).sort(), vectorFiles());
  // The browser has no files, so both indexes are given as bytes.
  const index = readFileSync(new URL("recognition/fixture.index", contracts));
  for (const name of ["contract", "fixture"]) {
    const info = core.load_index(name, index);
    assert.deepEqual([info.entries, info.problems], [7, undefined]);
  }
  for (const [path, answer] of Object.entries(answers)) {
    const vectors = lines(read(path)).map((line) => JSON.parse(line));
    const written = vectors.map(answer);
    record(path, written);
    vectors.forEach((vector, at) => assert.deepEqual(unstamped(written[at]), vector.expected, `${path}: ${vector.name}`));
  }
  assert.ok(core.unload_index("contract") && core.unload_index("fixture"));
  searchIndexes.forEach((index) => index.free());
  assert.equal(core.open_index, undefined);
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

test("a count crosses as a number, and a count that is not one is an error to catch", () => {
  const share = core.wilson(3, 10);
  assert.deepEqual([share.successes, share.n, share.value], [3, 10, 0.3]);
  assert.throws(() => core.wilson(1.5, 10));
});

test("outside a worker the browser's storage is refused, and the database stays in memory", async () => {
  const kept = await core.sync_keep_in_browser();
  assert.deepEqual(kept.problems.map((problem) => problem.code), ["store.unavailable"]);
});

test("an index built here is the fixture byte for byte", () => {
  const { spec, entries } = readJson("recognition/index.json");
  const built = core.build_index(spec, entries);
  assert.equal(built.problems, undefined);
  const fixture = readFileSync(new URL("recognition/fixture.index", contracts));
  assert.deepEqual(built.bytes, [...fixture]);
  record("recognition/index.json", [core.built_index_to_json(built)]);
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
  const writers = [
    [core.new_account_to_json, account],
    [core.sealed_to_json, byPrf],
    [core.passphrase_wrap_to_json, byPassphrase],
    [core.device_keys_to_json, device],
    [core.sealed_to_json, approval],
    [core.new_space_key_to_json, made],
    [core.sealed_to_json, sealedRow],
  ];
  for (const [write, result] of writers) {
    unstamped(write(result));
  }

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
  const sealedRows = new URL("sealed/", out);
  mkdirSync(sealedRows, { recursive: true });
  const written = sealedHere().map((vector) => JSON.stringify(vector) + "\n");
  writeFileSync(new URL("wasm.jsonl", sealedRows), written.join(""));
  for (const file of readdirSync(sealedRows)) {
    for (const line of lines(readFileSync(new URL(file, sealedRows), "utf8"))) {
      const vector = JSON.parse(line);
      const { opened } = JSON.parse(call(vector.function, vector.arguments));
      assert.equal(opened, vector.expected.opened, `${vector.function}, sealed in ${file}`);
    }
  }
});

test("the sample Arena log is read as the contract says", () => {
  const log = readFileSync(new URL("imports/arena/sample.log", contracts));
  const written = core.game_log_to_json(core.parse_arena_log(log));
  record("imports/arena/sample.json", [written]);
  assert.deepEqual(unstamped(written), readJson("imports/arena/sample.json"));
});

// The id of the one change waiting to be sent, after checking it carries the row as it stands.
function theOneChange(database, keyring, space, fields) {
  const outgoing = core.sync_outgoing(database, keyring, "contract", 10);
  unstamped(core.outgoing_to_json(outgoing));
  const [change, ...others] = outgoing.changes;
  assert.deepEqual(others, []);
  assert.equal(change.protocol_version, core.sync_protocol());
  const place = [change.key_id, space, change.row_id, (change.base_version ?? 0) + 1];
  const sent = core.decrypt_row(keyring.keys, ...place, change.payload);
  assert.deepEqual(JSON.parse(sent.opened), fields);
  return change.change_id;
}

// Under Node the database is a name in memory, which lasts as long as the module does.
test("a round of sync goes as the contract says", () => {
  const { space_id: space, keyring, mine, theirs, edit, rotated, expected } = readJson("sync/round.json");
  const database = "round.db";
  const operation = (given) => ({ ...given, fields: JSON.stringify(given.fields) });
  const written = [];

  written.push(core.progress_to_json(core.sync_begin(database, space)));
  written.push(core.applied_to_json(core.sync_apply(database, operation(mine))));
  let sent = theOneChange(database, keyring, space, mine.fields);
  const accepted = { change_id: sent, kind: "accepted", number: 1, version: 1 };
  written.push(core.progress_to_json(core.sync_settle(database, keyring, [accepted])));

  const [key] = keyring.keys;
  const { sealed } = core.encrypt_row(key, space, theirs.row_id, 1, JSON.stringify(theirs.record));
  const change = { ...theirs, number: 2, version: 1, key_id: key.key_id, payload: sealed };
  change.protocol_version = core.sync_protocol();
  const pulled = { kind: "changes", number: 2, changes: [change] };
  written.push(core.progress_to_json(core.sync_checkpoint(database, keyring, pulled)));

  written.push(core.applied_to_json(core.sync_apply(database, operation(edit))));
  sent = theOneChange(database, keyring, space, { ...mine.fields, ...edit.fields });
  const refused = { change_id: sent, kind: "refused", code: edit.refused };
  written.push(core.progress_to_json(core.sync_settle(database, keyring, [refused])));
  const notices = core.sync_notices(database);
  written.push(core.rows_to_json(notices));
  const [notice, ...others] = notices.notices;
  assert.deepEqual(others, []);
  written.push(core.progress_to_json(core.sync_dismiss(database, notice.id)));

  written.push(core.rows_to_json(core.sync_rows(database, mine.entity)));
  const digests = core.sync_digests(database);
  written.push(core.verification_to_json(digests), core.verification_to_json(core.sync_verify(database, digests.entities)));
  const newKeyring = { ...keyring, current: rotated.key_id, keys: [...keyring.keys, rotated] };
  written.push(core.resealed_to_json(core.sync_reseal(database, newKeyring)));
  written.push(core.progress_to_json(core.sync_sign_out(database)));

  record("sync/round.json", written);
  assert.deepEqual(written.map(unstamped), expected);
});
