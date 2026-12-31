//! Finding, copying, pasting, links, zoom and the messages about them.

use adw::prelude::*;
use slash_terminal::pickers::FindAll;
use slash_terminal::split::Split;
use vte::prelude::*;

use crate::help::*;
use crate::Stage;

pub fn run(stage: &Stage) {
    finding(stage);
    find_bar(stage);
    copying(stage);
    pasting(stage);
    read_only_and_reset(stage);
    gaps(stage);
    links(stage);
    zoom(stage);
}

fn finding(stage: &Stage) {
    let tab = stage.tab();
    let find = |needle: &str| tab.search(needle, false, false).unwrap_or(false);
    send(&tab, "clear; seq 1 500; echo needle-xyz\n", 1.5);
    check("search finds text", find("needle-xyz"), ());
    check("search finds older text", find("499"), ());
    check(
        "find next and previous",
        tab.find_previous() || tab.find_next(),
        (),
    );
    check("search reports no match", !find("not-there-qq"), ());
    tab.stop_search();

    send(&tab, "clear; printf 'qx%s\\n' A B C\n", 1.2);
    find("qxa");
    check(
        "count of a single match",
        tab.match_count() == (1, 1),
        tab.match_count(),
    );
    send(&tab, "clear; printf 'kw %s\\n' 1 2 3 4\n", 1.2);
    tab.clear_scrollback();
    pump(0.5);
    find("kw ");
    check(
        "occurrences counted",
        tab.match_count() == (4, 4),
        tab.match_count(),
    );
    check(
        "starts at the newest match",
        tab.match_position() == 4,
        tab.match_position(),
    );
    for _ in 0..3 {
        tab.find_previous();
    }
    check(
        "position follows previous",
        tab.match_position() == 1,
        tab.match_position(),
    );
    tab.find_previous();
    check(
        "position wraps",
        tab.match_position() == 4,
        tab.match_position(),
    );

    send(&tab, "clear; printf 'id=%s\\n' 71 72 73\n", 1.2);
    let _ = tab.search("id=7[0-9]", false, true);
    let mut seen = Vec::new();
    for _ in 0..3 {
        let picked = tab.vte().text_selected(vte::Format::Text);
        seen.push((tab.match_position(), picked.unwrap_or_default().to_string()));
        tab.find_previous();
        pump(0.2);
    }
    let right = seen[1..] == [(2, "id=72".to_string()), (1, "id=71".to_string())];
    check("position matches the highlighted line", right, &seen);
    let twins = "printf 'two %s two\\n' x y; clear; printf '%s twin %s\\n' twin . twin .\n";
    send(&tab, twins, 1.2);
    find("twin");
    check(
        "several matches on a line",
        tab.match_count() == (4, 2),
        tab.match_count(),
    );
    tab.stop_search();
}

