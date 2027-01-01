//! Start the user's shell so that it reports its commands.
//!
//! Only the shell started by this app is affected. No file of the user's is
//! edited, and other shells start exactly as usual.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::options::Environment;

const FILES: [(&str, &str); 3] = [
    ("gap.bash", include_str!("../shell/gap.bash")),
    ("gap.fish", include_str!("../shell/gap.fish")),
    ("zsh/.zshenv", include_str!("../shell/zsh/.zshenv")),
];

/// A private folder with the shell files, deleted when this is dropped.
pub struct ShellFiles(PathBuf);

impl ShellFiles {
    pub fn write() -> io::Result<Self> {
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let base = base
            .filter(|folder| folder.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let folder = gtk::glib::mkdtemp(base.join("xorez-terminal-XXXXXX"))
            .ok_or_else(io::Error::last_os_error)?;
        let files = ShellFiles(folder);
        fs::create_dir(files.0.join("zsh"))?;
        for (name, text) in FILES {
            fs::write(files.0.join(name), text)?;
        }
        Ok(files)
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }
}

impl Drop for ShellFiles {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fish_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The command for an interactive shell. `environment` may gain variables.
pub fn launch(shell: &Path, files: Option<&Path>, environment: &mut Environment) -> Vec<OsString> {
    let mut command = vec![shell.as_os_str().to_owned()];
    let Some(files) = files else {
        return command; // a plain shell, without exit codes and history jumps
    };
    match shell.file_name().and_then(OsStr::to_str) {
        Some("bash") => {
            command.push("--rcfile".into());
            command.push(files.join("gap.bash").into());
        }
        Some("fish") => {
            command.push("--init-command".into());
            command.push(format!("source {}", fish_quote(&files.join("gap.fish"))).into());
        }
        Some("zsh") => {
            let own = environment.get(OsStr::new("ZDOTDIR")).cloned();
            environment.insert("XOREZ_ZDOTDIR".into(), own.unwrap_or_default());
            environment.insert("ZDOTDIR".into(), files.join("zsh").into());
        }
        _ => {}
    }
    command
}
