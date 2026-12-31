#!/usr/bin/env bash
# Remove everything install.sh and default-terminal.sh created.
set -euo pipefail

src="$(cd "$(dirname "$0")/.." && pwd)"
. "$src/scripts/lib.sh"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/$slug"

[ -x "$bin" ] && "$bin" --unset-default

state="${XDG_STATE_HOME:-$HOME/.local/state}/$slug"
rm -f "$state/session.json" "$state/session.tmp"
config="${XDG_CONFIG_HOME:-$HOME/.config}/$slug"
rm -f "$config/saved.json" "$config/saved.tmp"
rmdir "$state" "$config" 2>/dev/null || true
rm -f "$bin" \
      "$data/applications/$app_id.desktop" \
      "$data/metainfo/$app_id.metainfo.xml" \
      "$data/icons/hicolor/scalable/apps/$app_id.svg" \
      "$data/nautilus/scripts/Open in $name"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$data/applications" || true
[ -d "$data/icons/hicolor" ] && touch "$data/icons/hicolor"
echo "Uninstalled."
