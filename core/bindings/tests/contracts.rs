//! The contract vectors, run through the functions every binding exports.
//!
//! Each vector's result is checked against the results schema and compared with the
//! vector's `expected` as JSON. The list text results are also written, one line of the
//! core's own JSON each, to `target/contracts/rust.jsonl`, where each binding's run of the
//! same vectors can be compared with them byte for byte.
//!
//! An account's keys are made here, sealed by every method, and written as vectors to
//! `target/contracts/sealed/rust.jsonl`. Every file in that folder is opened here, so that
//! what one binding sealed is opened through the others once each has run.

use std::fs;
use std::path::{Path, PathBuf};

use riffle_core_api::{
    AcceptedChange, Answer, AnswerKind, CardGroup, Cost, IndexEntry, IndexSpec, Keyring, ListText,
    Look, NameRow, Opened, Operation, ProductRow, PullKind, Pulled, Row, Source, SyncState,
    from_json, to_json,
};
use serde_json::value::RawValue;
use serde_json::{Value, json};

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../contracts")
}

fn read(path: &str) -> String {
    let path = contracts().join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn read_json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn vectors(file: &str) -> Vec<Value> {
    let lines = read(file);
    let vector =
        |line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{file}: {error}"));
    lines.lines().map(vector).collect()
}

/// The folder the runs of the contracts write to, for one run to be held against another.
fn out() -> PathBuf {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/contracts");
    fs::create_dir_all(out.join("sealed")).unwrap();
    out
}

fn blessing() -> bool {
    std::env::var_os("RIFFLE_BLESS").is_some()
}

/// Compare a result with the document a file holds. With `RIFFLE_BLESS` set, a file that
/// holds something else is written from the result instead.
fn held(file: &str, result: &Value) {
    if blessing() {
        if *result != read_json(file) {
            let text = serde_json::to_string_pretty(result).unwrap();
            fs::write(contracts().join(file), text + "\n").unwrap();
        }
    } else {
        assert_eq!(*result, read_json(file), "{file}");
    }
}

/// A JSON object's members as its text has them: in its own order, each value as written.
struct Members(Vec<(String, Box<RawValue>)>);

impl<'de> serde::Deserialize<'de> for Members {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Members;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Members, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

/// An object's text with its `expected` member replaced, every other member as it was
/// written and in its place. `indent` is the indentation of a member in an object written
/// one member to a line, or `None` for an object written on one line.
fn with_expected(text: &str, expected: &Value, indent: Option<&str>) -> String {
    let Members(members) = serde_json::from_str(text).unwrap();
    let member = |(key, value): &(String, Box<RawValue>)| {
        let value = match (key.as_str(), indent) {
            ("expected", None) => expected.to_string(),
            ("expected", Some(indent)) => serde_json::to_string_pretty(expected)
                .unwrap()
                .replace('\n', &format!("\n{indent}")),
            _ => value.get().to_owned(),
        };
        let key = serde_json::to_string(key).unwrap();
        match indent {
            None => format!("{key}:{value}"),
            Some(indent) => format!("{indent}{key}: {value}"),
        }
    };
    let members: Vec<String> = members.iter().map(member).collect();
    match indent {
        None => format!("{{{}}}", members.join(",")),
        Some(_) => format!("{{\n{}\n}}", members.join(",\n")),
    }
}

/// Run every vector of a file through `answer` and compare with its `expected`.
///
/// With `RIFFLE_BLESS` set, each vector whose `expected` differs from its answer has it
/// rewritten from the answer, for a reviewer to read before it is kept. Every other line,
/// and every other member of a rewritten line, stays as it was written; a file with no
/// change is not written.
fn run(file: &str, answer: impl Fn(&Value) -> Value) {
    let vectors = vectors(file);
    if blessing() {
        let text = read(file);
        let mut changed = false;
        let mut lines = String::new();
        for (line, vector) in text.lines().zip(&vectors) {
            let answered = answer(vector);
            if answered == vector["expected"] {
                lines.push_str(line);
            } else {
                changed = true;
                lines.push_str(&with_expected(line, &answered, None));
            }
            lines.push('\n');
        }
        if changed {
            fs::write(contracts().join(file), lines).unwrap();
        }
        return;
    }
    for (number, vector) in vectors.iter().enumerate() {
        let (line, name) = (number + 1, &vector["name"]);
        assert_eq!(
            answer(vector),
            vector["expected"],
            "{file}, line {line}: {name}"
        );
    }
}

/// Check that an instance fits a schema file, or one of the file's definitions.
fn assert_fits(file: &str, definition: Option<&str>, instance: &Value) {
    let mut schema = read_json(file);
    if let Some(definition) = definition {
        schema["$ref"] = json!(format!("#/$defs/{definition}"));
    }
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .map(|error| error.to_string())
        .collect();
    assert!(
        errors.is_empty(),
        "{instance} does not fit {file}: {errors:?}"
    );
}

/// A result as the vectors hold it: checked against its definition in the results schema,
/// and without its stamp, which is checked here so that a vector does not change with the
/// core's version.
fn judged<T: serde::Serialize>(definition: &str, result: &T) -> Value {
    let mut value: Value = serde_json::from_str(&to_json(result)).unwrap();
    assert_fits("results/schema.json", Some(definition), &value);
    let stamp = value
        .as_object_mut()
        .and_then(|object| object.remove("stamp"));
    assert_eq!(stamp.unwrap()["core_version"], riffle_core::version());
    value
}

fn text(vector: &Value, key: &str) -> String {
    let text = vector[key].as_str();
    text.unwrap_or_else(|| panic!("no text {key} in {vector}"))
        .to_owned()
}

fn number(vector: &Value, key: &str) -> u32 {
    let number = vector[key]
        .as_u64()
        .and_then(|number| u32::try_from(number).ok());
    number.unwrap_or_else(|| panic!("no number {key} in {vector}"))
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    from_json(&value.to_string()).unwrap_or_else(|error| panic!("{value}: {error}"))
}

/// A game's fixture release: names, products, and rows. A game with no fixture has none.
fn fixture(game: &str) -> (Vec<NameRow>, Vec<ProductRow>, Vec<Row>) {
    let path = format!("fixtures/{game}.json");
    if !contracts().join(&path).exists() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let fixture = read_json(&path);
    (
        typed(&fixture["names"]),
        typed(&fixture["products"]),
        typed(&fixture["rows"]),
    )
}

fn parse(vector: &Value) -> ListText {
    riffle_core::parse_list(text(vector, "game"), text(vector, "input"))
}

#[test]
fn list_text_is_read_as_the_vectors_say() {
    run("list-text/vectors.jsonl", |vector| {
        judged("list_text", &parse(vector))
    });
}

#[test]
fn a_read_list_survives_its_own_json() {
    let mut lines = String::new();
    for vector in vectors("list-text/vectors.jsonl") {
        let list = parse(&vector);
        let json = riffle_core::list_text_to_json(list.clone());
        assert_eq!(
            from_json::<ListText>(&json).unwrap(),
            list,
            "{}",
            vector["name"]
        );
        lines.push_str(&json);
        lines.push('\n');
    }
    fs::write(out().join("rust.jsonl"), lines).unwrap();
}

#[test]
fn lists_resolve_as_the_vectors_say() {
    run("list-text/resolve.jsonl", |vector| {
        let (names, products, _) = fixture(&text(vector, "game"));
        let mut list = parse(vector);
        // A host that already holds an identifier for a line gives it to the resolver.
        if let Some(ids) = vector["external_ids"].as_array() {
            for (entry, id) in list.entries.iter_mut().zip(ids) {
                entry.external_id = id.as_str().map(str::to_owned);
            }
        }
        let release = Some("fixture".to_owned());
        judged(
            "resolved_list",
            &riffle_core::resolve_list(list, names, products, release),
        )
    });
}

#[test]
fn lists_are_checked_against_formats_as_the_vectors_say() {
    run("format/vectors.jsonl", |vector| {
        let (names, products, rows) = fixture(&text(vector, "game"));
        let document = match &vector["format"] {
            Value::String(example) => read(&format!("format/examples/{example}.json")),
            document => document.to_string(),
        };
        let list = riffle_core::resolve_list(parse(vector), names, products, None);
        let market = text(vector, "market");
        judged(
            "check",
            &riffle_core::check_list(list, document, rows, market, None),
        )
    });
}

#[test]
fn every_example_format_fits_the_schema_and_is_read() {
    let examples = fs::read_dir(contracts().join("format/examples")).unwrap();
    let mut read_any = false;
    for example in examples.map(|entry| entry.unwrap().path()) {
        let document = fs::read_to_string(&example).unwrap();
        let instance = serde_json::from_str(&document).unwrap();
        assert_fits("format/format.schema.json", None, &instance);
        let prepared = riffle_core_lists::format::read(&document);
        assert!(prepared.is_ok(), "{}: {prepared:?}", example.display());
        read_any = true;
    }
    assert!(read_any, "no example formats were found");
}

#[test]
fn searches_match_as_the_vectors_say() {
    run("query/vectors.jsonl", |vector| {
        let game = text(vector, "game");
        let (_, _, rows) = fixture(&game);
        judged(
            "matches",
            &riffle_core::search(game, text(vector, "query"), rows, None),
        )
    });
}

#[test]
fn search_datasets_are_joined_as_the_vectors_say() {
    run("query/dataset.jsonl", |vector| {
        let table = |key| typed(&vector[key]);
        judged(
            "search_dataset",
            &riffle_core::search_dataset(
                text(vector, "game"),
                None,
                table("items"),
                table("printings"),
                table("names"),
            ),
        )
    });
}

#[test]
fn lists_are_measured_as_the_vectors_say() {
    run("measures/vectors.jsonl", |vector| {
        match text(vector, "function").as_str() {
            "list_swaps" => judged("swaps", &riffle_core::list_swaps(typed(&vector["zones"]))),
            "list_shape" => judged("shape", &riffle_core::list_shape(typed(&vector["cards"]))),
            "shape_distance" => json!(riffle_core::shape_distance(
                typed(&vector["a"]),
                typed(&vector["b"])
            )),
            function => panic!("no function {function}"),
        }
    });
}

#[test]
fn rounds_are_paired_and_players_placed_as_the_vectors_say() {
    run("pairings/vectors.jsonl", |vector| {
        let (players, tables) = (typed(&vector["players"]), typed(&vector["tables"]));
        match text(vector, "function").as_str() {
            "pair_round" => judged("round", &riffle_core::pair_round(players, tables)),
            "standings" => judged("standings", &riffle_core::standings(players, tables)),
            function => panic!("no function {function}"),
        }
    });
}

#[test]
fn names_are_normalised_as_the_vectors_say() {
    run("names/vectors.jsonl", |vector| {
        let input = text(vector, "input");
        json!(match text(vector, "form").as_str() {
            "fold" => riffle_core::fold_name(input),
            "seed" => riffle_core::seed_name(input),
            "handle" => riffle_core::normalize_handle(input),
            form => panic!("no form {form}"),
        })
    });
}

#[test]
fn the_mathematics_gives_the_numbers_the_vectors_say() {
    run("math/vectors.jsonl", |vector| {
        let population = || number(vector, "population");
        let (successes, draws) = (|| number(vector, "successes"), || number(vector, "draws"));
        match text(vector, "function").as_str() {
            "draw" => {
                let wanted = number(vector, "wanted");
                judged(
                    "odds",
                    &riffle_core::draw(population(), successes(), draws(), wanted),
                )
            }
            "draw_table" => judged(
                "distribution",
                &riffle_core::draw_table(population(), successes(), draws()),
            ),
            "draw_groups" => {
                let groups: Vec<CardGroup> = typed(&vector["groups"]);
                judged(
                    "chance",
                    &riffle_core::draw_groups(population(), groups, draws()),
                )
            }
            "mulligans" => {
                let looks: Vec<Look> = typed(&vector["looks"]);
                let wanted = number(vector, "wanted");
                judged(
                    "mulligans",
                    &riffle_core::mulligans(population(), wanted, looks),
                )
            }
            "castable" => {
                let sources: Vec<Source> = typed(&vector["sources"]);
                let cost: Cost = typed(&vector["cost"]);
                let seen = number(vector, "seen");
                judged(
                    "castability",
                    &riffle_core::castable(population(), sources, cost, seen),
                )
            }
            "wilson" => {
                let count = |key| vector[key].as_u64().unwrap();
                judged(
                    "proportion",
                    &riffle_core::wilson(count("successes"), count("n")),
                )
            }
            function => panic!("no function {function}"),
        }
    });
}

/// The fixture index, built from its entries as any host builds one.
fn fixture_index() -> Vec<u8> {
    let fixture = read_json("recognition/index.json");
    let spec: IndexSpec = typed(&fixture["spec"]);
    let entries: Vec<IndexEntry> = typed(&fixture["entries"]);
    let built = riffle_core::build_index(spec, entries);
    assert_eq!(built.problems, Vec::new());
    built.bytes
}

#[test]
fn the_fixture_index_is_written_byte_for_byte() {
    let file = contracts().join("recognition/fixture.index");
    if blessing() && fs::read(&file).ok() != Some(fixture_index()) {
        fs::write(&file, fixture_index()).unwrap();
    }
    assert_eq!(fixture_index(), fs::read(&file).unwrap());
}

#[test]
fn cards_are_recognised_as_the_vectors_say() {
    let info = riffle_core::load_index("contract".to_owned(), fixture_index());
    judged("index_info", &info);
    assert_eq!((info.problems.len(), info.entries), (0, 7));
    run("recognition/vectors.jsonl", |vector| {
        let (signals, settings) = (typed(&vector["signals"]), typed(&vector["settings"]));
        let scan = riffle_core::recognize(
            "contract".to_owned(),
            text(vector, "fingerprint"),
            signals,
            settings,
        );
        let written: Value =
            serde_json::from_str(&riffle_core::scan_to_json(scan.clone())).unwrap();
        assert_eq!(written, serde_json::to_value(&scan).unwrap());
        judged("scan", &scan)
    });
    assert!(riffle_core::unload_index("contract".to_owned()));
}

#[test]
fn printed_text_is_read_as_the_vectors_say() {
    run("recognition/printed-text.jsonl", |vector| {
        let signals = riffle_core::read_printed(text(vector, "game"), typed(&vector["lines"]));
        serde_json::to_value(signals).unwrap()
    });
}

#[test]
fn thresholds_are_measured_as_the_vectors_say() {
    run("recognition/calibration.jsonl", |vector| {
        judged(
            "calibration",
            &riffle_core::calibrate(typed(&vector["probes"])),
        )
    });
}

#[test]
fn photos_are_read_as_the_vectors_say() {
    riffle_core::load_index("fixture".to_owned(), fixture_index());
    run("recognition/photos.jsonl", |vector| {
        let picture = text(vector, "picture").into_bytes();
        let reading = match text(vector, "function").as_str() {
            "fingerprint_picture" => {
                riffle_core::fingerprint_picture(text(vector, "method"), picture)
            }
            "read_photo" => {
                riffle_core::read_photo(text(vector, "index"), picture, typed(&vector["lines"]))
            }
            function => panic!("no function {function}"),
        };
        judged("photo_reading", &reading)
    });
    riffle_core::unload_index("fixture".to_owned());
}

/// Open what a vector seals, through the function it names.
fn open(vector: &Value) -> Opened {
    let arguments = &vector["arguments"];
    let argument = |key| text(arguments, key);
    match text(vector, "function").as_str() {
        "unlock_by_recovery" => riffle_core::unlock_by_recovery(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            argument("words"),
        ),
        "recovery_words" => riffle_core::recovery_words(
            argument("user_id"),
            argument("key_id"),
            argument("master_key"),
            argument("recovery_wrapped_by_master"),
        ),
        "unlock_by_prf" => riffle_core::unlock_by_prf(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            argument("prf_output"),
            argument("credential_id"),
        ),
        "unlock_by_passphrase" => riffle_core::unlock_by_passphrase(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            typed(&arguments["kdf_params"]),
            argument("passphrase"),
        ),
        "unlock_by_approval" => riffle_core::unlock_by_approval(
            argument("user_id"),
            argument("request_id"),
            argument("approval"),
            argument("device_secret_key"),
        ),
        "unwrap_space_key" => riffle_core::unwrap_space_key(
            argument("space_id"),
            argument("key_id"),
            argument("master_key"),
            argument("wrapped"),
        ),
        "decrypt_row" => riffle_core::decrypt_row(
            typed(&arguments["keys"]),
            argument("key_id"),
            argument("space_id"),
            argument("row_id"),
            number(arguments, "version"),
            argument("ciphertext"),
        ),
        function => panic!("no function {function}"),
    }
}

#[test]
fn what_was_sealed_opens_as_the_vectors_say() {
    run("crypto/vectors.jsonl", |vector| {
        judged("opened", &open(vector))
    });
}

/// Make an account's keys here and seal each of them, as vectors any binding can open.
fn sealed_here() -> Vec<Value> {
    let name = |part: &str| format!("{part}, made by rust");
    let (user, space, row, request) = (name("user"), name("space"), name("row"), name("request"));
    let account = riffle_core::new_account(user.clone());
    judged("new_account", &account);
    let (master, keys) = (account.master_key.unwrap(), account.keys.unwrap());
    let key_id = keys.key_id;

    let prf = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
    let by_prf = riffle_core::wrap_by_prf(
        user.clone(),
        key_id.clone(),
        master.clone(),
        prf.to_owned(),
        "credential".to_owned(),
    );
    judged("sealed", &by_prf);
    let passphrase = name("a passphrase");
    let by_passphrase = riffle_core::wrap_by_passphrase(
        user.clone(),
        key_id.clone(),
        master.clone(),
        passphrase.clone(),
    );
    judged("passphrase_wrap", &by_passphrase);
    let device = riffle_core::new_device_keys();
    judged("device_keys", &device);
    let approval = riffle_core::approve_device(
        user.clone(),
        request.clone(),
        master.clone(),
        device.public_key.unwrap(),
    );
    let made = riffle_core::new_space_key(space.clone(), master.clone());
    judged("new_space_key", &made);
    let space_key = made.key.unwrap();
    let contents = r#"{"sealed_by":"rust"}"#;
    let sealed_row = riffle_core::encrypt_row(
        space_key.clone(),
        space.clone(),
        row.clone(),
        3,
        contents.to_owned(),
    );

    let sealed = [
        (
            "unlock_by_recovery",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": keys.wrapped_by_recovery,
                "words": account.recovery_words,
            }),
            &master,
        ),
        (
            "unlock_by_prf",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": by_prf.sealed,
                "prf_output": prf, "credential_id": "credential",
            }),
            &master,
        ),
        (
            "unlock_by_passphrase",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": by_passphrase.sealed,
                "kdf_params": by_passphrase.kdf_params, "passphrase": passphrase,
            }),
            &master,
        ),
        (
            "unlock_by_approval",
            json!({
                "user_id": user, "request_id": request, "approval": approval.sealed,
                "device_secret_key": device.secret_key,
            }),
            &master,
        ),
        (
            "unwrap_space_key",
            json!({
                "space_id": space, "key_id": space_key.key_id, "master_key": master,
                "wrapped": made.wrapped_by_master,
            }),
            &space_key.key,
        ),
        (
            "decrypt_row",
            json!({
                "keys": [space_key], "key_id": space_key.key_id, "space_id": space,
                "row_id": row, "version": 3, "ciphertext": sealed_row.sealed,
            }),
            &contents.to_owned(),
        ),
    ];
    let vector = |(function, arguments, opened): &(&str, Value, &String)| json!({"function": function, "arguments": arguments, "expected": {"opened": opened}});
    sealed.iter().map(vector).collect()
}

