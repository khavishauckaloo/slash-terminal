<p align="center">
  <img src=".github/icon.png" width="128" alt="Xorez Terminal icon">
</p>

<h1 align="center">Xorez Terminal</h1>

<p align="center"><i>One look. Your shell. Nothing to set up.</i></p>

<p align="center">
  <a href="https://github.com/khavishauckaloo/xorez-terminal/actions/workflows/tests.yml"><img src="https://github.com/khavishauckaloo/xorez-terminal/actions/workflows/tests.yml/badge.svg" alt="Tests"></a>
  <a href="https://github.com/khavishauckaloo/xorez-terminal/releases/latest"><img src="https://img.shields.io/github/v/release/khavishauckaloo/xorez-terminal?color=4682b4" alt="Latest release"></a>
  <a href="https://github.com/khavishauckaloo/xorez-terminal/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-blue" alt="Apache License 2.0"></a>
  <img src="https://img.shields.io/badge/platform-Linux-lightgrey" alt="Linux">
</p>

<p align="center">
  <a href="#installing"><b>Install</b></a>
  &nbsp;&middot;&nbsp;
  <a href="#getting-started"><b>Walk through it</b></a>
  &nbsp;&middot;&nbsp;
  <a href="#features"><b>Features</b></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/khavishauckaloo/xorez-terminal/releases"><b>Releases</b></a>
  &nbsp;&middot;&nbsp;
  <a href="TESTING.md"><b>Testing</b></a>
  &nbsp;&middot;&nbsp;
  <a href="ARCHITECTURE.md"><b>Architecture</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/panes.png" width="720" alt="One tab split into three terminals">
</p>

## Contents

