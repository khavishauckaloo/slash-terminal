//! The command line, the default terminal, updates and uninstalling.

use std::ffi::OsString;
use std::path::Path;

use adw::prelude::*;
use xorez_terminal::store::Layout;
use xorez_terminal::system::{stand_in, Effect};
use xorez_terminal::uninstall::{Kind, Outcome};
use xorez_terminal::{defaultterm, dirs, identity, userdata};

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage) {
    default_terminal(stage);
    releases(stage);
    command_line(stage);
    header(stage);
    uninstall(stage);
    for name in ["shortcuts", "about"] {
        stage.act(name, 0.8);
        check(&format!("{name} opens"), stage.window.has_dialog(), ());
        close_dialog(&stage.window);
    }
    update_on_disk(stage);
}

fn heading(stage: &Stage) -> String {
    let heading = question(&stage.window).and_then(|dialog| dialog.heading());
    heading.map(String::from).unwrap_or_default()
}

fn default_terminal(stage: &Stage) {
    let window = &stage.window;
    let list = dirs::config().join("ubuntu-xdg-terminals.list");
    std::fs::create_dir_all(dirs::config()).expect("a folder");
    std::fs::write(&list, "org.gnome.Ptyxis.desktop\n").expect("a file");
    std::env::set_var("XDG_CURRENT_DESKTOP", "ubuntu:GNOME");
    stand_in(|s| s.default_terminal = Some(Some(defaultterm::ENTRY.into())));
    stage.act("default-terminal", 0.6);
    check(
        "asks before becoming default",
        question(window).is_some(),
        (),
    );
    answer(window, "cancel");
    let untouched = read(&list) == "org.gnome.Ptyxis.desktop\n";
    check("cancel changes nothing", untouched, read(&list));
    stage.act("default-terminal", 0.6);
    answer(window, "yes");
    let now = read(&list);
    let set = now.starts_with(identity::APP_ID)
        && now.contains("Ptyxis")
        && stage.said() == "Set as your default terminal";
    check("set as default terminal", set, (now, stage.said()));
    for (found, wanted) in [
        (Some("other.desktop"), "Not the default yet"),
        (None, "Added to your terminal list"),
    ] {
        stand_in(|s| s.default_terminal = Some(found.map(String::from)));
        stage.act("default-terminal", 0.6);
        answer(window, "yes");
        let shown = heading(stage);
        let name = format!(
            "says so when the system answers {}",
            found.unwrap_or("nothing")
        );
        check(&name, shown == wanted, shown);
        answer(window, "ok");
    }
    stand_in(|s| s.refuse_default = true);
    stage.act("default-terminal", 0.6);
    answer(window, "yes");
    let shown = heading(stage);
    check(
        "reports a list it cannot write",
        shown == "Could not change it",
        shown,
    );
    answer(window, "ok");
    stand_in(|s| s.refuse_default = false);
    defaultterm::forget(&dirs::config());
    std::env::remove_var("XDG_CURRENT_DESKTOP");
}

fn releases(stage: &Stage) {
    let window = &stage.window;
    stand_in(|s| s.release = Some(Some("v99.0.0".into())));
    stage.act("check-updates", 0.6);
    let shown = heading(stage);
    check(
        "offers a newer release",
        shown == "Version 99.0.0 is available",
        shown,
    );
    effects();
    answer(window, "yes");
    let opened = effects();
    let page =
        matches!(&opened[..], [Effect::OpenLink(page)] if page.ends_with("/releases/latest"));
    check("opens the releases page", page, &opened);
    for (tag, said) in [
        (Some("v0.0.1"), "You have the newest version"),
        (None, "Could not check for updates"),
    ] {
        stand_in(|s| s.release = Some(tag.map(String::from)));
        stage.act("check-updates", 0.6);
        let name = format!("update check answered with {}", tag.unwrap_or("nothing"));
        check(&name, stage.said() == said, stage.said());
    }

    std::env::remove_var("XOREZ_TERMINAL_NO_UPDATE_CHECK");
    let long_ago = || userdata::update(|data| data.last_check = 0.0);
    long_ago();
    let once = window.check_releases_daily() && !window.check_releases_daily();
    check("daily check runs once", once, ());
    stage.act("auto-update-check", 0.3);
    long_ago();
    check(
        "daily check can be turned off",
        !window.check_releases_daily(),
        (),
    );
    stage.act("auto-update-check", 0.3);
    std::env::set_var("XOREZ_TERMINAL_NO_UPDATE_CHECK", "1");
}

