# How Xorez Terminal is tested

- [Running the tests yourself](#running-the-tests-yourself)
- [What is covered](#what-is-covered)
- [What the tests replace](#what-the-tests-replace)
- [How this page stays true](#how-this-page-stays-true)

## Running the tests yourself

```bash
sudo apt install xvfb xauth dbus-daemon openbox llvm tmux vim-tiny nano htop
bash tools/test.sh                    # every shell you have
bash tools/test.sh fish               # only one
bash tools/test.sh --coverage bash    # with coverage
```

`llvm` is only needed for coverage. A check for a program you do not have, such
as `htop`, is skipped.

They run on a virtual screen with a temporary home folder, so your own windows,
tabs and settings are not touched. Each shell takes a few minutes, because the
tests type into real terminals and wait for the answers.

CI runs them in bash, fish and zsh on Ubuntu 26.04 for every push to `main`,
and fails if a shell covers less than 90% of the lines.

## What is covered

<!-- generated: test-inventory -->

| Area | What it covers | Checks |
|---|---|---:|
| **Options, menus and keys** | Command line options, the paste warning, and that no menu entry or shortcut exists twice | 20 |
| **Files, saved data and system tools** | Paths, history, layouts, releases, containers, the default terminal, uninstalling | 40 |
| **Documentation** | Links, pictures, the version, the shortcut list and this list | 7 |
| **Starting it** | The real program, run the way other programs run it | 17 |
| **The window** | Real windows with a real shell, once each in bash, fish and zsh | 294 |
| | **Total** | **378** |

Some window checks run several times with different values, so a test run
counts more than this list.

<details>
<summary>Every check, by name</summary>

#### Options, menus and keys

`tests/options.rs`

- No options
- Folder and command
- Tabs splits and titles
- Bad options are refused
- A name that is not utf8 is kept
- Every way to give a command survives glib
- Nothing to protect
- Help and version
- A forced theme reaches the shell but not the app
- Environment words
- No menu offers a look
- Nothing is in two menus
- The right click menu follows links and splits
- No two actions share a key
- Ordinary control keys are left alone
- Every listed command has its key
- A single line is pasted at once
- Risky text asks first
- Editors are not interrupted
- The preview shows hidden characters

#### Files, saved data and system tools

`tests/parts.rs`

- Host of an ssh command
- Files named in output
- Text or not
- A pipe is not opened
- Editor and line
- Folders are shortened for tabs
- Dots and the home sign in paths
- Matches are counted by line
- Words for the count
- Words for a time
- Saved commands
- Saved groups and switches
- Damaged files are ignored
- A file that cannot be written is no disaster
- Windows are saved and loaded
- A file from the first release still loads
- A bad layout becomes side by side
- History of each shell
- Newer versions
- The answer from github
- Containers are listed once
- Helpers that fail or hang
- Goes first in every list that counts
- No new list for a second desktop name
- Without a desktop name
- Forgetting restores what was there
- An unreadable list is left alone
- What the system answers
- Which shell is started
- Each shell gets its own start
- Shell files are private and deleted
- A new copy is noticed
- Starting again waits for the old one
- How it was installed
- A user install is removed
- A user install that cannot be removed
- How removing the package can end
- Shells are found once each
- The chosen shell is remembered
- What was kept under the old name is carried over

#### Documentation

`tests/project.rs`

- Every picture and file link exists
- Every link inside a page has its heading
- The changelog starts with this version
- The app details name this version
- The website details point at real files
- Every shortcut in the app is in the readme
- The test list is current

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
- Opens while an older copy is closing
- A bad option ends with an error
- Leaves cleanly when the session ends
- Leaves no temporary files
- Says its version without a window

#### The window

`tests/window`

- … with nothing there
- Last command output
- Copy output message
- Previous command scrolls up
- Next command scrolls down
- Find still works after jumping
- Copy last output with a two line prompt
- Still right after empty lines
- Still right after clear
- Failed command shows its exit code
- Exit codes recorded
- Command text recorded
- Jumps to the failed command
- Says when there is no earlier failure
- Says when there is no later failure
- Runs the last command again
- Copies command with output
- Saves the last command
- Does not save it twice
- Saved command is in the palette
- Saved command is typed, not run
- And runs on Enter
- Saved commands removed
- Nothing is typed into a running program
- History includes other open terminals
- History search finds a command
- History entry is typed
- Palette opens
- Shortcuts wait while a dialog is open
- Arrows move in the palette
- Up from the top goes to the bottom
- Enter with no match keeps it open
- Palette finds by name
- Palette runs the choice
- An old palette is freed
- A container opens in a tab
- GTK had nothing to complain about
- … opens
- Asks before becoming default
- Cancel changes nothing
- Set as default terminal
- Says so when the system answers …
- Reports a list it cannot write
- Offers a newer release
- Opens the releases page
- Update check answered with …
- Daily check runs once
- Daily check can be turned off
- --tab opens in the same window
- --split down
- Bad option is explained
- Relative folder follows the caller
- A command goes to the new pane
- A folder opens a new window
- Which is not kept for next time
- --toggle hides and shows the same window
- Header buttons all have names
- Nothing to uninstall from source
- Uninstall says a password is needed
- Uninstall cancelled
- Uninstall failure is shown
- No notice before an update
- Notice after an update
- Split keys off without a split
- Split keys on with a split
- Split opens a second shell in the same folder
- Both sides are visible
- A line marks the active pane
- Sides are independent
- Switch to the left side
- Switch to the right side
- Exit closes one side only
- Remaining side still works
- Closing a busy side asks
- Closing a side ends its processes
- A closed pane is freed
- Three panes, one stacked
- Stacked pane is below
- No more than four panes
- Divider moves right
- Divider moves back
- Divider moves down
- Enlarged pane hides the others
- Panes come back
- Panes swap
- Typing goes to every pane
- Broadcast can be turned off
- Duplicate keeps the folder
- Closing panes leaves one
- Shell started
- Starts the expected shell
- Starts in home
- Command runs, environment set
- Real PTY and TERM
- Folder tracked
- Tab label follows the folder
- A program can be talked to
- Label shows the program
- Folder is current while a command runs
- Running job detected
- Ctrl+C interrupts
- Ctrl+Z suspends
- ANSI palette colour
- 256 and true colour pass through
- Sudo runs
- Resize reaches the program
- … is recognised
- … gets the command keys
- … runs and exits
- Notices a remote session
- Remote marker goes away
- Sees a password prompt
- A prompt in view is not reported
- Reports a hidden password prompt once
- Prompt over
- New tab has its own shell
- New tab opens in the same folder
- Closing a tab ends its processes (nohup survives)
- Other tab unaffected
- A closed terminal is freed
- Exit closes its tab
- Opening and closing tabs leaks no PTY
- Rapid open and close leaves no stray shells
- A program that cannot start says so
- Its tab closes like any other
- The dialog lists the shells
- The shell in use is picked
- Nothing to save yet
- Only one shell dialog at a time
- A new shell appears at once
- A shell outside the list cannot be a login shell
- A removed shell leaves the list
- A basic shell says what it lacks
- Saving asks first and explains
- Cancelling keeps the old shell
- Cancel closes the dialog
- Opens the picked shell in a new tab
- Opening it once saves nothing
- No history borrowed from another shell
- The choice is saved
- The dialog closed
- New tabs run the chosen shell
- Open tabs keep their shell
- The palette shows none of bash's history there
- The choice is kept for next time
- Reset asks first
- Reset follows the login shell again
- Nothing to reset twice
- A missing shell is never started
- Says so when the chosen shell is removed
- Explains the steps for a login shell
- Chsh is run in a tab
- The answer stays on screen
- Enter closes that tab
- Notices a new login shell, and follows it
- The login shell cannot be made it again
- Every action was tried in some order
- Still works after 700 random steps
- None of them left the app
- One tab shows a draggable title
- Two tabs show the tab bar
- Title dialog opens
- Custom title stays
- All Tabs lists every tab
- Search by title
- Search by folder
- Clicking a row opens that tab
- Closing one tab from All Tabs
- The overview is freed
- Empty title returns to automatic
- Dot on a background tab that failed
- Dot goes when the tab is opened
- Tab closed
- Reopen closed tab keeps folder and title
- Tab menu rename asks
- The only tab cannot move
- Move to new window
- Duplicate from the tab menu
- Close from the tab menu
- Pin from the tab menu
- Close others
- No others to close
- Tab moves left
- Tab moves right
- Next and previous go round
- Tab pins
- Snapshot keeps layout and pin
- Group saved
- Reopened tab keeps its stacked layout
- Group opens again
- Group removed
- No notification for the tab in view
- The time is shown instead
- Notification for a long command in another tab
- None for a short command
- Notification opens its tab
- An old notification does nothing
- Tab that exits during the question is removed
- Closing a busy tab names the program
- Cancel keeps the tab
- Yes closes it
- Closing busy tabs asks first
- Search finds text
- Search finds older text
- Find next and previous
- Search reports no match
- Count of a single match
- Occurrences counted
- Starts at the newest match
- Position follows previous
- Position wraps
- Position matches the highlighted line
- Several matches on a line
- Count shown in the find bar
- No matches shown
- Match case narrows the search
- Regular expression
- Unfinished expression is reported
- Find bar keys
- Esc closes the find bar
- Finds text in another tab
- Opens that tab with the search
- Find in All Tabs opens
- Find count follows the split side
- Copy with nothing selected says so
- Copy message
- Copy reaches the clipboard
- Clear scrollback
- Select text view opens
- Paste message
- Paste works
- Several lines ask first
- Cancel pastes nothing
- Confirmed paste arrives
- Sudo asks first
- Shift+Insert pastes
- Middle click pastes the selection
- Dropped path is quoted
- Read-only blocks typing
- Read-only blocks paste
- Lock shown
- Menu item is ticked
- Menu item is unticked
- Read-only off restores typing
- Reset repairs the character set
- Reset and clear erases output
- Blank line between commands
- No gap above the first line after clear
- Link detected without the full stop
- File links are never opened
- Ctrl+click opens a link
- Copy link
- Open link from the menu
- Finds the file under the pointer
- Ctrl+click opens a file
- Folders and programs are only shown in Files
- Saves output
- Exports HTML
- Reports a file it cannot write
- Zoom shown live
- Text is larger
- Zoom out shown
- Zoom reset message
- Ctrl+scroll zooms
- Menu offers Exit Full Screen
- Menu offers Full Screen again
- Tabs saved while working
- Saved file is private
- Saved file holds no output
- Closing several tabs asks first
- Closing the window keeps the tabs
- Restore
- Tabs, titles and split restored
- Same tab selected
- The closed window is freed
- Closing every tab yourself starts fresh
- Damaged file is ignored
- Nothing to restore from it
- Second window
- New window keeps the folder
- Closed window comes back
- Says when no window was closed
- Dragged tab keeps its shell
- Busy window asks before closing
- Second press keeps the window and its job
- Question can be asked again
- Close All asks first
- Close All forgets the tabs
- Close All leaves no processes or windows
- … asks while something runs
- Restart starts it again
- Restart keeps the tabs
- Logging out closes everything
- After uninstalling, the app closes and forgets the tabs

</details>

<!-- end generated -->

## What the tests replace

The window tests use real windows, shells and processes. These parts have a
stand-in, because a test machine does not have them:

- the desktop's password prompt when uninstalling
- the text editor and Files when a path is clicked
- Podman and Distrobox
- the answer from GitHub about new releases
- the desktop's notifications, which are recorded instead of shown

## How this page stays true

A test compares the list above with the tests. To write it again:

```bash
UPDATE_TEST_LIST=1 cargo test --test project
```
