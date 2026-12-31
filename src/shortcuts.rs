//! Keyboard shortcuts.
//!
//! Only Ctrl+Shift combinations and a few conventional terminal keys are taken,
//! so Ctrl+C, Ctrl+D, Ctrl+Z, F10 and friends reach the program in the terminal.

use adw::prelude::*;

use crate::commands::GROUPS;
use crate::theme::label;

/// With Shift held, a key reports its shifted symbol, so some list both.
pub const ACCELS: &[(&str, &[&str])] = &[
    ("win.new-tab", &["<Control><Shift>t"]),
    ("win.close-tab", &["<Control><Shift>w"]),
    ("app.new-window", &["<Control><Shift>n"]),
    ("win.copy", &["<Control><Shift>c"]),
    ("win.paste", &["<Control><Shift>v"]),
    ("win.find", &["<Control><Shift>f"]),
    ("win.close-window", &["<Control><Shift>x"]),
    ("win.select-all", &["<Control><Shift>a"]),
    ("win.clear-scrollback", &["<Control><Shift>k"]),
    ("win.all-tabs", &["<Control><Shift>o"]),
    ("win.set-title", &["<Control><Shift>r"]),
    (
        "win.shortcuts",
        &["<Control><Shift>question", "<Control><Shift>slash"],
    ),
    ("win.about", &["<Control><Shift>i"]),
    ("win.read-only", &["<Control><Shift>l"]),
    ("win.reset", &["<Control><Shift>s"]),
    ("win.reset-clear", &["<Control><Shift>Delete"]),
    ("win.previous-command", &["<Control><Shift>Up"]),
    ("win.next-command", &["<Control><Shift>Down"]),
    ("win.copy-output", &["<Control><Shift>y"]),
    ("win.open-folder", &["<Control><Shift>g"]),
    ("win.split", &["<Control><Shift>d"]),
    ("win.close-split", &["<Control><Shift>j"]),
    ("win.pane-left", &["<Control><Shift>Left"]),
    ("win.pane-right", &["<Control><Shift>Right"]),
    ("win.palette", &["<Control><Shift>p"]),
    ("win.duplicate-tab", &["<Control><Shift>m"]),
    ("win.move-tab-left", &["<Control><Shift>Page_Up"]),
    ("win.move-tab-right", &["<Control><Shift>Page_Down"]),
    ("win.split-down", &["<Control><Shift>h"]),
    (
        "win.zoom-pane",
        &["<Control><Shift>Return", "<Control><Shift>KP_Enter"],
    ),
    ("win.broadcast", &["<Control><Shift>b"]),
    ("win.resize-left", &["<Alt><Shift>Left"]),
    ("win.resize-right", &["<Alt><Shift>Right"]),
    ("win.resize-up", &["<Alt><Shift>Up"]),
    ("win.resize-down", &["<Alt><Shift>Down"]),
    ("win.history", &["<Control><Shift>e"]),
    ("win.select-mode", &["<Control><Shift>space"]),
    ("win.reopen-tab", &["<Control><Shift>z"]),
    (
        "win.zoom-in",
        &[
            "<Control><Shift>plus",
            "<Control>plus",
            "<Control><Shift>equal",
            "<Control>KP_Add",
        ],
    ),
    (
        "win.zoom-out",
        &[
            "<Control><Shift>minus",
            "<Control><Shift>underscore",
            "<Control>KP_Subtract",
        ],
    ),
    (
        "win.zoom-reset",
        &[
            "<Control><Shift>0",
            "<Control><Shift>parenright",
            "<Control>KP_0",
        ],
    ),
    ("win.fullscreen", &["F11"]),
    ("win.next-tab", &["<Control>Page_Down"]),
    ("win.previous-tab", &["<Control>Page_Up"]),
    ("app.quit", &["<Control><Shift>q"]),
    ("win.go-to-tab(0)", &["<Alt>1"]),
    ("win.go-to-tab(1)", &["<Alt>2"]),
    ("win.go-to-tab(2)", &["<Alt>3"]),
    ("win.go-to-tab(3)", &["<Alt>4"]),
    ("win.go-to-tab(4)", &["<Alt>5"]),
    ("win.go-to-tab(5)", &["<Alt>6"]),
    ("win.go-to-tab(6)", &["<Alt>7"]),
    ("win.go-to-tab(7)", &["<Alt>8"]),
    ("win.go-to-tab(8)", &["<Alt>9"]),
];

pub fn register(app: &impl IsA<gtk::Application>) {
    for (action, keys) in ACCELS {
        app.set_accels_for_action(action, keys);
    }
}

pub fn dialog() -> adw::Dialog {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    for (group, commands) in GROUPS {
        let heading = label(group, "group-title");
        heading.set_xalign(0.0);
        heading.set_margin_top(10);
        page.append(&heading);
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        rows.add_css_class("boxed-list");
        for command in commands.iter().filter(|c| !c.keys.is_empty()) {
            let row = adw::ActionRow::builder().title(command.title).build();
            let keys = label(command.keys, "keycap");
            keys.set_valign(gtk::Align::Center);
            row.add_suffix(&keys);
            rows.append(&row);
        }
        page.append(&rows);
    }
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&page)
        .build();
    let view = adw::ToolbarView::builder().content(&scroller).build();
    view.add_top_bar(&adw::HeaderBar::new());
    adw::Dialog::builder()
        .title("Keyboard Shortcuts")
        .child(&view)
        .content_width(480)
        .content_height(640)
        .build()
}
