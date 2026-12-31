//! Remove the app from inside the app.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

use gtk::gio;

use crate::{defaultterm, dirs, identity, store, userdata};

pub const PACKAGE_COMMAND: &[&str] = &["pkexec", "apt-get", "remove", "--yes", identity::SLUG];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Installed with the .deb.
    Package,
    /// Installed with scripts/install.sh.
    User,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done,
    /// The password prompt was dismissed.
    Cancelled,
    Failed(String),
}

/// How this program was installed. None if it runs from the source folder.
pub fn kind(program: &Path) -> Option<Kind> {
    if program == Path::new("/usr/bin").join(identity::SLUG) {
        return Some(Kind::Package);
    }
    let own = dirs::home().join(".local/bin").join(identity::SLUG);
    let own = fs::canonicalize(&own).unwrap_or(own);
    (program == own).then_some(Kind::User)
}

/// Delete what scripts/install.sh put in the home folder.
fn remove_user_files() -> io::Result<()> {
    let data = dirs::data();
    let id = identity::APP_ID;
    for path in [
        data.join(format!("applications/{id}.desktop")),
        data.join(format!("metainfo/{id}.metainfo.xml")),
        data.join(format!("icons/hicolor/scalable/apps/{id}.svg")),
        data.join("nautilus/scripts/Open in Slash Terminal"),
    ] {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    // The program last: without it there is nothing to try again with.
    fs::remove_file(dirs::home().join(".local/bin").join(identity::SLUG))
}

fn forget_everything() {
    defaultterm::forget(&dirs::config());
    store::forget(&store::path());
    userdata::forget();
}

/// Uninstall, then say how it went.
pub fn run(kind: Kind, package_command: &[&str], then: impl FnOnce(Outcome) + 'static) {
    if kind == Kind::User {
        then(match remove_user_files() {
            Ok(()) => {
                forget_everything();
                Outcome::Done
            }
            Err(error) => Outcome::Failed(error.to_string()),
        });
        return;
    }
    let words: Vec<&OsStr> = package_command.iter().map(OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_PIPE;
    let process = match gio::Subprocess::newv(&words, flags) {
        Ok(process) => process,
        Err(error) => return then(Outcome::Failed(error.message().into())),
    };
    let finished = process.clone();
    process.communicate_utf8_async(None, gio::Cancellable::NONE, move |result| {
        let errors = match result {
            Ok((_, errors)) => errors.unwrap_or_default(),
            Err(error) => return then(Outcome::Failed(error.message().into())),
        };
        let status = if finished.has_exited() {
            finished.exit_status()
        } else {
            -1
        };
        then(match status {
            0 => {
                forget_everything();
                Outcome::Done
            }
            126 => Outcome::Cancelled,
            _ => Outcome::Failed(match errors.trim().lines().last() {
                Some(line) => line.to_string(),
                None => format!("apt-get ended with {status}"),
            }),
        });
    });
}
