//! File paths shown in the terminal, and the host of an ssh command.

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::dirs;

/// ssh options that are followed by a value.
const SSH_VALUES: &str = "bcDEeFIiJLlmOopQRSWw";

/// The destination among ssh's arguments, without user name or port.
pub fn ssh_host(words: &[String]) -> Option<String> {
    let mut index = 0;
    while index < words.len() {
        let word = words[index].as_str();
        if word.len() > 1 && word.starts_with('-') {
            // -p 22 takes the next word, -p22 and -4 do not
            let letters = &word[1..];
            let taker = letters.find(|letter| SSH_VALUES.contains(letter));
            if taker.is_some_and(|at| at == letters.len() - 1) {
                index += 1;
            }
        } else if !word.is_empty() {
            let word = word.strip_prefix("ssh://").unwrap_or(word);
            let host = word.rsplit('@').next()?.split('/').next()?;
            return (!host.is_empty()).then(|| host.to_string());
        }
        index += 1;
    }
    None
}

/// The full path and the line, if the text names something that exists.
pub fn resolve(text: &str, folder: &Path) -> Option<(PathBuf, Option<u32>)> {
    let (name, line) = match text.rsplit_once(':') {
        Some((name, line)) => match line.parse() {
            Ok(line) => (name, Some(line)),
            Err(_) => (text, None),
        },
        None => (text, None),
    };
    if name.is_empty() {
        return None;
    }
    let path = dirs::normal(&folder.join(dirs::expand(Path::new(name))));
    path.exists().then_some((path, line))
}

pub fn is_text(path: &Path) -> bool {
    let mut start = Vec::new();
    path.is_file()
        && File::open(path).is_ok_and(|file| file.take(4096).read_to_end(&mut start).is_ok())
        && !start.contains(&0)
}

/// Open a text file at a line in whichever editor is installed.
pub fn editor_command(
    path: &Path,
    line: Option<u32>,
    installed: impl Fn(&str) -> bool,
) -> Option<Vec<OsString>> {
    if installed("code") {
        let mut place = path.as_os_str().to_owned();
        place.push(format!(":{}", line.unwrap_or(1)));
        return Some(vec!["code".into(), "--goto".into(), place]);
    }
    let editor = ["gnome-text-editor", "gedit"]
        .into_iter()
        .find(|editor| installed(editor))?;
    let mut command = vec![OsString::from(editor)];
    command.extend(line.map(|line| format!("+{line}").into()));
    command.push(path.into());
    Some(command)
}
