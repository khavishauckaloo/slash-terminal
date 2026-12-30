#!/usr/bin/env bash
# Install for the current user only. No sudo, no system settings touched.
set -euo pipefail

src="$(cd "$(dirname "$0")/.." && pwd)"

. "$src/scripts/lib.sh"

data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
dest="$data/$slug"

if [ -e "/usr/share/$slug" ]; then
    echo "The $slug package is already installed. Remove it first:"
    echo "  sudo apt remove $slug"
    exit 1
fi

if ! /usr/bin/python3 -c 'import gi
for n, v in (("Gtk", "4.0"), ("Adw", "1"), ("Vte", "3.91")):
    gi.require_version(n, v)' 2>/dev/null; then
    echo "Some dependencies are missing. Run this first, then install again:"
    echo "  sudo apt install python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 gir1.2-vte-3.91 fonts-liberation"
    exit 1
fi

rm -rf "$dest"
mkdir -p "$bin"
copy_app "$dest"

printf '#!/bin/sh\nexec /usr/bin/python3 "%s/main.py" "$@"\n' "$dest" > "$bin/$slug"
chmod 755 "$bin/$slug"

write_desktop_files "$data" "$bin/$slug"

command -v update-desktop-database >/dev/null && update-desktop-database -q "$data/applications" || true
# Tell the desktop the icon folder changed, without creating a cache file.
touch "$data/icons/hicolor"

echo "Installed $name $version. Find it in the app grid, or run: $slug"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "Note: $bin is not in your PATH yet. Log out and in again." ;;
esac
