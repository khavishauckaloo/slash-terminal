//! Every action, grouped. The command palette and the shortcut list both use
//! this.

pub struct Command {
    pub title: &'static str,
    /// None if it is not something to run, only something to know.
    pub action: Option<&'static str>,
    pub keys: &'static str,
}

const fn run(title: &'static str, action: &'static str, keys: &'static str) -> Command {
    Command {
        title,
        action: Some(action),
        keys,
    }
}

const fn know(title: &'static str, keys: &'static str) -> Command {
    Command {
        title,
        action: None,
        keys,
    }
}

pub const GROUPS: &[(&str, &[Command])] = &[
    (
        "Tabs",
        &[
            run("New Tab", "win.new-tab", "Ctrl+Shift+T"),
            run("Close Tab", "win.close-tab", "Ctrl+Shift+W"),
            run("Reopen Closed Tab", "win.reopen-tab", "Ctrl+Shift+Z"),
            run("Duplicate Tab", "win.duplicate-tab", "Ctrl+Shift+M"),
            run("Rename Tab", "win.set-title", "Ctrl+Shift+R"),
            run("Pin or Unpin Tab", "win.pin-tab", ""),
            run("Move Tab Left", "win.move-tab-left", "Ctrl+Shift+PgUp"),
            run("Move Tab Right", "win.move-tab-right", "Ctrl+Shift+PgDn"),
            run("All Tabs", "win.all-tabs", "Ctrl+Shift+O"),
            run("Move Tab to New Window", "win.move-tab", ""),
            run("Close Other Tabs", "win.close-others", ""),
            run("Save Tabs as a Group", "win.save-group", ""),
            know("Next or previous tab", "Ctrl+PgDn / PgUp"),
            know("Go to tab 1 to 9", "Alt+1 … 9"),
        ],
    ),
    (
        "Split",
        &[
            run("Split View", "win.split", "Ctrl+Shift+D"),
            run("Split Down", "win.split-down", "Ctrl+Shift+H"),
            run("Close Split", "win.close-split", "Ctrl+Shift+J"),
            run("Previous Pane", "win.pane-left", "Ctrl+Shift+Left"),
            run("Next Pane", "win.pane-right", "Ctrl+Shift+Right"),
            run(
                "Enlarge or Restore Pane",
                "win.zoom-pane",
                "Ctrl+Shift+Enter",
            ),
            run("Swap Panes", "win.swap-panes", ""),
            run("Type into All Panes", "win.broadcast", "Ctrl+Shift+B"),
            run("Move Divider Left", "win.resize-left", "Alt+Shift+Left"),
            run("Move Divider Right", "win.resize-right", "Alt+Shift+Right"),
            run("Move Divider Up", "win.resize-up", "Alt+Shift+Up"),
            run("Move Divider Down", "win.resize-down", "Alt+Shift+Down"),
        ],
    ),
    (
        "Commands",
        &[
            run("Search Command History", "win.history", "Ctrl+Shift+E"),
            run("Run Last Command Again", "win.run-last", ""),
            run("Previous Command", "win.previous-command", "Ctrl+Shift+Up"),
            run("Next Command", "win.next-command", "Ctrl+Shift+Down"),
            run("Previous Failed Command", "win.previous-failure", ""),
            run("Next Failed Command", "win.next-failure", ""),
            run("Save Last Command", "win.save-command", ""),
            run("Add Saved Command", "win.add-command", ""),
        ],
    ),
    (
        "Text",
        &[
            run("Copy", "win.copy", "Ctrl+Shift+C"),
            run("Paste", "win.paste", "Ctrl+Shift+V"),
            run("Select All", "win.select-all", "Ctrl+Shift+A"),
            run(
                "Select Text with the Keyboard",
                "win.select-mode",
                "Ctrl+Shift+Space",
            ),
            run("Copy Last Output", "win.copy-output", "Ctrl+Shift+Y"),
            run("Copy Command and Output", "win.copy-command", ""),
            run("Save Output to File", "win.save-output", ""),
            run("Export as HTML", "win.export-html", ""),
            run("Find", "win.find", "Ctrl+Shift+F"),
            run("Find in All Tabs", "win.find-all", ""),
            know("Find next or previous", "Shift+Enter / Enter"),
            know("Open a link or file path", "Ctrl+click"),
        ],
    ),
    (
        "View",
        &[
            run("Zoom In", "win.zoom-in", "Ctrl+Shift++"),
            run("Zoom Out", "win.zoom-out", "Ctrl+Shift+-"),
            run("Reset Zoom", "win.zoom-reset", "Ctrl+Shift+0"),
            know("Zoom with the mouse", "Ctrl+scroll"),
            run("Full Screen", "win.fullscreen", "F11"),
            run("Read-Only", "win.read-only", "Ctrl+Shift+L"),
            run("Clear Scrollback", "win.clear-scrollback", "Ctrl+Shift+K"),
            run("Reset", "win.reset", "Ctrl+Shift+S"),
            run("Reset and Clear", "win.reset-clear", "Ctrl+Shift+Delete"),
        ],
    ),
    (
        "App",
        &[
            run("New Window", "app.new-window", "Ctrl+Shift+N"),
            run("Reopen Closed Window", "app.reopen-window", ""),
            run("Close Window", "win.close-window", "Ctrl+Shift+X"),
            run("Open Folder in Files", "win.open-folder", "Ctrl+Shift+G"),
            run("Command Palette", "win.palette", "Ctrl+Shift+P"),
            run("Choose Shell", "win.shell", ""),
            run("Set as Default Terminal", "win.default-terminal", ""),
            run("Check for Updates", "win.check-updates", ""),
            run("Daily Update Check On or Off", "win.auto-update-check", ""),
            run("Keyboard Shortcuts", "win.shortcuts", "Ctrl+Shift+?"),
            run("About", "win.about", "Ctrl+Shift+I"),
            run("Quit", "app.quit", "Ctrl+Shift+Q"),
        ],
    ),
];
