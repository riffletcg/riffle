#!/bin/bash -eu
# Build every cargo-fuzz target of the core and the engine into $OUT, named for its product, with
# its committed corpus, where it has one, as its seed corpus. A target listed in either fuzz
# crate's Cargo.toml is picked up without a change here. Neither product folder has a Cargo.toml
# of its own (the repository root holds the one workspace), so each fuzz crate is named by
# --fuzz-dir: cargo-fuzz would otherwise look for it beside that root manifest.

for product in core engine; do
  cd "$SRC/riffle/$product"
  cargo fuzz build -O --fuzz-dir fuzz
  release=fuzz/target/x86_64-unknown-linux-gnu/release
  for target in $(cargo fuzz list --fuzz-dir fuzz); do
    cp "$release/$target" "$OUT/${product}_$target"
    if [ -d "fuzz/corpus/$target" ]; then
      zip -jq "$OUT/${product}_${target}_seed_corpus.zip" "fuzz/corpus/$target"/*
    fi
  done
done
