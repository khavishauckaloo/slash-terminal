//! What the app remembers about commands, the history and the palette.

use gtk::gdk::Key;
use gtk::prelude::*;
use vte::prelude::*;
use xorez_terminal::palette::Run;
use xorez_terminal::userdata;

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage) {
    nothing_yet(stage);
    output(stage);
    two_line_prompt(stage);
    failures(stage);
    saved(stage);
    history(stage);
    palette(stage);
}

fn nothing_yet(stage: &Stage) {
    stage.act("reset-clear", 1.0);
    for (action, said) in [
        ("previous-command", "No earlier command"),
        ("copy-output", "No command output to copy"),
        ("copy-command", "No command output to copy"),
        ("run-last", "No command to run again"),
        ("save-command", "No command to save"),
        ("previous-failure", "No earlier failed command"),
    ] {
        stage.act(action, 0.2);
        let name = format!("{action} with nothing there");
        check(&name, stage.said() == said, stage.said());
    }
}

fn output(stage: &Stage) {
    let tab = stage.tab();
    send(&tab, "clear\n", 1.0);
    send(&tab, "echo first-out\n", 1.0);
    send(&tab, "seq 201 203\n", 1.0);
    let last = tab.last_output(false);
    check(
        "last command output",
        last.as_deref() == Some("201\n202\n203"),
        &last,
    );
    stage.act("copy-output", 0.0);
    check(
        "copy output message",
        stage.said() == "Last output copied",
        stage.said(),
    );
    send(&tab, "seq 1 80\n", 1.5);
    send(&tab, "echo after-long\n", 1.0);
    let bottom = scroll_position(&tab);
    stage.act("previous-command", 0.1);
    stage.act("previous-command", 0.3);
    let up = scroll_position(&tab);
    check("previous command scrolls up", up < bottom, (bottom, up));
    stage.act("next-command", 0.3);
    let down = scroll_position(&tab);
    check("next command scrolls down", down > up, (up, down));
    let _ = tab.search("first-out", false, false);
    let picked = tab
        .vte()
        .text_selected(vte::Format::Text)
        .unwrap_or_default();
    check(
        "find still works after jumping",
        picked.contains("first-out"),
        picked,
    );
    tab.stop_search();
}

fn two_line_prompt(stage: &Stage) {
    stage.act("new-tab", 2.0);
    let tab = stage.tab();
    let clipboard = stage.window.clipboard();
    let last = || {
        stage.act("copy-output", 0.3);
        copied(&clipboard)
    };
    let prompt = match stage.shell.as_str() {
        "zsh" => "PROMPT=$'+--[%~]\\n+->$ '\n",
        "fish" => "function fish_prompt; echo '+--['(prompt_pwd)']'; echo -n '+->$ '; end\n",
        _ => "PS1='+--[\\w]\\n+->$ '\n",
    };
    send(&tab, prompt, 1.5);
    send(&tab, "echo alpha; echo omega\n", 1.5);
    let out = last();
    check(
        "copy last output with a two line prompt",
        out == "alpha\nomega",
        out,
    );
    send(&tab, "\n", 0.8);
    send(&tab, "\n", 0.8);
    send(&tab, "echo again\n", 1.5);
    let out = last();
    check("still right after empty lines", out == "again", out);
    send(&tab, "clear\n", 1.0);
    send(&tab, "echo cleared\n", 1.5);
    let out = last();
    check("still right after clear", out == "cleared", out);
    stage.act("close-tab", 1.0);
}

fn failures(stage: &Stage) {
    let tab = stage.tab();
    let fail = if stage.shell == "fish" {
        "sh -c 'exit 7'\n"
    } else {
        "(exit 7)\n"
    };
    stage.act("reset-clear", 1.0);
    send(&tab, "true\n", 1.2);
    send(&tab, fail, 1.2);
    let shown = stage.said().starts_with("Exit 7");
    check("failed command shows its exit code", shown, stage.said());
    for i in 0..30 {
        send(&tab, &format!("echo filler{i}\n"), 0.25);
    }
    pump(1.0);
    let commands = tab.commands();
    let codes: Vec<u32> = commands.iter().take(2).map(|c| c.code).collect();
    check("exit codes recorded", codes == [0, 7], codes);
    let last = commands.last().map(|c| c.text.clone());
    check(
        "command text recorded",
        last.as_deref() == Some("echo filler29"),
        &last,
    );
    let bottom = scroll_position(&tab);
    stage.act("previous-failure", 0.6);
    let now = scroll_position(&tab);
    let line = commands[1].row.map(|row| {
        let line = tab
            .vte()
            .text_range_format(vte::Format::Text, row, 0, row, 80);
        line.0.unwrap_or_default().to_string()
    });
    let there = now < bottom && line.as_ref().is_some_and(|line| line.contains("exit 7"));
    check("jumps to the failed command", there, (line, now, bottom));
    stage.act("previous-failure", 0.4);
    let said = stage.said();
    check(
        "says when there is no earlier failure",
        said == "No earlier failed command",
        said,
    );
    stage.act("next-failure", 0.4);
    let said = stage.said();
    check(
        "says when there is no later failure",
        said == "No later failed command",
        said,
    );
}

