# Architecture

Xorez Terminal is one GTK application with a VTE widget for each terminal. VTE
draws the text and speaks to the shell. Everything around it, such as tabs,
panes, search and the palette, is Rust.

```mermaid
flowchart TD
    A[App grid, command line, Files] --> B[app.rs: one process]
    B --> C[window.rs and actions.rs: windows and actions]
    C --> D[tabs.rs] --> E[split.rs: up to four panes]
    E --> F[terminal.rs: VTE, PTY and your shell]
    F -- marks when commands start and end --> C
    B --> G[(session.json)]
    C --> H[(saved.json)]
```

## Modules

| File | Job |
|---|---|
| `src/main.rs` | Starts the app |
| `src/migrate.rs` | Keeps settings and saved tabs from before the rename |
| `src/app.rs`, `options.rs` | Command line, windows, saved tabs, password and update notices |
| `src/window.rs`, `actions.rs` | A window and what its menus and keys do |
| `src/tabs.rs`, `split.rs` | The tab bar, and the tree of panes in each tab |
| `src/terminal.rs`, `vte_extra.rs` | One terminal: shell, PTY, search, links, command tracking |
| `src/integration.rs`, `shell/` | Starts the shell so that it reports its commands |
| `src/shells.rs`, `shell_dialog.rs` | The shells on this computer and which one new tabs use |
| `src/process.rs` | What runs in a terminal, read from `/proc` |
| `src/menu.rs`, `commands.rs`, `shortcuts.rs`, `palette.rs` | Menus, the list of actions, keys and the palette |
| `src/search.rs`, `pickers.rs`, `overview.rs` | Find, find in all tabs, keyboard selection, all tabs |
| `src/store.rs`, `userdata.rs`, `dirs.rs` | Saved tabs, saved commands and groups, and where they go |
| `src/paths.rs`, `containers.rs` | File paths in the output, and containers |
| `src/defaultterm.rs`, `releases.rs`, `update.rs` | Default terminal, new releases, restarting after an update |
| `src/system.rs` | The only way out of the app: browser, editor, Files, notifications |
| `src/paste.rs`, `notice.rs`, `timer.rs`, `uninstall.rs` | Paste check, small messages, timers, uninstall |
| `src/theme.rs`, `styles/application.css` | The one look |
| `src/identity.rs` | Name, IDs and version |
| `files-menu/` | The menu entry in Files |
| `data/` | The desktop file and app details |

## Rust and GTK

GTK owns its widgets and calls back into the app at any time. Two rules keep
that safe:

- State lives in `Cell` and `RefCell`. A `RefCell` is never held while calling
  GTK, because GTK may call straight back and borrow it again. The random
  actions in `tests/window/stress.rs` look for places that break this.
- Callbacks hold weak references, so closing a tab or window frees it. The
  window tests check that too.

`unsafe` is only in `process.rs`, `vte_extra.rs`, `update.rs`, `dirs.rs` and
`files-menu/`, around calls that have no safe version. Each one says why it is
sound.

## One process

`app.rs` is a `gio::Application`. Running `xorez-terminal --tab` a second time
passes its options, folder and environment to the process already running, then
exits. That is how `--tab`, `--split` and `--toggle` reach the open window.

GLib removes a `--` when nothing after it starts with a dash, so `-- top` would
arrive as an unknown option. `options::protect` puts a marker after it, and
`options::parse` takes the marker out again.

## Knowing what a command did

A terminal only sees a stream of text. To know where a command starts, ends and
fails, the shell has to say so.

```mermaid
flowchart LR
    S[Your shell files] --> G[shell/gap.*: hooks added in memory]
    G -- escape sequence --> V[VTE termprop]
    V --> T[terminal.rs: exit code, time, row]
    T --> N[Dot, message, notification, jumps]
```

| Shell | How the hooks get in |
|---|---|
| bash | `--rcfile` with a file that reads `~/.bashrc` first |
| fish | `--init-command` |
| zsh | `ZDOTDIR` points at a folder that hands back to yours |

Your own files are read and never written. The files in `shell/` are part of the
program. It writes them to a private folder when it starts and deletes that
folder when it quits, so an update in the background cannot change them under
open tabs. In any other shell, the app is a plain terminal without these extras.

## Panes

A tab holds a tree. Each node is a terminal or a `gtk::Paned` with two children,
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
| Style, icons and shell files | Built into the program | One file to install, and nothing it needs can go missing |
| Checking for a release | GLib's own network code | A web library would make the program several times larger for one request |
| Starting a shell | A direct call to VTE | The binding runs a callback between fork and exec, where freeing memory can hang |
| Files menu | A small library of its own | Files loads it by itself, so the app does not have to be running |

## Known limits

- Running programs and old output are not restored.
- Long output cannot be folded. VTE has no support for it.
- A command is only tracked in bash, fish and zsh, and not inside `ssh` or
  `tmux`.

## Release

Change `version` in `Cargo.toml`, add a section to [CHANGELOG.md](CHANGELOG.md)
and push a `v*` tag. The release workflow runs the
tests, builds the `.deb` and publishes it. See [CONTRIBUTING.md](CONTRIBUTING.md).
