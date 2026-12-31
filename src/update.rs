//! Notice when the app has been updated on disk, and restart into it.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::options::Environment;

/// This program's file. Ask once at the start: after an update the system
/// reports the old, deleted file.
pub fn program() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// Changes whenever a new copy is installed. None while there is no copy.
pub fn fingerprint(program: &Path) -> Option<(u64, i64, u64)> {
    let file = fs::metadata(program).ok()?;
    let changed = file.mtime() * 1_000_000_000 + file.mtime_nsec();
    Some((file.ino(), changed, file.len()))
}

/// The command that starts the app again once process `pid` has gone.
pub fn relaunch_command(program: &Path, environment: &Environment, pid: u32) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\"")
        .arg("sh")
        .arg(pid.to_string())
        .arg(program)
        .env_clear()
        .envs(environment)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid may be called between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid(); // outlive the terminal this was started from
            Ok(())
        });
    }
    command
}
