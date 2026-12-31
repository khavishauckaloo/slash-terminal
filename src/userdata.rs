//! Things the user chose to keep: saved commands, tab groups and switches.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::store::SavedTab;
use crate::{dirs, identity};

#[derive(Debug, Clone, PartialEq)]
pub struct UserData {
    pub commands: Vec<String>,
    pub groups: Vec<(String, Vec<SavedTab>)>,
    pub update_check: bool,
    /// The shell for new tabs. None follows the login shell.
    pub shell: Option<String>,
    /// Seconds since 1970.
    pub last_check: f64,
}

impl Default for UserData {
    fn default() -> Self {
        UserData {
            commands: Vec::new(),
            groups: Vec::new(),
            update_check: true,
            shell: None,
            last_check: 0.0,
        }
    }
}

pub fn path() -> PathBuf {
    dirs::config().join(identity::SLUG).join("saved.json")
}

impl UserData {
    /// What was saved. The defaults if there is nothing or it is damaged.
    pub fn load(path: &Path) -> Self {
        let data: Value = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let commands = data.get("commands").and_then(Value::as_array);
        let groups = data.get("groups").and_then(Value::as_object);
        UserData {
            commands: commands
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(String::from))
                .collect(),
            groups: groups
                .into_iter()
                .flatten()
                .filter_map(|(name, tabs)| {
                    let tabs = tabs.as_array()?;
                    let tabs = tabs.iter().filter_map(SavedTab::from_json);
                    Some((name.clone(), tabs.collect()))
                })
                .collect(),
            update_check: data.get("update_check") != Some(&Value::Bool(false)),
            shell: data.get("shell").and_then(Value::as_str).map(String::from),
            last_check: data
                .get("last_check")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
        }
    }

    pub fn save(&self, path: &Path) -> bool {
        let groups: Map<String, Value> = self
            .groups
            .iter()
            .map(|(name, tabs)| (name.clone(), tabs.iter().map(SavedTab::to_json).collect()))
            .collect();
        let data = json!({
            "commands": self.commands,
            "groups": groups,
            "update_check": self.update_check,
            "shell": self.shell,
            "last_check": self.last_check,
        });
        dirs::write_private(path, &data.to_string()).is_ok()
    }

    /// False if there is nothing to add or it is already there.
    pub fn add_command(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || self.commands.iter().any(|c| c == text) {
            return false;
        }
        self.commands.push(text.to_string());
        let extra = self.commands.len().saturating_sub(200);
        self.commands.drain(..extra);
        true
    }

    pub fn remove_command(&mut self, text: &str) {
        self.commands.retain(|c| c != text);
    }

    pub fn set_group(&mut self, name: &str, tabs: Vec<SavedTab>) {
        match self.groups.iter_mut().find(|(known, _)| known == name) {
            Some(group) => group.1 = tabs,
            None => self.groups.push((name.to_string(), tabs)),
        }
    }

    pub fn group(&self, name: &str) -> Vec<SavedTab> {
        let found = self.groups.iter().find(|(known, _)| known == name);
        found.map(|(_, tabs)| tabs.clone()).unwrap_or_default()
    }

    pub fn remove_group(&mut self, name: &str) {
        self.groups.retain(|(known, _)| known != name);
    }
}

/// Change what is saved. The result is `change`'s own.
pub fn update<T>(change: impl FnOnce(&mut UserData) -> T) -> T {
    let path = path();
    let mut data = UserData::load(&path);
    let result = change(&mut data);
    data.save(&path);
    result
}

pub fn load() -> UserData {
    UserData::load(&path())
}

/// Delete the saved commands and groups.
pub fn forget() {
    dirs::remove_private(&path());
}

pub fn history_file(shell: &str, home: &Path, data: &Path) -> PathBuf {
    match shell {
        "fish" => data.join("fish/fish_history"),
        "zsh" => home.join(".zsh_history"),
        _ => home.join(".bash_history"),
    }
}

/// Commands from a shell's own history file, newest first, each once.
pub fn shell_history(shell: &str, file: &Path, limit: usize) -> Vec<String> {
    let mut bytes = Vec::new();
    let read = || -> std::io::Result<Vec<u8>> {
        let mut handle = fs::File::open(file)?;
        let end = handle.seek(SeekFrom::End(0))?;
        handle.seek(SeekFrom::Start(end.saturating_sub(200_000)))?;
        handle.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let Ok(bytes) = read() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for line in text.lines().rev() {
        let line = match shell {
            "fish" => match line.strip_prefix("- cmd: ") {
                Some(line) => line,
                None => continue,
            },
            "zsh" if line.starts_with(": ") => line.split_once(';').map_or(line, |(_, l)| l),
            _ => line,
        };
        // bash writes the time of a command as a comment above it
        let stamp = line.strip_prefix('#');
        if stamp.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let line = line.trim();
        if !line.is_empty() && seen.insert(line) {
            found.push(line.to_string());
            if found.len() >= limit {
                break;
            }
        }
    }
    found
}
