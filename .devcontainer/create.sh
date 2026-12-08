#!/usr/bin/env bash
# Runs once, when the codespace is created: the Rust toolchain rust-toolchain.toml pins (the
# core's Python package is built from Rust), the project, and a database password. .env lives in
# the workspace, which survives rebuilds.
set -euo pipefail

rustup toolchain install
uv sync --locked

if [ ! -f .env ]; then
  printf 'POSTGRES_PASSWORD=%s\n' "$(openssl rand -hex 24)" > .env
fi
