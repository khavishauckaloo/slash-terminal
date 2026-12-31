#!/usr/bin/env bash
# Build and run from the source tree without installing.
exec cargo run --quiet --manifest-path "$(cd "$(dirname "$0")/.." && pwd)/Cargo.toml" -- "$@"