#[test]
fn what_any_binding_sealed_opens_here() {
    let folder = out().join("sealed");
    let lines: String = sealed_here()
        .iter()
        .map(|vector| format!("{vector}\n"))
        .collect();
    fs::write(folder.join("rust.jsonl"), lines).unwrap();

    for file in fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
    {
        for line in fs::read_to_string(&file).unwrap().lines() {
            let vector: Value = serde_json::from_str(line).unwrap();
            assert_eq!(
                judged("opened", &open(&vector)),
                vector["expected"],
                "{}, sealed in {}",
                vector["function"],
                file.display()
            );
        }
    }
}

#[test]
fn the_sample_arena_log_is_read_as_the_contract_says() {
    let log = fs::read(contracts().join("imports/arena/sample.log")).unwrap();
    let read = riffle_core::parse_arena_log(log);
    let written: Value =
        serde_json::from_str(&riffle_core::game_log_to_json(read.clone())).unwrap();
    assert_eq!(written, serde_json::to_value(&read).unwrap());
    held("imports/arena/sample.json", &judged("game_log", &read));
}

/// A vector's operations, each as a device applies it.
fn operations(vector: &Value) -> Vec<Operation> {
    let operation = |held: &Value| Operation {
        entity: text(held, "entity"),
        row_id: held["row_id"].as_str().map(str::to_owned),
        operation: text(held, "operation"),
        fields: held["fields"].to_string(),
    };
    vector["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(operation)
        .collect()
}

#[test]
fn operations_are_applied_all_or_none_as_the_vectors_say() {
    run("sync/apply-all.jsonl", |vector| {
        let database = out()
            .join("apply-all-rust.db")
            .to_string_lossy()
            .into_owned();
        let path = || database.clone();
        riffle_core::sync_sign_out(path());
        riffle_core::sync_begin(path(), text(vector, "space_id"));
        let applied = riffle_core::sync_apply_all(path(), operations(vector));
        let held: Vec<String> = riffle_core::sync_rows(path(), text(vector, "entity"))
            .rows
            .into_iter()
            .map(|row| row.id)
            .collect();
        let queued = riffle_core::sync_status(path()).queued;
        assert_eq!(
            usize::try_from(queued).unwrap(),
            held.len(),
            "every row held is queued, and only those"
        );
        riffle_core::sync_sign_out(path());
        json!({"applied": judged("applied_all", &applied), "held": held})
    });
}

#[test]
fn a_round_of_sync_goes_as_the_contract_says() {
    let round = read_json("sync/round.json");
    let database = out().join("round-rust.db").to_string_lossy().into_owned();
    let path = || database.clone();
    assert_eq!(riffle_core::sync_sign_out(path()).problems, Vec::new());
    let keyring = || typed::<Keyring>(&round["keyring"]);
    let space = text(&round, "space_id");

    let begun = riffle_core::sync_begin(path(), space.clone());
    assert_eq!((begun.state, begun.problems.len()), (SyncState::Idle, 0));

    // The person makes a row, and the device sends it sealed for its place.
    let (mine, theirs) = (&round["mine"], &round["theirs"]);
    let operation = Operation {
        entity: text(mine, "entity"),
        row_id: Some(text(mine, "row_id")),
        operation: text(mine, "operation"),
        fields: mine["fields"].to_string(),
    };
    let applied = riffle_core::sync_apply(path(), operation);
    judged("applied", &applied);
    assert_eq!(applied.row_id, Some(text(mine, "row_id")));
    let outgoing = riffle_core::sync_outgoing(path(), keyring(), "contract".to_owned(), 10);
    judged("outgoing", &outgoing);
    let [change] = outgoing.changes.as_slice() else {
        panic!("one change was expected: {outgoing:?}");
    };
    assert_eq!(change.protocol_version, riffle_core::sync_protocol());
    let sent = riffle_core::decrypt_row(
        keyring().keys,
        change.key_id.clone().unwrap(),
        space.clone(),
        change.row_id.clone(),
        1,
        change.payload.clone().unwrap(),
    );
    let sent: Value = serde_json::from_str(&sent.opened.unwrap()).unwrap();
    assert_eq!(sent, mine["fields"]);

    // The service accepts it, and then gives a row another device made.
    let accepted = Answer {
        change_id: change.change_id.clone(),
        kind: AnswerKind::Accepted,
        number: Some(1),
        version: Some(1),
        key_id: None,
        payload: None,
        code: None,
    };
    let settled = riffle_core::sync_settle(path(), keyring(), vec![accepted]);
    assert_eq!((settled.queued, settled.problems.len()), (0, 0));
    let key = keyring().keys.remove(0);
    let sealed = riffle_core::encrypt_row(
        key.clone(),
        space,
        text(theirs, "row_id"),
        1,
        theirs["record"].to_string(),
    );
    let pulled = Pulled {
        kind: PullKind::Changes,
        number: 2,
        changes: vec![AcceptedChange {
            number: 2,
            entity: text(theirs, "entity"),
            row_id: text(theirs, "row_id"),
            version: 1,
            operation: text(theirs, "operation"),
            key_id: Some(key.key_id),
            payload: sealed.sealed,
            protocol_version: riffle_core::sync_protocol(),
        }],
    };
    let progress = riffle_core::sync_checkpoint(path(), keyring(), pulled);
    judged("progress", &progress);
    assert_eq!((progress.applied, progress.problems.len()), (2, 0));

    // Both rows are held, and the device's digests agree with themselves.
    let rows = riffle_core::sync_rows(path(), text(mine, "entity"));
    let digests = riffle_core::sync_digests(path());
    let mut held_rows = judged("rows", &rows);
    for row in held_rows["rows"].as_array_mut().unwrap() {
        row["record"] = serde_json::from_str(row["record"].as_str().unwrap()).unwrap();
    }
    let expected =
        json!({"rows": held_rows["rows"], "digests": judged("verification", &digests)["entities"]});
    if blessing() {
        if expected != round["expected"] {
            let text = with_expected(&read("sync/round.json"), &expected, Some("  "));
            fs::write(contracts().join("sync/round.json"), text + "\n").unwrap();
        }
    } else {
        assert_eq!(expected, round["expected"]);
    }
    let verified = riffle_core::sync_verify(path(), digests.entities);
    assert!(verified.matches && verified.problems.is_empty());
    assert_eq!(riffle_core::sync_notices(path()).notices, Vec::new());

    // Signing out leaves nothing behind.
    assert_eq!(riffle_core::sync_sign_out(path()).problems, Vec::new());
    assert!(!Path::new(&database).exists());
}
