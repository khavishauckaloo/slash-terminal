#!/usr/bin/env bash
# Build dist/xorez-terminal_<version>_<architecture>.deb
set -euo pipefail
umask 022

src="$(cd "$(dirname "$0")/.." && pwd)"
. "$src/scripts/lib.sh"

cd "$src"
cargo build --release --locked --workspace
built="${CARGO_TARGET_DIR:-$src/target}/release"
arch="$(dpkg --print-architecture)"
triplet="$(dpkg-architecture -qDEB_HOST_MULTIARCH)"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
install -Dm755 "$built/$slug" "$root/usr/bin/$slug"
install -Dm644 "$built/libxorez_terminal_files.so" \
    "$root/usr/lib/$triplet/nautilus/extensions-4/libxorez-terminal.so"
install_data "$root/usr/share" "/usr/bin/$slug"
install -d "$root/usr/share/doc/$slug" "$root/DEBIAN" "$src/dist"
cat "$src/NOTICE" "$src/LICENSE" "$src/data/third-party.txt" > "$root/usr/share/doc/$slug/copyright"

# The libraries the program was linked with, and their oldest versions.
install -d "$work/debian"
echo "Source: $slug" > "$work/debian/control"
libraries="$(cd "$work" && dpkg-shlibdeps -O "root/usr/bin/$slug" 2>/dev/null | sed 's/^shlibs:Depends=//')"

cat > "$root/DEBIAN/control" <<CONTROL
Package: $slug
Replaces: slash-terminal
Conflicts: slash-terminal
Provides: slash-terminal
Version: $version
Section: x11
Priority: optional
Architecture: $arch
Depends: $libraries, fonts-liberation, glib-networking, pkexec
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Maintainer: Khavish Auckaloo <a.khavish.personal@gmail.com>
Homepage: https://github.com/khavishauckaloo/xorez-terminal
Description: $summary
 $name runs your own shell on a real terminal, with tabs, search and
 one fixed dark look.
CONTROL

out="$src/dist/${slug}_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$root" "$out" >/dev/null
echo "$out"
