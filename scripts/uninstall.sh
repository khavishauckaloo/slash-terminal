#!/usr/bin/env bash
# Remove everything install.sh and default-terminal.sh created.
set -euo pipefail

src="$(cd "$(dirname "$0")/.." && pwd)"
id_of() { sed -n "s/^$1 = \"\(.*\)\"$/\1/p" "$src/application/identity.py"; }
slug="$(id_of SLUG)"; app_id="$(id_of APP_ID)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"

"$src/scripts/default-terminal.sh" unset

rm -rf "${data:?}/${slug:?}"
state="${XDG_STATE_HOME:-$HOME/.local/state}/$slug"
rm -f "$state/session.json" "$state/session.tmp"
config="${XDG_CONFIG_HOME:-$HOME/.config}/$slug"
rm -f "$config/saved.json"
rmdir "$config" 2>/dev/null || true
rm -f "$HOME/.local/bin/$slug" \
      "$data/applications/$app_id.desktop" \
      "$data/metainfo/$app_id.metainfo.xml" \
      "$data/icons/hicolor/scalable/apps/$app_id.svg" \
      "$data/nautilus-python/extensions/slash_terminal.py"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$data/applications" || true
[ -d "$data/icons/hicolor" ] && touch "$data/icons/hicolor"
echo "Uninstalled."