- [What it does](#what-it-does)
- [Systems tested](#systems-tested)
- [Installing](#installing)
- [Getting started](#getting-started)
- [Features](#features)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Command line](#command-line)
- [Default terminal](#default-terminal)
- [Updating](#updating)
- [Troubleshooting](#troubleshooting)
- [Your data](#your-data)
- [Uninstalling](#uninstalling)
- [For developers](#for-developers)

## What it does

Xorez Terminal is a terminal for the Linux desktop. It runs the shell you
already use, with your own prompt, aliases and settings, and adds tabs, panes,
search and a command palette around it. To use a different shell, choose it under
[**Shell**](#shell) in the menu.

It has one dark look, the same as [my website](https://khavishauckaloo.github.io),
and no appearance settings. Your desktop theme does not change it, and it does
not change your desktop. Programs can still use 16, 256 and true colour.

## Systems tested

| System | Status |
|---|:---:|
| Ubuntu 26.04 with GNOME | ✅ Tested |
| Other distributions and desktops | ⚠️ Not tried |

It needs GTK 4.14, libadwaita 1.5 and VTE 0.78 or newer. There is no Windows or
macOS version.

## Installing

### Package (Ubuntu)

Download the package for your computer:

| Computer | Package |
|---|---|
| 64-bit Intel or AMD | [xorez-terminal_amd64.deb](https://github.com/khavishauckaloo/xorez-terminal/releases/latest/download/xorez-terminal_amd64.deb) |
| 64-bit ARM | [xorez-terminal_arm64.deb](https://github.com/khavishauckaloo/xorez-terminal/releases/latest/download/xorez-terminal_arm64.deb) |

Then, in the folder it is in:

```bash
sudo apt install ./xorez-terminal_$(dpkg --print-architecture).deb
```

Open **Xorez Terminal** from the app grid, or run `xorez-terminal`.

### From source

```bash
git clone https://github.com/khavishauckaloo/xorez-terminal.git
cd xorez-terminal
bash scripts/install.sh
```

This builds the app, which takes a few minutes, and installs it for your user
only. If a build tool or library is missing, it asks before installing it with
`apt`, which is the only step that needs your password. Add `--yes` to skip the
question. On systems without `apt`, it tells you what to install. Use one method
or the other, not both.

## Getting started

### 1. Open the command palette

Press `Ctrl+Shift+P` and type part of what you want, such as `split` or
`zoom`. Every action is in there, with its shortcut next to it.

<p align="center">
  <img src="docs/screenshots/palette.png" alt="The command palette">
</p>

### 2. Split the tab

`Ctrl+Shift+D` splits to the right and `Ctrl+Shift+H` splits down, up to four
panes. New panes and tabs open in the folder you are in.

### 3. Find something

`Ctrl+Shift+F` searches the current tab. **Aa** matches case and **.\*** turns
on regular expressions. **Find in All Tabs** is in the palette.

<p align="center">
  <img src="docs/screenshots/find.png" alt="A match highlighted by the find bar">
</p>

### 4. Choose your shell

New tabs run your login shell. To use another one, open the menu, choose
**Shell**, pick it from the list and press **Save**.

<p align="center">
  <img src="docs/screenshots/mainmenu.png" alt="Shell in the main menu">
</p>

### 5. Close it

Your tabs, folders, titles and panes come back next time. Running programs and
old output do not.

## Features

### Tabs and windows

- Rename, duplicate, move and pin tabs. Double-click a tab to rename it.
- Reopen a closed tab or window.
- Save the tabs of a window as a named group and open them again later.
- See every tab in one list with `Ctrl+Shift+O`, and search it by title, folder
  or running program.
- A background tab shows a green dot when its command finishes and a red one
  when it fails. Tabs using `ssh` or running as administrator are marked.

<p align="center">
  <img src="docs/screenshots/tabs.png" alt="The list of all tabs">
</p>

### Panes

Swap panes, move the divider from the keyboard, enlarge one pane for a moment
with `Ctrl+Shift+Enter`, or type into all of them at once with `Ctrl+Shift+B`.

### Commands

These work in bash, fish and zsh. Your own shell files are read as usual and
never edited.

- A command that fails, or takes 10 seconds or more, shows its exit code and
  how long it took.
- `Ctrl+Shift+E` searches your history. The command you pick is typed at the
  prompt, and runs when you press Enter.
- Jump between commands, or only between the ones that failed.
- Copy the last output, or a command together with its output.
- Save commands you use often. They appear in the palette.
- A notification tells you when a long command ends, or a program is waiting
  for a password, in a tab you are not looking at.

| A failed command | Command history |
|---|---|
| ![Exit code after an error](docs/screenshots/failed.png) | ![Searching the history](docs/screenshots/history.png) |

### Text and files

- `Ctrl+click` opens a link, or a file path such as `src/main.rs:42` in your
  editor at that line. Links to anything other than web pages, FTP and mail
  are not opened.
- Pasting several lines, or anything with `sudo`, asks first and shows you the
  text.
- Select text with the keyboard only: `Ctrl+Shift+Space`.
- Save the output as text, or as HTML with its colours.
- Drop a file on the window to type its path.

### Right-click

The terminal, each tab and folders in Files have their own menu. The one in
Files is **Open in Xorez Terminal**. Run `nautilus -q` once after installing to
see it. If you installed from source, it is under **Scripts** in the same menu.

<p align="center">
  <img src="docs/screenshots/menu.png" alt="The right-click menu">
</p>

### Shell

**Shell** in the menu, or **Choose Shell** in the palette, lists the shells on
this computer with where each one is. It marks your login shell and the one new
tabs use.

<p align="center">
  <img src="docs/screenshots/shell.png" alt="The list of shells">
</p>

| Button | What it does |
|---|---|
| **Save** | New tabs and panes run the shell you picked |
| **Also make it my login shell** | Turn this on before **Save** to change it for your account too |
| **Open in New Tab** | Tries a shell once, without saving |
| **Reset** | Goes back to following your login shell |
| **Cancel** | Closes the list without changing anything |

Open tabs keep their shell, so nothing running is closed. Before anything is
saved, you are told what happens next:

| New tabs only | Login shell |
|---|---|
| ![Confirming a shell for new tabs](docs/screenshots/shell-save.png) | ![Steps for changing the login shell](docs/screenshots/shell-login.png) |

For a login shell, a tab opens and asks for your password. It is typed straight
into `chsh`, the system's own tool, and the app never sees or keeps it. Xorez
Terminal uses the new shell at once. Other terminals use it after you log out
and back in. Only shells listed in `/etc/shells` can be a login shell.

The list updates as shells are installed and removed. If the one you chose is
removed, new tabs use your login shell again and you are told.

bash, fish and zsh work with everything. Other shells, marked **Basic**, run
normally with these differences:

| Works in every shell | Needs bash, fish or zsh |
|---|---|
| Tabs, windows and panes | Blank line after each command |
| Find, copy and paste | Success or failure marker on tabs |
| Links and zoom | Long-command notification |
| Folder in the tab title | Jumping between commands |
| Warning before closing a running program | Copy or save the last command or output |
| SSH and administrator markers | Command history from the shell |

<p align="center">
  <img src="docs/screenshots/shell-basic.png" alt="A basic shell and what it lacks">
</p>

### Containers

Distrobox and Podman containers you already have are listed in the palette.
Choosing one opens a shell inside it in a new tab.

## Keyboard shortcuts

The same list is in the app: `Ctrl+Shift+?`

<details>
<summary>Every shortcut</summary>

**Tabs**

| Keys | What it does |
|---|---|
| `Ctrl+Shift+T` | New Tab |
| `Ctrl+Shift+W` | Close Tab |
| `Ctrl+Shift+Z` | Reopen Closed Tab |
| `Ctrl+Shift+M` | Duplicate Tab |
| `Ctrl+Shift+R` | Rename Tab |
| `Ctrl+Shift+PgUp` | Move Tab Left |
| `Ctrl+Shift+PgDn` | Move Tab Right |
| `Ctrl+Shift+O` | All Tabs |
| `Ctrl+PgDn / PgUp` | Next or previous tab |
| `Alt+1 … 9` | Go to tab 1 to 9 |

**Split**

| Keys | What it does |
|---|---|
| `Ctrl+Shift+D` | Split View |
| `Ctrl+Shift+H` | Split Down |
| `Ctrl+Shift+J` | Close Split |
| `Ctrl+Shift+Left` | Previous Pane |
| `Ctrl+Shift+Right` | Next Pane |
| `Ctrl+Shift+Enter` | Enlarge or Restore Pane |
| `Ctrl+Shift+B` | Type into All Panes |
| `Alt+Shift+Left` | Move Divider Left |
| `Alt+Shift+Right` | Move Divider Right |
| `Alt+Shift+Up` | Move Divider Up |
| `Alt+Shift+Down` | Move Divider Down |

**Commands**

| Keys | What it does |
|---|---|
| `Ctrl+Shift+E` | Search Command History |
| `Ctrl+Shift+Up` | Previous Command |
| `Ctrl+Shift+Down` | Next Command |

**Text**

| Keys | What it does |
|---|---|
| `Ctrl+Shift+C` | Copy |
| `Ctrl+Shift+V` | Paste |
| `Ctrl+Shift+A` | Select All |
| `Ctrl+Shift+Space` | Select Text with the Keyboard |
| `Ctrl+Shift+Y` | Copy Last Output |
| `Ctrl+Shift+F` | Find |
| `Shift+Enter / Enter` | Find next or previous |
| `Ctrl+click` | Open a link or file path |

**View**

| Keys | What it does |
|---|---|
| `Ctrl+Shift++` | Zoom In |
| `Ctrl+Shift+-` | Zoom Out |
| `Ctrl+Shift+0` | Reset Zoom |
| `Ctrl+scroll` | Zoom with the mouse |
| `F11` | Full Screen |
| `Ctrl+Shift+L` | Read-Only |
| `Ctrl+Shift+K` | Clear Scrollback |
| `Ctrl+Shift+S` | Reset |
| `Ctrl+Shift+Delete` | Reset and Clear |

**App**

| Keys | What it does |
|---|---|
| `Ctrl+Shift+N` | New Window |
| `Ctrl+Shift+X` | Close Window |
| `Ctrl+Shift+G` | Open Folder in Files |
| `Ctrl+Shift+P` | Command Palette |
| `Ctrl+Shift+?` | Keyboard Shortcuts |
| `Ctrl+Shift+I` | About |
| `Ctrl+Shift+Q` | Quit |

</details>

Everything else, such as pinning a tab, saving a group or exporting the output,
is in the palette.

## Command line

```
xorez-terminal [options] [-- command [args...]]
```

| Option | What it does |
|---|---|
| `-w`, `--working-directory DIR` | Start in this folder |
| `--` or `-e` | Run the command that follows instead of a shell |
| `--tab` | Open in a new tab of the current window |
| `--split right\|down` | Open beside or below the current terminal |
| `--title NAME` | Name the tab |
| `--toggle` | Show the window, or minimise it if it is in front |
| `--version`, `--help` | Print and exit |

**One key to show and hide it.** Wayland does not let an app claim a key for
itself. In GNOME Settings, open **Keyboard**, then **Custom Shortcuts**, and
add the command `xorez-terminal --toggle` on a key you like.

## Default terminal

To open it with `Ctrl+Alt+T`, choose **Set as Default Terminal** in the
palette. It asks first, then checks that your desktop really picks it.

It adds one line to `xdg-terminals.list` and to your desktop's own list, such
as `ubuntu-xdg-terminals.list`, both in `~/.config`. Your other terminals stay
installed. To undo it, delete the `XorezTerminal` line from those files.

## Updating

**Coming from Slash Terminal?** Install the Xorez Terminal package. It removes the old one and
keeps your settings, saved tabs and saved commands.

Once a day the app asks GitHub whether there is a newer release and tells you
if there is. It sends nothing about you and installs nothing. Turn it off with
**Daily Update Check On or Off** in the palette.

To update, install the newer `.deb` the same way. You can do it from inside
Xorez Terminal, then press **Restart** on the bar that appears. Your tabs come
back.

## Troubleshooting

| Problem | Fix |
|---|---|
| `Ctrl+Alt+T` opens another terminal | Run `xdg-terminal-exec --print-id` to see which one is chosen, then use **Set as Default Terminal** |
| **Open in Xorez Terminal** is missing in Files | Run `nautilus -q`, then open Files again. From source, look under **Scripts** |
| No exit codes, history jumps or tab dots | They need bash, fish or zsh. Check which shell is in use under **Shell** in the menu |
| Typing does nothing | Read-only may be on: `Ctrl+Shift+L` |
| The screen shows garbled characters | **Reset**: `Ctrl+Shift+S` |

## Your data

| What | Where |
|---|---|
| Open tabs, folders, titles and window sizes | `~/.local/state/xorez-terminal/session.json` |
| Saved commands, tab groups, chosen shell, update setting | `~/.config/xorez-terminal/saved.json` |

Both can only be read by you. What you type and what programs print are never
saved, except when you save a command or export the output yourself.

## Uninstalling

Choose **Uninstall Xorez Terminal** in the app menu, which also removes the
files above, or run:

```bash
sudo apt remove xorez-terminal      # keeps your saved tabs and commands
bash scripts/uninstall.sh           # if you installed from source
```

## For developers

Rust with GTK 4, libadwaita and VTE through [gtk-rs](https://gtk-rs.org).

- [ARCHITECTURE.md](ARCHITECTURE.md): how the code fits together
- [TESTING.md](TESTING.md): what is tested and how to run it
- [CONTRIBUTING.md](CONTRIBUTING.md): what to run before committing
- [CHANGELOG.md](CHANGELOG.md): what changed in each version

```bash
bash scripts/dev.sh              # build and run without installing
bash tools/test.sh bash          # run the tests away from your desktop
bash scripts/build-deb.sh        # build dist/*.deb
```

Part of Xorez. Built by [Khavish Auckaloo](https://khavishauckaloo.github.io).

## License

[Apache License 2.0](LICENSE) © 2026 Khavish Auckaloo.
