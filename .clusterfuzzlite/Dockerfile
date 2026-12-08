# OSS-Fuzz's image for Rust: clang, libFuzzer, and cargo-fuzz. It is named by tag, since pinning it
# by digest needs a pull; Renovate pins it by digest on its first run.
FROM gcr.io/oss-fuzz-base/base-builder-rust

# zip packs each target's committed corpus into the seed corpus ClusterFuzzLite starts from.
RUN apt-get update && apt-get install -y --no-install-recommends zip && rm -rf /var/lib/apt/lists/*

# The image's own nightly is older than the rust-version the core's and the engine's crates
# declare. cargo-fuzz needs a nightly for its sanitizer flags, so this is one newer than
# rust-toolchain.toml's stable release; move it on when that file moves.
RUN rustup toolchain install nightly-2026-12-07 --profile minimal
ENV RUSTUP_TOOLCHAIN=nightly-2026-12-07

COPY . $SRC/riffle
WORKDIR $SRC/riffle
COPY .clusterfuzzlite/build.sh $SRC/
