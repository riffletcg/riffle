# riffle-core-recognition

Recognition's decision rule and the lookup in a game's index of fingerprints.

A host photographs a card, makes a fingerprint of the picture, and reads what text it can. This crate takes the fingerprint and the readings, looks them up in the game's index, and answers one of three things: accept the best candidate, ask the person to choose, or refuse. It does not read text, and the only fingerprint it makes is by `exact-bytes-1`, the SHA-256 of a picture's file; a host makes any other, so the decision is not tied to a method for either. What it does with the text a host read is its own: it takes each game's printed code, number, and language from the lines, by one rule on every platform.

It also holds the two other rules every app must share: when a card in view counts as a new scan of a stack, and how an index's threshold and margin are measured on labelled cards, by the same rule a scan is decided by.

The format of an index and the whole of the rule are in `core/contracts/recognition/index.md`, with vectors beside it.

## What is data and what is code

The threshold a score must reach, the margin the best candidate must lead by, the weight of each reading, and whether a printed code vetoes other printings are in the index's metadata. They are measured on labelled photographs when the index is built. None of them is a constant here, and an index built with different numbers is decided differently by the same code.

## Use

```rust
use riffle_core_recognition::{load, recognize};

let info = load("mtg", bytes);
let scan = recognize("mtg", &fingerprint, &signals, &settings);
```

- `load(name, bytes)` keeps an index in memory under a name. `open(name, path)` maps an index file instead, so its pages are read as the search touches them; the file must not change while it is loaded. `unload(name)` forgets it, and says whether there was one.
- `recognize(name, fingerprint, signals, settings)` decides one scan. The fingerprint is base64url text without padding.
- `build(spec, entries)` writes an index.
- `read_printed(game, lines)` takes the code, number, and language a game prints from the lines a text reader found.
- `read_photo(name, photo, lines)` makes a photograph's fingerprint by the method the index under a name was made by, and reads its lines for the index's game. `fingerprint_picture(method, picture)` makes a fingerprint by a named method alone. A method the crate cannot make, such as one that needs Apple's Vision, is refused with `recognition.method_unknown`.
- `start_stack(steady_frames)`, `see_frame(count, card, offered)`, and `tap_frame(count, offered)` count a stack frame by frame: a host carries the count from one frame to the next and acts on a frame when it `counts`.
- `calibrate(probes)` measures a threshold and a margin on labelled cards.
- `index::{Layout, Index}` and `decide` are the same lookup over bytes the caller holds, for Rust callers.

In a browser there is no file to map, so `open` reads the file through whatever file system the build has, and a page gives the bytes to `load`.

## Measurements

The search is one pass over every fingerprint. The table is from `cargo run --release -p riffle-core-recognition --example measure` on an Apple M4 Max, one thread, with made-up catalogs whose identifiers are 36 characters long. Every scan read a code and a number, so the whole rule ran for every entry.

| Entries | Fingerprint | Compared by | File | Load | One scan |
| ---: | ---: | --- | ---: | ---: | ---: |
| 10,000 | 8 bytes | hamming | 0.9 MB | 0.1 ms | 0.06 ms |
| 30,000 | 8 bytes | hamming | 2.8 MB | 0.1 ms | 0.12 ms |
| 100,000 | 8 bytes | hamming | 9.2 MB | 0.4 ms | 0.39 ms |
| 300,000 | 8 bytes | hamming | 27.6 MB | 1.2 ms | 1.19 ms |
| 10,000 | 32 bytes | hamming | 1.2 MB | 0.0 ms | 0.05 ms |
| 30,000 | 32 bytes | hamming | 3.5 MB | 0.1 ms | 0.14 ms |
| 100,000 | 32 bytes | hamming | 11.6 MB | 0.4 ms | 0.45 ms |
| 300,000 | 32 bytes | hamming | 34.8 MB | 1.4 ms | 1.34 ms |
| 10,000 | 128 bytes | cosine | 2.1 MB | 0.0 ms | 0.26 ms |
| 30,000 | 128 bytes | cosine | 6.4 MB | 0.1 ms | 0.81 ms |
| 100,000 | 128 bytes | cosine | 21.2 MB | 0.4 ms | 2.71 ms |
| 300,000 | 128 bytes | cosine | 63.6 MB | 1.5 ms | 8.22 ms |
| 10,000 | 256 bytes | cosine | 3.4 MB | 0.0 ms | 0.46 ms |
| 30,000 | 256 bytes | cosine | 10.2 MB | 0.1 ms | 1.38 ms |
| 100,000 | 256 bytes | cosine | 34.0 MB | 0.4 ms | 4.54 ms |
| 300,000 | 256 bytes | cosine | 102.0 MB | 1.9 ms | 13.59 ms |

How to read it: "Load" is the time to check a whole file before its first scan, and "One scan" is the mean of 50 decisions against it. "File" is what a device stores, and an index that is mapped is also at most what a scan brings into memory.

What the table does not say:

- The four sizes and the four fingerprint widths were chosen to bracket what a game might need. No real catalog was indexed, and no fingerprint method has been chosen, so no row is a real index.
- The times are from a desktop processor. Nothing was measured on a phone or in a browser, and no budget for either has been set to hold them against.
- Most of a small index is identifiers: with 8-byte fingerprints, about 80 of each entry's 92 bytes are the product's and the illustration's identifiers and the entry's six string numbers. Shorter identifiers make a smaller file.
