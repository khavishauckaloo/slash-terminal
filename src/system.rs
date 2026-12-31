//! Everything that reaches outside the app goes through here: the browser,
//! Files, editors, notifications and leaving. The tests put a recorder in its
//! place, so they never open anything on the machine they run on.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::uninstall::{Kind, Outcome};
use crate::{defaultterm, dirs, identity, releases, uninstall, update};

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    OpenLink(String),
    OpenFolder(PathBuf),
    ShowInFolder(PathBuf),
    StartEditor(Vec<OsString>),
    Notify {
        id: String,
        title: String,
        body: String,
        /// The terminal it is about.
        terminal: u32,
    },
    Restart,
    Quit,
}

/// What the tests want the outside world to look like. None means real.
#[derive(Default)]
pub struct StandIn {
    pub effects: Vec<Effect>,
    pub shell: Option<PathBuf>,
    /// In place of /etc/shells and the folders on PATH.
    pub shell_list: Option<PathBuf>,
    pub path_folders: Option<Vec<PathBuf>>,
    /// The program run in place of chsh.
    pub change_shell: Option<PathBuf>,
    pub default_terminal: Option<Option<String>>,
    pub refuse_default: bool,
    pub release: Option<Option<String>>,
    pub installed_as: Option<Option<Kind>>,
    pub uninstall: Option<Outcome>,
    /// Editors that seem installed.
    pub editors: Option<Vec<String>>,
    pub long_command: Option<f64>,
    pub looking: Option<bool>,
}

thread_local! {
    static STAND_IN: RefCell<Option<StandIn>> = const { RefCell::new(None) };
}

/// Change the stand-in, putting it in place if there is none yet.
pub fn stand_in<T>(change: impl FnOnce(&mut StandIn) -> T) -> T {
    STAND_IN.with_borrow_mut(|current| change(current.get_or_insert_with(StandIn::default)))
}

fn pretend<T>(read: impl FnOnce(&StandIn) -> Option<T>) -> Option<T> {
    STAND_IN.with_borrow(|current| current.as_ref().and_then(read))
}

/// Record an effect instead of doing it. False when there is no stand-in.
pub(crate) fn recorded(effect: &Effect) -> bool {
    STAND_IN.with_borrow_mut(|current| match current {
        Some(stand_in) => {
            stand_in.effects.push(effect.clone());
            true
        }
        None => false,
    })
}

/// Do something outside the app. False if it could not even be started.
pub fn perform(effect: Effect, window: Option<&gtk::Window>) -> bool {
    if recorded(&effect) {
        return true;
    }
    let none = gio::Cancellable::NONE;
    match effect {
        Effect::OpenLink(uri) => gtk::UriLauncher::new(&uri).launch(window, none, |_| {}),
        Effect::OpenFolder(path) => {
            let file = gio::File::for_path(path);
            gtk::FileLauncher::new(Some(&file)).launch(window, none, |_| {});
        }
        Effect::ShowInFolder(path) => {
            let file = gio::File::for_path(path);
            gtk::FileLauncher::new(Some(&file)).open_containing_folder(window, none, |_| {});
        }
        Effect::StartEditor(command) => {
            let words: Vec<&std::ffi::OsStr> = command.iter().map(|word| word.as_ref()).collect();
            return gio::Subprocess::newv(&words, gio::SubprocessFlags::NONE).is_ok();
        }
        Effect::Notify {
            id,
            title,
            body,
            terminal,
        } => {
            let Some(app) = gio::Application::default() else {
                return false;
            };
            let notification = gio::Notification::new(&title);
            notification.set_body(Some(&body));
            notification.set_icon(&gio::ThemedIcon::new(identity::APP_ID));
            notification
                .set_default_action_and_target_value("app.show-tab", Some(&terminal.to_variant()));
            app.send_notification(Some(&id), &notification);
        }
        Effect::Restart | Effect::Quit => {
            if let Some(app) = gio::Application::default() {
                app.quit();
            }
        }
    }
    true
}

pub fn shell() -> Option<PathBuf> {
    pretend(|s| s.shell.clone())
}

pub fn shell_list() -> PathBuf {
    pretend(|s| s.shell_list.clone()).unwrap_or_else(|| crate::shells::LIST.into())
}

pub fn path_folders() -> Vec<PathBuf> {
    pretend(|s| s.path_folders.clone()).unwrap_or_else(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path).collect()
    })
}

pub fn change_shell() -> Option<PathBuf> {
    pretend(|s| s.change_shell.clone()).or_else(|| dirs::which("chsh"))
}

pub fn is_installed(program: &str) -> bool {
    pretend(|s| {
        let editors = s.editors.as_ref()?;
        Some(editors.iter().any(|editor| editor == program))
    })
    .unwrap_or_else(|| dirs::which(program).is_some())
}

/// A command must run this long, in seconds, before its end is worth telling.
pub fn long_command() -> f64 {
    pretend(|s| s.long_command).unwrap_or(10.0)
}

pub fn is_looking_at(window: &gtk::Window) -> bool {
    pretend(|s| s.looking).unwrap_or_else(|| window.is_active())
}

/// Make this the default terminal. Then the answer is what the system would
/// open, or None if it cannot say.
pub fn set_default_terminal() -> Result<Option<String>, String> {
    if pretend(|s| s.refuse_default.then_some(())).is_some() {
        return Err("Read-only file system".into());
    }
    defaultterm::set_default(&dirs::config(), &defaultterm::desktop())
        .map_err(|error| error.to_string())?;
    Ok(pretend(|s| s.default_terminal.clone()).unwrap_or_else(defaultterm::current))
}

/// Ask for the latest release without holding up the window.
pub fn latest_release(then: impl FnOnce(Option<String>) + 'static) {
    if let Some(release) = pretend(|s| s.release.clone()) {
        then(release);
        return;
    }
    glib::spawn_future_local(async move {
        let answer = gio::spawn_blocking(releases::latest).await;
        then(answer.unwrap_or(None));
    });
}

pub fn installed_as() -> Option<Kind> {
    pretend(|s| s.installed_as).unwrap_or_else(|| uninstall::kind(&update::program()))
}

pub fn run_uninstall(kind: Kind, then: impl FnOnce(Outcome) + 'static) {
    match pretend(|s| s.uninstall.clone()) {
        Some(outcome) => then(outcome),
        None => uninstall::run(kind, uninstall::PACKAGE_COMMAND, then),
    }
}

/// Open a path the user clicked. Folders open in Files and text in an editor.
/// Nothing is ever run.
pub fn open_path(path: &Path, line: Option<u32>, window: Option<&gtk::Window>) {
    use crate::paths;
    if path.is_dir() {
        perform(Effect::OpenFolder(path.into()), window);
        return;
    }
    if paths::is_text(path) {
        if let Some(command) = paths::editor_command(path, line, is_installed) {
            if perform(Effect::StartEditor(command), window) {
                return;
            }
        }
    }
    // Show it in its folder instead of handing it to a program.
    perform(Effect::ShowInFolder(path.into()), window);
}
