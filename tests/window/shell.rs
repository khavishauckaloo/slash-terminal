//! The shell, the programs in it, and what the app knows about them.

use std::path::Path;

use vte::prelude::*;
use xorez_terminal::system::stand_in;
use xorez_terminal::terminal::is_full_screen;
use xorez_terminal::{dirs, process};

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage, shell: &Path) {
    let (window, tab) = (&stage.window, stage.tab());

    check("shell started", tab.pid() > 0, tab.pid());
    let exe = std::fs::read_link(format!("/proc/{}/exe", tab.pid())).ok();
    let wanted = shell.canonicalize().ok();
    check("starts the expected shell", exe == wanted, (exe, wanted));
    check("starts in home", tab.folder() == dirs::home(), tab.folder());

    send(&tab, "echo marker-$HOME\n", 1.0);
    let marker = format!("marker-{}", dirs::home().display());
    check(
        "command runs, environment set",
        expect(&tab, &marker),
        text(&tab),
    );
    send(&tab, "sh -c 'test -t 0 && echo \"$TERM is-a-tty\"'\n", 1.0);
    check(
        "real PTY and TERM",
        expect(&tab, "xterm-256color is-a-tty"),
        text(&tab),
    );

    send(&tab, "cd /usr/share\n", 1.0);
    check(
        "folder tracked",
        tab.folder() == Path::new("/usr/share"),
        tab.folder(),
    );
    let label = tab.automatic_label();
    check("tab label follows the folder", label == "/usr/share", label);

    send(&tab, "cat\n", 1.0);
    send(&tab, "to and fro\n", 1.0);
    let twice = text(&tab).matches("to and fro").count() == 2;
    check("a program can be talked to", twice, text(&tab));
    check(
        "label shows the program",
        tab.automatic_label() == "cat",
        tab.automatic_label(),
    );
    send(&tab, "\x04", 1.0);

    send(&tab, "cd /usr; sleep 30\n", 1.0);
    let folder = tab.folder();
    check(
        "folder is current while a command runs",
        folder == Path::new("/usr"),
        folder,
    );
    send(&tab, "\x03", 1.0);
    send(&tab, "cd /usr/share\n", 1.0);
    send(&tab, "sleep 60\n", 1.0);
    let program = tab.running_command();
    check(
        "running job detected",
        tab.has_jobs() && program.as_deref() == Some("sleep"),
        program,
    );
    send(&tab, "\x03", 1.0);
    check("Ctrl+C interrupts", !tab.has_jobs(), text(&tab));
    send(&tab, "sleep 61\n", 1.0);
    send(&tab, "\x1a", 1.0);
    let suspended = tab.running_command().is_none() && tab.has_jobs();
    check("Ctrl+Z suspends", suspended, tab.running_command());
    send(&tab, "kill %1; fg\n", 1.5);

    let colours = "clear; printf '\\033[31mRED\\033[0m \\033[38;5;208mX256\\033[0m \
                   \\033[38;2;1;200;3mTRUE\\033[0m\\n'\n";
    send(&tab, colours, 1.0);
    let html = tab.vte().text_format(vte::Format::Html).unwrap_or_default();
    let html = html.to_uppercase();
    check("ANSI palette colour", html.contains("#DD8B7C"), &html);
    let passed = html.contains("#FF8700") && html.contains("#01C803");
    check("256 and true colour pass through", passed, &html);

    if dirs::which("sudo").is_some() {
        send(&tab, "clear; sudo -n id -u\n", 1.0);
        // The answer may be the first line, or follow a warning.
        let answered = wait_until(|| text(&tab).split('\n').any(|line| line == "0"));
        let refused = text(&tab).contains("password");
        check("sudo runs", answered || refused, text(&tab));
    }

    send(&tab, "clear; stty size\n", 1.0);
    let before = text(&tab);
    window.set_default_size(1200, 760);
    pump(1.5);
    send(&tab, "clear; stty size\n", 1.0);
    let size = format!("{} {}", tab.vte().row_count(), tab.vte().column_count());
    let after = text(&tab);
    check(
        "resize reaches the program",
        after.contains(&size) && after != before,
        after,
    );

    for (name, command, leave) in [
        ("vim", "vim.tiny -u NONE", "\x1b:q!\n"),
        ("nano", "nano", "\x18"),
        ("htop", "htop", "q"),
        ("tmux", "tmux new", "exit\n"),
    ] {
        if dirs::which(command.split(' ').next().unwrap_or("")).is_none() {
            println!("SKIP {name}");
            continue;
        }
        send(&tab, &format!("{command}\n"), 2.0);
        let program = tab.running_command();
        let seen = is_full_screen(program.as_deref());
        check(&format!("{name} is recognised"), seen, &program);
        let keys_free = !window.can_run("win.previous-command");
        check(&format!("{name} gets the command keys"), keys_free, ());
        send(&tab, leave, 1.5);
        let gone = tab.running_command().is_none();
        check(
            &format!("{name} runs and exits"),
            program.is_some() && gone,
            text(&tab),
        );
    }

    markers(stage);
    processes(stage);
}

