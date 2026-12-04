# The service's image: the one binary `riffle-service`, built so that the same commit
# gives the same image.
#
# Build it from the repository root, where the Cargo workspace is:
#
#   docker buildx build --file service/Dockerfile \
#     --build-arg SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)" \
#     --output type=image,name=riffle-service,rewrite-timestamp=true .
#
# Three things make the build repeatable. Both base images are named by digest, so the
# compiler and the runtime never change unnoticed. Cargo builds from the lock file and the
# prepared query data, with no network beyond the locked crates and no database. Every
# timestamp is the commit's: `SOURCE_DATE_EPOCH` dates the image, and `rewrite-timestamp`
# dates the files in its layers.

# PLACEHOLDER DIGESTS. The two values below are not real, and a build that uses them stops
# at the first step because no such image exists. Replace each with the digest of the image
# it names, read from the registry and written here so that it is reviewed like any other
# change:
#
#   docker buildx imagetools inspect docker.io/library/rust:1.100.1-slim-trixie --format '{{.Manifest.Digest}}'
#   docker buildx imagetools inspect gcr.io/distroless/cc-debian13:nonroot --format '{{.Manifest.Digest}}'
#
# The runtime's Debian release must be the build image's, because the binary links to the
# C library it was built against.
ARG RUST_VERSION=1.100.1
ARG RUST_DIGEST=sha256:0000000000000000000000000000000000000000000000000000000000000000
ARG RUNTIME_DIGEST=sha256:0000000000000000000000000000000000000000000000000000000000000000

FROM docker.io/library/rust:${RUST_VERSION}-slim-trixie@${RUST_DIGEST} AS build

ARG RUST_VERSION
ARG SOURCE_DATE_EPOCH=0

# The image is the toolchain: rustup must not fetch the extra targets and components that
# `rust-toolchain.toml` lists for other builds. The queries are checked against the data in
# each crate's `.sqlx` folder, so no database is needed. The path prefixes are rewritten so
# that no path of the build machine reaches the binary.
ENV RUSTUP_TOOLCHAIN=${RUST_VERSION} \
    SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH} \
    SQLX_OFFLINE=true \
    CARGO_INCREMENTAL=0 \
    RUSTFLAGS="--remap-path-prefix=/build=. --remap-path-prefix=/usr/local/cargo=/cargo"

WORKDIR /build

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./

# The build stops here unless the repository's pinned compiler and the image's compiler are
# both the version named above.
RUN grep --quiet "channel = \"${RUST_VERSION}\"" rust-toolchain.toml \
    && case "$(rustc --version)" in "rustc ${RUST_VERSION} "*) ;; *) exit 1 ;; esac

COPY core core
COPY engine engine
COPY companion companion
COPY service service

# The registry cache holds only downloaded crates, each checked against the lock file.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo build --locked --release --package riffle-service \
    && touch --no-create --date="@${SOURCE_DATE_EPOCH}" target/release/riffle-service

# The runtime has the C library, the certificate authorities, and a user that is not root.
# It has no shell and no package manager.
FROM gcr.io/distroless/cc-debian13:nonroot@${RUNTIME_DIGEST}

LABEL org.opencontainers.image.title="riffle-service" \
      org.opencontainers.image.description="Riffle's service: accounts and what players save" \
      org.opencontainers.image.source="https://github.com/riffletcg/riffle" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later"

COPY --from=build /build/target/release/riffle-service /usr/local/bin/riffle-service

USER 65532:65532

# Plain HTTP on a private port. Whatever runs the container puts a proxy in front of it and
# sets `RIFFLE_SERVICE_LISTEN` to move it.
EXPOSE 8080

# There is no HEALTHCHECK: the image has nothing to run one with. Whatever runs the
# container asks `GET /v1/health` (the process is up) and `GET /v1/ready` (the database
# answers and a catalog release is loaded) from outside it.
ENTRYPOINT ["/usr/local/bin/riffle-service"]
CMD ["serve"]
