//! Keeps settings, saved tabs and the default choice from before the rename.

use std::fs;
use std::path::Path;

const OLD_ID: &str = "io.github.khavishauckaloo.SlashTerminal";

pub fn run(config: &Path, state: &Path) {
    adopt(
        &config.join("slash-terminal"),
        &config.join("xorez-terminal"),
    );
    adopt(&state.join("slash-terminal"), &state.join("xorez-terminal"));
    let Ok(entries) = fs::read_dir(config) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .ends_with("xdg-terminals.list")
        {
            reword(&entry.path(), OLD_ID, crate::identity::APP_ID);
        }
    }
}

/// Move what is in `old` to `new`. Nothing that already exists is overwritten.
fn adopt(old: &Path, new: &Path) {
    let Ok(entries) = fs::read_dir(old) else {
        return;
    };
    let _ = fs::create_dir_all(new);
    for entry in entries.flatten() {
        let to = new.join(entry.file_name());
        if !to.exists() {
            let _ = fs::rename(entry.path(), to);
        }
    }
    let _ = fs::remove_dir(old);
}

/// Change one name for another inside a file, if the file has it.
fn reword(file: &Path, old: &str, new: &str) {
    match fs::read_to_string(file) {
        Ok(text) if text.contains(old) => {
            let _ = fs::write(file, text.replace(old, new));
        }
        _ => {}
    }
}
