//! The README, the website details, the version and the test list agree with
//! the files.
//!
//! After adding a test, write the list in TESTING.md again with
//! UPDATE_TEST_LIST=1 cargo test --test project

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib::{GString, Regex, RegexCompileFlags, RegexMatchFlags};
use slash_terminal::commands::GROUPS;
use slash_terminal::identity;

const DOCS: [&str; 5] = [
    "README.md",
    "ARCHITECTURE.md",
    "CONTRIBUTING.md",
    "TESTING.md",
    "CHANGELOG.md",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// The first group of every match, or the whole match without groups.
fn find(pattern: &str, text: &str) -> Vec<String> {
    let flags = RegexCompileFlags::MULTILINE;
    let regex = Regex::new(pattern, flags, RegexMatchFlags::DEFAULT);
    let regex = regex.expect("a valid pattern").expect("a pattern");
    let text = GString::from(text);
    let mut found = Vec::new();
    let Ok(matches) = regex.match_(text.as_gstr(), RegexMatchFlags::DEFAULT) else {
        return found;
    };
    while matches.matches() {
        let group = i32::from(matches.match_count() > 1);
        found.extend(matches.fetch(group).map(String::from));
        if matches.next().is_err() {
            break;
        }
    }
    found
}

/// The anchor GitHub gives a heading.
fn anchor(heading: &str) -> String {
    let heading = heading.trim().to_lowercase();
    let kept = heading
        .chars()
        .filter(|c| c.is_alphanumeric() || "_- ".contains(*c));
    kept.collect::<String>().replace(' ', "-")
}

fn without_code(text: &str) -> String {
    text.split("```").step_by(2).collect()
}

#[test]
fn every_picture_and_file_link_exists() {
    for name in DOCS {
        let text = read(name);
        let mut links = find(r#"(?:src|href)="([^"]+)""#, &text);
        links.extend(find(r"\]\(([^)]+)\)", &text));
        for link in links {
            if link.starts_with("http") || link.starts_with('#') {
                continue;
            }
            let file = link.split('#').next().unwrap_or("");
            assert!(root().join(file).exists(), "{name}: {link}");
        }
    }
}

#[test]
fn every_link_inside_a_page_has_its_heading() {
    for name in DOCS {
        let text = without_code(&read(name));
        let headings = find(r"^#+ (.+)$", &text);
        let anchors: HashSet<String> = headings.iter().map(|h| anchor(h)).collect();
        for link in find(r##"(?:\]\(|href=")#([^)"]+)"##, &text) {
            assert!(anchors.contains(&link), "{name}: #{link}");
        }
    }
}

#[test]
fn the_changelog_starts_with_this_version() {
    let versions = find(r"^## (\S+)", &read("CHANGELOG.md"));
    assert_eq!(versions[0], identity::VERSION);
}

#[test]
fn the_app_details_name_this_version() {
    let name = format!("data/{}.metainfo.xml", identity::APP_ID);
    let versions = find(r#"<release version="([^"]+)""#, &read(&name));
    assert_eq!(versions[0], identity::VERSION);
}

#[test]
fn the_website_details_point_at_real_files() {
    let data: serde_json::Value = serde_json::from_str(&read("project-store.json")).unwrap();
    let mut files = vec![data["icon"].as_str().expect("an icon")];
    let shots = data["screenshots"].as_array().expect("screenshots");
    files.extend(shots.iter().filter_map(|shot| shot.as_str()));
    assert!(files.len() > 1);
    for file in files {
        assert!(root().join(file).is_file(), "{file}");
    }
}

#[test]
fn every_shortcut_in_the_app_is_in_the_readme() {
    let text = read("README.md");
    for command in GROUPS.iter().flat_map(|(_, commands)| *commands) {
        let key = format!("`{}`", command.keys);
        assert!(
            command.keys.is_empty() || text.contains(&key),
            "{}",
            command.title
        );
    }
}

// The list in TESTING.md

const START: &str = "<!-- generated: test-inventory -->";
const END: &str = "<!-- end generated -->";

const AREAS: [(&str, &str, &str); 5] = [
    (
        "options.rs",
        "Options, menus and keys",
        "Command line options, the paste warning, and that no menu entry or shortcut exists twice",
    ),
    (
        "parts.rs",
        "Files, saved data and system tools",
        "Paths, history, layouts, releases, containers, the default terminal, uninstalling",
    ),
    (
        "project.rs",
        "Documentation",
        "Links, pictures, the version, the shortcut list and this list",
    ),
    (
        "launch_test.sh",
        "Starting it",
        "The real program, run the way other programs run it",
    ),
    (
        "window",
        "The window",
        "Real windows with a real shell, once each in bash, fish and zsh",
    ),
];

fn sentence(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut letters = words.trim().chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// The names given to `check`, with … for what is only known when it runs.
fn window_checks(folder: &Path) -> Vec<String> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| !path.ends_with("help.rs"))
        .collect();
    files.sort();
    let pattern = r#"(?:\bcheck\(\s*(?:&format!\(\s*)?|let name = format!\(\s*)"([^"]+)""#;
    let mut names = Vec::new();
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        for name in find(pattern, &text) {
            let mut plain = String::new();
            for (at, part) in name.split(['{', '}']).enumerate() {
                plain += if at % 2 == 0 { part } else { "…" };
            }
            names.push(sentence(&plain));
        }
    }
    names
}

fn checks_in(name: &str) -> Vec<String> {
    let path = root().join("tests").join(name);
    if path.is_dir() {
        return window_checks(&path);
    }
    let text = fs::read_to_string(path).unwrap();
    if name.ends_with(".sh") {
        let found = find(r#"^    check "\$1: ([^"]+)""#, &text);
        let rounds = ["First launch", "Already running"];
        let named = |round| found.iter().map(move |name| format!("{round}: {name}"));
        let once = find(r#"^result "([^"]+)""#, &text);
        let once = once.iter().map(|name| sentence(name));
        return rounds.into_iter().flat_map(named).chain(once).collect();
    }
    let tests = find(r"#\[test\]\s+fn (\w+)", &text);
    tests.iter().map(|name| sentence(name)).collect()
}

fn test_list() -> String {
    let areas = AREAS.map(|(name, title, about)| (name, title, about, checks_in(name)));
    let mut lines = vec![
        START.to_string(),
        String::new(),
        "| Area | What it covers | Checks |".into(),
        "|---|---|---:|".into(),
    ];
    let mut total = 0;
    for (_, title, about, checks) in &areas {
        total += checks.len();
        lines.push(format!("| **{title}** | {about} | {} |", checks.len()));
    }
    lines.push(format!("| | **Total** | **{total}** |"));
    let text = "\nSome window checks run several times with different values, so a test run\n\
                counts more than this list.\n\n<details>\n\
                <summary>Every check, by name</summary>\n";
    lines.push(text.into());
    for (name, title, _, checks) in &areas {
        lines.push(format!("#### {title}\n\n`tests/{name}`\n"));
        lines.extend(checks.iter().map(|check| format!("- {check}")));
        lines.push(String::new());
    }
    lines.push(format!("</details>\n\n{END}"));
    lines.join("\n")
}

#[test]
fn the_test_list_is_current() {
    let current = read("TESTING.md");
    let (head, rest) = current.split_once(START).expect("the first marker");
    let (_, tail) = rest.split_once(END).expect("the second marker");
    let wanted = format!("{head}{}{tail}", test_list());
    if std::env::var_os("UPDATE_TEST_LIST").is_some() {
        fs::write(root().join("TESTING.md"), &wanted).unwrap();
    } else if current != wanted {
        panic!("Run: UPDATE_TEST_LIST=1 cargo test --test project");
    }
}