fn saved(stage: &Stage) {
    let (window, tab) = (&stage.window, stage.tab());
    let run = |title: &str| {
        let entries = window.saved_entries().into_iter();
        let mut found = 0;
        for entry in entries.filter(|entry| entry.title.starts_with(title)) {
            found += 1;
            if let Run::Call(call) = entry.run {
                call();
            }
        }
        found
    };
    stage.act("run-last", 1.5);
    let count = tab.all_text().matches("\nfiller29").count();
    check("runs the last command again", count == 2, count);
    stage.act("copy-command", 0.3);
    let got = copied(&window.clipboard());
    let both = got.contains("echo filler29") && got.ends_with("filler29");
    check("copies command with output", both, got);

    stage.act("save-command", 0.3);
    let commands = userdata::load().commands;
    check(
        "saves the last command",
        commands == ["echo filler29"],
        commands,
    );
    stage.act("save-command", 0.3);
    check(
        "does not save it twice",
        stage.said() == "Already saved",
        stage.said(),
    );
    stage.act("add-command", 0.6);
    answer_text(window, &format!("echo saved-{}", sum(&stage.shell, "5+5")));
    let found = run("Run: echo saved");
    pump(0.6);
    check("saved command is in the palette", found == 1, found);
    let waits = !tab.all_text().contains("saved-10");
    check("saved command is typed, not run", waits, ());
    send(&tab, "\n", 1.2);
    check("and runs on Enter", tab.all_text().contains("saved-10"), ());
    run("Remove saved");
    let commands = userdata::load().commands;
    check("saved commands removed", commands.is_empty(), commands);

    send(&tab, "sleep 30\n", 0.6);
    window.type_command("echo no", false);
    let said = stage.said();
    check(
        "nothing is typed into a running program",
        said == "Wait for the prompt first",
        said,
    );
    send(&tab, "\x03", 0.6);
}

fn history(stage: &Stage) {
    let (window, tab) = (&stage.window, stage.tab());
    stage.act("new-tab", 1.5);
    let entries = window.history_entries();
    let found = entries.iter().any(|entry| entry.title == "echo filler7");
    check(
        "history includes other open terminals",
        found,
        entries.len(),
    );
    stage.act("close-tab", 1.0);
    stage.act("history", 0.8);
    let palette = window.palette().expect("the history is open");
    palette.search.set_text("filler7");
    pump(0.4);
    let shown = palette.shown_actions().len();
    check("history search finds a command", shown == 1, shown);
    palette.choose_selected();
    pump(1.0);
    send(&tab, "\n", 1.2);
    let count = tab.all_text().matches("\nfiller7").count();
    check("history entry is typed", count == 2, count);
}

fn palette(stage: &Stage) {
    let window = &stage.window;
    stage.act("palette", 0.8);
    check("palette opens", window.has_dialog(), ());
    let free = !window.can_run("win.new-tab");
    check("shortcuts wait while a dialog is open", free, ());
    let palette = window.palette().expect("the palette is open");
    let first = palette.selected_index();
    let _ = palette.key(Key::Down);
    let second = palette.selected_index();
    let _ = palette.key(Key::Up);
    let back = palette.selected_index();
    check(
        "arrows move in the palette",
        first != second && first == back,
        (first, second, back),
    );
    let _ = palette.key(Key::Up);
    let last = palette.selected_index();
    let count = palette.shown_actions().len() as i32;
    check(
        "Up from the top goes to the bottom",
        last == Some(count - 1),
        (last, count),
    );
    palette.search.set_text("no such thing");
    pump(0.3);
    palette.choose_selected();
    check("Enter with no match keeps it open", window.has_dialog(), ());
    palette.search.set_text("split view");
    pump(0.3);
    let shown = palette.shown_actions();
    check("palette finds by name", shown == ["win.split"], &shown);
    palette.choose_selected();
    pump(2.0);
    let split = window
        .current_split()
        .is_some_and(|split| split.is_divided());
    check(
        "palette runs the choice",
        split && !window.has_dialog(),
        split,
    );
    let weak = std::rc::Rc::downgrade(&palette);
    drop(palette);
    stage.act("palette", 0.6);
    close_dialog(window);
    check(
        "an old palette is freed",
        weak.upgrade().is_none(),
        weak.strong_count(),
    );

    let container = xorez_terminal::containers::Container {
        name: "box".into(),
        kind: "Podman",
        command: ["sh", "-c", "echo in-the-box; sleep 9"]
            .map(Into::into)
            .into(),
    };
    if let Run::Call(open) = window.container_entry(container).run {
        open();
    }
    pump(1.5);
    let inside = stage.tab().all_text().contains("in-the-box");
    let label = window.current_split().map(|split| split.label());
    check(
        "a container opens in a tab",
        inside && label.as_deref() == Some("box"),
        label,
    );
    stage.tidy();
}
