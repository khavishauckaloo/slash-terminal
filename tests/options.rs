//! Command line options, the paste warning, menus and keys.

use std::collections::HashSet;
use std::ffi::OsString;

use gtk::gio;
use gtk::gio::prelude::*;
use xorez_terminal::commands::GROUPS;
use xorez_terminal::options::{self, Environment, Options, MARKER};
use xorez_terminal::shortcuts::ACCELS;
use xorez_terminal::{identity, menu, paste};

fn words(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn parse(args: &[&str]) -> Options {
    options::parse(&words(args)).expect("these are valid")
}

#[test]
fn no_options() {
    assert_eq!(parse(&[]), Options::default());
}

#[test]
fn folder_and_command() {
    let options = parse(&["-w", "/tmp", "--", "ls", "-l"]);
    assert_eq!(options.directory, Some("/tmp".into()));
    assert_eq!(options.command, Some(words(&["ls", "-l"])));
    let options = parse(&["--working-directory=/a b"]);
    assert_eq!(
        (options.directory, options.command),
        (Some("/a b".into()), None)
    );
    let options = parse(&["-e", "vim", "--help"]);
    assert_eq!(options.command, Some(words(&["vim", "--help"])));
}

#[test]
fn tabs_splits_and_titles() {
    let options = parse(&["--tab", "--title", "Logs", "--split=down", "--", "top"]);
    assert_eq!((options.tab, options.split), (true, Some(true)));
    assert_eq!(options.title, "Logs");
    assert_eq!(parse(&["--split", "right"]).split, Some(false));
    assert!(parse(&["--toggle"]).toggle);
}

#[test]
fn bad_options_are_refused() {
    for args in [
        vec!["--theme"],
        vec!["-w"],
        vec!["--split", "up"],
        vec!["--split"],
        vec!["--title"],
        vec!["--tab=yes"],
        vec!["top"],
    ] {
        assert!(options::parse(&words(&args)).is_err(), "{args:?}");
    }
}

#[test]
fn a_name_that_is_not_utf8_is_kept() {
    use std::os::unix::ffi::OsStringExt;
    let odd = OsString::from_vec(b"/tmp/\xff".to_vec());
    let options = options::parse(&["-w".into(), odd.clone()]).unwrap();
    assert_eq!(options.directory, Some(odd.into()));
}

#[test]
fn every_way_to_give_a_command_survives_glib() {
    for given in [
        vec!["--", "top"],
        vec!["-e", "top"],
        vec!["-x", "top"],
        vec!["--execute", "top"],
        vec!["--", "ls", "--help"],
        vec!["--", "grep", "--", "x"],
        vec!["--", MARKER],
    ] {
        let mut argv = words(&["app", "-w", "/tmp"]);
        argv.extend(words(&given));
        let safe = options::protect(argv);
        assert_eq!(safe[3..5], words(&["--", MARKER]), "{given:?}");
        let command = options::parse(&safe[1..]).unwrap().command;
        assert_eq!(command, Some(words(&given[1..])), "{given:?}");
    }
}

#[test]
fn nothing_to_protect() {
    for argv in [
        vec!["app"],
        vec!["app", "--tab"],
        vec!["app", "--title", "--"],
    ] {
        assert_eq!(options::protect(words(&argv)), words(&argv));
    }
    let empty = options::protect(words(&["app", "--"]));
    assert_eq!(options::parse(&empty[1..]).unwrap().command, None);
}

#[test]
fn help_and_version() {
    let answer = |args: &[&str]| options::answer(&words(args));
    assert!(answer(&["x", "--help"])
        .unwrap()
        .starts_with("Usage: xorez-terminal"));
    assert!(answer(&["x", "--version"])
        .unwrap()
        .contains(identity::VERSION));
    assert_eq!(answer(&["x", "--", "--help"]), None);
    assert_eq!(answer(&["x"]), None);
}

#[test]
fn a_forced_theme_reaches_the_shell_but_not_the_app() {
    std::env::set_var("GTK_THEME", "x");
    options::put_theme_aside();
    assert_eq!(std::env::var_os("GTK_THEME"), None);
    let shell: Environment = options::restore_theme(std::env::vars_os().collect());
    assert_eq!(shell.get(&OsString::from("GTK_THEME")), Some(&"x".into()));
    let saved = shell.keys().any(|name| name == "XOREZ_TERMINAL_SAVED_ENV");
    assert!(!saved);
}

#[test]
fn environment_words() {
    let environment = options::environment(words(&["A=1", "B=x=y", "odd"]));
    assert_eq!(environment.len(), 2);
    assert_eq!(environment[&OsString::from("B")], "x=y");
}

/// The label and action of every item, in sections and submenus too.
fn items(model: &gio::MenuModel) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for at in 0..model.n_items() {
        let text = |name| {
            let value = model.item_attribute_value(at, name, None)?;
            value.get::<String>()
        };
        if let Some(action) = text("action") {
            found.push((text("label").unwrap_or_default(), action));
        }
        for link in ["section", "submenu"] {
            if let Some(child) = model.item_link(at, link) {
                found.extend(items(&child));
            }
        }
    }
    found
}

