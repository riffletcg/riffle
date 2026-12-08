#!/bin/bash -eu
# Build every cargo-fuzz target of the core and the engine into $OUT, named for its product, with
# its committed corpus, where it has one, as its seed corpus. A target listed in either fuzz
# crate's Cargo.toml is picked up without a change here.

for product in core engine; do
  cd "$SRC/riffle/$product"
  cargo fuzz build -O
  release=fuzz/target/x86_64-unknown-linux-gnu/release
  for target in $(cargo fuzz list); do
    cp "$release/$target" "$OUT/${product}_$target"
    if [ -d "fuzz/corpus/$target" ]; then
      zip -jq "$OUT/${product}_${target}_seed_corpus.zip" "fuzz/corpus/$target"/*
    fi
  done
done
