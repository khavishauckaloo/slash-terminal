//! Windows, tabs remembered between runs, and leaving.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use slash_terminal::process;
use slash_terminal::split::Split;
use slash_terminal::store;
use slash_terminal::system::{stand_in, Effect};
use slash_terminal::uninstall::{Kind, Outcome};
use slash_terminal::window::Window;

use crate::help::*;
use crate::Stage;

pub fn run(stage: &mut Stage) {
    remembering(stage);
    several(stage);
    busy(stage);
    close_all(stage);
    leaving(stage);
}

fn folders(window: &Window) -> Vec<Vec<PathBuf>> {
    let splits = window.splits();
    let folders = splits
        .iter()
        .map(|split| split.panes().iter().map(|p| p.folder()).collect());
    folders.collect()
}

fn remembering(stage: &mut Stage) {
    let window = stage.window.clone();
    let page = window.current_page().expect("a tab is open");
    window.set_tab_title(&page, "");
    send(&stage.tab(), "cd /usr/share\n", 1.0);
    stage.act("split", 1.5);
    send(&stage.tab(), "cd /etc\n", 1.0);
    window.set_tab_title(&page, "Work");
    stage.act("new-tab", 1.5);
    send(&stage.tab(), "cd /var/log\n", 1.0);
    pump(2.5);
    let wanted: Vec<Vec<PathBuf>> = vec![
        vec!["/usr/share".into(), "/etc".into()],
        vec!["/var/log".into()],
    ];
    let saved = store::load(&store::path());
    let kept = saved.len() == 1
        && saved[0]
            .tabs
            .iter()
            .map(|tab| tab.layout.panes())
            .collect::<Vec<_>>()
            == wanted
        && saved[0].tabs[0].title == "Work";
    check("tabs saved while working", kept, &saved);
    let mode = std::fs::metadata(store::path()).map(|about| about.permissions());
    let private = mode.is_ok_and(|mode| {
        use std::os::unix::fs::PermissionsExt;
        mode.mode() & 0o777 == 0o600
    });
    check("saved file is private", private, ());
    let held = read(&store::path()).contains("still-fine");
    check("saved file holds no output", !held, ());

    drop(page);
    window.close();
    pump(0.6);
    check(
        "closing several tabs asks first",
        question(&window).is_some(),
        (),
    );
    answer(&window, "yes");
    pump(1.0);
    let saved = store::load(&store::path());
    let kept = saved.len() == 1 && saved[0].tabs.len() == 2;
    check("closing the window keeps the tabs", kept, &saved);
    let gone = window.downgrade();
    stage.window = window;

    check("restore", stage.app.restore(&environment()), ());
    pump(2.5);
    let back = others(&stage.app, &stage.window);
    let back = back.first().expect("a window is back").clone();
    stage.window = back.clone();
    let now = folders(&back);
    let titled = back.splits().first().map(Split::label);
    let same = now == wanted && titled.as_deref() == Some("Work");
    check("tabs, titles and split restored", same, (now, titled));
    let selected = back.current_split() == back.splits().get(1).cloned();
    check("same tab selected", selected, ());
    pump(0.5);
    check("the closed window is freed", gone.upgrade().is_none(), ());

    for session in back.sessions() {
        send(&session, "exit\n", 1.5);
    }
    pump(2.0);
    let saved = store::load(&store::path());
    check(
        "closing every tab yourself starts fresh",
        saved.is_empty(),
        saved,
    );
    let _ = std::fs::write(store::path(), "{nonsense");
    let saved = store::load(&store::path());
    check("damaged file is ignored", saved.is_empty(), saved);
    check(
        "nothing to restore from it",
        !stage.app.restore(&environment()),
        (),
    );
    stage.window = stage.app.open_window(Some("/usr".into()));
    pump(2.0);
}

