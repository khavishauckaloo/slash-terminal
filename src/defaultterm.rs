//! Choosing this app as the preferred terminal, for this user only.
//!
//! xdg-terminal-exec reads a list per desktop, such as
//! ubuntu-xdg-terminals.list, before the general xdg-terminals.list. The entry
//! has to go in both, or a desktop list naming another terminal wins.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::process;

const GENERAL: &str = "xdg-terminals.list";
pub const ENTRY: &str = "io.github.khavishauckaloo.XorezTerminal.desktop";

/// The lists that must name this app: this desktop's, others that exist, and
/// the general one.
pub fn targets(config: &Path, desktop: &str) -> Vec<PathBuf> {
    let desktop = desktop.to_lowercase();
    let names = desktop
        .split(':')
        .filter(|name| !name.is_empty() && !name.contains('/'));
    let mut wanted: Vec<PathBuf> = names
        .map(|name| config.join(format!("{name}-{GENERAL}")))
        .enumerate()
        .filter(|(at, path)| *at == 0 || path.is_file())
        .map(|(_, path)| path)
        .collect();
    wanted.push(config.join(GENERAL));
    wanted
}

fn lines(path: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().map(String::from).collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Put this app first in each list and leave the rest as it was.
pub fn set_default(config: &Path, desktop: &str) -> io::Result<()> {
    for path in targets(config, desktop) {
        let mut wanted = vec![ENTRY.to_string()];
        wanted.extend(lines(&path)?.into_iter().filter(|line| line != ENTRY));
        fs::create_dir_all(config)?;
        fs::write(&path, wanted.join("\n") + "\n")?;
    }
    Ok(())
}

/// Take this app out of every list in the user's configuration.
pub fn forget(config: &Path) {
    let Ok(entries) = fs::read_dir(config) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !name.ends_with(GENERAL) {
            continue;
        }
        let Ok(before) = lines(&path) else { continue };
        let rest: Vec<_> = before.iter().filter(|line| *line != ENTRY).collect();
        if rest.len() == before.len() {
            continue;
        }
        let _ = if rest.is_empty() {
            fs::remove_file(&path)
        } else {
            let rest: Vec<&str> = rest.into_iter().map(String::as_str).collect();
            fs::write(&path, rest.join("\n") + "\n")
        };
    }
}

pub fn desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

/// The terminal the system would open now, or None if it cannot say.
pub fn current() -> Option<String> {
    let limit = Duration::from_secs(5);
    let answer = process::output_of("xdg-terminal-exec", &["--print-id"], limit)?;
    let answer = answer.trim();
    (!answer.is_empty()).then(|| answer.to_string())
}

/// Whether an answer from `current` is this app.
pub fn is_this_app(answer: &str) -> bool {
    answer.split(':').next() == Some(ENTRY)
}