fn find_bar(stage: &Stage) {
    use gtk::gdk::{Key, ModifierType};
    let (window, tab) = (&stage.window, stage.tab());
    let bar = window.search_bar();
    let count = || bar.status.text().to_string();
    send(&tab, "clear; printf 'kw %s\\n' 1 2 3 4\n", 1.2);
    stage.act("find", 0.2);
    bar.entry.set_text("kw ");
    pump(0.6);
    check("count shown in the find bar", count() == "4 of 4", count());
    bar.entry.set_text("nothing-zz");
    pump(0.6);
    check("no matches shown", count() == "No matches", count());

    send(&tab, "clear\n", 0.8);
    send(&tab, "printf 'Error one\\nerror two\\nERR9R\\n'\n", 1.2);
    bar.entry.set_text("Error");
    pump(0.6);
    let both = tab.match_count().0;
    bar.case.set_active(true);
    pump(0.4);
    let exact = tab.match_count().0;
    check(
        "match case narrows the search",
        both > exact && exact >= 1,
        (both, exact),
    );
    bar.case.set_active(false);
    bar.regex.set_active(true);
    bar.entry.set_text("^err[0-9]r");
    pump(0.6);
    check(
        "regular expression",
        tab.match_count().0 == 1,
        tab.match_count(),
    );
    bar.entry.set_text("err[");
    pump(0.6);
    check(
        "unfinished expression is reported",
        count() == "Not a valid expression",
        count(),
    );
    bar.regex.set_active(false);

    bar.entry.set_text("err");
    pump(0.6);
    let shift = ModifierType::SHIFT_MASK;
    let none = ModifierType::empty();
    let press = |key, state| window.search_key(key, state).is_stop();
    let taken = [
        press(Key::Return, none),
        press(Key::Return, shift),
        press(Key::a, none),
        press(Key::Escape, none),
    ];
    check("find bar keys", taken == [true, true, false, true], taken);
    pump(0.4);
    check("Esc closes the find bar", !window.is_searching(), ());
    bar.entry.set_text("");

    // Every tab
    stage.act("new-tab", 1.5);
    let command = format!("echo needle-{}\n", sum(&stage.shell, "2+3"));
    send(&stage.tab(), &command, 1.0);
    window.select_tab(0);
    pump(0.5);
    let finder = FindAll::show(window);
    finder.entry.set_text("needle-5");
    finder.search();
    check(
        "finds text in another tab",
        finder.hits() == 1,
        finder.hits(),
    );
    finder.open(0);
    pump(1.0);
    let there = stage.tab().all_text().contains("needle-5") && bar.entry.text() == "needle-5";
    check("opens that tab with the search", there, bar.entry.text());
    window.hide_search();
    stage.act("find-all", 0.6);
    check(
        "Find in All Tabs opens",
        window.finder().is_some() && window.has_dialog(),
        (),
    );
    close_dialog(window);
    stage.act("close-tab", 1.0);

    // A split
    stage.act("split", 1.5);
    let panes = window
        .current_split()
        .as_ref()
        .map(Split::panes)
        .unwrap_or_default();
    let (left, right) = (&panes[0], &panes[1]);
    send(left, "clear; echo zebra zebra\n", 1.0);
    send(right, "clear; echo nothing\n", 1.0);
    left.vte().grab_focus();
    pump(0.5);
    stage.act("find", 0.0);
    bar.entry.set_text("zebra");
    pump(1.0);
    let on_left = count();
    right.vte().grab_focus();
    pump(1.0);
    let on_right = count();
    let follows = on_left != on_right && on_right == "No matches";
    check(
        "find count follows the split side",
        follows,
        (on_left, on_right),
    );
    window.hide_search();
    stage.tidy();
}

fn copying(stage: &Stage) {
    let tab = stage.tab();
    let clipboard = stage.window.clipboard();
    tab.vte().unselect_all();
    stage.act("copy", 0.0);
    check(
        "copy with nothing selected says so",
        stage.said() == "Select some text to copy",
        stage.said(),
    );
    send(&tab, "clear; echo copy-me-123\n", 1.0);
    stage.act("select-all", 0.0);
    stage.act("copy", 0.3);
    check(
        "copy message",
        stage.said() == "Copied to clipboard",
        stage.said(),
    );
    tab.vte().unselect_all();
    let got = copied(&clipboard);
    check(
        "copy reaches the clipboard",
        got.contains("copy-me-123"),
        got,
    );

    let before = {
        send(&tab, "clear; seq 1 500\n", 1.5);
        tab.all_text().lines().count()
    };
    stage.act("clear-scrollback", 0.8);
    let after = tab.all_text().lines().count();
    check(
        "clear scrollback",
        after < 100 && before > 400,
        (before, after),
    );

    stage.act("select-mode", 0.8);
    check("select text view opens", stage.window.has_dialog(), ());
    close_dialog(&stage.window);
}

fn pasting(stage: &Stage) {
    use gtk::gdk::{Key, ModifierType};
    let (window, tab) = (&stage.window, stage.tab());
    let clipboard = window.clipboard();
    // Quoted so that the typed text and the answer differ
    clipboard.set_text("echo pasted-'4'2");
    pump(0.3);
    stage.act("paste", 0.5);
    check(
        "paste message",
        stage.said() == "Pasted from clipboard",
        stage.said(),
    );
    send(&tab, "\n", 1.0);
    check("paste works", expect(&tab, "pasted-42"), text(&tab));

    clipboard.set_text("echo one-'x'\necho two-'x'\n");
    pump(0.3);
    stage.act("paste", 0.8);
    let body = question(window).map(|dialog| dialog.body().to_string());
    let asks = body.as_ref().is_some_and(|body| body.contains("2 lines"));
    check("several lines ask first", asks, body);
    answer(window, "cancel");
    check(
        "cancel pastes nothing",
        !tab.all_text().contains("one-"),
        text(&tab),
    );
    stage.act("paste", 0.8);
    answer(window, "yes");
    send(&tab, "\n", 1.0);
    check("confirmed paste arrives", expect(&tab, "two-x"), rows(&tab));
    clipboard.set_text("sudo -n true");
    pump(0.3);
    stage.act("paste", 0.8);
    let body = question(window).map(|dialog| dialog.body().to_string());
    let asks = body.as_ref().is_some_and(|body| body.contains("sudo"));
    check("sudo asks first", asks, body);
    close_dialog(window);

    // The other ways to paste
    clipboard.set_text("echo ins-'a'");
    pump(0.3);
    let shift = ModifierType::SHIFT_MASK;
    let taken = tab.key_pressed(Key::Insert, shift).is_stop();
    let left_alone = !tab.key_pressed(Key::a, ModifierType::empty()).is_stop();
    pump(0.5);
    send(&tab, "\n", 1.0);
    let arrived = expect(&tab, "ins-a");
    check(
        "Shift+Insert pastes",
        taken && left_alone && arrived,
        text(&tab),
    );
    tab.clipboard_or_selection(true).set_text("echo mid-'b'");
    pump(0.3);
    tab.middle_click();
    pump(0.5);
    send(&tab, "\n", 1.0);
    check(
        "middle click pastes the selection",
        expect(&tab, "mid-b"),
        text(&tab),
    );

    // Dropped files
    send(&tab, "\x15clear\n", 1.0);
    tab.insert_paths(&[gtk::gio::File::for_path("/tmp/a b/it's.txt")]);
    send(&tab, "\x01", 0.5);
    send(&tab, "printf '[%s]' ", 0.5);
    send(&tab, "\x05\n", 1.0);
    check(
        "dropped path is quoted",
        expect(&tab, "[/tmp/a b/it's.txt]"),
        rows(&tab),
    );
}

