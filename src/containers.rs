//! Podman and Distrobox containers on this computer.

use std::ffi::OsString;
use std::time::Duration;

use crate::{dirs, process};

const PODMAN_SHELL: &str = "podman start \"$1\" >/dev/null && exec podman exec -it \"$1\" \
     sh -c \"command -v bash >/dev/null && exec bash; exec sh\"";

#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub name: String,
    pub kind: &'static str,
    /// Opens a shell inside it.
    pub command: Vec<OsString>,
}

/// Ask the installed tools. This can take a moment, so not on the main thread.
pub fn find() -> Vec<Container> {
    let run = |program: &str, arguments: &[&str]| {
        dirs::which(program)?;
        process::output_of(program, arguments, Duration::from_secs(3))
    };
    list(
        run("distrobox", &["list", "--no-color"]).as_deref(),
        run("podman", &["ps", "-a", "--format", "{{.Names}}"]).as_deref(),
    )
}

/// Read what the tools printed. None for one that is not installed.
pub fn list(distrobox: Option<&str>, podman: Option<&str>) -> Vec<Container> {
    let words = |words: &[&str]| words.iter().map(OsString::from).collect();
    let mut found: Vec<Container> = Vec::new();
    for line in distrobox.unwrap_or("").lines().skip(1) {
        let name = line.split('|').nth(1).unwrap_or("").trim();
        if !name.is_empty() {
            found.push(Container {
                name: name.into(),
                kind: "Distrobox",
                command: words(&["distrobox", "enter", name]),
            });
        }
    }
    for name in podman.unwrap_or("").lines().map(str::trim) {
        let known = found.iter().any(|box_| box_.name == name);
        if !name.is_empty() && !name.starts_with('-') && !known {
            found.push(Container {
                name: name.into(),
                kind: "Podman",
                command: words(&["/bin/sh", "-c", PODMAN_SHELL, "sh", name]),
            });
        }
    }
    found
}
