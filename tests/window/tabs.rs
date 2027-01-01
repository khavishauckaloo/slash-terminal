//! Tabs: titles, the overview, pins, groups, reopening and the dot.

use std::path::Path;

use adw::prelude::*;
use xorez_terminal::split::Split;
use xorez_terminal::store::Layout;
use xorez_terminal::system;
use xorez_terminal::tabs::split_of;
use xorez_terminal::userdata;

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage) {
    send(&stage.tab(), "cd /usr/share\n", 1.0);
    titles_and_overview(stage);
    dots(stage);
    reopening(stage);
    menu(stage);
    keeping(stage);
    notifications(stage);
    questions(stage);
}

fn titles_and_overview(stage: &Stage) {
    let window = &stage.window;
    let first = stage.tab();
    let bar = &window.tabs().bar;
    let single = window.shows_title() && !bar.is_visible();
    check("one tab shows a draggable title", single, ());
    stage.act("new-tab", 1.5);
    let many = bar.is_visible() && !window.shows_title();
    check("two tabs show the tab bar", many, ());
    let page = window.current_page().expect("a tab is open");
    stage.act("set-title", 0.6);
    check("title dialog opens", question(window).is_some(), ());
    answer_text(window, "  Build server  ");
    send(&stage.tab(), "cd /tmp\n", 1.0);
    check(
        "custom title stays",
        page.title() == "Build server",
        page.title(),
    );

    stage.act("all-tabs", 1.0);
    let overview = window.overview().expect("the dialog is open");
    let shown = overview.shown_titles();
    check("All Tabs lists every tab", shown.len() == 2, &shown);
    overview.search.set_text("build ser");
    pump(0.5);
    let shown = overview.shown_titles();
    check("search by title", shown == ["Build server"], &shown);
    overview.search.set_text("/usr/share");
    pump(0.5);
    let shown = overview.shown_titles();
    check("search by folder", shown == ["/usr/share"], &shown);
    overview.search.set_text("");
    pump(0.3);
    if let Some(row) = overview.row_widget(0) {
        ActionRowExt::activate(&row);
    }
    pump(0.8);
    let there = stage.tab() == first && !window.has_dialog();
    check("clicking a row opens that tab", there, ());
    stage.act("all-tabs", 1.0);
    let overview = window.overview().expect("the dialog is open");
    overview.close_one(window, &page);
    pump(1.0);
    let left = overview.shown_titles();
    let closed = stage.tab_count() == 1 && left.len() == 1;
    check("closing one tab from All Tabs", closed, &left);
    let weak = std::rc::Rc::downgrade(&overview);
    drop(overview);
    close_dialog(window);
    check(
        "the overview is freed",
        weak.upgrade().is_none(),
        weak.strong_count(),
    );

    let page = window.current_page().expect("a tab is open");
    window.set_tab_title(&page, "Mine");
    window.set_tab_title(&page, "");
    check(
        "empty title returns to automatic",
        page.title() == "/usr/share",
        page.title(),
    );
}

fn dots(stage: &Stage) {
    let window = &stage.window;
    stage.act("new-tab", 1.5);
    let page = window.current_page().expect("a tab is open");
    send(&stage.tab(), "sleep 1; false\n", 0.2);
    window.select_tab(0);
    pump(2.0);
    let split = split_of(&page);
    let dot = page.icon().is_some() && split.finished() == Some(false);
    check("dot on a background tab that failed", dot, split.finished());
    window.tab_view().set_selected_page(&page);
    pump(0.3);
    let gone = page.icon().is_none() && split.finished().is_none();
    check("dot goes when the tab is opened", gone, split.finished());
}

fn reopening(stage: &Stage) {
    let window = &stage.window;
    send(&stage.tab(), "cd /var/log\n", 1.0);
    let page = window.current_page().expect("a tab is open");
    window.set_tab_title(&page, "Logs");
    let count = stage.tab_count();
    stage.act("close-tab", 1.5);
    check(
        "tab closed",
        stage.tab_count() == count - 1,
        stage.tab_count(),
    );
    stage.act("reopen-tab", 2.0);
    let label = window.current_split().map(|split| split.label());
    let folder = stage.tab().folder();
    let back = stage.tab_count() == count
        && folder == Path::new("/var/log")
        && label.as_deref() == Some("Logs");
    check(
        "reopen closed tab keeps folder and title",
        back,
        (folder, label),
    );
    stage.tidy();
}

fn menu(stage: &Stage) {
    let window = &stage.window;
    let clicked = || window.tabs().menu_page.replace(window.current_page());
    clicked();
    stage.act("tab-rename", 0.6);
    check("tab menu rename asks", question(window).is_some(), ());
    close_dialog(window);
    stage.act("tab-move", 0.3);
    check(
        "the only tab cannot move",
        stage.said() == "This is the only tab",
        stage.said(),
    );
    stage.act("new-tab", 1.5);
    clicked();
    stage.act("tab-move", 1.5);
    let moved = others(&stage.app, window);
    check(
        "move to new window",
        moved.len() == 1 && stage.tab_count() == 1,
        moved.len(),
    );
    stage.tidy();
    stage.act("new-tab", 1.5);
    clicked();
    stage.act("tab-duplicate", 1.0);
    check(
        "duplicate from the tab menu",
        stage.tab_count() == 3,
        stage.tab_count(),
    );
    stage.act("tab-close", 1.0);
    check(
        "close from the tab menu",
        stage.tab_count() == 2,
        stage.tab_count(),
    );
    clicked();
    stage.act("tab-pin", 0.3);
    let pinned = window.current_page().is_some_and(|page| page.is_pinned());
    check("pin from the tab menu", pinned, ());
    stage.act("tab-pin", 0.3);
    stage.act("tab-close-others", 1.5);
    check("close others", stage.tab_count() == 1, stage.tab_count());
    stage.act("tab-close-others", 0.3);
    check(
        "no others to close",
        stage.said() == "There are no other tabs",
        stage.said(),
    );
}