fn actions(model: &gio::Menu) -> HashSet<String> {
    items(model.upcast_ref())
        .into_iter()
        .map(|(_, action)| action)
        .collect()
}

#[test]
fn no_menu_offers_a_look() {
    for model in [
        menu::main_menu().0,
        menu::context_menu(false, true),
        menu::context_menu(true, false),
        menu::tab_menu(),
    ] {
        for (label, _) in items(model.upcast_ref()) {
            let label = label.to_lowercase();
            for word in ["theme", "color", "colour", "font", "prefer"] {
                assert!(!label.contains(word), "{label}");
            }
        }
    }
}

#[test]
fn nothing_is_in_two_menus() {
    let main = actions(&menu::main_menu().0);
    let right = actions(&menu::context_menu(true, true));
    let tab = actions(&menu::tab_menu());
    let plain: HashSet<String> = tab.iter().map(|name| name.replace("tab-", "")).collect();
    assert!(main.is_disjoint(&right));
    assert!(main.is_disjoint(&plain));
    assert!(right.is_disjoint(&tab));
}

#[test]
fn the_right_click_menu_follows_links_and_splits() {
    let model = menu::context_menu(false, false);
    for (split, link) in [
        (true, true),
        (true, true),
        (false, false),
        (false, true),
        (true, false),
        (false, false),
    ] {
        menu::update_context_menu(&model, split, link);
        let fresh = menu::context_menu(split, link);
        assert_eq!(items(model.upcast_ref()), items(fresh.upcast_ref()));
    }
}

#[test]
fn no_two_actions_share_a_key() {
    let mut seen = HashSet::new();
    for key in ACCELS.iter().flat_map(|(_, keys)| *keys) {
        assert!(seen.insert(key.to_lowercase()), "{key}");
    }
}

#[test]
fn ordinary_control_keys_are_left_alone() {
    for key in ACCELS.iter().flat_map(|(_, keys)| *keys) {
        let letter = key.strip_prefix("<Control>").filter(|rest| rest.len() == 1);
        let taken = letter.is_some_and(|l| l.chars().all(|c| c.is_ascii_lowercase()));
        assert!(!taken, "{key}");
    }
}

#[test]
fn every_listed_command_has_its_key() {
    for command in GROUPS.iter().flat_map(|(_, commands)| *commands) {
        if let Some(action) = command.action.filter(|_| !command.keys.is_empty()) {
            let known = ACCELS.iter().any(|(name, _)| *name == action);
            assert!(known, "{}", command.title);
        }
    }
}

#[test]
fn a_single_line_is_pasted_at_once() {
    assert_eq!(paste::warning("ls -la", None), None);
    assert_eq!(paste::warning("cat pseudo.txt sudoers", None), None);
}

#[test]
fn risky_text_asks_first() {
    for (text, reason) in [
        ("a\nb", "2 lines"),
        ("ls\n", "run at once"),
        ("ls\r", "run at once"),
        ("sudo apt update", "sudo"),
        ("true && sudo reboot", "sudo"),
    ] {
        let warning = paste::warning(text, None).unwrap_or_default();
        assert!(warning.contains(reason), "{text:?}: {warning}");
    }
}

#[test]
fn editors_are_not_interrupted() {
    assert_eq!(paste::warning("a\nb", Some("vim")), None);
}

#[test]
fn the_preview_shows_hidden_characters() {
    assert!(!paste::preview("ok\x1b[31m").contains('\x1b'));
}
