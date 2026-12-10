# The platform's image: Python, the locked dependencies with the build extra, the shared
# core built from this repository's Rust, and Riffle, for running a build whose releases
# name the image they ran in.
#
# Build it from the repository root:
#
#   docker buildx build --file Containerfile \
#     --build-arg SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)" \
#     --output type=image,name=riffle,rewrite-timestamp=true .
#
# Run a build in it from a checkout at the image's tag, mounted at /riffle, so that the
# build's manifest records the commit and the tag it ran from; the data directory at /data;
# and RIFFLE_IMAGE naming the image by its digest, which staging requires:
#
#   podman run --rm -v "$PWD:/riffle:ro" -v /data/riffle:/data \
#     -e RIFFLE_IMAGE=ghcr.io/riffletcg/riffle@sha256:... \
#     ghcr.io/riffletcg/riffle@sha256:... build run
#
# THE BASE IMAGES ARE NOT PINNED YET. Each is named by its tag, which a registry can move, so
# two builds of one commit may use different interpreters or compilers. Pinning needs each
# image's digest read from the registry, which needs a pull:
#
#   docker buildx imagetools inspect docker.io/library/python:3.14-slim-trixie --format '{{.Manifest.Digest}}'
#   docker buildx imagetools inspect docker.io/library/rust:1.100.1-slim-trixie --format '{{.Manifest.Digest}}'
#   docker buildx imagetools inspect ghcr.io/astral-sh/uv:0.13.13 --format '{{.Manifest.Digest}}'
#
# Then write each after its tag as `@sha256:...`, so that it is reviewed like any other
# change. Python's image and Rust's must be the same Debian release, because the core is
# built against the C library the interpreter runs on.
ARG PYTHON_VERSION=3.14
ARG RUST_VERSION=1.100.1
ARG UV_VERSION=0.13.13

FROM docker.io/library/rust:${RUST_VERSION}-slim-trixie AS rust
FROM ghcr.io/astral-sh/uv:${UV_VERSION} AS uv

FROM docker.io/library/python:${PYTHON_VERSION}-slim-trixie AS build

ARG RUST_VERSION
ARG SOURCE_DATE_EPOCH=0

# The core's C, which is SQLite, needs a C compiler.
# Debian keeps only the newest build of each package in a release, so a pinned version stops
# installing at its next security update; the base image's digest is what pins these.
# hadolint ignore=DL3008
RUN apt-get update \
    && apt-get install --yes --no-install-recommends gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*

COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
COPY --from=uv /uv /usr/local/bin/uv

# The image is the toolchain: rustup must not fetch the extra targets and components that
# `rust-toolchain.toml` lists for other builds. uv uses the image's Python, keeps the
# environment outside the source, so that a checkout mounted over /riffle leaves it in
# place, and copies files rather than linking them to a cache the image does not keep.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH \
    RUSTUP_TOOLCHAIN=${RUST_VERSION} \
    CARGO_INCREMENTAL=0 \
    SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH} \
    UV_PYTHON_DOWNLOADS=never \
    UV_PROJECT_ENVIRONMENT=/opt/riffle \
    UV_COMPILE_BYTECODE=1 \
    UV_LINK_MODE=copy

WORKDIR /riffle

# The shared core is a member of the Cargo workspace, which Cargo reads whole, so every
# member's folder comes in, as the service's image does.
COPY pyproject.toml uv.lock .python-version LICENSE Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY src src
COPY contracts contracts
COPY curation curation
COPY core core
COPY engine engine
COPY companion companion
COPY service service

# The registry caches hold only downloaded packages and crates, each checked against its
# lock file.
RUN --mount=type=cache,target=/root/.cache/uv \
    --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    uv sync --locked --no-dev --extra build

# The runtime has Python, git, which the build asks for the commit and tag it runs from,
# and a user that is not root. Nothing in it can compile.
FROM docker.io/library/python:${PYTHON_VERSION}-slim-trixie

ARG SOURCE_DATE_EPOCH=0

LABEL org.opencontainers.image.title="riffle" \
      org.opencontainers.image.description="Riffle's data platform, for running a build its releases can name" \
      org.opencontainers.image.source="https://github.com/riffletcg/riffle" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later"

# A checkout mounted from the host is owned by another user, which git otherwise refuses. The
# packages are pinned by the base image's digest, as above.
# hadolint ignore=DL3008
RUN apt-get update \
    && apt-get install --yes --no-install-recommends git \
    && rm -rf /var/lib/apt/lists/* \
    && git config --system --add safe.directory /riffle \
    && useradd --uid 10001 --create-home riffle \
    && install --directory --owner riffle --group riffle /data

# The environment, and what Riffle reads from its checkout: its code, the lock file a build
# records, the contracts, the curation, and the core's words. The other Rust stays behind.
COPY --from=build /opt/riffle /opt/riffle
COPY --from=build /riffle/pyproject.toml /riffle/uv.lock /riffle/.python-version /riffle/
COPY --from=build /riffle/src /riffle/src
COPY --from=build /riffle/contracts /riffle/contracts
COPY --from=build /riffle/curation /riffle/curation
COPY --from=build /riffle/core/messages /riffle/core/messages

ENV PATH=/opt/riffle/bin:$PATH \
    RIFFLE_DATA=/data \
    SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH}

USER 10001:10001
WORKDIR /riffle

ENTRYPOINT ["riffle"]
CMD ["--help"]
