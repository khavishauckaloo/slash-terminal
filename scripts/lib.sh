#!/usr/bin/env bash
# Shared by the other scripts, which set src.
# shellcheck disable=SC2034,SC2154
name="Xorez Terminal"
slug="xorez-terminal"
app_id="io.github.khavishauckaloo.XorezTerminal"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$src/Cargo.toml" | head -n 1)"
summary="$(sed -n 's/^description = "\(.*\)"$/\1/p' "$src/Cargo.toml" | head -n 1)"

install_data() {  # data-directory program
    install -d "$1/applications"
    # The desktop file has to name the program by its full path.
    sed "s|/usr/bin/$slug|$2|" "$src/data/$app_id.desktop" > "$1/applications/$app_id.desktop"
    chmod 644 "$1/applications/$app_id.desktop"
    install -Dm644 "$src/data/$app_id.metainfo.xml" "$1/metainfo/$app_id.metainfo.xml"
    install -Dm644 "$src/assets/icons/$slug.svg" "$1/icons/hicolor/scalable/apps/$app_id.svg"
}
