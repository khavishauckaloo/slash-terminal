//! The shells on this computer, and which one new tabs use.
//!
//! Nothing here changes the system. The app only remembers a choice of its own;
//! changing the login shell is left to `chsh`, where the user types the password.

use std::fs;
use std::path::{Path, PathBuf};

use crate::options::Environment;
use crate::{dirs, process, system, userdata};

/// The list the system keeps of the shells that may be a login shell.
pub const LIST: &str = "/etc/shells";

/// Shells looked for on PATH as well, as not all of them add themselves to the list.
const KNOWN: [&str; 12] = [
    "bash", "fish", "zsh", "dash", "sh", "nu", "elvish", "xonsh", "pwsh", "tcsh", "ksh", "mksh",
];

/// Entries of the list that are no use as a terminal's shell.
const LEFT_OUT: [&str; 7] = [
    "rbash",
    "git-shell",
    "nologin",
    "false",
    "true",
    "tmux",
    "screen",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub path: PathBuf,
    pub name: String,
    /// In the system's list, so it can be a login shell.
    pub listed: bool,
}

pub fn name_of(shell: &Path) -> String {
    let name = shell.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// True for the shells that tell the app where each command starts and ends.
pub fn full_support(name: &str) -> bool {
    ["bash", "fish", "zsh"].contains(&name)
}

/// The same shell, however it is reached: `/bin/bash` and `/usr/bin/bash`.
pub fn same(first: &Path, second: &Path) -> bool {
    first == second
        || (name_of(first) == name_of(second)
            && first.canonicalize().ok() == second.canonicalize().ok())
}

fn usable(path: &Path) -> bool {
    path.is_file() && dirs::is_executable(path)
}

/// The shells in `list` (the text of /etc/shells) and in `folders`, each once.
pub fn find(list: &str, folders: &[PathBuf]) -> Vec<Shell> {
    let mut paths: Vec<PathBuf> = list
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    paths.sort_by_key(|path| !path.starts_with("/usr/bin"));
    let listed = paths.len();
    for name in KNOWN {
        let found = folders.iter().map(|folder| folder.join(name));
        paths.extend(found.filter(|path| usable(path)).take(1));
    }
    let mut shells: Vec<Shell> = Vec::new();
    for (index, path) in paths.into_iter().enumerate() {
        let name = name_of(&path);
        let known = shells.iter().any(|shell| shell.name == name);
        if known || LEFT_OUT.contains(&name.as_str()) || !usable(&path) {
            continue;
        }
        shells.push(Shell {
            path,
            name,
            listed: index < listed,
        });
    }
    // `sh` and `csh` are often only another name for a shell already here.
    let real: Vec<_> = shells
        .iter()
        .filter(|shell| !["sh", "csh"].contains(&shell.name.as_str()))
        .map(|shell| shell.path.canonicalize().ok())
        .collect();
    shells.retain(|shell| {
        !["sh", "csh"].contains(&shell.name.as_str())
            || !real.contains(&shell.path.canonicalize().ok())
    });
    shells.sort_by_key(|shell| (!full_support(&shell.name), shell.name.clone()));
    shells
}

/// The shells on this computer now.
pub fn installed() -> Vec<Shell> {
    let list = fs::read_to_string(system::shell_list()).unwrap_or_default();
    find(&list, &system::path_folders())
}

/// The shell of the user's account.
pub fn login(environment: &Environment) -> PathBuf {
    system::shell().unwrap_or_else(|| process::user_shell(environment))
}

/// The shell chosen in the app, if it is still there.
pub fn chosen() -> Option<PathBuf> {
    let saved = userdata::load().shell.map(PathBuf::from);
    saved.filter(|path| path.is_absolute() && usable(path))
}

/// What new tabs and panes start.
pub fn for_new_tabs(environment: &Environment) -> PathBuf {
    chosen().unwrap_or_else(|| login(environment))
}

/// Remember a choice. None follows the login shell.
pub fn choose(shell: Option<&Path>) {
    let shell = shell.map(|path| path.to_string_lossy().into_owned());
    userdata::update(|data| data.shell = shell);
}

/// What can change while the app runs.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub shells: Vec<Shell>,
    pub login: PathBuf,
}

impl State {
    pub fn now(environment: &Environment) -> Self {
        State {
            shells: installed(),
            login: login(environment),
        }
    }
}