fn keeping(stage: &Stage) {
    let window = &stage.window;
    stage.act("new-tab", 1.5);
    send(&stage.tab(), "cd /var/log\n", 1.0);
    stage.act("split-down", 1.5);
    send(&stage.tab(), "cd /etc\n", 1.0);
    let page = window.current_page().expect("a tab is open");
    window.set_tab_title(&page, "Stack");
    let position = || window.tab_view().page_position(&page);
    stage.act("move-tab-left", 0.5);
    check("tab moves left", position() == 0, position());
    stage.act("move-tab-right", 0.5);
    check("tab moves right", position() == 1, position());
    stage.act("next-tab", 0.3);
    let round = stage.window.current_page().as_ref() != Some(&page);
    stage.act("previous-tab", 0.3);
    let back = stage.window.current_page().as_ref() == Some(&page);
    check("next and previous go round", round && back, (round, back));
    stage.act("pin-tab", 0.5);
    check("tab pins", page.is_pinned() && page.icon().is_some(), ());
    let pane = |folder: &str| Layout::Pane(folder.into());
    let stacked = Layout::split(true, pane("/var/log"), pane("/etc"));
    let saved = window.snapshot().tabs;
    let kept = saved[0].pinned && saved[0].layout == stacked;
    check("snapshot keeps layout and pin", kept, &saved);

    stage.act("save-group", 0.6);
    answer_text(window, "Work set");
    let groups = userdata::load().groups;
    check(
        "group saved",
        groups.iter().any(|(name, _)| name == "Work set"),
        &groups,
    );
    stage.act("pin-tab", 0.5);
    stage.act("close-tab", 1.0);
    stage.act("reopen-tab", 2.0);
    let layout = window.current_split().map(|split| split.layout());
    check(
        "reopened tab keeps its stacked layout",
        layout == Some(stacked),
        &layout,
    );
    stage.act("close-tab", 1.0);
    window.open_group("Work set");
    pump(2.5);
    let opened = window.splits();
    let opened = opened
        .iter()
        .any(|s| s.label() == "Stack" && s.panes().len() == 2);
    check(
        "group opens again",
        opened,
        window.splits().iter().map(Split::label).collect::<Vec<_>>(),
    );
    window.remove_group("Work set");
    let groups = userdata::load().groups;
    check("group removed", groups.is_empty(), groups);
    stage.tidy();
}

fn notifications(stage: &Stage) {
    let window = &stage.window;
    let tab = stage.tab();
    let id = format!("command-{}", tab.number());
    system::stand_in(|s| {
        s.long_command = Some(2.0);
        s.looking = Some(true);
    });
    notified();
    send(&tab, "sleep 3\n", 4.0);
    let sent = notified();
    check("no notification for the tab in view", sent.is_empty(), sent);
    check(
        "the time is shown instead",
        stage.said().starts_with("Finished after 3"),
        stage.said(),
    );
    send(&tab, "sleep 3\n", 0.5);
    stage.act("new-tab", 4.0);
    let sent = notified();
    check(
        "notification for a long command in another tab",
        sent == [id],
        sent,
    );
    send(&stage.tab(), "true\n", 1.0);
    let sent = notified();
    check("none for a short command", sent.is_empty(), sent);
    let number = tab.number().to_variant();
    stage.app.activate_action("show-tab", Some(&number));
    check(
        "notification opens its tab",
        stage.tab() == tab,
        stage.tab().number(),
    );
    check(
        "an old notification does nothing",
        !window.show_session(999_999),
        (),
    );
    system::stand_in(|s| {
        s.long_command = None;
        s.looking = None;
    });
    stage.tidy();
}

fn questions(stage: &Stage) {
    let window = &stage.window;
    stage.act("new-tab", 1.5);
    send(&stage.tab(), "sleep 2; exit\n", 0.5);
    stage.act("close-tab", 0.0);
    stage.act("close-tab", 0.0);
    pump(3.5);
    let gone = stage.tab_count() == 1 && !window.has_dialog();
    check(
        "tab that exits during the question is removed",
        gone,
        stage.tab_count(),
    );

    stage.act("new-tab", 1.5);
    send(&stage.tab(), "sleep 40\n", 1.0);
    stage.act("close-tab", 0.6);
    let body = question(window).map(|dialog| dialog.body().to_string());
    let named = body
        .as_ref()
        .is_some_and(|body| body.starts_with("sleep is still"));
    check("closing a busy tab names the program", named, body);
    answer(window, "cancel");
    check(
        "cancel keeps the tab",
        stage.tab_count() == 2,
        stage.tab_count(),
    );
    stage.act("close-tab", 0.6);
    answer(window, "yes");
    check("yes closes it", stage.tab_count() == 1, stage.tab_count());

    stage.act("new-tab", 1.5);
    send(&stage.tab(), "sleep 40\n", 1.0);
    window.select_tab(0);
    pump(0.3);
    stage.act("close-others", 0.6);
    let asked = question(window).is_some();
    answer(window, "yes");
    check(
        "closing busy tabs asks first",
        asked && stage.tab_count() == 1,
        stage.tab_count(),
    );
}
