//! `riffle-parse release`: a catalog's faces in, one document to an item out.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn riffle_parse(arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_riffle-parse"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("riffle-parse starts");
    let mut stdin = child.stdin.take().expect("riffle-parse reads its input");
    stdin
        .write_all(input.as_bytes())
        .expect("the input is written");
    drop(stdin);
    child.wait_with_output().expect("riffle-parse finishes")
}

#[test]
fn each_item_gets_one_document_naming_the_lines_not_read() {
    let faces = [
        json!({"item_id": "lotus", "face": 0, "game_id": "mtg", "name": "Black Lotus",
            "type_line": "Artifact", "cost": "{0}",
            "rules_text": "{T}, Sacrifice Black Lotus: Add three mana of any one color."}),
        json!({"item_id": "bolt", "face": 0, "game_id": "mtg", "name": "Lightning Bolt",
            "type_line": "Instant", "cost": "{R}", "power": null,
            "rules_text": "Lightning Bolt deals 3 damage to any target."}),
        json!({"item_id": "fire-ice", "face": 1, "game_id": "mtg", "name": "Ice",
            "type_line": "Instant", "cost": "{1}{U}", "rules_text": "Tap target permanent."}),
        json!({"item_id": "fire-ice", "face": 0, "game_id": "mtg", "name": "Fire",
            "type_line": null, "cost": "{1}{R}", "rules_text": null}),
        json!({"item_id": "bears", "face": 0, "game_id": "mtg", "name": "Grizzly Bears",
            "type_line": "Creature — Bear", "cost": "{1}{G}", "rules_text": null,
            "power": "2", "toughness": "2"}),
    ];
    let input: String = faces.iter().map(|face| format!("{face}\n\n")).collect();
    let output = riffle_parse(&["release"], &input);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let released: Vec<Value> = String::from_utf8(output.stdout)
        .expect("the output is text")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is a JSON object"))
        .collect();
    let read: Vec<(&str, &str, &str, Value)> = released
        .iter()
        .map(|item| {
            assert_eq!(item["parser_version"], riffle_engine_parser::VERSION);
            let document = &item["document"];
            assert_eq!(document["parser_version"], item["parser_version"]);
            let unread = document.get("unread").cloned().unwrap_or(json!([]));
            assert_eq!(unread, item["unread"]);
            (
                document["item_id"].as_str().unwrap(),
                document["behaviour"]["name"].as_str().unwrap(),
                document["source"].as_str().unwrap(),
                item["unread"].clone(),
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("bears", "Grizzly Bears", "parsed", json!([])),
            ("bolt", "Lightning Bolt", "parsed", json!([])),
            (
                "fire-ice",
                "Fire // Ice",
                "needs_engine_change",
                json!(["a card of more than one face"])
            ),
            (
                "lotus",
                "Black Lotus",
                "needs_engine_change",
                json!(["{T}, Sacrifice Black Lotus: Add three mana of any one color."])
            ),
        ]
    );
    assert_eq!(released[0]["document"]["behaviour"]["power"], 2);
}

#[test]
fn input_it_cannot_read_is_refused() {
    let unknown = riffle_parse(&["release", "faces.jsonl"], "");
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).starts_with("usage: riffle-parse"));

    let broken = riffle_parse(&["release"], "{\"item_id\": \"bolt\"}\nnot a face\n");
    assert_eq!(broken.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&broken.stderr).starts_with("line 1: "));
}