fn read_only_and_reset(stage: &Stage) {
    let (window, tab) = (&stage.window, stage.tab());
    window.clipboard().set_text("x");
    stage.act("read-only", 0.3);
    let before = text(&tab);
    send(&tab, "echo blocked-input\n", 1.0);
    let blocked = text(&tab) == before && tab.is_read_only();
    check("read-only blocks typing", blocked, text(&tab));
    stage.act("paste", 0.3);
    check(
        "read-only blocks paste",
        stage.said() == "This tab is read-only",
        stage.said(),
    );
    let icon = window.current_page().and_then(|page| page.indicator_icon());
    check(
        "lock shown",
        window.shows_lock() && icon.is_some(),
        icon.is_some(),
    );
    let state = || {
        window
            .action_state("read-only")
            .and_then(|on| on.get::<bool>())
    };
    check("menu item is ticked", state() == Some(true), state());
    stage.act("read-only", 0.3);
    check("menu item is unticked", state() == Some(false), state());
    send(&tab, "echo typing-again\n", 1.0);
    check(
        "read-only off restores typing",
        expect(&tab, "typing-again"),
        text(&tab),
    );

    send(
        &tab,
        "clear; echo keep-me; printf '\\033(0\\033[31m'\n",
        1.0,
    );
    stage.act("reset", 0.5);
    send(&tab, "echo plain-again\n", 1.0);
    let repaired = expect(&tab, "plain-again");
    check("reset repairs the character set", repaired, text(&tab));
    stage.act("reset-clear", 1.0);
    let all = tab.all_text();
    let clean = !all.contains("plain-again") && !all.trim().is_empty();
    check("reset and clear erases output", clean, rows(&tab));
}

fn gaps(stage: &Stage) {
    let tab = stage.tab();
    send(&tab, "clear\n", 1.0);
    send(&tab, "echo gap-one\n", 1.0);
    send(&tab, "echo gap-two\n", 1.0);
    let text = text(&tab);
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let at = lines.iter().position(|line| *line == "gap-one");
    let gap =
        at.is_some_and(|at| lines[at + 1].is_empty() && lines[at + 2].contains("echo gap-two"));
    check("blank line between commands", gap, &lines);
    check(
        "no gap above the first line after clear",
        !lines[0].is_empty(),
        &lines,
    );
}

/// Look at every spot of the first lines until something is found.
fn spot<T>(width: i32, find: impl Fn(f64, f64) -> Option<T>) -> Option<(f64, f64, T)> {
    for y in (0..200).step_by(6) {
        for x in (0..width).step_by(6) {
            let (x, y) = (f64::from(x), f64::from(y));
            if let Some(found) = find(x, y) {
                return Some((x, y, found));
            }
        }
    }
    None
}

