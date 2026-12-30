#!/usr/bin/env bash
# Shared by install.sh and build-deb.sh, which set src.
# shellcheck disable=SC2034,SC2154
id_of() { sed -n "s/^$1 = \"\(.*\)\"$/\1/p" "$src/application/identity.py"; }
name="$(id_of NAME)"; slug="$(id_of SLUG)"; app_id="$(id_of APP_ID)"
version="$(id_of VERSION)"; summary="$(id_of SUMMARY)"

copy_app() {  # destination
    mkdir -p "$1"
    cp -r "$src/main.py" "$src/application" "$src/styles" "$src/shell" \
          "$src/assets" "$1/"
    find "$1" -name __pycache__ -type d -exec rm -rf {} +
}

write_desktop_files() {  # data-directory command
    mkdir -p "$1/applications" "$1/metainfo" "$1/icons/hicolor/scalable/apps" \
             "$1/nautilus-python/extensions"
    cp "$src/files/slash_terminal.py" "$1/nautilus-python/extensions/"
    cp "$src/assets/icons/slash-terminal.svg" \
       "$1/icons/hicolor/scalable/apps/$app_id.svg"
    cat > "$1/applications/$app_id.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$name
Comment=$summary
Exec="$2"
TryExec=$2
Icon=$app_id
Terminal=false
Categories=System;TerminalEmulator;
Keywords=slash;terminal;shell;prompt;command;commandline;
StartupNotify=true
StartupWMClass=$app_id
Actions=new-window;
X-TerminalArgExec=--
X-TerminalArgDir=--working-directory=

[Desktop Action new-window]
Name=New Window
Exec="$2"
DESKTOP
    cat > "$1/metainfo/$app_id.metainfo.xml" <<META
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>$app_id</id>
  <name>$name</name>
  <summary>$summary</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>Apache-2.0</project_license>
  <developer id="io.github.khavishauckaloo"><name>Khavish Auckaloo</name></developer>
  <description>
    <p>Slash Terminal runs the shell you already use, in one dark look with
    nothing to set up. It has tabs, panes, search and a command palette.</p>
  </description>
  <url type="homepage">https://github.com/khavishauckaloo/slash-terminal</url>
  <url type="bugtracker">https://github.com/khavishauckaloo/slash-terminal/issues</url>
  <content_rating type="oars-1.1"/>
  <launchable type="desktop-id">$app_id.desktop</launchable>
  <releases><release version="$version" date="2026-12-30"/></releases>
</component>
META
}
