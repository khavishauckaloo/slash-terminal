# How Slash Terminal is tested

- [Running the tests yourself](#running-the-tests-yourself)
- [What is covered](#what-is-covered)
- [What the tests replace](#what-the-tests-replace)
- [How this page stays true](#how-this-page-stays-true)

## Running the tests yourself

```bash
sudo apt install xvfb xauth dbus-daemon openbox python3-coverage tmux vim-tiny nano htop
bash tools/test.sh                    # every shell you have
bash tools/test.sh fish               # only one
bash tools/test.sh --coverage bash    # with coverage
```

A check for a program you do not have, such as `htop`, is skipped.

They run on a virtual screen with a temporary home folder, so your own windows,
tabs and settings are not touched. Each shell takes a few minutes, because the
tests type into real terminals and wait for the answers.

CI runs them in bash, fish and zsh on Ubuntu 26.04 for every push to `main`,
and fails if a shell covers less than 90% of the lines.

## What is covered

<!-- generated: test-inventory -->

| Area | What it covers | Checks |
|---|---|---:|
| **Options, menus and keys** | Command line options, the paste warning, and that no menu entry or shortcut exists twice | 14 |
| **Files, saved data and system tools** | Paths, history, layouts, releases, containers, the default terminal, uninstalling | 34 |
| **Documentation** | Links, pictures, the version and the shortcut list | 5 |
| **Starting it** | The real program, run the way other programs run it | 12 |
| **The window** | Real windows with a real shell, once each in bash, fish and zsh | 224 |
| | **Total** | **289** |

Some window checks run several times with different values, so a test run
counts more than this list.

<details>
<summary>Every check, by name</summary>

#### Options, menus and keys

`tests/test_args.py`

- Parse Args: defaults
- Parse Args: directory and command
- Parse Args: bad input
- Environment: theme variables reach the shell
- Menus: no appearance entries
- Menus: nothing is listed twice
- Menus: updating the right click menu
- Menus: no two actions share a key
- Menus: ordinary control keys are left alone
- Menus: every listed command has its key
- Paste Warning: single line is pasted at once
- Paste Warning: risky text asks
- Paste Warning: editors are not interrupted
- Paste Warning: preview shows hidden characters

#### Files, saved data and system tools

`tests/test_features.py`

- Options: new options
- Options: bad values
- Paths: ssh host
- Paths: resolve
- Paths: text or not
- Paths: editor
- User Data: commands
- User Data: groups and switches
- User Data: damaged file
- User Data: shell history
- Layouts: tree is kept
- Layouts: bad tree falls back
- Releases: compare
- Releases: fetch
- Containers: listing
- Containers: nothing installed
- Containers: failing tool
- Default Terminal: goes first in every list that counts
- Default Terminal: no new list for a second desktop name
- Default Terminal: without a desktop name
- Default Terminal: forget restores what was there
- Default Terminal: unreadable list is left alone
- Default Terminal: asking the system
- Default Terminal: script commands
- Separator: every form survives
- Separator: nothing to protect
- Pictures: a missing picture does not stop the app
- Integration: each shell
- Integration: files kept until quit
- Uninstall: kind
- Uninstall: user install is removed
- Uninstall: user install that cannot be removed
- Uninstall: package outcomes
- Command Line: help and version

#### Documentation

`tests/test_project.py`

- Project: every picture and file link exists
- Project: every link inside a page has its heading
- Project: the changelog starts with this version
- Project: the website details point at real files
- Project: every shortcut in the app is in the readme

#### Starting it

`tests/launch_test.sh`

- First launch: -- command
- First launch: -e command
- First launch: -x command
- First launch: folder then command
- First launch: command with its own options
- First launch: command with --help
- Already running: -- command
- Already running: -e command
- Already running: -x command
- Already running: folder then command
- Already running: command with its own options
- Already running: command with --help

#### The window

`tests/live_test.py`

- Copy last output with a two line prompt
- Still right after empty lines
- Still right after clear
- Dot on a background tab that failed
- Dot goes when the tab is opened
- Tab closed
- Reopen closed tab keeps folder and title
- Split keys off without a split
- Split keys on with a split
- Find count follows the split side
- Palette opens
- Shortcuts wait while a dialog is open
- Palette finds by name
- Palette runs the choice
- Tab menu rename asks
- Move to new window
- Close others
- Copy link
- No notice before an update
- Notice after an update
- Three panes, one stacked
- Stacked pane is below
- No more than four panes
- Divider moves
- Enlarged pane hides the others
- Panes come back
- Panes swap
- Typing goes to every pane
- Broadcast can be turned off
- Duplicate keeps the folder
- Closing panes leaves one
- Tab moves left
- Tab moves right
- Tab pins
- Snapshot keeps layout and pin
- Group saved
- Reopened tab keeps its stacked layout
- Group opens again
- Group removed
- Closed window comes back
- Failed command shows its exit code
- Exit codes recorded
- Command text recorded
- Jumps to the failed command
- Says when there is no earlier failure
- Says when there is no later failure
- Runs the last command again
- Copies command with output
- Saves the last command
- Saved command is in the palette
- Saved command is typed, not run
- And runs on Enter
- Saved commands removed
- History includes other open terminals
- History search finds a command
- History entry is typed
- Match case narrows the search
- Regular expression
- Unfinished expression is reported
- Finds text in another tab
- Opens that tab with the search
- Saves output
- Exports HTML
- Reports a file it cannot write
- Save asks where
- Finds the file under the pointer
- Select text view opens
- Shell is running before the marker tests
- Notices a remote session
- Remote marker goes away
- Sees a password prompt
- Reports a hidden password prompt once
- Prompt over
- Asks before becoming default
- Set as default terminal
- Says so when it reads …
- Reports a list it cannot write
- Offers a newer release
- Update check says …
- Daily check runs once
- Daily check can be turned off
- --tab opens in the same window
- --split down
- Header buttons all have names
- Shift+Insert pastes
- Middle click asks to paste
- Ctrl+scroll zooms
- Ctrl+click opens a link or a file
- Files open in the editor, the rest in Files
- Open folder
- … with nothing there
- … opens
- Find bar keys
- Arrows move in the palette
- Nothing to uninstall from source
- Uninstall cancelled
- Uninstall failure is shown
- Bad option is explained
- Relative folder follows the caller
- Opened there
- A command goes to the new pane
- A program that cannot start says so
- Says when no window was closed
- Asks while something runs
- Restart starts it again
- Logging out closes everything
- Shell started
- Starts the expected shell
- Starts in home
- Command runs, environment set
- Real PTY and TERM
- Directory tracked
- Tab label follows directory
- Python interactive
- Label shows program
- Folder is current while a command runs
- Running job detected
- Ctrl+C interrupts
- Ctrl+Z suspends
- ANSI palette colour
- 256 and true colour pass through
- Sudo runs
- Resize reaches the program
- Tmux is recognised
- … runs and exits
- Search finds text
- Search finds older text
- Find next/previous
- Search reports no match
- Copy reaches clipboard
- Paste works
- Clear scrollback
- New tab has its own shell
- New tab opens in same directory
- Closing a tab ends its processes (nohup survives)
- Other tab unaffected
- Exit closes its tab
- Opening and closing tabs leaks no PTY
- Zoom in
- Zoom reset
- Blank line between commands
- No gap above the first line after clear
- Count of a single match
- Occurrences counted
- Starts at the newest match
- Position follows previous
- Position wraps
- Position matches the highlighted line
- Several matches on a line
- Count shown in the find bar
- No matches shown
- Copy with nothing selected says so
- Copy message
- Paste message
- Zoom shown live
- Zoom out shown
- Zoom reset message
- Menu offers Exit Full Screen
- Menu offers Full Screen again
- One tab shows a draggable title
- Two tabs show the tab bar
- Title dialog opens
- Custom title stays
- All Tabs lists every tab
- Search by title
- Search by folder
- Clicking a row opens that tab
- Closing one tab from All Tabs
- Empty title returns to automatic
- Read-only blocks typing
- Read-only blocks paste
- Lock shown
- Menu item is ticked
- Read-only off restores typing
- Reset repairs the character set
- Reset and clear erases output
- Last command output
- Copy output message
- Previous command scrolls up
- Next command scrolls down
- Find still works after jumping
- Link detected without the full stop
- File links are never opened
- Several lines ask first
- Cancel pastes nothing
- Confirmed paste arrives
- Sudo asks first
- Dropped path is quoted
- Ctrl+scroll zooms
- No notification for the tab in view
- Notification for a long command in another tab
- None for a short command
- Notification opens its tab
- Split opens a second shell in the same folder
- Both sides are visible
- A second split is allowed
- Sides are independent
- Switch to the left side
- Switch to the right side
- Exit closes one side only
- Remaining side still works
- Closing a busy side asks
- Closing a side ends its processes
- Tabs saved while working
- Saved file is private
- Saved file holds no output
- Closing several tabs asks first
- Closing the window keeps the tabs
- Restore
- Tabs, titles and split restored
- Same tab selected
- Closing every tab yourself starts fresh
- Damaged file is ignored
- Second window
- New window keeps the directory
- Tab that exits during the question is removed
- Busy window asks before closing
- Second press keeps the window and its job
- Question can be asked again
- Dragged tab keeps its shell
- Rapid open and close leaves no stray shells
- Close All asks first
- Close All forgets the tabs
- Close All leaves no processes or windows

</details>

<!-- end generated -->

## What the tests replace

The window tests use real windows, shells and processes. These parts have a
stand-in, because a test machine does not have them:

- the desktop's password prompt when uninstalling
- the text editor and Files when a path is clicked
- Podman and Distrobox
- the answer from GitHub about new releases

## How this page stays true

`tools/test-report.py` writes the list above from the tests, and CI checks that
it is current:

```bash
python3 tools/test-report.py
```
