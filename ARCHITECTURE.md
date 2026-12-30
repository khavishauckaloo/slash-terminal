# Architecture

Slash Terminal is one GTK application with a VTE widget for each terminal. VTE
draws the text and speaks to the shell. Everything around it, such as tabs,
panes, search and the palette, is Python.

```mermaid
flowchart TD
    A[App grid, command line, Files] --> B[app.py: one process]
    B --> C[window.py and features.py: windows and actions]
    C --> D[tabs.py] --> E[split.py: up to four panes]
    E --> F[terminal.py: VTE, PTY and your shell]
    F -- marks when commands start and end --> C
    B --> G[(session.json)]
    C --> H[(saved.json)]
```

## Modules

| File | Job |
|---|---|
| `main.py` | Checks the dependencies and starts the app |
| `application/app.py` | Options, windows, saved tabs, password and update notices |
| `application/window.py`, `features.py` | A window and its actions |
| `application/tabs.py`, `split.py` | The tab bar, and the tree of panes in each tab |
| `application/terminal.py` | One terminal: shell, PTY, search, links, command tracking |
| `application/integration.py`, `shell/` | Starts the shell so that it reports its commands |
| `application/menu.py`, `commands.py`, `shortcuts.py`, `palette.py` | Menus, the list of actions, keys and the palette |
| `application/search.py`, `pickers.py`, `overview.py` | Find, find in all tabs, keyboard selection, all tabs |
| `application/store.py`, `userdata.py` | Saved tabs, and saved commands and groups |
| `application/paths.py`, `containers.py` | File paths in the output, and containers |
| `application/defaultterm.py`, `releases.py`, `update.py` | Default terminal, new releases, restarting after an update |
| `application/paste.py`, `notice.py`, `uninstall.py` | Paste check, small messages, uninstall |
| `application/theme.py`, `styles/application.css` | The one look |
| `application/identity.py` | Name, IDs and version |
| `files/` | The menu entry in Files |

## One process

`app.py` is a `Gio.Application`. Running `slash-terminal --tab` a second time
passes its options, folder and environment to the process already running, then
exits. That is how `--tab`, `--split` and `--toggle` reach the open window.

GLib removes a `--` when nothing after it starts with a dash, so `-- top` would
arrive as an unknown option. `main.py` puts a marker after it, and `parse_args`
takes the marker out again.

## Knowing what a command did

A terminal only sees a stream of text. To know where a command starts, ends and
fails, the shell has to say so.

```mermaid
flowchart LR
    S[Your shell files] --> G[shell/gap.*: hooks added in memory]
    G -- escape sequence --> V[VTE termprop]
    V --> T[terminal.py: exit code, time, row]
    T --> N[Dot, message, notification, jumps]
```

| Shell | How the hooks get in |
|---|---|
| bash | `--rcfile` with a file that reads `~/.bashrc` first |
| fish | `--init-command` |
| zsh | `ZDOTDIR` points at a folder that hands back to yours |

Your own files are read and never written. The app keeps a private copy of
`shell/` while it runs, so an update in the background cannot change it under
open tabs. In any other shell, the app is a plain terminal without these extras.

## Panes

A tab holds a tree. Each node is a terminal or a `Gtk.Paned` with two children,
so any mix of right and down works. The same tree is saved as nested lists:

```json
["h", "/home/me", ["v", "/etc", "/var/log"]]
```

A saved tree that does not make sense is replaced with panes side by side
instead of being trusted.

## Closing

Closing a tab sends `SIGHUP` to every process in its session, as other
terminals do. Programs started with `nohup` keep running. The app asks first if
something other than the shell is still running.

## Safety rules

- Nothing is typed or run for you without a choice you made. History and saved
  commands are typed at the prompt and wait for Enter.
- Only web, FTP and mail links open with a click. Other kinds can start a
  program.
- A clicked file opens in an editor if it is text. Otherwise its folder opens.
  It is never executed.
- Pasted text with several lines or `sudo` is shown before it is sent, with
  hidden characters made visible.
- Saved tabs and commands are written so that only you can read them (`0600`).
- The only network request is the daily look at the latest GitHub release.
- Becoming the default terminal needs a click, and only changes this app's own
  line in the lists.

## Decisions

| Problem | Choice | Why |
|---|---|---|
| Drawing a terminal | VTE | It is what GNOME's own terminals use, and it handles the hard parts |
| Appearance settings | None | One look that always works, and less code |
| `GTK_THEME` and similar | Removed for the app, given back to the shell | A forced theme would break the look, but your programs may need it |
| Icons inside the window | PNG | GTK reads PNG itself. SVG needs a sandboxed helper that some systems block, and then the app would not start |
| Default terminal | Write the desktop's own list as well as the general one | The desktop's list is read first, so the general one alone can be ignored |
| Global show and hide key | `--toggle` | Wayland does not let an app claim a key |
| Updating while open | Offer a restart | The running copy keeps working until you are ready |
| Python cache files | Never written by the package | Removing it leaves nothing in `/usr` |

## Known limits

- Running programs and old output are not restored.
- Long output cannot be folded. VTE has no support for it.
- A command is only tracked in bash, fish and zsh, and not inside `ssh` or
  `tmux`.

## Release

Change `VERSION` in `application/identity.py`, add a section to
[CHANGELOG.md](CHANGELOG.md) and push a `v*` tag. The release workflow runs the
tests, builds the `.deb` and publishes it. See [CONTRIBUTING.md](CONTRIBUTING.md).
