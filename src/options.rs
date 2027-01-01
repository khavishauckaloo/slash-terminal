//! The command line.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use crate::identity;

pub type Environment = BTreeMap<OsString, OsString>;

/// GTK reads these and could restyle the app. They are put aside under one name
/// before GTK starts and handed back to the shells.
const FORCED_LOOK: [&str; 4] = [
    "GTK_THEME",
    "ADW_DEBUG_COLOR_SCHEME",
    "ADW_DEBUG_ACCENT_COLOR",
    "ADW_DEBUG_HIGH_CONTRAST",
];
const SAVED_ENV: &str = "XOREZ_TERMINAL_SAVED_ENV";

const SEPARATORS: [&str; 4] = ["--", "-e", "-x", "--execute"];
/// GLib drops "--" unless something after it starts with a dash, which would
/// turn "-- top" into an unknown option. This marker keeps it in place.
pub const MARKER: &str = "-xorez-command";

pub fn usage() -> String {
    format!(
        "Usage: {} [options] [-- command [args...]]

  -w, --working-directory DIR  start in DIR (default: your home directory)
  -e, -x, --                   run the command that follows instead of a shell
      --tab                    open in a new tab of the current window
      --split right|down       open beside or below the current terminal
      --title NAME             name the tab
      --toggle                 show the window, or minimise it if in front
      --version                print the version
  -h, --help                   show this help
",
        identity::SLUG
    )
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Options {
    pub directory: Option<PathBuf>,
    pub command: Option<Vec<OsString>>,
    pub tab: bool,
    /// Some(true) splits down, Some(false) to the right.
    pub split: Option<bool>,
    pub title: String,
    pub toggle: bool,
}

fn is_separator(word: &OsStr) -> bool {
    SEPARATORS.iter().any(|s| word == *s)
}

/// The arguments as they must be handed to GLib.
pub fn protect(argv: Vec<OsString>) -> Vec<OsString> {
    let mut index = 1;
    while index < argv.len() {
        if is_separator(&argv[index]) {
            let mut safe = argv[..index].to_vec();
            safe.extend(["--".into(), MARKER.into()]);
            safe.extend_from_slice(&argv[index + 1..]);
            return safe;
        }
        // The value of an option is not a separator, whatever it looks like.
        let takes = ["-w", "--working-directory", "--split", "--title"]
            .iter()
            .any(|o| argv[index] == *o);
        index += if takes { 2 } else { 1 };
    }
    argv
}

/// Read the arguments after the program's own name.
pub fn parse(args: &[OsString]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if is_separator(arg) {
            let mut command = &args[index + 1..];
            if command.first().is_some_and(|word| word == MARKER) {
                command = &command[1..];
            }
            if !command.is_empty() {
                options.command = Some(command.to_vec());
            }
            break;
        }
        let bytes = arg.as_bytes();
        let equals = bytes.iter().position(|b| *b == b'=');
        let name = String::from_utf8_lossy(&bytes[..equals.unwrap_or(bytes.len())]).into_owned();
        match name.as_str() {
            "-w" | "--working-directory" | "--split" | "--title" => {
                let value = match equals {
                    Some(at) => OsString::from_vec(bytes[at + 1..].to_vec()),
                    None => {
                        index += 1;
                        args.get(index)
                            .cloned()
                            .ok_or_else(|| format!("{name} needs a value"))?
                    }
                };
                match name.as_str() {
                    "--split" => {
                        options.split = Some(match value.to_str() {
                            Some("right") => false,
                            Some("down") => true,
                            _ => return Err("--split takes right or down".into()),
                        });
                    }
                    "--title" => {
                        options.title = value.to_string_lossy().chars().take(60).collect();
                    }
                    _ => options.directory = Some(value.into()),
                }
            }
            "--tab" if equals.is_none() => options.tab = true,
            "--toggle" if equals.is_none() => options.toggle = true,
            "--new-window" if equals.is_none() => {}
            _ => return Err(format!("unknown option: {}", arg.to_string_lossy())),
        }
        index += 1;
    }
    Ok(options)
}

/// What `--help` or `--version` prints, if one was given for this program and
/// not for the command it should run.
pub fn answer(argv: &[OsString]) -> Option<String> {
    for arg in argv.iter().skip(1) {
        if is_separator(arg) {
            return None;
        }
        if arg == "-h" || arg == "--help" {
            return Some(usage());
        }
        if arg == "--version" {
            return Some(format!("{} {}\n", identity::NAME, identity::VERSION));
        }
    }
    None
}

/// Keep a forced theme away from this process. Call before anything else runs.
pub fn put_theme_aside() {
    let saved: serde_json::Map<String, serde_json::Value> = FORCED_LOOK
        .iter()
        .filter_map(|name| {
            let value = std::env::var_os(name)?;
            std::env::remove_var(name);
            Some((name.to_string(), value.to_string_lossy().into()))
        })
        .collect();
    if !saved.is_empty() {
        std::env::set_var(SAVED_ENV, serde_json::Value::Object(saved).to_string());
    }
}

/// The environment for shells, with the variables above back in place.
pub fn restore_theme(mut environment: Environment) -> Environment {
    if let Some(saved) = environment.remove(OsStr::new(SAVED_ENV)) {
        let saved = serde_json::from_str(&saved.to_string_lossy());
        if let Ok(serde_json::Value::Object(saved)) = saved {
            for (name, value) in saved {
                if let Some(value) = value.as_str() {
                    environment.insert(name.into(), value.into());
                }
            }
        }
    }
    environment
}

/// `NAME=value` words as a map.
pub fn environment(words: impl IntoIterator<Item = OsString>) -> Environment {
    words
        .into_iter()
        .filter_map(|word| {
            let bytes = word.as_bytes();
            let at = bytes.iter().position(|b| *b == b'=')?;
            Some((
                OsString::from_vec(bytes[..at].to_vec()),
                OsString::from_vec(bytes[at + 1..].to_vec()),
            ))
        })
        .collect()
}
