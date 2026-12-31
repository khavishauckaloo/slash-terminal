//! Decide whether pasted text deserves a second look.

/// Editors take several lines as ordinary text.
const EDITORS: [&str; 8] = [
    "vim", "vi", "vim.tiny", "nvim", "nano", "emacs", "micro", "hx",
];

fn plain_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn uses_sudo(text: &str) -> bool {
    text.match_indices("sudo").any(|(at, word)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || ";&|(`".contains(c))
            && after.is_none_or(char::is_whitespace)
    })
}

/// Why to ask before pasting, or None to paste at once.
pub fn warning(text: &str, program: Option<&str>) -> Option<String> {
    if program.is_some_and(|name| EDITORS.contains(&name)) {
        return None;
    }
    let body = plain_lines(text);
    let lines = body.trim_end_matches('\n').matches('\n').count() + 1;
    let mut reasons = Vec::new();
    if lines > 1 {
        reasons.push(format!("It has {lines} lines."));
    } else if body.ends_with('\n') {
        reasons.push("It ends with a new line, so it may run at once.".into());
    }
    if uses_sudo(&body) {
        reasons.push("It uses sudo, which runs with full system rights.".into());
    }
    (!reasons.is_empty()).then(|| reasons.join(" "))
}

/// The start of the text, with hidden control characters made visible.
pub fn preview(text: &str) -> String {
    const ROWS: usize = 8;
    const WIDTH: usize = 72;
    let text = plain_lines(text);
    let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    let mut shown: Vec<String> = lines
        .iter()
        .take(ROWS)
        .map(|line| {
            let clean: String = line
                .replace('\t', "    ")
                .chars()
                .map(|c| if is_hidden(c) { '\u{fffd}' } else { c })
                .collect();
            if clean.chars().count() <= WIDTH {
                clean
            } else {
                clean.chars().take(WIDTH - 1).chain(['…']).collect()
            }
        })
        .collect();
    if lines.len() > ROWS {
        shown.push(format!("… and {} more lines", lines.len() - ROWS));
    }
    shown.join("\n")
}

/// Control characters, and the invisible ones that can reorder or hide text.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{ad}')
}
