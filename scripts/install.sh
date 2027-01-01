#!/usr/bin/env bash
# Build and install for the current user only.
#
#   bash scripts/install.sh          asks before installing what is missing
#   bash scripts/install.sh --yes    installs it without asking
#
# Only the build tools and libraries need sudo. The app itself goes in your
# home folder.
set -euo pipefail

packages=(cargo build-essential pkg-config libgtk-4-dev libadwaita-1-dev
          libvte-2.91-gtk4-dev glib-networking fonts-liberation)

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

if [ -e "/usr/bin/$slug" ]; then
    echo "The $slug package is already installed. Remove it first:"
    echo "  sudo apt remove $slug"
    exit 1
fi

wanted_rust="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' "$src/Cargo.toml")"

at_least() {  # wanted found
    [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -n 1)" = "$1" ]
}

ready() {
    command -v cc >/dev/null && command -v cargo >/dev/null &&
        at_least "$wanted_rust" "$(rustc --version | cut -d ' ' -f 2)" &&
        pkg-config --exists "gtk4 >= 4.14" "libadwaita-1 >= 1.5" \
            "vte-2.91-gtk4 >= 0.78" 2>/dev/null
}

install_packages() {
    local admin=()
    if ! command -v apt-get >/dev/null; then
        echo "Install these with your package manager, then run this again:"
        echo "  Rust $wanted_rust, a C compiler, pkg-config, and the development files of"
        echo "  GTK 4.14, libadwaita 1.5 and VTE 0.78 or newer"
        return 1
    fi
    if [ "$(id -u)" != 0 ]; then
        if ! command -v sudo >/dev/null; then
            echo "Ask an administrator to run: apt install ${packages[*]}"
            return 1
        fi
        admin=(sudo)
    fi
    echo "These packages are needed to build it:"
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
    install_packages || exit 1
    if ! ready; then
        echo "The packages on this system are too old."
        echo "$name needs Rust $wanted_rust, GTK 4.14, libadwaita 1.5 and VTE 0.78 or newer."
        echo "A newer Rust is at https://rustup.rs"
        exit 1
    fi
fi

echo "Building. This takes a few minutes the first time."
cargo build --release --locked --manifest-path "$src/Cargo.toml"
built="${CARGO_TARGET_DIR:-$src/target}/release/$slug"

# Replace it in one step, so a copy that is running is not disturbed.
install -Dm755 "$built" "$bin/$slug.new"
mv "$bin/$slug.new" "$bin/$slug"
install_data "$data" "$bin/$slug"
install -Dm755 "$src/data/Open in $name" "$data/nautilus/scripts/Open in $name"

command -v update-desktop-database >/dev/null && update-desktop-database -q "$data/applications" || true
# Tell the desktop the icon folder changed, without creating a cache file.
touch "$data/icons/hicolor"

echo "Installed $name $version. Find it in the app grid, or run: $slug"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "Note: $bin is not in your PATH yet. Log out and in again." ;;
esac

# Remove what an install under the old name left here.
old="io.github.khavishauckaloo.SlashTerminal"
rm -f "$bin/slash-terminal" "$data/applications/$old.desktop" "$data/metainfo/$old.metainfo.xml" \
      "$data/icons/hicolor/scalable/apps/$old.svg" "$data/icons/hicolor/256x256/apps/$old.png" \
      "$data/nautilus/scripts/Open in Slash Terminal"