fn command_line(stage: &Stage) {
    let (app, window) = (&stage.app, &stage.window);
    let start = |words: &[&str], caller: &str| {
        let words = ["xorez-terminal"].iter().chain(words);
        let words: Vec<OsString> = words.map(OsString::from).collect();
        let environment = std::env::vars_os().collect();
        app.launch(&words, Some(caller.into()), environment)
    };
    send(&stage.tab(), "cd /srv\n", 1.0);
    let before = stage.tab_count();
    let done = start(&["--tab", "--title", "From CLI", "-w", "/tmp"], "/");
    pump(1.5);
    let label = window.current_split().map(|split| split.label());
    let there = done.is_ok()
        && stage.tab_count() == before + 1
        && label.as_deref() == Some("From CLI")
        && stage.tab().folder() == Path::new("/tmp");
    check("--tab opens in the same window", there, label);
    let done = start(&["--split", "down"], "/");
    pump(1.5);
    let layout = window.current_split().map(|split| split.layout());
    let stacked = matches!(layout, Some(Layout::Split { vertical: true, .. }));
    check("--split down", done.is_ok() && stacked, &layout);
    let bad = start(&["--nope"], "/");
    let told = bad
        .as_ref()
        .is_err_and(|why| why.contains("unknown option"));
    check("bad option is explained", told, &bad);
    let done = start(&["--tab", "-w", "bin"], "/usr");
    pump(1.5);
    let folder = stage.tab().folder();
    let there = done.is_ok() && folder == Path::new("/usr/bin");
    check("relative folder follows the caller", there, folder);
    let words = [
        "--split",
        "right",
        "--",
        "sh",
        "-c",
        "echo from cli; sleep 5",
    ];
    let done = start(&words, "/");
    pump(1.5);
    let ran = stage.tab().all_text().contains("from cli");
    check(
        "a command goes to the new pane",
        done.is_ok() && ran,
        stage.tab().all_text(),
    );
    stage.tidy();

    let done = start(&["-w", "/var"], "/");
    pump(1.5);
    let opened = others(app, window);
    let there = opened.first().map(|other| current(other).folder());
    let there = done.is_ok() && there.as_deref() == Some(Path::new("/var"));
    check("a folder opens a new window", there, opened.len());
    let kept = opened.iter().any(|other| other.is_remembered());
    check("which is not kept for next time", !kept, ());
    stage.tidy();

    stand_in(|s| s.looking = Some(true));
    let hidden = start(&["--toggle"], "/").is_ok();
    pump(0.7);
    stand_in(|s| s.looking = Some(false));
    let shown = start(&["--toggle"], "/").is_ok();
    pump(0.7);
    stand_in(|s| s.looking = None);
    let same = others(app, window).is_empty() && window.is_mapped();
    check(
        "--toggle hides and shows the same window",
        hidden && shown && same,
        (),
    );
}

/// Every button in the header must have a name for a screen reader.
fn header(stage: &Stage) {
    fn walk(widget: &gtk::Widget, unnamed: &mut Vec<String>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            let label = button.label().or_else(|| {
                let child = button.child().and_downcast::<gtk::Label>();
                child.map(|child| child.text())
            });
            if button.is_mapped() && label.is_none() && button.tooltip_text().is_none() {
                unnamed.push(format!("{:?}", button.css_classes()));
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            // GTK names the window buttons itself, and a menu button carries the
            // name of the button inside it.
            if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
                if menu.tooltip_text().is_none() {
                    unnamed.push("a menu button".into());
                }
            } else if !widget.is::<gtk::WindowControls>() {
                walk(&widget, unnamed);
            }
            child = widget.next_sibling();
        }
    }
    let mut unnamed = Vec::new();
    walk(stage.window.header().upcast_ref(), &mut unnamed);
    check("header buttons all have names", unnamed.is_empty(), unnamed);
}

fn uninstall(stage: &Stage) {
    let window = &stage.window;
    stand_in(|s| s.installed_as = Some(None));
    stage.act("uninstall", 0.3);
    let told = stage.said().starts_with("Running from source");
    check("nothing to uninstall from source", told, stage.said());
    stand_in(|s| {
        s.installed_as = Some(Some(Kind::Package));
        s.uninstall = Some(Outcome::Cancelled);
    });
    stage.act("uninstall", 0.6);
    let body = question(window).map(|dialog| dialog.body().to_string());
    let warned = body.as_ref().is_some_and(|body| body.contains("password"));
    check("uninstall says a password is needed", warned, body);
    answer(window, "yes");
    let said = stage.said();
    check("uninstall cancelled", said == "Uninstall cancelled", said);
    stand_in(|s| s.uninstall = Some(Outcome::Failed("disk full".into())));
    stage.act("uninstall", 0.6);
    answer(window, "yes");
    let shown = heading(stage);
    check(
        "uninstall failure is shown",
        shown == "Uninstall failed",
        shown,
    );
    answer(window, "ok");
    stand_in(|s| s.installed_as = None);
}

fn update_on_disk(stage: &Stage) {
    let window = &stage.window;
    stage.app.check_for_update();
    check(
        "no notice before an update",
        !window.shows_update_banner(),
        (),
    );
    // Give the program a new date, as an update would.
    let program = std::fs::File::open("/proc/self/exe").expect("this program");
    let date = program.metadata().and_then(|about| about.modified());
    let date = date.expect("a date");
    let set = |date| program.set_modified(date).expect("our own file");
    set(date + std::time::Duration::from_secs(60));
    stage.app.check_for_update();
    check("notice after an update", window.shows_update_banner(), ());
    set(date);
    stage.app.set_updated(false);
}
