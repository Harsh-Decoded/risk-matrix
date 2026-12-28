#!/usr/bin/env bash
# The code checks: format, lints, tests. The tests include the module rules (crates/architecture).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
