//! What the window tests are written with.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use vte::prelude::*;
use xorez_terminal::app::Application;
use xorez_terminal::options::Environment;
use xorez_terminal::system::{self, Effect};
use xorez_terminal::terminal::Session;
use xorez_terminal::window::Window;

thread_local! {
    static RESULTS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

pub fn check(name: &str, ok: bool, detail: impl Debug) {
    RESULTS.with_borrow_mut(|results| results.push(ok));
    if ok {
        println!("PASS {name}");
    } else {
        println!("FAIL {name}  {detail:?}");
    }
}

/// How many passed, and how many there were.
pub fn results() -> (usize, usize) {
    RESULTS.with_borrow(|results| (results.iter().filter(|ok| **ok).count(), results.len()))
}

/// Let the app run for a while.
pub fn pump(seconds: f64) {
    let main = glib::MainLoop::new(None, false);
    let quit = main.clone();
    glib::timeout_add_local_once(Duration::from_secs_f64(seconds), move || quit.quit());
    main.run();
}

/// Let the app run until something is true, or for eight seconds.
pub fn wait_until(ready: impl Fn() -> bool) -> bool {
    for _ in 0..40 {
        if ready() {
            return true;
        }
        pump(0.2);
    }
    ready()
}

/// The part of the terminal in view.
pub fn text(session: &Session) -> String {
    let text = session.vte().text_format(vte::Format::Text);
    text.map(String::from).unwrap_or_default()
}

pub fn rows(session: &Session) -> Vec<String> {
    let all = session.all_text();
    all.split('\n').map(|row| row.trim_end().into()).collect()
}

/// Type something.
pub fn send(session: &Session, typed: &str, wait: f64) {
    session.vte().feed_child(typed.as_bytes());
    pump(wait);
}

pub fn expect(session: &Session, needle: &str) -> bool {
    wait_until(|| text(session).contains(needle))
}

/// Run a window action, as its menu item or key would.
pub fn act(window: &Window, name: &str, wait: f64) {
    window.run(&format!("win.{name}"));
    pump(wait);
}

pub fn current(window: &Window) -> Session {
    window.current().expect("a tab is open")
}

/// The question or message in view.
pub fn question(window: &Window) -> Option<adw::AlertDialog> {
    window.visible_dialog().and_downcast()
}

/// Answer the question in view.
pub fn answer(window: &Window, response: &str) {
    if let Some(dialog) = question(window) {
        dialog.emit_by_name::<()>("response", &[&response]);
        dialog.force_close();
    }
    pump(1.0);
}

/// Fill in the line the question asks for, then save.
pub fn answer_text(window: &Window, text: &str) {
    let entry = question(window).and_then(|dialog| dialog.extra_child());
    if let Some(entry) = entry.and_downcast::<gtk::Entry>() {
        entry.set_text(text);
    }
    answer(window, "save");
}

pub fn close_dialog(window: &Window) {
    if let Some(dialog) = window.visible_dialog() {
        dialog.force_close();
    }
    pump(0.6);
}

pub fn copied(clipboard: &gtk::gdk::Clipboard) -> String {
    let found = Rc::new(RefCell::new(None));
    let into = found.clone();
    clipboard.read_text_async(gtk::gio::Cancellable::NONE, move |text| {
        into.replace(text.ok().flatten());
    });
    pump(0.6);
    let text = found.take();
    text.map(String::from).unwrap_or_default()
}

pub fn effects() -> Vec<Effect> {
    system::stand_in(|s| std::mem::take(&mut s.effects))
}

/// The ids of the notifications sent since the last look.
pub fn notified() -> Vec<String> {
    let sent = effects().into_iter().filter_map(|effect| match effect {
        Effect::Notify { id, .. } => Some(id),
        _ => None,
    });
    sent.collect()
}

pub fn environment() -> Rc<Environment> {
    Rc::new(std::env::vars_os().collect::<BTreeMap<_, _>>())
}

/// The other windows in view.
pub fn others(app: &Application, window: &Window) -> Vec<Window> {
    let windows = app.xorez_windows().into_iter();
    windows
        .filter(|other| other != window && other.is_mapped())
        .collect()
}

/// A new empty folder.
pub fn new_folder() -> PathBuf {
    glib::mkdtemp(std::env::temp_dir().join("xorez-test-XXXXXX")).expect("a folder")
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// A sum the shell works out, so the typed text never matches the answer.
pub fn sum(shell: &str, expression: &str) -> String {
    if shell == "fish" {
        format!("(math \"{expression}\")")
    } else {
        format!("$(({expression}))")
    }
}

pub fn scroll_position(session: &Session) -> f64 {
    let scrolled: gtk::Scrollable = session.vte().clone().upcast();
    scrolled.vadjustment().map_or(0.0, |a| a.value())
}
