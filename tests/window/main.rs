//! Drive the real application with real shells and check what happens.
//!
//! Needs a display:  bash tools/test.sh [shell]

mod commands;
mod help;
mod outside;
mod panes;
mod shell;
mod shells;
mod stress;
mod tabs;
mod text;
mod windows;

use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use gtk::glib;
use gtk::prelude::*;
use help::*;
use xorez_terminal::app::Application;
use xorez_terminal::terminal::Session;
use xorez_terminal::window::Window;
use xorez_terminal::{dirs, identity, process, system};

static COMPLAINTS: AtomicUsize = AtomicUsize::new(0);

pub struct Stage {
    pub app: Application,
    pub window: Window,
    /// "bash", "fish" or "zsh"
    pub shell: String,
}

impl Stage {
    pub fn tab(&self) -> Session {
        current(&self.window)
    }

    pub fn act(&self, name: &str, wait: f64) {
        act(&self.window, name, wait);
    }

    pub fn said(&self) -> String {
        self.window.last_notice()
    }

    pub fn tab_count(&self) -> i32 {
        self.window.tab_view().n_pages()
    }

    /// Back to one tab with one terminal.
    pub fn tidy(&self) {
        close_dialog(&self.window);
        for window in others(&self.app, &self.window) {
            window.destroy_now();
        }
        self.window.close_other_tabs(&self.window.pages()[0]);
        pump(0.5);
        let split = self.window.current_split().expect("a tab is open");
        while split.is_divided() {
            split.close_pane(&split.panes()[split.panes().len() - 1]);
        }
        pump(0.5);
    }
}

/// Count what GTK and GLib complain about. There should be nothing.
fn listen_for_complaints() {
    glib::log_set_writer_func(|level, fields| {
        let field = |key: &str| {
            let found = fields.iter().find(|field| field.key() == key);
            found.and_then(|field| field.value_str()).unwrap_or("")
        };
        // The message bus of the test has no desktop behind it.
        let ours = [
            "Gtk",
            "Gdk",
            "GLib",
            "GLib-GObject",
            "Adwaita",
            "VTE",
            "GLib-GIO",
        ];
        let serious = matches!(level, glib::LogLevel::Critical | glib::LogLevel::Warning);
        if serious && ours.contains(&field("GLIB_DOMAIN")) {
            COMPLAINTS.fetch_add(1, Ordering::Relaxed);
            eprintln!("{}: {}", field("GLIB_DOMAIN"), field("MESSAGE"));
        }
        glib::LogWriterOutput::Handled
    });
}

fn main() -> ExitCode {
    // Never touch the tabs and settings of whoever runs this.
    let private = new_folder();
    for name in [
        "XDG_STATE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_RUNTIME_DIR",
        "TMPDIR",
    ] {
        let folder = private.join(name);
        std::fs::create_dir(&folder).expect("a folder");
        std::env::set_var(name, folder);
    }
    listen_for_complaints();

    let chosen = std::env::args().nth(1);
    let shell = chosen.map_or_else(
        || process::user_shell(&std::env::vars_os().collect()),
        |name| dirs::which(&name).expect("that shell is not installed"),
    );
    system::stand_in(|s| s.shell = Some(shell.clone()));

    let app = Application::new(&format!("{}.Test", identity::APP_ID));
    app.register(gtk::gio::Cancellable::NONE)
        .expect("a display");
    let window = app.open_window(None);
    pump(2.5);
    let name = shell.file_name().unwrap_or_default().to_string_lossy();
    let mut stage = Stage {
        app,
        window,
        shell: name.into_owned(),
    };

    // Name parts to run only those.
    let parts: Vec<String> = std::env::args().skip(2).collect();
    let wanted = |part: &str| parts.is_empty() || parts.iter().any(|name| name == part);
    if wanted("shell") {
        shell::run(&stage, &shell);
    }
    if wanted("text") {
        text::run(&stage);
    }
    if wanted("tabs") {
        tabs::run(&stage);
    }
    if wanted("panes") {
        panes::run(&stage);
    }
    if wanted("commands") {
        commands::run(&stage);
    }
    if wanted("shells") {
        shells::run(&stage);
    }
    if wanted("outside") {
        outside::run(&stage);
    }
    if wanted("stress") {
        stress::run(&mut stage);
    }
    if wanted("windows") {
        windows::run(&mut stage);
    }

    let complaints = COMPLAINTS.load(Ordering::Relaxed);
    check(
        "GTK had nothing to complain about",
        complaints == 0,
        complaints,
    );

    let _ = std::fs::remove_dir_all(private);
    let (passed, all) = results();
    println!("\n{passed}/{all} passed");
    if passed == all {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
