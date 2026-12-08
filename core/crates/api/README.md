# riffle-core-api

The plain data that crosses from Riffle's core into every host language: Python, TypeScript, Swift, and Kotlin.

Every type is a record or an enumeration of strings, numbers, lists, and maps, defined once with the `record!` and `choice!` macros. Nothing here has a lifetime, a generic parameter, a trait object, a pointer, or a callback, so a value means the same in every language. The `python`, `uniffi`, and `wasm` features add each binding generator's marks; with none of them the crate is serde types and nothing else, and it has no unsafe code.

## What is here

- The results every rule crate returns. Each names the core's version in its `stamp`, and the release it read when it read one (ADR 0027).
- `Problem` and `QueryError`: what went wrong, as a code and parameters, never prose. `Code` lists every code with its severity and parameters.
- `to_json` and `from_json`: the JSON form the contracts describe, compact and with every map's keys in order, so equal values give equal bytes in every build.
- `bytes_to_text` and `text_to_bytes`: bytes as they cross, in base64url without padding.

## The codes

`Code` in `src/codes.rs`, the published list in `core/contracts/results/codes.json`, and the English messages in `core/messages/en.json` are one list. `message` in `src/words.rs` fills a problem's message in for a language, falling back to English and then to the code: it reads the ICU MessageFormat the messages use (arguments, `plural` with `#`, `select`, and quoting), writes a number grouped and to at most three places, and every binding and app shows a problem's words through it. `tests/codes.rs` holds them equal and checks that each message uses only its code's parameters. A new code is added to all three at once.
