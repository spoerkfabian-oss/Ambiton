#!/usr/bin/env bash
# All checks that must pass before a commit. The last line is ALLGREEN or RED.
cd "$(dirname "$0")/.." || exit 1
trap '[ $? -eq 0 ] && echo ALLGREEN || echo RED' EXIT
# Without this, a check that was cut short would end with ALLGREEN.
trap 'exit 1' TERM INT HUP
set -e
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
# The guard that aborts on allocations in the audio callback exists in debug builds only.
cargo test -p ambiton --locked
# Recording for the Timesaver profiler.
cargo clippy -p ambiton --all-targets --locked --features profiling -- -D warnings
cargo test -p ambiton --locked --features profiling
