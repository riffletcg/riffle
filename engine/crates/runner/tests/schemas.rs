//! Every contract's schema is the one the types it describes give: the behaviour
//! language's, the observation contract's, and the experiment definition's.

use std::path::PathBuf;

use riffle_engine::environment::encoding;
use riffle_engine_runner::{GAMES, definition};
use serde_json::Value;

/// Each schema's file, from the engine's folder, with the schema its types give.
fn schemas() -> [(&'static str, Value); 3] {
    let encoded: Vec<&str> = (GAMES.iter())
        .filter(|played| played.encoding.is_some())
        .map(|played| played.game())
        .collect();
    [
        (
            "contracts/behaviours/behaviour.schema.json",
            riffle_engine::language::schema(),
        ),
        (
            "contracts/observation/observation.schema.json",
            encoding::schema(&encoded),
        ),
        ("contracts/experiment.schema.json", definition::schema()),
    ]
}

/// Run with `RIFFLE_WRITE_SCHEMA=1` to write the files after a type they describe has
/// changed.
#[test]
fn each_schema_file_is_the_one_its_types_give() {
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, schema) in schemas() {
        let path = engine.join(file);
        let written = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        if std::env::var_os("RIFFLE_WRITE_SCHEMA").is_some() {
            std::fs::write(&path, &written).unwrap();
        }
        let kept = std::fs::read_to_string(&path).unwrap();
        assert!(
            kept == written,
            "engine/{file} is not what its types give; run this test with \
             RIFFLE_WRITE_SCHEMA=1 to write it again"
        );
        println!("✓ engine/{file} is the one its types give.");
    }
}