/// Remote sessions and password prompts.
fn markers(stage: &Stage) {
    let tab = stage.tab();
    let folder = new_folder();
    let folder = folder.display();
    send(
        &tab,
        &format!("ln -sf /bin/bash {folder}/mosh-client\n"),
        0.5,
    );
    let command = format!("{folder}/mosh-client -c 'sleep 4; true' me@box\n");
    send(&tab, &command, 1.5);
    tab.look_who_is_in_front();
    check(
        "notices a remote session",
        tab.ssh_host().is_some(),
        tab.ssh_host(),
    );
    pump(4.0);
    tab.look_who_is_in_front();
    check(
        "remote marker goes away",
        tab.ssh_host().is_none(),
        tab.ssh_host(),
    );

    stand_in(|s| s.looking = Some(true));
    notified();
    send(&tab, "bash -c 'read -rs secret'\n", 1.5);
    check("sees a password prompt", tab.is_asking_for_password(), ());
    stage.app.check_passwords();
    let sent = notified();
    check("a prompt in view is not reported", sent.is_empty(), sent);
    stage.act("new-tab", 1.5);
    stage.app.check_passwords();
    stage.app.check_passwords();
    let sent = notified();
    let id = format!("password-{}", tab.number());
    check("reports a hidden password prompt once", sent == [id], sent);
    stand_in(|s| s.looking = None);
    stage.window.select_tab(0);
    pump(0.5);
    send(&tab, "secret\n", 1.0);
    check("prompt over", !tab.is_asking_for_password(), ());
    stage.tidy();
}

fn terminals() -> usize {
    let open = std::fs::read_dir("/proc/self/fd").into_iter().flatten();
    let open = open
        .flatten()
        .filter_map(|fd| std::fs::read_link(fd.path()).ok());
    open.filter(|to| to.to_string_lossy().contains("ptmx"))
        .count()
}

/// Shells of ours that still run.
fn shells(name: &str) -> usize {
    let me = std::process::id() as i32;
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let all = all.filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok());
    all.filter(|pid| process::stat(*pid).is_some_and(|(_, parent, _)| parent == me))
        .filter(|pid| process::name(*pid).as_deref() == Some(name))
        .count()
}

/// Closing must end what ran, and give everything back.
fn processes(stage: &Stage) {
    let window = &stage.window;
    let first = stage.tab();
    stage.act("new-tab", 2.0);
    let second = stage.tab();
    let own = second.pid() != 0 && second.pid() != first.pid();
    check("new tab has its own shell", own, second.pid());
    let same = second.folder() == first.folder();
    check("new tab opens in the same folder", same, second.folder());
    send(&second, "nohup sleep 62 >/dev/null 2>&1 &\n", 1.0);
    send(&second, "sleep 63\n", 1.0);
    let doomed = process::session_members(second.pid());
    let page = window.current_page().expect("a tab is open");
    second.close();
    window.tab_view().close_page(&page);
    drop(page);
    pump(2.0);
    let left: Vec<i32> = doomed
        .into_iter()
        .filter(|p| process::is_alive(*p))
        .collect();
    let names: Vec<_> = left.iter().filter_map(|pid| process::name(*pid)).collect();
    check(
        "closing a tab ends its processes (nohup survives)",
        names == ["sleep"],
        names,
    );
    for pid in left {
        // SAFETY: a process this test started.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    let fine = process::is_alive(first.pid()) && stage.tab_count() == 1;
    check("other tab unaffected", fine, stage.tab_count());

    let weak = second.downgrade();
    drop(second);
    pump(1.0);
    check("a closed terminal is freed", weak.upgrade().is_none(), ());

    stage.act("new-tab", 2.0);
    send(&stage.tab(), "exit\n", 2.0);
    check(
        "exit closes its tab",
        stage.tab_count() == 1,
        stage.tab_count(),
    );

    let before = terminals();
    for _ in 0..10 {
        stage.act("new-tab", 0.6);
        stage.act("close-tab", 0.4);
    }
    pump(1.0);
    let after = terminals();
    check(
        "opening and closing tabs leaks no PTY",
        before == after,
        (before, after),
    );

    for _ in 0..25 {
        stage.act("new-tab", 0.0);
        stage.act("close-tab", 0.0);
    }
    pump(4.0);
    let (running, open) = (shells(&stage.shell), window.sessions().len());
    check(
        "rapid open and close leaves no stray shells",
        running == open,
        (running, open),
    );

    let nothing = Some(vec!["/no/such/program".into()]);
    window.open_tab(&environment(), None, nothing, "");
    pump(1.5);
    let said = stage.tab().all_text().contains("Could not start");
    check(
        "a program that cannot start says so",
        said,
        stage.tab().all_text(),
    );
    stage.act("close-tab", 1.0);
    let alone = stage.tab_count() == 1 && stage.tab() == first && !window.has_dialog();
    check(
        "its tab closes like any other",
        alone,
        (stage.tab_count(), window.has_dialog()),
    );
}
