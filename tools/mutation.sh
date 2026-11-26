#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Proprietary
# Mutation testing for the trace: a test that survives a mutation does not
# check the behavior. Install cargo-mutants first.
set -eu
if ! command -v cargo-mutants >/dev/null 2>&1; then
  echo "cargo-mutants is not installed: cargo install cargo-mutants" >&2
  exit 2
fi
cargo mutants \
  --package thread-flow-program \
  --file crates/program/src/trace.rs \
  --timeout 120 \
  "$@"
