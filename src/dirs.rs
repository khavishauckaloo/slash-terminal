//! Where files go, following the XDG base directory rules.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    gtk::glib::home_dir()
}

fn base(variable: &str, fallback: &str) -> PathBuf {
    match env::var_os(variable) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => home().join(fallback),
    }
}

pub fn config() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config")
}

pub fn state() -> PathBuf {
    base("XDG_STATE_HOME", ".local/state")
}

pub fn data() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}

/// Write a file only the user can read. It is replaced in one step, so a power
/// cut never leaves half of it.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(text.as_bytes())?;
    fs::rename(&temporary, path)
}

/// Delete a file written by `write_private`, and its folder if that is empty.
pub fn remove_private(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(path.with_extension("tmp"));
    if let Some(parent) = path.parent() {
        let _ = fs::remove_dir(parent);
    }
}

/// `~` and `~/folder` as full paths. Anything else is returned as it is.
pub fn expand(path: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) if rest.as_os_str().is_empty() => home(),
        Ok(rest) => home().join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// The path without `.` and `..`, whether or not it exists.
pub fn normal(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    clean
}

/// The full path of a program, as a shell would find it.
pub fn which(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|folder| folder.join(program))
        .find(|file| file.is_file() && is_executable(file))
}

pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `name` is a valid C string for the whole call.
    unsafe { libc::access(name.as_ptr(), libc::X_OK) == 0 }
}