fn several(stage: &Stage) {
    let (app, window) = (&stage.app, &stage.window);
    app.activate_action("new-window", None);
    pump(2.0);
    let open = others(app, window);
    check("second window", open.len() == 1, open.len());
    let folder = current(&open[0]).folder();
    check(
        "new window keeps the folder",
        folder == stage.tab().folder(),
        folder,
    );
    send(&current(&open[0]), "cd /usr/lib\n", 1.0);
    open[0].close();
    pump(1.0);
    app.activate_action("reopen-window", None);
    pump(2.5);
    let back = others(app, window);
    let folder = back.first().map(|other| current(other).folder());
    let good = back.len() == 1 && folder.as_deref() == Some(Path::new("/usr/lib"));
    check("closed window comes back", good, folder);
    for other in back {
        other.destroy_now();
    }
    pump(0.5);
    for _ in 0..6 {
        app.activate_action("reopen-window", None);
        pump(0.1);
    }
    let said = app
        .slash_windows()
        .iter()
        .any(|w| w.last_notice() == "No closed window to reopen");
    check("says when no window was closed", said, stage.said());
    stage.tidy();

    // Dragging a tab out does this.
    stage.act("new-tab", 1.5);
    let moving = stage.tab();
    let pid = moving.pid();
    let page = window.current_page().expect("a tab is open");
    let target = window
        .tab_view()
        .emit_by_name::<Option<adw::TabView>>("create-window", &[]);
    let target = target.expect("a window for the tab");
    window.tab_view().transfer_page(&page, &target, 0);
    pump(1.0);
    send(&moving, "echo moved-'ok'\n", 1.0);
    let root = moving.root().and_downcast::<Window>();
    let good =
        process::is_alive(pid) && expect(&moving, "moved-ok") && root.as_ref() != Some(window);
    check("dragged tab keeps its shell", good, text(&moving));
    stage.tidy();
}

fn busy(stage: &Stage) {
    let window = &stage.window;
    stage.act("new-tab", 1.5);
    send(&stage.tab(), "sleep 40\n", 1.0);
    window.close();
    pump(0.5);
    check("busy window asks before closing", window.has_dialog(), ());
    window.close();
    pump(1.0);
    let kept = !window.has_dialog() && window.is_mapped() && stage.tab().has_jobs();
    check("second press keeps the window and its job", kept, ());
    window.close();
    pump(0.5);
    check("question can be asked again", window.has_dialog(), ());
    answer(window, "cancel");
    send(&stage.tab(), "\x03", 0.5);
    send(&stage.tab(), "exit\n", 1.5);
}

fn close_all(stage: &mut Stage) {
    let window = stage.window.clone();
    let tab = stage.tab();
    send(&tab, "sleep 64\n", 1.0);
    let started: Vec<i32> = window
        .sessions()
        .iter()
        .flat_map(|session| process::session_members(session.pid()))
        .collect();
    window.close_all_tabs();
    pump(0.8);
    let waits = question(&window).is_some() && process::is_alive(tab.pid());
    check("Close All asks first", waits, ());
    answer(&window, "yes");
    pump(1.5);
    let saved = store::load(&store::path());
    check("Close All forgets the tabs", saved.is_empty(), saved);
    let left: Vec<_> = started
        .iter()
        .filter(|pid| process::is_alive(**pid))
        .collect();
    let clean = left.is_empty() && !window.is_mapped();
    check("Close All leaves no processes or windows", clean, left);
}

fn leaving(stage: &mut Stage) {
    let app = stage.app.clone();
    let mut window = app.open_window(None);
    pump(2.0);
    effects();
    send(&current(&window), "sleep 30\n", 1.0);
    for name in ["restart", "quit"] {
        match name {
            "restart" => app.restart(&window),
            _ => app.request_quit(),
        }
        pump(0.6);
        check(
            &format!("{name} asks while something runs"),
            window.has_dialog(),
            (),
        );
        answer(&window, "cancel");
    }
    app.restart(&window);
    pump(0.6);
    answer(&window, "yes");
    let done = effects();
    check(
        "restart starts it again",
        done == [Effect::Restart, Effect::Quit],
        &done,
    );
    let kept = store::load(&store::path());
    check("restart keeps the tabs", kept.len() == 1, &kept);

    window = app.open_window(None);
    pump(2.0);
    app.finish();
    pump(1.0);
    let done = effects();
    let gone = done == [Effect::Quit] && !window.is_mapped();
    check("logging out closes everything", gone, &done);

    window = app.open_window(None);
    pump(2.0);
    stand_in(|s| {
        s.installed_as = Some(Some(Kind::User));
        s.uninstall = Some(Outcome::Done);
    });
    act(&window, "uninstall", 0.6);
    answer(&window, "yes");
    effects();
    answer(&window, "ok");
    let left = effects();
    let clean = left == [Effect::Quit] && store::load(&store::path()).is_empty();
    check(
        "after uninstalling, the app closes and forgets the tabs",
        clean,
        &left,
    );
}
