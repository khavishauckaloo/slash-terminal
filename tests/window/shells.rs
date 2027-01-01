//! Choosing a shell, and keeping up with shells that come and go.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use xorez_terminal::shell_dialog::ShellDialog;
use xorez_terminal::system::stand_in;
use xorez_terminal::{dirs, shells, userdata};

use crate::help::*;
use crate::Stage;

fn program(path: &Path, script: &str) {
    fs::write(path, format!("#!/bin/sh\n{script}\n")).expect("a script");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("made executable");
}

fn open(stage: &Stage) -> Rc<ShellDialog> {
    close_dialog(&stage.window);
    stage.act("shell", 0.8);
    stage
        .window
        .shell_dialog()
        .expect("the shell dialog is open")
}

fn click(button: &gtk::Button) {
    button.emit_clicked();
    pump(1.0);
}

fn asked(stage: &Stage) -> (String, String) {
    question(&stage.window).map_or_else(Default::default, |dialog| {
        let heading = dialog.heading().map(String::from).unwrap_or_default();
        (heading, dialog.body().into())
    })
}

pub fn run(stage: &Stage) {
    stage.tidy();
    let window = &stage.window;
    let app = &stage.app;
    let folder = new_folder();
    let login: PathBuf = stand_in(|s| s.shell.clone()).expect("the shell under test");
    let login_name = shells::name_of(&login);
    let nu = folder.join("nu");
    let elvish = folder.join("elvish");
    program(&nu, "echo this-is-nu; exec /bin/sh -i");
    let list = folder.join("shells");
    let listed = format!("# shells\n{}\n{}\n", login.display(), nu.display());
    fs::write(&list, &listed).expect("the list");
    let change = folder.join("chsh");
    let record = folder.join("asked");
    program(&change, &format!("echo \"$@\" > '{}'", record.display()));
    stand_in(|s| {
        s.shell_list = Some(list.clone());
        s.path_folders = Some(vec![folder.clone()]);
        s.change_shell = Some(change.clone());
    });
    app.check_shells();

    // The list
    let dialog = open(stage);
    let names = dialog.names();
    check(
        "the dialog lists the shells",
        names == [login_name.clone(), "nu".into()],
        &names,
    );
    let picked = dialog.picked().map(|shell| shell.name);
    check(
        "the shell in use is picked",
        picked == Some(login_name.clone()),
        picked,
    );
    check(
        "nothing to save yet",
        !dialog.save.is_sensitive() && !dialog.login_row.is_sensitive(),
        dialog.save.is_sensitive(),
    );
    stage.act("shell", 0.5);
    check(
        "only one shell dialog at a time",
        window
            .shell_dialog()
            .is_some_and(|d| Rc::ptr_eq(&d, &dialog)),
        "",
    );

    // Installed and removed while the dialog is open
    program(&elvish, "exec /bin/sh -i");
    app.check_shells();
    check(
        "a new shell appears at once",
        dialog.names().contains(&"elvish".to_string()),
        dialog.names(),
    );
    dialog.pick("elvish");
    check(
        "a shell outside the list cannot be a login shell",
        !dialog.login_row.is_sensitive() && dialog.save.is_sensitive(),
        dialog.login_row.subtitle(),
    );
    fs::remove_file(&elvish).expect("removed");
    app.check_shells();
    let picked = dialog.picked().map(|shell| shell.name);
    check(
        "a removed shell leaves the list",
        !dialog.names().contains(&"elvish".to_string()) && picked == Some(login_name.clone()),
        dialog.names(),
    );

    // Cancel
    dialog.pick("nu");
    check(
        "a basic shell says what it lacks",
        dialog.note().contains("need bash, fish or zsh"),
        dialog.note(),
    );
    click(&dialog.save);
    let (heading, body) = asked(stage);
    check(
        "saving asks first and explains",
        heading == "Use nu for new tabs?" && body.contains("No password or restart"),
        (&heading, &body),
    );
    answer(window, "cancel");
    check(
        "cancelling keeps the old shell",
        shells::chosen().is_none() && dialog.is_open(),
        shells::chosen(),
    );
    click(&dialog.cancel);
    check("Cancel closes the dialog", !window.has_dialog(), "");

    // Open in a new tab, without saving
    let dialog = open(stage);
    dialog.pick("nu");
    click(&dialog.open);
    let tab = stage.tab();
    check(
        "opens the picked shell in a new tab",
        stage.tab_count() == 2 && tab.shell_name() == "nu" && expect(&tab, "this-is-nu"),
        (tab.shell_name(), text(&tab)),
    );
    check(
        "opening it once saves nothing",
        shells::chosen().is_none(),
        shells::chosen(),
    );
    let other = window.history_entries();
    check(
        "no history borrowed from another shell",
        other.iter().all(|e| !e.title.contains("kept-by-bash")),
        other.len(),
    );
    stage.tidy();

    // Use it for new tabs
    fs::write(dirs::home().join(".bash_history"), "kept-by-bash\n").expect("history");
    let first = stage.tab();
    let dialog = open(stage);
    dialog.pick("nu");
    click(&dialog.save);
    answer(window, "yes");
    check(
        "the choice is saved",
        shells::chosen() == Some(nu.clone()) && stage.said() == "New tabs use nu",
        (shells::chosen(), stage.said()),
    );
    check("the dialog closed", !window.has_dialog(), "");
    stage.act("new-tab", 1.5);
    let tab = stage.tab();
    check(
        "new tabs run the chosen shell",
        tab.shell_name() == "nu" && expect(&tab, "this-is-nu"),
        text(&tab),
    );
    check(
        "open tabs keep their shell",
        first.shell_name() == login_name && first.pid() > 0,
        first.shell_name(),
    );
    check(
        "the palette shows none of bash's history there",
        window
            .history_entries()
            .iter()
            .all(|e| e.title != "kept-by-bash"),
        "",
    );
    stage.tidy();
    check(
        "the choice is kept for next time",
        userdata::load().shell == Some(nu.to_string_lossy().into_owned()),
        userdata::load().shell,
    );

    // Reset
    let dialog = open(stage);
    click(&dialog.reset);
    check(
        "reset asks first",
        asked(stage).0 == "Follow your login shell?",
        asked(stage),
    );
    answer(window, "yes");
    let picked = dialog.picked().map(|shell| shell.name);
    check(
        "reset follows the login shell again",
        shells::chosen().is_none() && picked == Some(login_name.clone()),
        picked,
    );
    click(&dialog.reset);
    check(
        "nothing to reset twice",
        stage.said() == "Already following your login shell",
        stage.said(),
    );

    // Removed while chosen
    program(&elvish, "exec /bin/sh -i");
    app.check_shells();
    dialog.pick("elvish");
    click(&dialog.save);
    answer(window, "yes");
    fs::remove_file(&elvish).expect("removed");
    check(
        "a missing shell is never started",
        shells::for_new_tabs(&window.environment()) == login,
        shells::for_new_tabs(&window.environment()),
    );
    app.check_shells();
    check(
        "says so when the chosen shell is removed",
        stage.said() == format!("elvish was removed. New tabs use {login_name}")
            && userdata::load().shell.is_none(),
        stage.said(),
    );

    // Make it the login shell
    let dialog = open(stage);
    dialog.pick("nu");
    dialog.login_row.set_active(true);
    click(&dialog.save);
    let (heading, body) = asked(stage);
    check(
        "explains the steps for a login shell",
        heading == "Make nu your login shell?"
            && body.contains("password")
            && body.contains("Log out"),
        (&heading, &body),
    );
    answer(window, "yes");
    pump(1.0);
    let wanted = format!("-s {}", nu.display());
    check(
        "chsh is run in a tab",
        wait_until(|| read(&record).trim() == wanted),
        read(&record),
    );
    check(
        "the answer stays on screen",
        expect(&stage.tab(), "Press Enter to close this tab"),
        text(&stage.tab()),
    );
    send(&stage.tab(), "\n", 1.5);
    check(
        "Enter closes that tab",
        stage.tab_count() == 1,
        stage.tab_count(),
    );

    // The account changes
    stand_in(|s| s.shell = Some(nu.clone()));
    app.check_shells();
    check(
        "notices a new login shell, and follows it",
        stage.said() == "Your login shell is now nu" && userdata::load().shell.is_none(),
        (stage.said(), userdata::load().shell),
    );
    let dialog = open(stage);
    dialog.pick("nu");
    check(
        "the login shell cannot be made it again",
        !dialog.login_row.is_sensitive(),
        dialog.login_row.subtitle(),
    );
    close_dialog(window);

    stand_in(|s| {
        s.shell = Some(login.clone());
        s.shell_list = None;
        s.path_folders = None;
        s.change_shell = None;
    });
    shells::choose(None);
    app.check_shells();
    let _ = fs::remove_dir_all(folder);
    stage.tidy();
}
