#!/usr/bin/env bash
# Install for the current user only.
#
#   bash scripts/install.sh          asks before installing missing libraries
#   bash scripts/install.sh --yes    installs them without asking
#
# Only the libraries need sudo. The app itself goes in your home folder.
set -euo pipefail

packages=(python3 python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 gir1.2-vte-3.91 fonts-liberation)

yes=
case "${1:-}" in
    "") ;;
    -y|--yes) yes=1 ;;
    *) echo "Usage: bash scripts/install.sh [--yes]"; exit 2 ;;
esac

if [ -n "${SUDO_USER:-}" ] && [ "$(id -u)" = 0 ]; then
    echo "Run this without sudo, or the app is installed for root and not for you."
    echo "It asks for your password itself if it needs to."
    exit 1
fi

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

ready() {
    /usr/bin/python3 - 2>/dev/null <<'PYTHON'
import gi
for name, version in (("Gtk", "4.0"), ("Adw", "1"), ("Vte", "3.91")):
    gi.require_version(name, version)
from gi.repository import Adw, Vte
assert (Adw.MAJOR_VERSION, Adw.MINOR_VERSION) >= (1, 5)
assert (Vte.MAJOR_VERSION, Vte.MINOR_VERSION) >= (0, 78)
PYTHON
}

install_libraries() {
    local admin=()
    if ! command -v apt-get >/dev/null; then
        echo "Install these with your package manager, then run this again:"
        echo "  Python 3 with PyGObject, GTK 4, libadwaita 1.5 and VTE 0.78 or newer"
        return 1
    fi
    if [ "$(id -u)" != 0 ]; then
        if ! command -v sudo >/dev/null; then
            echo "Ask an administrator to run: apt install ${packages[*]}"
            return 1
        fi
        admin=(sudo)
    fi
    echo "These libraries are needed:"
    echo "  ${packages[*]}"
    if [ -z "$yes" ]; then
        local answer=
        read -r -p "Install them now with apt? [Y/n] " answer || answer=n
        case "$answer" in
            ""|[Yy]|[Yy][Ee][Ss]) ;;
            *) echo "Nothing was installed."; return 1 ;;
        esac
    fi
    "${admin[@]}" apt-get update || echo "Could not refresh the package list. Trying anyway."
    "${admin[@]}" apt-get install -y "${packages[@]}"
}

if ! ready; then
    install_libraries || exit 1
    if ! ready; then
        echo "The libraries on this system are too old."
        echo "$name needs libadwaita 1.5 and VTE 0.78 or newer."
        exit 1
    fi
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
