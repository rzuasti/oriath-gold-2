#!/usr/bin/env bash
# All checks: format, dependencies, lints, tests. The advisories need the network.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo deny check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