fn links(stage: &Stage) {
    use slash_terminal::system::{stand_in, Effect};
    use std::path::Path;
    let (window, tab) = (&stage.window, stage.tab());
    let page = "https://example.com/page";
    send(&tab, "clear; echo https://example.com/page.\n", 1.0);
    let found = spot(400, |x, y| tab.link_at(x, y));
    let link = found.as_ref().map(|(_, _, link)| link.clone());
    check(
        "link detected without the full stop",
        link.as_deref() == Some(page),
        &link,
    );
    let refused = !tab.open_link("file:///bin/sh") && !tab.open_link("javascript:alert(1)");
    check("file links are never opened", refused, ());
    effects();
    if let Some((x, y, _)) = found {
        tab.open_at(x, y);
    }
    let opened = effects();
    check(
        "Ctrl+click opens a link",
        opened == [Effect::OpenLink(page.into())],
        &opened,
    );
    tab.prepare_menu(Some("https://example.com/x".into()));
    stage.act("copy-link", 0.3);
    let got = copied(&window.clipboard());
    check("copy link", got == "https://example.com/x", got);
    stage.act("open-link", 0.2);
    let opened = effects();
    check(
        "open link from the menu",
        opened == [Effect::OpenLink("https://example.com/x".into())],
        &opened,
    );
    tab.prepare_menu(None);

    // Files named in the output
    let folder = new_folder();
    let file = folder.join("a.py");
    let shown = folder.display();
    send(
        &tab,
        &format!("cd {shown}; echo x > a.py; clear; echo a.py:3\n"),
        1.5,
    );
    let found = spot(120, |x, y| tab.path_at(x, y));
    let place = found.as_ref().map(|(_, _, place)| place.clone());
    check(
        "finds the file under the pointer",
        place == Some((file.clone(), Some(3))),
        &place,
    );
    stand_in(|s| s.editors = Some(vec!["gedit".into()]));
    if let Some((x, y, _)) = found {
        tab.open_at(x, y);
    }
    let opened = effects();
    let editor = ["gedit".into(), "+3".into(), file.clone().into_os_string()];
    check(
        "Ctrl+click opens a file",
        opened == [Effect::StartEditor(editor.into())],
        &opened,
    );
    let parent = window.upcast_ref::<gtk::Window>();
    slash_terminal::system::open_path(Path::new("/etc"), None, Some(parent));
    slash_terminal::system::open_path(Path::new("/usr/bin/env"), None, Some(parent));
    stand_in(|s| s.editors = Some(Vec::new()));
    slash_terminal::system::open_path(&file, None, Some(parent));
    stage.act("open-folder", 0.3);
    let opened = effects();
    let wanted = [
        Effect::OpenFolder("/etc".into()),
        Effect::ShowInFolder("/usr/bin/env".into()),
        Effect::ShowInFolder(file.clone()),
        Effect::OpenFolder(tab.folder()),
    ];
    check(
        "folders and programs are only shown in Files",
        opened == wanted,
        &opened,
    );

    // Saving output
    let out = folder.join("out.txt");
    let saved = window.write_output(&out, &tab.export(false)) && read(&out).contains("a.py:3");
    check("saves output", saved, read(&out));
    let html = tab.export(true);
    let good = html.starts_with("<!doctype html>") && html.contains("a.py:3");
    check("exports HTML", good, html);
    let refused = !window.write_output(Path::new("/no/such/file"), "x");
    check(
        "reports a file it cannot write",
        refused && question(window).is_some(),
        (),
    );
    answer(window, "ok");
}

fn zoom(stage: &Stage) {
    use gtk::gdk::ModifierType;
    let (window, tab) = (&stage.window, stage.tab());
    stage.act("zoom-in", 0.0);
    stage.act("zoom-in", 0.0);
    let live = window.zoom_text() == "120%" && stage.said() == "Zoom 120%";
    check("zoom shown live", live, (window.zoom_text(), stage.said()));
    check(
        "text is larger",
        tab.vte().font_scale() > 1.1,
        tab.vte().font_scale(),
    );
    stage.act("zoom-out", 0.0);
    check(
        "zoom out shown",
        window.zoom_text() == "110%",
        window.zoom_text(),
    );
    stage.act("zoom-reset", 0.0);
    let reset = stage.said() == "Zoom reset to 100%" && window.zoom_text() == "100%";
    check(
        "zoom reset message",
        reset && tab.vte().font_scale() == 1.0,
        stage.said(),
    );
    let taken = tab.scrolled(ModifierType::CONTROL_MASK, -2.0).is_stop();
    let left_alone = !tab.scrolled(ModifierType::empty(), 1.0).is_stop();
    let zoomed = window.zoom_text() == "120%";
    check(
        "Ctrl+scroll zooms",
        taken && left_alone && zoomed,
        window.zoom_text(),
    );
    stage.act("zoom-reset", 0.0);

    stage.act("fullscreen", 1.0);
    let label = window.full_screen_text();
    check(
        "menu offers Exit Full Screen",
        label.as_deref() == Some("Exit Full Screen"),
        &label,
    );
    stage.act("fullscreen", 1.0);
    let label = window.full_screen_text();
    check(
        "menu offers Full Screen again",
        label.as_deref() == Some("Full Screen"),
        &label,
    );
}
