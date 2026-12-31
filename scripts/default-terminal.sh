#!/usr/bin/env bash
# Choose or un-choose this app as your preferred terminal (per user).
# It edits only the xdg-terminal-exec lists in ~/.config. Nothing is removed
# from the system.
set -euo pipefail

case "${1:-}" in
    set|unset) ;;
    *) echo "Usage: scripts/default-terminal.sh set|unset"; exit 2 ;;
esac
for program in "$HOME/.local/bin/slash-terminal" /usr/bin/slash-terminal; do
    [ -x "$program" ] && exec "$program" "--$1-default"
done
echo "Slash Terminal is not installed."
exit 1
