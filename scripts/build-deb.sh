#!/usr/bin/env bash
# Build dist/slash-terminal_<version>_all.deb
set -euo pipefail
umask 022

src="$(cd "$(dirname "$0")/.." && pwd)"
. "$src/scripts/lib.sh"

root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

copy_app "$root/usr/share/$slug"
write_desktop_files "$root/usr/share" "/usr/bin/$slug"
mkdir -p "$root/usr/bin" "$root/usr/share/doc/$slug" "$root/DEBIAN" "$src/dist"
cat "$src/NOTICE" "$src/LICENSE" > "$root/usr/share/doc/$slug/copyright"
# -B: never write cache files into /usr, so removal leaves nothing behind.
printf '#!/bin/sh\nexec /usr/bin/python3 -B /usr/share/%s/main.py "$@"\n' "$slug" \
    > "$root/usr/bin/$slug"
chmod -R u=rwX,go=rX "$root"
chmod 755 "$root/usr/bin/$slug"

cat > "$root/DEBIAN/control" <<CONTROL
Package: $slug
Version: $version
Section: x11
Priority: optional
Architecture: all
Depends: python3, python3-gi, gir1.2-gtk-4.0, gir1.2-adw-1 (>= 1.5), gir1.2-vte-3.91 (>= 0.78), fonts-liberation, pkexec
Recommends: python3-nautilus
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Maintainer: Khavish Auckaloo <a.khavish.personal@gmail.com>
Homepage: https://github.com/khavishauckaloo/slash-terminal
Description: $summary
 $name runs your own shell on a real terminal, with tabs, search and
 one fixed dark look.
CONTROL

# Files keeps a compiled copy of the menu entry; remove it with the package.
cat > "$root/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
rm -f /usr/share/nautilus-python/extensions/__pycache__/slash_terminal.*.pyc
POSTRM
chmod 755 "$root/DEBIAN/postrm"

out="$src/dist/${slug}_${version}_all.deb"
dpkg-deb --root-owner-group --build "$root" "$out" >/dev/null
echo "$out"
