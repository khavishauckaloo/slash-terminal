#!/usr/bin/env bash
# Run from the source tree without installing.
exec /usr/bin/python3 "$(cd "$(dirname "$0")/.." && pwd)/main.py" "$@"
