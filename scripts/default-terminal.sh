#!/usr/bin/env bash
# Choose or un-choose this app as your preferred terminal (per user).
# It edits only the xdg-terminal-exec lists in ~/.config. Nothing is removed
# from the system.
set -euo pipefail

src="$(cd "$(dirname "$0")/.." && pwd)"
exec python3 -B -c 'import sys
sys.path.insert(0, sys.argv[1])
from application.defaultterm import main
sys.exit(main(sys.argv[2:]))' "$src" "$@"
