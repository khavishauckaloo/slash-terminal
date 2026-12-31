//! Remember open tabs between runs.
//!
//! Only folders, tab titles and window sizes are written, never commands or
//! output, to a file that only the user can read.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::{dirs, identity};

pub const MAX_PANES: usize = 4;

/// The panes of a tab: a folder, or two halves side by side or stacked.
#[derive(Debug, Clone, PartialEq)]
pub enum Layout {
    Pane(PathBuf),
    Split {
        vertical: bool,
        halves: Box<(Layout, Layout)>,
    },
}

impl Layout {
    pub fn split(vertical: bool, first: Layout, second: Layout) -> Self {
        Layout::Split {
            vertical,
            halves: Box::new((first, second)),
        }
    }

    /// The top left pane.
    pub fn first(&self) -> &Path {
        match self {
            Layout::Pane(folder) => folder,
            Layout::Split { halves, .. } => halves.0.first(),
        }
    }

    pub fn panes(&self) -> Vec<PathBuf> {
        match self {
            Layout::Pane(folder) => vec![folder.clone()],
            Layout::Split { halves, .. } => {
                let mut panes = halves.0.panes();
                panes.extend(halves.1.panes());
                panes
            }
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Layout::Pane(folder) => json!(folder.to_string_lossy()),
            Layout::Split { vertical, halves } => json!([
                if *vertical { "v" } else { "h" },
                halves.0.to_json(),
                halves.1.to_json()
            ]),
        }
    }

    fn from_json(value: &Value, depth: usize) -> Option<Self> {
        if let Some(folder) = value.as_str() {
            return Some(Layout::Pane(folder.into()));
        }
        let [kind, first, second] = value.as_array()?.as_slice() else {
            return None;
        };
        let vertical = match kind.as_str()? {
            "v" => true,
            "h" => false,
            _ => return None,
        };
        if depth >= MAX_PANES {
            return None;
        }
        Some(Layout::split(
            vertical,
            Layout::from_json(first, depth + 1)?,
            Layout::from_json(second, depth + 1)?,
        ))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedTab {
    pub title: String,
    pub layout: Layout,
    pub pinned: bool,
    pub focused: usize,
}

impl SavedTab {
    pub fn to_json(&self) -> Value {
        let panes: Vec<_> = self.layout.panes();
        let panes: Vec<_> = panes.iter().map(|p| p.to_string_lossy()).collect();
        json!({
            "title": self.title,
            "panes": panes,
            "layout": self.layout.to_json(),
            "pinned": self.pinned,
            "focused": self.focused,
        })
    }

    /// One saved tab with anything unexpected left out.
    pub fn from_json(value: &Value) -> Option<Self> {
        let panes: Vec<PathBuf> = value
            .get("panes")?
            .as_array()?
            .iter()
            .filter_map(|pane| pane.as_str().map(PathBuf::from))
            .take(MAX_PANES)
            .collect();
        let layout = value
            .get("layout")
            .and_then(|layout| Layout::from_json(layout, 0))
            .filter(|layout| layout.panes().len() == panes.len())
            // A tree that makes no sense becomes panes side by side.
            .or_else(|| {
                panes
                    .into_iter()
                    .map(Layout::Pane)
                    .reduce(|all, pane| Layout::split(false, all, pane))
            })?;
        let title = value.get("title").and_then(Value::as_str).unwrap_or("");
        Some(SavedTab {
            title: title.chars().take(60).collect(),
            layout,
            pinned: value.get("pinned") == Some(&Value::Bool(true)),
            focused: number(value, "focused", 0),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    pub selected: usize,
    pub width: i32,
    pub height: i32,
}

fn number(value: &Value, key: &str, fallback: usize) -> usize {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(fallback)
}

fn size(value: &Value, key: &str, fallback: i32) -> i32 {
    i32::try_from(number(value, key, fallback as usize))
        .ok()
        .filter(|n| (1..=32_000).contains(n))
        .unwrap_or(fallback)
}

pub fn path() -> PathBuf {
    dirs::state().join(identity::SLUG).join("session.json")
}

pub fn save(path: &Path, windows: &[SavedWindow]) {
    let windows: Vec<_> = windows
        .iter()
        .map(|window| {
            json!({
                "tabs": window.tabs.iter().map(SavedTab::to_json).collect::<Vec<_>>(),
                "selected": window.selected,
                "width": window.width,
                "height": window.height,
            })
        })
        .collect();
    let text = json!({"version": 1, "windows": windows}).to_string();
    // A full or read-only disk must not stop the terminal.
    let _ = dirs::write_private(path, &text);
}

/// The saved windows. Empty if there are none or the file is damaged.
pub fn load(path: &Path) -> Vec<SavedWindow> {
    let read = || -> Option<Vec<SavedWindow>> {
        let text = std::fs::read_to_string(path).ok()?;
        let data: Value = serde_json::from_str(&text).ok()?;
        let windows = data.get("windows")?.as_array()?;
        Some(windows.iter().filter_map(load_window).collect())
    };
    read().unwrap_or_default()
}

fn load_window(value: &Value) -> Option<SavedWindow> {
    let tabs = value.get("tabs")?.as_array()?;
    let tabs: Vec<_> = tabs.iter().filter_map(SavedTab::from_json).collect();
    if tabs.is_empty() {
        return None;
    }
    Some(SavedWindow {
        tabs,
        selected: number(value, "selected", 0),
        width: size(value, "width", 940),
        height: size(value, "height", 600),
    })
}

pub fn forget(path: &Path) {
    dirs::remove_private(path);
}
