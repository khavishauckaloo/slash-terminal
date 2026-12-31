# Changelog

## 1.2.0

### Added

- A package for 64-bit ARM computers, next to the one for Intel and AMD.

## 1.1.0

### Added

- **Shell** in the menu: see the shells on this computer, open one in a new
  tab, use one for new tabs, or make it your login shell. The list updates as
  shells are installed and removed.

### Fixed

- The rows in the list dialogs no longer pick up the style of the header bar.
- The command history no longer shows bash commands inside other shells.

## 1.0.0

Initial release.

### Features

- Tabs that can be renamed, duplicated, moved, pinned and saved as groups, with
  a searchable list of all of them.
- Up to four panes in a tab. Swap, resize or enlarge them, or type into all at
  once.
- A command palette with every action, your saved commands and your containers.
- Exit codes, run times, history search and jumps between commands in bash,
  fish and zsh.
- Find with match case and regular expressions, in one tab or all of them.
- `Ctrl+click` on links and file paths.
- Tabs, folders, titles and panes come back after a restart.
- **Open in Slash Terminal** in Files, and an option to be the default terminal.

### Installing and removing

- A `.deb` for Ubuntu on 64-bit Intel and AMD, and an installer that builds it
  from source.
- Uninstall from the app menu or with `apt`.

### Requirements

- Linux with GTK 4.14, libadwaita 1.5 and VTE 0.78 or newer. Tested on
  Ubuntu 26.04.
