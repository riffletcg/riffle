//! The codes in the source, the codes the results contract publishes, and the English
//! messages are one list.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use riffle_core_api::{Code, to_json};
use serde_json::{Value, json};

fn read(path: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_contract_publishes_every_code_as_the_source_defines_it() {
    let defined: Vec<Value> = Code::ALL
        .iter()
        .map(|code| {
            let severity: Value = serde_json::from_str(&to_json(&code.severity())).unwrap();
            json!({"code": code.as_str(), "severity": severity, "params": code.params()})
        })
        .collect();
    assert_eq!(read("contracts/results/codes.json"), Value::Array(defined));
}

#[test]
fn every_code_has_an_english_message_that_uses_only_its_parameters() {
    let messages = read("messages/en.json");
    let messages = messages.as_object().unwrap();
    let codes: Vec<&str> = Code::ALL.iter().map(|code| code.as_str()).collect();
    assert_eq!(
        messages.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        codes.iter().copied().collect()
    );
    for code in Code::ALL {
        let message = messages[code.as_str()].as_str().unwrap();
        let mut used = BTreeSet::new();
        arguments(&mut message.chars().peekable(), &mut used);
        let known: BTreeSet<String> = code
            .params()
            .iter()
            .map(|param| (*param).to_owned())
            .collect();
        assert!(
            used.is_subset(&known),
            "{}: {used:?} is not within {known:?}",
            code.as_str()
        );
    }
}

/// Collect the argument names of an ICU message: `{name}` and `{name, kind, key {message} …}`,
/// where each nested message may hold arguments of its own.
fn arguments(chars: &mut std::iter::Peekable<std::str::Chars>, used: &mut BTreeSet<String>) {
    while let Some(c) = chars.next() {
        match c {
            '}' => return,
            '{' => {
                let mut head = String::new();
                while let Some(c) = chars.next_if(|c| *c != '{' && *c != '}') {
                    head.push(c);
                }
                used.insert(head.split(',').next().unwrap_or("").trim().to_owned());
                // What follows the head is either the closing brace or the nested messages.
                while chars.peek() == Some(&'{') {
                    chars.next();
                    arguments(chars, used);
                    while chars.next_if(|c| *c != '{' && *c != '}').is_some() {}
                }
                assert_eq!(chars.next(), Some('}'), "an argument is never closed");
            }
            _ => {}
        }
    }
}
