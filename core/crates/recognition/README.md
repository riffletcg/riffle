# riffle-core-recognition

Recognition's decision rule and the lookup in a game's index of fingerprints.

A host photographs a card, makes a fingerprint of the picture, and reads what text it can. This crate takes the fingerprint and the readings, looks them up in the game's index, and answers one of three things: accept the best candidate, ask the person to choose, or refuse. It does not read text. It makes fingerprints by two methods: `exact-bytes-1`, the SHA-256 of a picture's file, and `card-dct256-1`, a perceptual hash of the card in a photograph, flattened by the four corners the host's card finder gives. A host makes any other, such as Apple's Vision feature print, so the decision is not tied to a method. What it does with the text a host read is its own: it takes each game's printed code, number, and language from the lines, by one rule on every platform.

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

- `load(name, bytes)` keeps an index in memory under a name. `open(name, path)` reads an index file whole and loads it the same way. A file is read rather than mapped: every scan touches every fingerprint, so a mapping would save no memory, and a file cut short while mapped would stop the program instead of being refused. `unload(name)` forgets it, and says whether there was one.
- `recognize(name, fingerprint, signals, settings)` decides one scan. The fingerprint is base64url text without padding.
- `build(spec, entries)` writes an index.
- `read_printed(game, lines)` takes the code, number, and language a game prints from the lines a text reader found.
- `read_photo(name, photo, lines)` makes a photograph's fingerprint from its file by the method the index under a name was made by, and reads its lines for the index's game. `read_card(name, card, lines)` does the same from the picture's pixels and the card's corners. `fingerprint_picture(method, picture)` and `fingerprint_card(method, card)` make a fingerprint by a named method alone. A method the crate cannot make, such as one that needs Apple's Vision, is refused with `recognition.method_unknown`, and a method given the other kind of picture with `recognition.picture_kind`.
- `start_stack(steady_frames)`, `see_frame(count, card, offered)`, and `tap_frame(count, offered)` count a stack frame by frame: a host carries the count from one frame to the next and acts on a frame when it `counts`.
- `calibrate(probes)` measures a threshold and a margin on labelled cards.
- `index::{Layout, Index}` and `decide` are the same lookup over bytes the caller holds, for Rust callers.

In a browser `open` reads the file through whatever file system the build has, and a page gives the bytes to `load`.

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

How to read it: "Load" is the time to check a whole file before its first scan, and "One scan" is the mean of 50 decisions against it. "File" is what a device stores, and also what a loaded index holds in memory.

What the table does not say:

- The four sizes and the four fingerprint widths were chosen to bracket what a game might need. No real catalog was indexed, and no fingerprint method has been chosen, so no row is a real index.
- The times are from a desktop processor. Nothing was measured on a phone or in a browser, and no budget for either has been set to hold them against.
- Most of a small index is identifiers: with 8-byte fingerprints, about 80 of each entry's 92 bytes are the product's and the illustration's identifiers and the entry's six string numbers. Shorter identifiers make a smaller file.

## How far `card-dct256-1` moves in a photograph

`card-dct256-1` is the method every platform can make, so one index serves the iPhone, Android, and the browser. Its steps are in `core/contracts/recognition/index.md`, and why it is a DCT hash of 256 bits, with the sources, is in `src/perceptual.rs`. In short: the low frequencies of the discrete cosine transform hold a card's broad layout and colour masses, which survive blur, resampling, noise, and a change of brightness, where a difference hash's bits on a card's flat frame are decided by noise.

The table is from `cargo run --release -p riffle-core-recognition --example robustness`. It draws 200 cards that share one layout and differ in the colour of their frame, the shapes of their art, and the length of their lines of text (`tests/drawn/mod.rs`), fingerprints each straight on as an index would, and photographs each on a table under one condition at a time, in a frame of 600 by 800 pixels. A distance is the share of the 256 bits that differ, so a likeness of 0.8 is a distance of 0.2. "Least lead" is the smallest gap, over the 200 photographs, between the nearest other card's distance and the card's own.

Different cards, straight on, differ by at least 0.211 (1st percentile 0.273, median 0.359).

| Photographed | Mean distance to its own card | 95th percentile | Most | Nearest to its own | Least lead |
| --- | ---: | ---: | ---: | ---: | ---: |
| straight on | 0.012 | 0.023 | 0.039 | 200 of 200 | 0.188 |
| turned 15° | 0.012 | 0.023 | 0.031 | 200 of 200 | 0.188 |
| turned 40° | 0.012 | 0.023 | 0.039 | 200 of 200 | 0.188 |
| tilted, top 15% narrower | 0.012 | 0.023 | 0.039 | 200 of 200 | 0.195 |
| small, 40% of the frame | 0.012 | 0.023 | 0.039 | 200 of 200 | 0.195 |
| blurred, radius 2 | 0.013 | 0.023 | 0.047 | 200 of 200 | 0.188 |
| blurred, radius 4 | 0.014 | 0.023 | 0.039 | 200 of 200 | 0.188 |
| dim, 60% light | 0.012 | 0.023 | 0.031 | 200 of 200 | 0.188 |
| tone curve, gamma 1.5 | 0.038 | 0.062 | 0.094 | 200 of 200 | 0.156 |
| uneven light, 40% darker across | 0.054 | 0.078 | 0.102 | 200 of 200 | 0.156 |
| noise, σ 8 | 0.013 | 0.023 | 0.039 | 200 of 200 | 0.188 |
| corners missed by 1% | 0.057 | 0.094 | 0.141 | 200 of 200 | 0.125 |
| corners missed by 2% | 0.104 | 0.156 | 0.195 | 200 of 200 | 0.086 |
| corners missed by 3% | 0.138 | 0.203 | 0.242 | 200 of 200 | 0.055 |
| all at once | 0.095 | 0.141 | 0.164 | 200 of 200 | 0.125 |

"Corners missed" moves each corner the finder gives by up to that share of the card's width, in a random direction; "all at once" turns the card 12°, tilts it 10%, shrinks it to 60% of the frame, dims it to 75%, bends the tone curve to 1.2, shades it 30% across, blurs it by 2, adds noise of 5, and misses the corners by 1.5%.

What it says: once the card is found, turning, tilting, size, blur, dimming, and noise barely move the hash, because the perspective is undone before it is made. Uneven light and the tone curve move it a little. The finder's accuracy matters most: every photograph whose corners are within 2% of the card's width is closer than 0.2 to its own card, and every other card is further than 0.21, so on these cards a likeness threshold of 0.8 with a margin of 0.05 accepts each photograph as its own and nothing else. The tests use those numbers.

Before choosing, cards drawn the same way were measured, by a variant of the example, with other hashes. A difference hash of 128 bits (8 by 8, across and down) moved by 0.064 on a card turned 15° and 0.070 under noise, against 0.013 for this hash, because resampling and noise decide its bits on flat areas. A DCT hash of 8 by 8 frequencies left different cards as little as 0.127 apart, and one of 12 by 12 as little as 0.182, with no gain in robustness. A difference hash and a DCT hash joined did no better than the DCT hash alone.

What the table does not say:

- The cards are drawn. Real cards share far more of their layout than these, a real catalog holds tens of thousands of them, and many printings share their art; the text read from the card tells those apart. A threshold and a margin for real cards are measured on labelled photographs with `riffle-index` (`ios/`), and no such measurement has been made yet.
- The photographs are drawn too: no lens, glare, sleeve, foil, motion, or compression.
- The finders' own accuracy on real photographs, Vision's on the iPhone and the scan module's on Android, has not been measured.
