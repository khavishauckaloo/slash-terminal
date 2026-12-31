//! What runs in a terminal, read from /proc.

use std::ffi::CStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::dirs;
use crate::options::Environment;

/// Processes whose session leader is `leader`: the shell and what it started.
pub fn session_members(leader: i32) -> Vec<i32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        .filter(|pid| match stat(*pid) {
            Some((state, _, session)) => session == leader && state != b'Z',
            None => false,
        })
        .collect()
}

/// State, parent and session of a process.
pub fn stat(pid: i32) -> Option<(u8, i32, i32)> {
    let text = fs::read(format!("/proc/{pid}/stat")).ok()?;
    // The name comes first, in brackets, and may contain anything.
    let after = text.iter().rposition(|b| *b == b')')? + 1;
    let fields: Vec<&[u8]> = text[after..]
        .split(|b| b.is_ascii_whitespace())
        .filter(|field| !field.is_empty())
        .collect();
    let number = |at: usize| std::str::from_utf8(fields.get(at)?).ok()?.parse().ok();
    Some((*fields.first()?.first()?, number(1)?, number(3)?))
}

pub fn is_alive(pid: i32) -> bool {
    stat(pid).is_some_and(|(state, _, _)| state != b'Z')
}

/// Do what closing a terminal does: SIGHUP the whole session.
pub fn hang_up(leader: i32) {
    if leader <= 0 {
        return;
    }
    for pid in session_members(leader) {
        // SAFETY: sending a signal touches no memory. Failing is fine: the
        // process is gone, or belongs to another user (sudo).
        unsafe {
            libc::kill(pid, libc::SIGHUP);
            libc::kill(pid, libc::SIGCONT); // wake stopped jobs so they exit
        }
    }
}

/// The short name of a program. tmux calls itself "tmux: client".
pub fn name(pid: i32) -> Option<String> {
    let text = fs::read(format!("/proc/{pid}/comm")).ok()?;
    let text = String::from_utf8_lossy(&text);
    Some(text.trim().split(':').next()?.to_string())
}

pub fn arguments(pid: i32) -> Vec<String> {
    let text = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    text.split(|b| *b == 0)
        .map(|word| String::from_utf8_lossy(word).into_owned())
        .collect()
}

pub fn folder(pid: i32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub fn owner(pid: i32) -> Option<u32> {
    Some(fs::metadata(format!("/proc/{pid}")).ok()?.uid())
}

pub fn my_user() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// The process group in front of the terminal, or 0.
pub fn foreground(terminal: i32) -> i32 {
    // SAFETY: a bad descriptor makes this return -1.
    unsafe { libc::tcgetpgrp(terminal) }.max(0)
}

/// True while a program reads a line without showing what is typed.
pub fn hides_typing(terminal: i32) -> bool {
    let mut settings = std::mem::MaybeUninit::<libc::termios>::uninit();
    // SAFETY: tcgetattr fills `settings` when it returns 0.
    let flags = unsafe {
        if libc::tcgetattr(terminal, settings.as_mut_ptr()) != 0 {
            return false;
        }
        settings.assume_init().c_lflag
    };
    flags & libc::ICANON != 0 && flags & libc::ECHO == 0
}

fn account_shell() -> Option<PathBuf> {
    // SAFETY: called on the main thread. The entry is copied before any other
    // call could replace it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        let shell = CStr::from_ptr((*entry).pw_shell).to_str().ok()?;
        Some(PathBuf::from(shell))
    }
}

/// The login shell from the account database, then $SHELL, then sh.
pub fn user_shell(environment: &Environment) -> PathBuf {
    choose_shell(account_shell(), environment)
}

pub fn choose_shell(account: Option<PathBuf>, environment: &Environment) -> PathBuf {
    let variable = environment.get(std::ffi::OsStr::new("SHELL"));
    [account, variable.map(PathBuf::from)]
        .into_iter()
        .flatten()
        .find(|shell| shell.is_absolute() && dirs::is_executable(shell))
        .unwrap_or_else(|| PathBuf::from("/bin/sh"))
}

/// Run a helper and return what it printed. None if it fails or takes too long.
pub fn output_of(program: &str, arguments: &[&str], limit: Duration) -> Option<String> {
    use std::io::Read;
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = pipe.read_to_end(&mut text);
        let _ = send.send(text);
    });
    let begun = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if begun.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(Some(_)) => return None,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    // Something it started may keep the pipe open, so do not wait for ever.
    let text = receive.recv_timeout(limit).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}
