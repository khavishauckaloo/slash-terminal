//! Splitting, resizing, swapping, enlarging and typing into panes.

use std::path::Path;

use gtk::prelude::*;
use slash_terminal::process;
use slash_terminal::store::Layout;
use slash_terminal::terminal::Session;

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage) {
    two(stage);
    four(stage);
}

fn two(stage: &Stage) {
    let window = &stage.window;
    let tab = stage.tab();
    send(&tab, "cd /usr/share\n", 1.0);
    let off = !window.can_run("win.pane-left") && !window.can_run("win.close-split");
    check("split keys off without a split", off, ());
    stage.act("split", 2.0);
    check(
        "split keys on with a split",
        window.can_run("win.pane-left"),
        (),
    );
    let split = window.current_split().expect("a tab is open");
    let right = stage.tab();
    let good = split.panes().len() == 2
        && right != tab
        && right.pid() != tab.pid()
        && right.folder() == Path::new("/usr/share");
    check(
        "split opens a second shell in the same folder",
        good,
        right.folder(),
    );
    let widths = (tab.width(), right.width());
    check(
        "both sides are visible",
        widths.0 > 100 && widths.1 > 100,
        widths,
    );
    let line = |pane: &Session| pane.vte().compute_bounds(pane).map(|place| place.y());
    let marked = line(&right) > line(&tab);
    check(
        "a line marks the active pane",
        marked,
        (line(&tab), line(&right)),
    );
    send(&right, "echo right-side\n", 1.0);
    send(&tab, "echo left-side\n", 1.0);
    let apart = !right.all_text().contains("left-side") && !tab.all_text().contains("right-side");
    check("sides are independent", apart, ());
    stage.act("pane-left", 0.2);
    check("switch to the left side", stage.tab() == tab, ());
    stage.act("pane-right", 0.2);
    check("switch to the right side", stage.tab() == right, ());
    send(&right, "exit\n", 2.0);
    let one = split.panes() == [tab.clone()] && stage.tab_count() == 1 && stage.tab() == tab;
    check("exit closes one side only", one, split.panes().len());
    send(&tab, "echo still-here\n", 1.0);
    check(
        "remaining side still works",
        expect(&tab, "still-here"),
        text(&tab),
    );

    stage.act("split", 2.0);
    let right = stage.tab();
    send(&right, "sleep 50\n", 1.0);
    stage.act("close-split", 0.6);
    let asked = question(window).is_some() && split.panes().len() == 2;
    check("closing a busy side asks", asked, split.panes().len());
    let jobs = process::session_members(right.pid());
    answer(window, "yes");
    pump(1.0);
    let ended = !split.is_divided() && !jobs.iter().any(|pid| process::is_alive(*pid));
    check("closing a side ends its processes", ended, jobs);
    let weak = right.downgrade();
    drop(right);
    pump(0.5);
    check("a closed pane is freed", weak.upgrade().is_none(), ());
}

fn four(stage: &Stage) {
    let window = &stage.window;
    window.maximize();
    pump(1.0);
    let split = window.current_split().expect("a tab is open");
    let first = stage.tab();
    stage.act("split", 2.0);
    let second = stage.tab();
    stage.act("split-down", 2.0);
    let third = stage.tab();
    let shape = match split.layout() {
        Layout::Split { vertical, halves } => {
            !vertical && matches!(halves.1, Layout::Split { vertical: true, .. })
        }
        Layout::Pane(_) => false,
    };
    check(
        "three panes, one stacked",
        split.panes().len() == 3 && shape,
        split.layout(),
    );
    let heights = (third.height(), first.height());
    check("stacked pane is below", heights.0 < heights.1, heights);
    stage.act("split", 2.0);
    let fourth = stage.tab();
    stage.act("split", 1.0);
    let full = split.panes().len() == 4 && stage.said() == "A tab holds up to four terminals";
    check("no more than four panes", full, stage.said());

    split.focus_pane(&first);
    pump(0.5);
    let before = first.width();
    stage.act("resize-right", 0.5);
    check(
        "divider moves right",
        first.width() > before,
        (before, first.width()),
    );
    stage.act("resize-left", 0.5);
    check(
        "divider moves back",
        first.width() == before,
        (before, first.width()),
    );
    split.focus_pane(&second);
    let before = second.height();
    stage.act("resize-down", 0.5);
    check(
        "divider moves down",
        second.height() > before,
        (before, second.height()),
    );
    stage.act("resize-up", 0.5);
    split.focus_pane(&first);

    stage.act("zoom-pane", 1.0);
    let alone = split.is_enlarged() && !second.is_mapped() && first.is_mapped();
    check("enlarged pane hides the others", alone, ());
    stage.act("zoom-pane", 1.0);
    let back = !split.is_enlarged() && second.is_mapped() && fourth.is_mapped();
    check("panes come back", back, ());
    let order = split.panes();
    stage.act("swap-panes", 1.0);
    let now = split.panes();
    let swapped = now[0] == order[1] && now[1] == order[0] && stage.tab() == first;
    check(
        "panes swap",
        swapped,
        now.iter().map(Session::number).collect::<Vec<_>>(),
    );
    stage.act("swap-panes", 1.0);

    stage.act("broadcast", 0.3);
    let command = format!("echo to-{}\n", sum(&stage.shell, "40+2"));
    send(&stage.tab(), &command, 2.0);
    let heard = |word: &str, pane: &Session| pane.all_text().contains(word);
    let all = split.panes().iter().all(|pane| heard("to-42", pane));
    check("typing goes to every pane", all, ());
    stage.act("broadcast", 0.3);
    send(
        &first,
        &format!("echo only-{}\n", sum(&stage.shell, "1+1")),
        1.0,
    );
    let quiet = heard("only-2", &first) && !heard("only-2", &second);
    check("broadcast can be turned off", quiet, ());

    stage.act("duplicate-tab", 1.5);
    let same = stage.tab().folder() == first.folder();
    check("duplicate keeps the folder", same, stage.tab().folder());
    stage.act("close-tab", 1.0);
    window.select_tab(0);
    pump(0.5);
    for pane in [&fourth, &third, &second] {
        split.focus_pane(pane);
        stage.act("close-split", 1.0);
    }
    check(
        "closing panes leaves one",
        split.panes() == [first],
        split.layout(),
    );
}
