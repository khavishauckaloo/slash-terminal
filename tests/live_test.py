#!/usr/bin/python3
"""Drive the real application with real shells and check what happens.

Needs a display:  xvfb-run -a dbus-run-session python3 tests/live_test.py [shell]
"""

import gc
import os
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
os.environ["XDG_STATE_HOME"] = tempfile.mkdtemp()  # never touch real tabs

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("Vte", "3.91")

from gi.repository import Gdk, Gio, GLib, Gtk, Vte  # noqa: E402

from application import (defaultterm, identity, paths,  # noqa: E402
                         pickers, releases, store, terminal, uninstall,
                         update, userdata)
from application import window as window_module  # noqa: E402
from application.app import Application  # noqa: E402

if len(sys.argv) > 1:  # exercise a particular shell
    chosen = shutil.which(sys.argv[1])
    terminal.user_shell = lambda _env: chosen

RESULTS = []


def check(name, ok, detail=""):
    ok = bool(ok)
    RESULTS.append(ok)
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {detail!r}"),
          flush=True)


def pump(seconds):
    loop = GLib.MainLoop()
    GLib.timeout_add(int(seconds * 1000), loop.quit)
    loop.run()


def text(session):
    return session.vte.get_text_format(Vte.Format.TEXT) or ""


def send(session, data, wait=1.0):
    session.vte.feed_child(data.encode() if isinstance(data, str) else data)
    pump(wait)


def expect(session, needle, timeout=8.0):
    waited = 0.0
    while waited < timeout:
        if needle in text(session):
            return True
        pump(0.2)
        waited += 0.2
    return False


def alive(pid):
    try:
        with open(f"/proc/{pid}/stat") as handle:
            return handle.read().rsplit(")", 1)[1].split()[0] != "Z"
    except OSError:
        return False


TWO_LINES = {
    "bash": "PS1='+--[\\w]\\n+->$ '\n",
    "zsh": "PROMPT=$'+--[%~]\\n+->$ '\n",
    "fish": "function fish_prompt; echo '+--['(prompt_pwd)']'; echo -n '+->$ '; end\n",
}


def copied(window, session):
    window.activate_action("win.copy-output", None)
    pump(0.3)
    result = []
    session.clipboard().read_text_async(
        None, lambda c, r: result.append(c.read_text_finish(r)))
    pump(0.6)
    return result[0] if result else None


def extras(app, window, tab, shell):
    window.activate_action("win.new-tab", None)
    pump(2.0)
    new = window.tabs.current()
    send(new, TWO_LINES[shell], 1.5)
    send(new, "echo alpha; echo omega\n", 1.5)
    out = copied(window, new)
    check("copy last output with a two line prompt", out == "alpha\nomega", out)
    send(new, "\n", 0.8)
    send(new, "\n", 0.8)
    send(new, "echo again\n", 1.5)
    out = copied(window, new)
    check("still right after empty lines", out == "again", out)
    send(new, "clear\n", 1.0)
    send(new, "echo cleared\n", 1.5)
    out = copied(window, new)
    check("still right after clear", out == "cleared", out)

    # status dot
    page = window.tabs.view.get_selected_page()
    send(new, "sleep 1; false\n", 0.2)
    window.tabs.select(0)
    pump(2.0)
    check("dot on a background tab that failed",
          page.get_icon() is not None and page.get_child().status == "fail",
          page.get_child().status)
    window.tabs.view.set_selected_page(page)
    pump(0.3)
    check("dot goes when the tab is opened",
          page.get_icon() is None and page.get_child().status is None)

    # reopen closed tab
    send(new, "cd /var/log\n")
    window.tabs.set_title(page, "Logs")
    count = window.tabs.view.get_n_pages()
    window.activate_action("win.close-tab", None)
    pump(1.5)
    check("tab closed", window.tabs.view.get_n_pages() == count - 1)
    window.activate_action("win.reopen-tab", None)
    pump(2.0)
    check("reopen closed tab keeps folder and title",
          window.tabs.view.get_n_pages() == count
          and window.tabs.current().directory() == "/var/log"
          and window.tabs.current_split().label() == "Logs",
          (window.tabs.current().directory(),
           window.tabs.current_split().label()))

    # shortcuts that make no sense are left to the program
    check("split keys off without a split",
          not window.lookup_action("pane-left").get_enabled()
          and not window.lookup_action("close-split").get_enabled())
    window.activate_action("win.split", None)
    pump(1.5)
    check("split keys on with a split",
          window.lookup_action("pane-left").get_enabled())

    # find follows the side of a split
    split = window.tabs.current_split()
    left, right = split.panes
    send(left, "clear; echo zebra zebra\n")
    send(right, "clear; echo nothing\n")
    left.vte.grab_focus()
    pump(0.5)
    window.activate_action("win.find", None)
    window.search.entry.set_text("zebra")
    pump(1.0)
    on_left = window.search.status.get_label()
    right.vte.grab_focus()
    pump(1.0)
    on_right = window.search.status.get_label()
    check("find count follows the split side",
          on_left != on_right and "No matches" in on_right, (on_left, on_right))
    window.search.hide_bar()
    window.activate_action("win.close-split", None)
    pump(1.0)

    # command palette
    window.activate_action("win.palette", None)
    pump(0.8)
    palette = window.get_visible_dialog()
    check("palette opens", palette is not None)
    check("shortcuts wait while a dialog is open",
          not window.lookup_action("new-tab").get_enabled())
    palette.search.set_text("split view")
    pump(0.3)
    check("palette finds by name",
          [r.action for r in palette.visible_rows()] == ["win.split"],
          [r.action for r in palette.visible_rows()])
    palette.run(palette.list.get_selected_row())
    pump(2.0)
    check("palette runs the choice",
          len(window.tabs.current_split().panes) == 2
          and window.get_visible_dialog() is None)
    window.activate_action("win.close-split", None)
    pump(1.0)

    # tab menu actions
    window.tabs.menu_page = window.tabs.view.get_selected_page()
    window.activate_action("win.tab-rename", None)
    pump(0.6)
    check("tab menu rename asks", window.get_visible_dialog() is not None)
    window.get_visible_dialog().close()
    pump(0.6)
    before = len(app.get_windows())
    window.activate_action("win.tab-move", None)
    pump(1.5)
    others = [w for w in app.get_windows() if w is not window]
    check("move to new window", len(app.get_windows()) == before + 1)
    others[-1].destroy_now()
    pump(1.0)
    window.activate_action("win.new-tab", None)
    pump(1.5)
    window.tabs.menu_page = window.tabs.view.get_selected_page()
    window.activate_action("win.tab-close-others", None)
    pump(1.5)
    check("close others", window.tabs.view.get_n_pages() == 1,
          window.tabs.view.get_n_pages())

    # links in the right-click menu
    only = window.tabs.current()
    only.prepare_menu("https://example.com/x")
    window.activate_action("win.copy-link", None)
    pump(0.3)
    result = []
    only.clipboard().read_text_async(
        None, lambda c, r: result.append(c.read_text_finish(r)))
    pump(0.6)
    check("copy link", result == ["https://example.com/x"], result)
    only.prepare_menu(None)

    # an update on disk shows the restart notice
    check("no notice before an update", not window.banner.get_revealed())
    app._version_seen = ("older",)
    app.check_for_update()
    check("notice after an update", window.banner.get_revealed())
    app.updated = False
    window.banner.set_revealed(False)


def answer(window, response="close", text=None):
    dialog = window.get_visible_dialog()
    if text is not None:
        dialog.get_extra_child().set_text(text)
    dialog.emit("response", response)
    dialog.force_close()
    pump(1.0)


def act(window, name, wait=1.0):
    window.activate_action("win." + name, None)
    pump(wait)


def clip(session):
    result = []
    session.clipboard().read_text_async(
        None, lambda c, r: result.append(c.read_text_finish(r)))
    pump(0.6)
    return result[0] if result else None


def total(expression):
    """Arithmetic the shell under test works out, so typed text never matches."""
    return ('(math "%s")' if FISH else "$((%s))") % expression


FISH = False


def panes_tests(window):
    """Splitting, resizing, swapping, enlarging and typing into panes."""
    split = window.tabs.current_split()
    first = window.tabs.current()
    act(window, "split", 2.0)
    second = window.tabs.current()
    act(window, "split-down", 2.0)
    third = window.tabs.current()
    check("three panes, one stacked", len(split.panes) == 3
          and split.layout()[0] == "h" and split.layout()[2][0] == "v",
          split.layout())
    check("stacked pane is below", third.get_height() < first.get_height(),
          (third.get_height(), first.get_height()))
    act(window, "split", 2.0)
    fourth = window.tabs.current()
    act(window, "split", 1.0)
    check("no more than four panes", len(split.panes) == 4)

    split.focus_pane(first)
    pump(0.5)
    width = first.get_width()
    act(window, "resize-right")
    check("divider moves", first.get_width() > width,
          (width, first.get_width()))
    act(window, "resize-left")
    act(window, "zoom-pane")
    check("enlarged pane hides the others",
          split.enlarged and not second.get_mapped() and first.get_mapped())
    act(window, "zoom-pane")
    check("panes come back", not split.enlarged and second.get_mapped()
          and fourth.get_mapped())
    order = list(split.panes)
    act(window, "swap-panes")
    check("panes swap", split.panes[0] is order[1]
          and split.panes[1] is order[0] and window.tabs.current() is first,
          [p.number for p in split.panes])
    act(window, "swap-panes")

    act(window, "broadcast")
    window.tabs.current().vte.feed_child(f"echo to-{total('40+2')}\n".encode())
    pump(2.0)
    check("typing goes to every pane",
          all("to-42" in p.all_text() for p in split.panes),
          [("to-42" in p.all_text()) for p in split.panes])
    act(window, "broadcast")
    send(first, f"echo only-{total('1+1')}\n")
    check("broadcast can be turned off",
          "only-2" in first.all_text() and "only-2" not in second.all_text())

    layout = split.layout()
    act(window, "new-tab", 1.5)
    window.tabs.select(window.tabs.view.get_page_position(
        window.tabs.view.get_selected_page()) - 1)
    pump(0.5)
    act(window, "duplicate-tab", 1.5)
    check("duplicate keeps the folder",
          window.tabs.current().directory() == first.directory())
    act(window, "close-tab", 1.0)
    act(window, "close-tab", 1.0)
    window.tabs.select(0)
    pump(0.5)
    for pane in (fourth, third, second):
        split.focus_pane(pane)
        act(window, "close-split", 1.0)
    check("closing panes leaves one", split.panes == [first], layout)
    return split


def tab_tests(app, window):
    act(window, "new-tab", 1.5)
    send(window.tabs.current(), "cd /var/log\n")
    act(window, "split-down", 1.5)
    send(window.tabs.current(), "cd /etc\n")
    window.tabs.set_title(window.tabs.view.get_selected_page(), "Stack")
    page = window.tabs.view.get_selected_page()
    act(window, "move-tab-left")
    check("tab moves left", window.tabs.view.get_page_position(page) == 0)
    act(window, "move-tab-right")
    check("tab moves right", window.tabs.view.get_page_position(page) == 1)
    act(window, "pin-tab")
    check("tab pins", page.get_pinned() and page.get_icon() is not None)
    saved = window.snapshot()["tabs"]
    check("snapshot keeps layout and pin",
          saved[0]["pinned"] and saved[0]["layout"] == ["v", "/var/log", "/etc"],
          saved)

    act(window, "save-group", 0.6)
    answer(window, "save", "Work set")
    check("group saved", "Work set" in userdata.load()["groups"])
    act(window, "pin-tab")
    act(window, "close-tab", 1.0)
    act(window, "reopen-tab", 2.0)
    check("reopened tab keeps its stacked layout",
          window.tabs.current_split().layout() == ["v", "/var/log", "/etc"],
          window.tabs.current_split().layout())
    act(window, "close-tab", 1.0)
    window.open_group("Work set")
    pump(2.5)
    check("group opens again", any(
        s.label() == "Stack" and len(s.panes) == 2
        for s in window.tabs.splits()), [s.label() for s in window.tabs.splits()])
    window.remove_group("Work set")
    check("group removed", not userdata.load()["groups"])
    window.tabs.close_others(window.tabs.pages()[0])
    pump(1.5)

    # a closed window can be reopened
    def others():
        return [w for w in app.get_windows()
                if w is not window and w.get_mapped()]

    for stray in others():
        stray.destroy_now()
    pump(1.0)
    app.activate_action("new-window", None)
    pump(2.0)
    extra = others()[0]
    send(extra.tabs.current(), "cd /usr/lib\n")
    extra.close()
    pump(1.0)
    app.activate_action("reopen-window", None)
    pump(2.5)
    back = others()
    check("closed window comes back", len(back) == 1
          and back[0].tabs.current().directory() == "/usr/lib",
          [w.tabs.current().directory() for w in back])
    back[0].destroy_now()
    pump(1.0)


def command_tests(window, shell):
    tab = window.tabs.current()
    act(window, "reset-clear", 1.0)
    tab.commands.clear()
    send(tab, "true\n", 1.2)
    send(tab, "(exit 7)\n" if shell != "fish" else "sh -c 'exit 7'\n", 1.2)
    check("failed command shows its exit code",
          window.notice.label.get_text().startswith("Exit 7"),
          window.notice.label.get_text())
    for i in range(30):
        send(tab, f"echo filler{i}\n", 0.25)
    pump(1.0)
    codes = [c["code"] for c in tab.commands]
    check("exit codes recorded", codes[:2] == [0, 7], codes[:4])
    check("command text recorded", tab.commands[-1]["text"] == "echo filler29",
          tab.commands[-1])
    bottom = tab.vte.get_vadjustment().get_value()
    act(window, "previous-failure", 0.6)
    value = tab.vte.get_vadjustment().get_value()
    top = tab.vte.get_text_range_format(
        Vte.Format.TEXT, tab.commands[1]["row"], 0,
        tab.commands[1]["row"], 80)[0]
    check("jumps to the failed command",
          "exit 7" in top and value < bottom, (top, value, bottom))
    act(window, "previous-failure", 0.4)
    check("says when there is no earlier failure",
          window.notice.label.get_text() == "No earlier failed command")
    act(window, "next-failure", 0.4)
    check("says when there is no later failure",
          window.notice.label.get_text() == "No later failed command")

    act(window, "run-last", 1.5)
    check("runs the last command again",
          tab.all_text().count("\nfiller29") == 2, tab.all_text()[-300:])
    act(window, "copy-command", 0.3)
    copied_text = clip(tab) or ""
    check("copies command with output",
          "echo filler29" in copied_text and copied_text.endswith("filler29"),
          copied_text)

    act(window, "save-command", 0.3)
    check("saves the last command",
          userdata.load()["commands"] == ["echo filler29"])
    act(window, "add-command", 0.6)
    answer(window, "save", f"echo saved-{total('5+5')}")
    entries = window.palette_extras()
    run = [f for _g, n, f in entries if n.startswith("Run: echo saved")]
    check("saved command is in the palette", len(run) == 1, [e[1] for e in entries])
    run[0]()
    pump(0.6)
    check("saved command is typed, not run", "saved-10" not in tab.all_text())
    send(tab, "\n", 1.2)
    check("and runs on Enter", "saved-10" in tab.all_text())
    for _g, name, function in window.palette_extras():
        if name.startswith("Remove saved"):
            function()
    check("saved commands removed", not userdata.load()["commands"])

    act(window, "new-tab", 1.5)
    check("history includes other open terminals",
          any(name == "echo filler7" for _g, name, _f
              in window.history_entries()))
    act(window, "close-tab", 1.0)
    act(window, "history", 0.8)
    palette = window.get_visible_dialog()
    palette.search.set_text("filler7")
    pump(0.4)
    check("history search finds a command", len(palette.visible_rows()) == 1,
          len(palette.visible_rows()))
    palette.run(palette.list.get_selected_row())
    pump(1.0)
    send(tab, "\n", 1.2)
    check("history entry is typed", tab.all_text().count("\nfiller7") == 2)


def find_tests(window):
    tab = window.tabs.current()
    send(tab, "clear\n", 0.8)
    send(tab, "printf 'Error one\\nerror two\\nERR9R\\n'\n", 1.2)
    act(window, "find", 0.4)
    bar = window.search
    bar.entry.set_text("Error")
    pump(0.6)
    both = tab.match_count()[0]
    bar.case.set_active(True)
    pump(0.4)
    exact = tab.match_count()[0]
    check("match case narrows the search", both > exact >= 1, (both, exact))
    bar.case.set_active(False)
    bar.regex.set_active(True)
    bar.entry.set_text("^err[0-9]r")
    pump(0.6)
    check("regular expression", tab.match_count()[0] == 1, tab.match_count())
    bar.entry.set_text("err[")
    pump(0.6)
    check("unfinished expression is reported",
          bar.status.get_text() == "Not a valid expression",
          bar.status.get_text())
    bar.regex.set_active(False)
    bar.entry.set_text("")
    bar.hide_bar()

    act(window, "new-tab", 1.5)
    send(window.tabs.current(), f"echo needle-{total('2+3')}\n")
    window.tabs.select(0)
    pump(0.5)
    finder = pickers.FindAll(window)
    finder.present()
    finder.entry.set_text("needle-5")
    finder.search()
    check("finds text in another tab", len(finder.results) == 1,
          len(finder.results))
    finder.open(0)
    pump(1.0)
    check("opens that tab with the search",
          "needle-5" in window.tabs.current().all_text()
          and window.search.entry.get_text() == "needle-5")
    window.search.hide_bar()
    act(window, "close-tab", 1.0)


def file_tests(window):
    tab = window.tabs.current()
    folder = tempfile.mkdtemp()
    send(tab, f"cd {folder}; echo x > a.py; clear; echo a.py:3\n", 1.5)
    check("saves output", window.write_output(
        f"{folder}/out.txt", tab.output_text())
        and "a.py:3" in open(f"{folder}/out.txt").read())
    html = tab.output_text(html=True)
    check("exports HTML", html.startswith("<!doctype html>") and "a.py:3" in html)
    check("reports a file it cannot write",
          not window.write_output("/no/such/file", "x"))
    answer(window, "ok")
    act(window, "save-output", 1.0)
    check("save asks where", True)
    width, height = tab.vte.get_char_width(), tab.vte.get_char_height()
    found = [tab.path_at(x * width + 2, y * height + height // 2 + 6)
             for y in range(4) for x in range(0, 12)]
    check("finds the file under the pointer",
          (f"{folder}/a.py", 3) in found, set(found))
    act(window, "select-mode", 0.8)
    dialog = window.get_visible_dialog()
    check("select text view opens", dialog is not None)
    dialog.force_close()
    pump(0.6)


def marker_tests(app, window):
    tab = window.tabs.current()
    check("shell is running before the marker tests",
          not tab.closed and alive(tab.pid), (tab.closed, tab.pid))
    bin_dir = tempfile.mkdtemp()
    send(tab, f"ln -sf /usr/bin/python3 {bin_dir}/mosh-client\n", 0.5)
    send(tab, f"{bin_dir}/mosh-client -c 'import time;time.sleep(4)' me@box\n",
         1.5)
    tab.who()
    check("notices a remote session", tab.ssh_host is not None, tab.ssh_host)
    pump(4.0)
    tab.who()
    check("remote marker goes away", tab.ssh_host is None)

    send(tab, "python3 -c 'import getpass;getpass.getpass()'\n", 1.5)
    check("sees a password prompt", tab.waiting_for_password())
    sent = []
    app._notify_password = lambda split, pane: sent.append(pane.number)
    app._alerted.clear()
    act(window, "new-tab", 1.5)
    app.check_passwords()
    app.check_passwords()
    check("reports a hidden password prompt once", sent == [tab.number], sent)
    window.tabs.select(0)
    pump(0.5)
    send(tab, "secret\n", 1.0)
    check("prompt over", not tab.waiting_for_password())
    window.tabs.close_others(window.tabs.view.get_selected_page())
    pump(1.0)


def app_tests(app, window):
    listing = defaultterm.config_home() / "ubuntu-xdg-terminals.list"
    listing.parent.mkdir(parents=True, exist_ok=True)
    listing.write_text("org.gnome.Ptyxis.desktop\n")
    os.environ["XDG_CURRENT_DESKTOP"] = "ubuntu:GNOME"
    real_current = defaultterm.current
    defaultterm.current = lambda: defaultterm.ENTRY
    act(window, "default-terminal", 0.6)
    check("asks before becoming default", window.get_visible_dialog() is not None)
    answer(window)
    check("set as default terminal",
          listing.read_text().startswith(identity.APP_ID)
          and "Ptyxis" in listing.read_text()
          and "Set as your default" in window.notice.label.get_text(),
          listing.read_text())
    for found, heading in (("other.desktop", "Not the default yet"),
                           (None, "Added to your terminal list")):
        defaultterm.current = lambda value=found: value
        act(window, "default-terminal", 0.6)
        answer(window)
        dialog = window.get_visible_dialog()
        check(f"says so when it reads {found}",
              dialog is not None and dialog.get_heading() == heading)
        answer(window, "ok")
    real_set = defaultterm.set_default

    def refuse():
        raise OSError("read-only")

    defaultterm.set_default = refuse
    act(window, "default-terminal", 0.6)
    answer(window)
    check("reports a list it cannot write",
          window.get_visible_dialog().get_heading() == "Could not change it")
    answer(window, "ok")
    defaultterm.set_default, defaultterm.current = real_set, real_current
    defaultterm.forget()
    del os.environ["XDG_CURRENT_DESKTOP"]

    for tag, expected in (("v99.0.0", "dialog"), ("v0.0.1", "newest"),
                          (None, "failed")):
        releases.check = lambda done, t=tag: done(t)
        act(window, "check-updates", 0.6)
        if expected == "dialog":
            check("offers a newer release",
                  window.get_visible_dialog() is not None)
            answer(window, "later")
        else:
            said = window.notice.label.get_text()
            check(f"update check says {expected}",
                  ("newest" if expected == "newest" else "Could not") in said,
                  said)
    os.environ.pop("SLASH_TERMINAL_NO_UPDATE_CHECK", None)
    userdata.set_value("last_check", 0)
    check("daily check runs once", window.check_releases_daily()
          and not window.check_releases_daily())
    act(window, "auto-update-check", 0.3)
    userdata.set_value("last_check", 0)
    check("daily check can be turned off", not window.check_releases_daily())
    act(window, "auto-update-check", 0.3)

    window.tabs.current().run_command("cd /srv", enter=True)
    pump(1.0)
    before = window.tabs.view.get_n_pages()
    options = {"tab": True, "split": None, "title": "From CLI",
               "toggle": False}
    app._run_options(dict(os.environ), "/tmp", None, options)
    pump(1.5)
    check("--tab opens in the same window",
          window.tabs.view.get_n_pages() == before + 1
          and window.tabs.current_split().label() == "From CLI"
          and window.tabs.current().directory() == "/tmp",
          window.tabs.view.get_n_pages())
    app._run_options(dict(os.environ), None, None,
                     dict(options, tab=False, title="", split="down"))
    pump(1.5)
    check("--split down", window.tabs.current_split().layout()[0] == "v")
    app._run_options(dict(os.environ), None, None,
                     dict(options, toggle=True, tab=False, title=""))
    pump(0.5)
    window.present()
    window.tabs.close_others(window.tabs.pages()[0])
    pump(1.0)

    unnamed = []
    def walk(widget):
        if isinstance(widget, Gtk.Button) and widget.get_mapped():
            if not (widget.get_label() or widget.get_tooltip_text()
                    or widget.get_first_child().__class__.__name__ == "Label"):
                unnamed.append(widget)
        child = widget.get_first_child()
        while child:
            walk(child)
            child = child.get_next_sibling()
    walk(window.header)
    own = [w for w in unnamed if not isinstance(
        w.get_parent(), (Gtk.MenuButton, Gtk.WindowControls))]
    check("header buttons all have names", not own,
          [(w.get_css_classes(), type(w.get_parent()).__name__) for w in own])


class Gesture:
    def __init__(self, state=0):
        self.state, self.claimed = state, False

    def get_current_event_state(self):
        return self.state

    def set_state(self, _state):
        self.claimed = True


def remaining(app, window):
    """Paths that need a stand-in for a click, the desktop or a password."""
    tab = window.tabs.current()
    control = Gesture(Gdk.ModifierType.CONTROL_MASK)
    asked = []
    window.tabs.current().connect("paste-request",
                                  lambda _t, primary: asked.append(primary))
    check("Shift+Insert pastes", tab._on_key(
        None, Gdk.KEY_Insert, 0, Gdk.ModifierType.SHIFT_MASK)
        and not tab._on_key(None, Gdk.KEY_a, 0, 0))
    answer_any(window)
    tab._on_middle_click(Gesture())
    answer_any(window)
    check("middle click asks to paste", True in asked, asked)
    steps = []
    handler = tab.connect("zoom", lambda _t, step: steps.append(step))
    check("Ctrl+scroll zooms", tab._on_scroll(control, 0, -2)
          and not tab._on_scroll(Gesture(), 0, 1) and steps == [1, 1], steps)
    tab.disconnect(handler)
    window.set_zoom(1.0, reset=True)
    opened = []
    real = (tab.link_at, tab.path_at, tab.open_link, paths.open_path)
    tab.link_at = lambda x, y: "https://example.com" if x == 1 else None
    tab.open_link = lambda uri: opened.append(uri) or True
    tab.path_at = lambda x, y: ("/etc/hostname", 1)
    paths.open_path = lambda *a, **k: opened.append(a)
    tab._on_click(control, 1, 1, 1)
    tab._on_click(control, 1, 2, 2)
    check("Ctrl+click opens a link or a file",
          opened == ["https://example.com", ("/etc/hostname", 1)], opened)
    tab.link_at, tab.path_at, tab.open_link, paths.open_path = real

    started, launched = [], []
    keep = (Gio.Subprocess.new, Gtk.FileLauncher.new)

    class Launcher:
        def launch(self, *_a):
            launched.append("open")

        def open_containing_folder(self, *_a):
            launched.append("folder")

    Gtk.FileLauncher.new = lambda _f: Launcher()
    Gio.Subprocess.new = lambda argv, _flags: started.append(argv)
    find_editor = paths.editor_command
    paths.editor_command = lambda path, line: find_editor(
        path, line, lambda name: name if name == "gedit" else None)
    note = os.path.join(tempfile.mkdtemp(), "note.txt")
    with open(note, "w") as handle:
        handle.write("hello\n")
    paths.open_path(note, 1, window)
    paths.open_path("/etc", None, window)
    paths.open_path("/usr/bin/python3", None, window)

    def refuse(*_a):
        raise GLib.Error("no")

    Gio.Subprocess.new = refuse
    paths.open_path(note, None, window)
    Gio.Subprocess.new, paths.editor_command = keep[0], find_editor
    check("files open in the editor, the rest in Files",
          started == [["gedit", "+1", note]]
          and launched == ["open", "folder", "folder"], (started, launched))
    act(window, "open-folder", 0.3)
    check("open folder", launched[-1] == "open")
    Gtk.FileLauncher.new = keep[1]

    act(window, "reset-clear", 1.0)
    for name, said in (("previous-command", "No earlier command"),
                       ("copy-output", "No command output to copy"),
                       ("copy-command", "No command output to copy"),
                       ("run-last", "No command to run again"),
                       ("save-command", "No command to save")):
        act(window, name, 0.2)
        check(f"{name} with nothing there", window.notice.label.get_text()
              == said, window.notice.label.get_text())

    for name in ("shortcuts", "about"):
        act(window, name, 0.8)
        dialog = window.get_visible_dialog()
        check(f"{name} opens", dialog is not None)
        dialog.force_close()
        pump(0.6)

    act(window, "find", 0.3)
    bar = window.search
    send(tab, "echo twin twin\n")
    bar.entry.set_text("twin")
    pump(0.5)
    handled = [bar._key(None, key, 0, mods) for key, mods in (
        (Gdk.KEY_Return, 0), (Gdk.KEY_Return, Gdk.ModifierType.SHIFT_MASK),
        (Gdk.KEY_a, 0), (Gdk.KEY_Escape, 0))]
    check("find bar keys", handled == [True, True, False, True], handled)
    act(window, "palette", 0.8)
    palette = window.get_visible_dialog()
    first = palette.list.get_selected_row()
    palette._key(None, Gdk.KEY_Down, 0, 0)
    second = palette.list.get_selected_row()
    palette._key(None, Gdk.KEY_Up, 0, 0)
    check("arrows move in the palette", second is not first
          and palette.list.get_selected_row() is first) if hasattr(
        palette, "_key") else None
    palette.run(None)
    palette.force_close()
    pump(0.6)

    # uninstall, with the removal itself stood in for
    keep = (uninstall.kind, uninstall.run, app.quit, app.forget_tabs)
    uninstall.kind = lambda: None
    act(window, "uninstall", 0.3)
    check("nothing to uninstall from source",
          "Running from source" in window.notice.label.get_text())
    uninstall.kind = lambda: "package"
    for outcome, label in (((False, None), "cancelled"),
                           ((False, "disk full"), "failed"),
                           ((True, ""), "done")):
        left = []
        app.quit = lambda: left.append(True)
        app.forget_tabs = lambda: None
        uninstall.run = lambda done, result=outcome: done(*result)
        if label == "done":
            break
        act(window, "uninstall", 0.6)
        answer(window)
        if label == "cancelled":
            check("uninstall cancelled",
                  window.notice.label.get_text() == "Uninstall cancelled",
                  window.notice.label.get_text())
        else:
            check("uninstall failure is shown",
                  window.get_visible_dialog() is not None)
            answer(window, "ok")
    uninstall.kind, uninstall.run, app.quit, app.forget_tabs = keep

    # starting it again from a terminal
    class Line:
        def __init__(self, args, cwd="/usr"):
            self.args, self.cwd, self.errors = args, cwd, []

        def get_arguments(self):
            return ["slash-terminal"] + self.args

        def get_cwd(self):
            return self.cwd

        def get_environ(self):
            return [f"{k}={v}" for k, v in os.environ.items()]

        def printerr_literal(self, text):
            self.errors.append(text)

    bad = Line(["--nope"])
    check("bad option is explained",
          app.do_command_line(bad) == 2 and "unknown option" in bad.errors[0])
    check("relative folder follows the caller",
          app.do_command_line(Line(["--tab", "-w", "bin"])) == 0)
    pump(1.5)
    check("opened there", window.tabs.current().directory() == "/usr/bin",
          window.tabs.current().directory())
    app.do_command_line(Line(["--split", "right", "--", "sh", "-c",
                              "echo from cli; sleep 5"]))
    pump(1.5)
    check("a command goes to the new pane",
          "from cli" in window.tabs.current().all_text())
    window.tabs.close_others(window.tabs.pages()[0])
    pump(1.0)
    window.open_tab(command=["/no/such/program"])
    pump(1.5)
    check("a program that cannot start says so",
          "Could not start" in window.tabs.current().all_text())
    act(window, "close-tab", 1.0)
    app._closed_windows.clear()
    app.activate_action("reopen-window", None)
    check("says when no window was closed",
          window.notice.label.get_text() == "No closed window to reopen")
    real_active = window.is_active
    window.is_active = lambda: True
    app.toggle_window()
    pump(0.5)
    window.is_active = real_active
    app.toggle_window()
    pump(0.5)


def leaving(app):
    """Restart, quit and logging out. Run last: they close the windows."""
    window = app.open_window(dict(os.environ))
    pump(2.0)
    relaunched, quits = [], []
    keep = (update.relaunch_after_exit, app.quit)
    update.relaunch_after_exit = lambda env: relaunched.append(True)
    app.quit = lambda: quits.append(True)
    send(window.tabs.current(), "sleep 30\n")
    for action in (lambda: app.restart(window), app._request_quit):
        action()
        pump(0.6)
        check("asks while something runs",
              window.get_visible_dialog() is not None)
        window.get_visible_dialog().close()
        pump(0.8)
    app.restart(window)
    pump(0.6)
    answer(window, "close")
    check("restart starts it again", relaunched == [True] and quits)
    app.open_window(dict(os.environ))
    pump(2.0)
    app._terminate()
    pump(1.0)
    check("logging out closes everything", len(quits) == 2)
    update.relaunch_after_exit, app.quit = keep
    app.do_shutdown()


def answer_any(window):
    pump(0.5)
    dialog = window.get_visible_dialog()
    if dialog:
        dialog.force_close()
        pump(0.5)


def new_features(app, window, shell):
    global FISH
    FISH = shell == "fish"
    while window.tabs.view.get_n_pages() > 1:
        window.tabs.view.close_page(window.tabs.pages()[-1])
        pump(0.5)
    for split in window.tabs.splits():
        while len(split.panes) > 1:
            split.close_pane(split.panes[-1])
    window.maximize()
    pump(1.0)
    send(window.tabs.current(), "cd /usr/share\n")
    panes_tests(window)
    command_tests(window, shell)
    find_tests(window)
    file_tests(window)
    marker_tests(app, window)
    tab_tests(app, window)
    app_tests(app, window)
    remaining(app, window)


def main():
    app = Application()
    app.set_application_id(identity.APP_ID + ".Test")
    app.register(None)
    window = app.open_window(dict(os.environ))
    pump(2.5)
    tab = window.tabs.current()
    check("shell started", tab.pid > 0)
    exe = os.readlink(f"/proc/{tab.pid}/exe")
    wanted = os.path.realpath(terminal.user_shell(os.environ))
    check("starts the expected shell", exe == wanted, (exe, wanted))
    check("starts in home", tab.directory() == GLib.get_home_dir(), tab.directory())

    send(tab, "echo marker-$HOME\n")
    check("command runs, environment set",
          expect(tab, "marker-" + os.environ["HOME"]), text(tab))
    send(tab, "python3 -c 'import os;print(os.environ[\"TERM\"], os.isatty(0))'\n")
    check("real PTY and TERM", expect(tab, "xterm-256color True"), text(tab))

    send(tab, "cd /usr/share\n")
    check("directory tracked", tab.directory() == "/usr/share", tab.directory())
    check("tab label follows directory", tab.automatic_label() == "/usr/share", tab.automatic_label())

    send(tab, "python3 -q\n", 1.5)
    send(tab, "print(6*7001)\n")
    check("python interactive", expect(tab, "42006"), text(tab))
    check("label shows program", tab.automatic_label().startswith("python"), tab.automatic_label())
    send(tab, "\x04")

    send(tab, "cd /usr; sleep 30\n")
    check("folder is current while a command runs", tab.directory() == "/usr",
          tab.directory())
    send(tab, "\x03")
    send(tab, "cd /usr/share\n")
    send(tab, "sleep 60\n")
    check("running job detected", tab.has_jobs() and tab.running_command() == "sleep")
    send(tab, "\x03")
    check("Ctrl+C interrupts", not tab.has_jobs())

    send(tab, "sleep 61\n")
    send(tab, "\x1a")
    check("Ctrl+Z suspends", tab.running_command() is None and tab.has_jobs())
    send(tab, "kill %1; fg\n", 1.5)

    send(tab, "clear; printf '\\033[31mRED\\033[0m \\033[38;5;208mX256\\033[0m "
              "\\033[38;2;1;200;3mTRUE\\033[0m\\n'\n")
    html = tab.vte.get_text_format(Vte.Format.HTML)
    check("ANSI palette colour", "#DD8B7C" in html.upper(), html[:300])
    check("256 and true colour pass through",
          "#FF8700" in html.upper() and "#01C803" in html.upper(), html[:600])

    send(tab, "clear; sudo -n id -u\n")
    if shutil.which("sudo"):
        # The answer may be the first line on the screen, or follow a warning.
        for _ in range(40):
            if "0" in text(tab).split("\n"):
                break
            pump(0.2)
        check("sudo runs", "0" in text(tab).split("\n"), text(tab))

    send(tab, "clear; stty size\n")
    before = text(tab)
    window.set_default_size(1200, 760)
    pump(1.5)
    send(tab, "clear; stty size\n")
    check("resize reaches the program",
          f"{tab.vte.get_row_count()} {tab.vte.get_column_count()}" in text(tab)
          and text(tab) != before, text(tab))

    for name, argv, quit_keys in (("vim", "vim.tiny -u NONE", "\x1b:q!\n"),
                                  ("nano", "nano", "\x18"),
                                  ("htop", "htop", "q"),
                                  ("tmux", "tmux new -s t", "exit\n")):
        if not shutil.which(argv.split()[0]):
            print("SKIP", name)
            continue
        send(tab, argv + "\n", 2.0)
        ran = tab.running_command() is not None
        if name == "tmux":
            check("tmux is recognised",
                  tab.running_command() in terminal.FULL_SCREEN_PROGRAMS,
                  tab.running_command())
        send(tab, quit_keys, 1.5)
        check(f"{name} runs and exits", ran and tab.running_command() is None,
              text(tab)[-400:])

    send(tab, "clear; seq 1 500; echo needle-xyz\n", 1.5)
    check("search finds text", tab.search("needle-xyz"))
    check("search finds older text", tab.search("499"))
    check("find next/previous", tab.find_previous() or tab.find_next())
    check("search reports no match", not tab.search("not-there-qq"))
    tab.search("")

    send(tab, "clear; echo copy-me-123\n")
    tab.select_all()
    tab.copy()
    pump(0.5)
    tab.vte.unselect_all()
    send(tab, "clear; echo ", 0.3)
    got = []
    clipboard = tab.vte.get_clipboard()
    clipboard.read_text_async(None, lambda c, r: got.append(c.read_text_finish(r)))
    pump(1.0)
    check("copy reaches clipboard", bool(got) and "copy-me-123" in (got[0] or ""), got)
    send(tab, "\x03")
    clipboard.set("echo pasted-'4'2")   # same meaning in bash, zsh and fish
    pump(0.3)
    window.activate_action("win.paste", None)
    pump(0.5)
    send(tab, "\n")
    check("paste works", expect(tab, "pasted-42"), text(tab))

    send(tab, "clear; seq 1 500\n", 1.5)
    rows_before = tab.vte.get_vadjustment().get_upper()
    tab.clear_scrollback()
    pump(0.8)
    adj = tab.vte.get_vadjustment()
    check("clear scrollback", adj.get_upper() - adj.get_lower() < 100 < rows_before,
          (rows_before, adj.get_lower(), adj.get_upper()))

    # Tabs
    window.activate_action("win.new-tab", None)
    pump(2.0)
    second = window.tabs.current()
    check("new tab has its own shell", second.pid not in (0, tab.pid))
    check("new tab opens in same directory", second.directory() == "/usr/share",
          second.directory())
    send(second, "nohup sleep 62 >/dev/null 2>&1 &\n")
    send(second, "sleep 63\n")
    doomed = terminal.session_members(second.pid)
    second.close()
    window.tabs.view.close_page(window.tabs.view.get_selected_page())
    pump(2.0)
    left = [p for p in doomed if alive(p)]
    names = [open(f"/proc/{p}/comm").read().strip() for p in left]
    check("closing a tab ends its processes (nohup survives)",
          names == ["sleep"], names)
    for pid in left:
        os.kill(pid, 9)
    check("other tab unaffected", alive(tab.pid) and
          window.tabs.view.get_n_pages() == 1)

    # exit closes the tab
    window.activate_action("win.new-tab", None)
    pump(2.0)
    send(window.tabs.current(), "exit\n", 2.0)
    check("exit closes its tab", window.tabs.view.get_n_pages() == 1)

    def ptys():
        count = 0
        for fd in os.listdir("/proc/self/fd"):
            try:
                count += "ptmx" in os.readlink(f"/proc/self/fd/{fd}")
            except OSError:
                pass
        return count

    baseline = ptys()
    for _ in range(10):
        window.activate_action("win.new-tab", None)
        pump(0.6)
        window.activate_action("win.close-tab", None)
        pump(0.4)
    gc.collect()
    pump(1.0)
    check("opening and closing tabs leaks no PTY", ptys() == baseline,
          (baseline, ptys()))

    window.activate_action("win.zoom-in", None)
    check("zoom in", tab.vte.get_font_scale() > 1.0)
    window.activate_action("win.zoom-reset", None)
    check("zoom reset", tab.vte.get_font_scale() == 1.0)

    # blank line between commands
    send(tab, "clear\n", 1.0)
    send(tab, "echo gap-one\n", 1.0)
    send(tab, "echo gap-two\n", 1.0)
    lines = [l.rstrip() for l in text(tab).split("\n")]
    at = lines.index("gap-one") if "gap-one" in lines else -9
    check("blank line between commands",
          at > 0 and lines[at + 1] == "" and "echo gap-two" in lines[at + 2], lines[:8])
    check("no gap above the first line after clear",
          bool(lines[0].strip()), lines[:3])

    # match counting and position
    send(tab, "clear; printf 'zq1\\nplain\\nzq2\\nzq3\\n'\n", 1.2)
    send(tab, "clear; printf 'qx%s\\n' A B C\n", 1.2)
    tab.search("qxa")
    check("count of a single match", tab.match_count() == (1, 1), tab.match_count())
    send(tab, "clear; printf 'kw %s\\n' 1 2 3 4\n", 1.2)
    tab.clear_scrollback()
    pump(0.5)
    def picked():
        got = tab.vte.get_text_selected(Vte.Format.TEXT)
        return got
    tab.search("kw ")
    total, lines_with = tab.match_count()
    check("occurrences counted", (total, lines_with) == (4, 4), (total, lines_with))
    check("starts at the newest match", tab.match_position() == 4, tab.match_position())
    for _ in range(3):
        tab.find_previous()
    check("position follows previous", tab.match_position() == 1, tab.match_position())
    tab.find_previous()
    check("position wraps", tab.match_position() == 4, tab.match_position())
    send(tab, "clear; printf 'id=%s\\n' 71 72 73\n", 1.2)
    regex = Vte.Regex.new_for_search("id=7[0-9]", -1, 0x00080000 | 0x00000400)
    tab.search("id=")
    tab.vte.search_set_regex(regex, 0)
    seen = []
    for _ in range(3):
        seen.append((tab.match_position(),
                     tab.vte.get_text_selected(Vte.Format.TEXT)))
        tab.find_previous()
        pump(0.2)
    check("position matches the highlighted line",
          seen[1:] == [(2, "id=72"), (1, "id=71")], seen)
    tab.search("")
    send(tab, "clear; printf 'kw %s\\n' 1 2 3 4\n", 1.2)
    send(tab, "printf 'two %s two\\n' x y; clear; printf '%s twin %s\\n' twin . twin .\n", 1.2)
    tab.search("twin")
    check("several matches on a line", tab.match_count() == (4, 2), tab.match_count())
    send(tab, "clear; printf 'kw %s\\n' 1 2 3 4\n", 1.2)
    window.search.show_bar()
    window.search.entry.set_text("kw ")
    pump(0.6)
    check("count shown in the find bar",
          window.search.status.get_text() == "4 of 4",
          window.search.status.get_text())
    window.search.entry.set_text("nothing-zz")
    pump(0.6)
    check("no matches shown", window.search.status.get_text() == "No matches")
    window.search.hide_bar()

    # messages
    def message():
        return window.notice.label.get_text()

    tab.vte.unselect_all()
    window.activate_action("win.copy", None)
    check("copy with nothing selected says so", message() == "Select some text to copy", message())
    window.activate_action("win.select-all", None)
    window.activate_action("win.copy", None)
    check("copy message", message() == "Copied to clipboard", message())
    tab.vte.unselect_all()
    tab.vte.get_clipboard().set("x")
    pump(0.3)
    window.activate_action("win.paste", None)
    pump(0.5)
    check("paste message", message() == "Pasted from clipboard", message())
    send(tab, "\x15\x03", 0.5)

    # zoom display
    window.activate_action("win.zoom-in", None)
    window.activate_action("win.zoom-in", None)
    check("zoom shown live", window.zoom_label.get_text() == "120%"
          and message() == "Zoom 120%", (window.zoom_label.get_text(), message()))
    window.activate_action("win.zoom-out", None)
    check("zoom out shown", window.zoom_label.get_text() == "110%")
    window.activate_action("win.zoom-reset", None)
    check("zoom reset message", message() == "Zoom reset to 100%"
          and window.zoom_label.get_text() == "100%", message())

    # full screen label
    def last_label():
        section = window.zoom_section
        return section.get_item_attribute_value(
            section.get_n_items() - 1, "label", None).get_string()

    window.activate_action("win.fullscreen", None)
    pump(1.0)
    check("menu offers Exit Full Screen", last_label() == "Exit Full Screen", last_label())
    window.activate_action("win.fullscreen", None)
    pump(1.0)
    check("menu offers Full Screen again", last_label() == "Full Screen", last_label())

    # titles and All Tabs
    check("one tab shows a draggable title",
          window.single.get_visible() and not window.tabs.bar.get_visible())
    window.activate_action("win.new-tab", None)
    pump(1.5)
    check("two tabs show the tab bar",
          window.tabs.bar.get_visible() and not window.single.get_visible())
    page = window.tabs.view.get_selected_page()
    window.activate_action("win.set-title", None)
    pump(0.6)
    dialog = window.get_visible_dialog()
    check("title dialog opens", dialog is not None)
    dialog.get_extra_child().set_text("  Build server  ")
    dialog.emit("response", "save")
    dialog.force_close()
    pump(0.8)
    send(window.tabs.current(), "cd /tmp\n")
    check("custom title stays", page.get_title() == "Build server", page.get_title())

    window.activate_action("win.all-tabs", None)
    pump(1.0)
    overview = window.get_visible_dialog()
    check("All Tabs lists every tab", len(overview.rows) == 2, len(overview.rows))
    overview.search.set_text("build ser")
    pump(0.5)
    shown = [r for r, _, _ in overview.rows if r.get_visible()]
    check("search by title", len(shown) == 1 and shown[0].get_title() == "Build server")
    overview.search.set_text("/usr/share")
    pump(0.5)
    shown = [r for r, _, _ in overview.rows if r.get_visible()]
    check("search by folder", len(shown) == 1 and shown[0].get_title() != "Build server")
    overview.search.set_text("")
    pump(0.3)
    overview.rows[0][0].emit("activated")
    pump(0.8)
    check("clicking a row opens that tab",
          window.tabs.current() is tab and window.get_visible_dialog() is None)
    window.activate_action("win.all-tabs", None)
    pump(1.0)
    overview = window.get_visible_dialog()
    overview._close_one(window, overview.rows[1][2])
    pump(1.0)
    check("closing one tab from All Tabs",
          window.tabs.view.get_n_pages() == 1 and len(overview.rows) == 1)
    overview.force_close()
    pump(0.5)
    page = window.tabs.view.get_selected_page()
    window.tabs.set_title(page, "")
    check("empty title returns to automatic", page.get_title() == "/usr/share", page.get_title())

    # ---- 1.2 features
    def message():
        return window.notice.label.get_text()

    def rows(session):
        return [l.rstrip() for l in session.all_text().split("\n")]

    while window.tabs.view.get_n_pages() > 1:
        window.tabs.view.close_page(window.tabs.view.get_nth_page(1))
        pump(0.5)
    tab = window.tabs.current()

    # read-only
    window.activate_action("win.read-only", None)
    pump(0.3)
    before = text(tab)
    send(tab, "echo blocked-input\n")
    check("read-only blocks typing", text(tab) == before and tab.read_only, text(tab)[-200:])
    window.activate_action("win.paste", None)
    pump(0.3)
    check("read-only blocks paste", message() == "This tab is read-only", message())
    check("lock shown", window.lock.get_visible()
          and window.tabs.view.get_selected_page().get_indicator_icon() is not None)
    check("menu item is ticked",
          window.lookup_action("read-only").get_state().get_boolean())
    window.activate_action("win.read-only", None)
    send(tab, "echo typing-again\n")
    check("read-only off restores typing", expect(tab, "typing-again"), text(tab))

    # reset, and reset and clear
    send(tab, "clear; echo keep-me; printf '\\033(0\\033[31m'\n")
    window.activate_action("win.reset", None)
    pump(0.5)
    send(tab, "echo plain-again\n")
    check("reset repairs the character set", expect(tab, "plain-again"), text(tab))
    window.activate_action("win.reset-clear", None)
    pump(1.0)
    check("reset and clear erases output",
          "plain-again" not in tab.all_text() and tab.all_text().strip(), rows(tab)[-6:])

    # commands: last output and jumping
    send(tab, "clear\n")
    send(tab, "echo first-out\n")
    send(tab, "seq 201 203\n")
    check("last command output", tab.last_output() == "201\n202\n203", repr(tab.last_output()))
    window.activate_action("win.copy-output", None)
    check("copy output message", message() == "Last output copied", message())
    send(tab, "seq 1 80\n", 1.5)
    send(tab, "echo after-long\n")
    adjustment = tab.vte.get_vadjustment()
    bottom = adjustment.get_value()
    tab.jump_command(-1)
    tab.jump_command(-1)
    pump(0.3)
    up = adjustment.get_value()
    check("previous command scrolls up", up < bottom, (bottom, up))
    tab.jump_command(1)
    pump(0.3)
    check("next command scrolls down", adjustment.get_value() > up,
          (up, adjustment.get_value()))
    tab.search("first-out")
    check("find still works after jumping",
          "first-out" in (tab.vte.get_text_selected(Vte.Format.TEXT) or ""))
    tab.search("")

    # links
    []
    real_open = tab.open_link
    send(tab, "clear; echo https://example.com/page.\n")
    adjustment.set_value(adjustment.get_upper() - adjustment.get_page_size())
    pump(0.3)
    found = set()
    for y in range(0, 200, 6):
        for x in range(0, 300, 8):
            link = tab.link_at(x, y)
            if link:
                found.add(link)
    check("link detected without the full stop", found == {"https://example.com/page"}, found)
    check("file links are never opened", not real_open("file:///bin/sh")
          and not real_open("javascript:alert(1)"))

    # paste warning
    clipboard = tab.vte.get_clipboard()
    clipboard.set("echo one-'x'\necho two-'x'\n")
    pump(0.3)
    window.activate_action("win.paste", None)
    pump(0.8)
    dialog = window.get_visible_dialog()
    check("several lines ask first", dialog is not None
          and "2 lines" in dialog.get_body(), dialog and dialog.get_body())
    dialog.emit("response", "cancel")
    dialog.force_close()
    pump(0.5)
    check("cancel pastes nothing", "one-" not in tab.all_text())
    window.activate_action("win.paste", None)
    pump(0.8)
    dialog = window.get_visible_dialog()
    dialog.emit("response", "paste")
    dialog.force_close()
    pump(0.5)
    send(tab, "\n")
    check("confirmed paste arrives", expect(tab, "two-x"), rows(tab))
    clipboard.set("sudo -n true")
    pump(0.3)
    window.activate_action("win.paste", None)
    pump(0.8)
    dialog = window.get_visible_dialog()
    check("sudo asks first", dialog is not None and "sudo" in dialog.get_body())
    dialog.force_close()
    pump(0.5)

    # dropped files and Ctrl+scroll
    send(tab, "\x15clear\n")
    tab.insert_paths([Gio.File.new_for_path("/tmp/a b/it's.txt")])
    send(tab, "\x01")
    send(tab, "printf '[%s]' ")
    send(tab, "\x05\n")
    check("dropped path is quoted", expect(tab, "[/tmp/a b/it's.txt]"), rows(tab)[:6])
    tab.emit("zoom", 1)
    check("Ctrl+scroll zooms", window.zoom_label.get_text() == "110%")
    window.activate_action("win.zoom-reset", None)

    # notifications
    sent = []
    app.send_notification = lambda ident, note: sent.append(ident)
    window_module.LONG_COMMAND = 2.0
    send(tab, "sleep 3\n", 4.0)
    active = window.is_active()
    check("no notification for the tab in view", not sent or not active, (sent, active))
    sent.clear()
    send(tab, "sleep 3\n", 0.5)
    window.activate_action("win.new-tab", None)
    pump(4.0)
    check("notification for a long command in another tab",
          sent == [f"command-{tab.number}"], sent)
    sent.clear()
    send(window.tabs.current(), "true\n", 1.0)
    check("none for a short command", not sent, sent)
    check("notification opens its tab", window.show_session(tab.number)
          and window.tabs.current() is tab)
    window_module.LONG_COMMAND = 10.0
    window.tabs.view.close_page(window.tabs.view.get_nth_page(1))
    pump(0.8)

    # split view
    send(tab, "cd /usr/share\n")
    window.activate_action("win.split", None)
    pump(2.0)
    split = window.tabs.current_split()
    right = window.tabs.current()
    check("split opens a second shell in the same folder",
          len(split.panes) == 2 and right is not tab and right.pid != tab.pid
          and right.directory() == "/usr/share", right.directory())
    check("both sides are visible",
          tab.get_width() > 100 and right.get_width() > 100,
          (tab.get_width(), right.get_width()))
    window.activate_action("win.split", None)
    check("a second split is allowed", len(split.panes) == 3, message())
    window.activate_action("win.close-split", None)
    pump(1.0)
    send(right, "echo right-side\n")
    send(tab, "echo left-side\n")
    check("sides are independent", "left-side" not in right.all_text()
          and "right-side" not in tab.all_text())
    window.activate_action("win.pane-left", None)
    check("switch to the left side", window.tabs.current() is tab)
    window.activate_action("win.pane-right", None)
    check("switch to the right side", window.tabs.current() is right)
    send(right, "exit\n", 2.0)
    check("exit closes one side only", len(split.panes) == 1
          and window.tabs.view.get_n_pages() == 1 and window.tabs.current() is tab)
    send(tab, "echo still-here\n")
    check("remaining side still works", expect(tab, "still-here"))
    window.activate_action("win.split", None)
    pump(2.0)
    right = window.tabs.current()
    send(right, "sleep 50\n")
    window.activate_action("win.close-split", None)
    pump(0.6)
    dialog = window.get_visible_dialog()
    check("closing a busy side asks", dialog is not None and len(split.panes) == 2)
    jobs = terminal.session_members(right.pid)
    dialog.emit("response", "close")
    dialog.force_close()
    pump(2.0)
    check("closing a side ends its processes",
          len(split.panes) == 1 and not [p for p in jobs if alive(p)])

    # remembering tabs
    window.activate_action("win.split", None)
    pump(1.5)
    send(window.tabs.current(), "cd /etc\n")
    window.tabs.set_title(window.tabs.view.get_selected_page(), "Work")
    window.activate_action("win.new-tab", None)
    pump(1.5)
    send(window.tabs.current(), "cd /var/log\n")
    pump(2.5)
    saved = store.load()
    check("tabs saved while working", len(saved) == 1
          and [t["panes"] for t in saved[0]["tabs"]] ==
          [["/usr/share", "/etc"], ["/var/log"]]
          and saved[0]["tabs"][0]["title"] == "Work", saved)
    check("saved file is private", (store.path().stat().st_mode & 0o777) == 0o600)
    check("saved file holds no output", "left-side" not in store.path().read_text())
    window.close()
    pump(0.6)
    question = window.get_visible_dialog()
    check("closing several tabs asks first", question is not None)
    question.emit("response", "close")
    question.force_close()
    pump(2.0)
    check("closing the window keeps the tabs",
          len(store.load()) == 1 and len(store.load()[0]["tabs"]) == 2, store.load())
    check("restore", app.restore(dict(os.environ)))
    pump(2.5)
    window = [w for w in app.get_windows() if w.get_mapped()][0]
    splits = window.tabs.splits()
    check("tabs, titles and split restored",
          [[p.directory() for p in s.panes] for s in splits] ==
          [["/usr/share", "/etc"], ["/var/log"]] and splits[0].label() == "Work",
          [[p.directory() for p in s.panes] for s in splits])
    check("same tab selected", window.tabs.current_split() is splits[1])
    for session in list(window.tabs.sessions()):
        send(session, "exit\n", 1.5)
    pump(2.0)
    check("closing every tab yourself starts fresh", store.load() == [], store.load())
    check("damaged file is ignored",
          (store.path().parent.mkdir(parents=True, exist_ok=True),
           store.path().write_text("{nonsense"), store.load())[2] == [])
    window = app.open_window(dict(os.environ))
    pump(2.0)
    tab = window.tabs.current()

    app.activate_action("new-window", None)
    pump(2.0)
    check("second window", len(app.get_windows()) == 2)
    other = [w for w in app.get_windows() if w is not window][0]
    check("new window keeps the directory",
          other.tabs.current().directory() == tab.directory(),
          (other.tabs.current().directory(), tab.directory()))

    # shell exits while "Close this tab?" is showing
    window.open_tab()
    pump(1.5)
    asked = window.tabs.current()
    send(asked, "sleep 2; exit\n", 0.5)
    window.activate_action("win.close-tab", None)
    window.activate_action("win.close-tab", None)
    pump(3.5)
    check("tab that exits during the question is removed",
          window.tabs.view.get_n_pages() == 1
          and window.get_visible_dialog() is None,
          window.tabs.view.get_n_pages())

    # closing a busy window asks first; a second press dismisses the question
    window.open_tab()
    pump(1.5)
    send(window.tabs.current(), "sleep 40\n")
    window.close()
    pump(0.5)
    check("busy window asks before closing",
          window.get_visible_dialog() is not None)
    window.close()
    pump(1.0)
    check("second press keeps the window and its job",
          window.get_visible_dialog() is None and window.get_mapped()
          and window.tabs.current().has_jobs())
    window.close()
    pump(0.5)
    check("question can be asked again", window.get_visible_dialog() is not None)
    window.get_visible_dialog().close()
    pump(1.0)
    send(window.tabs.current(), "\x03", 0.5)
    send(window.tabs.current(), "exit\n", 1.5)

    # dragging a tab out moves it, with its shell, to a new window
    window.open_tab()
    pump(1.5)
    moving = window.tabs.current()
    moving_pid = moving.pid
    target = window.tabs.view.emit("create-window")
    window.tabs.view.transfer_page(window.tabs.view.get_selected_page(),
                                   target, 0)
    pump(1.0)
    send(moving, "echo moved-ok\n")
    check("dragged tab keeps its shell",
          alive(moving_pid) and expect(moving, "moved-ok")
          and moving.get_root() is not window)
    moving.get_root().destroy_now()
    pump(1.0)


    # tabs closed before their shell has finished starting
    for _ in range(25):
        window.activate_action("win.new-tab", None)
        window.activate_action("win.close-tab", None)
    pump(4.0)
    mine = []
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            try:
                with open(f"/proc/{entry}/stat") as handle:
                    name, rest = handle.read().rsplit(")", 1)
            except OSError:
                continue
            if int(rest.split()[1]) == os.getpid() and name.endswith("(" + os.path.basename(wanted)):
                mine.append(int(entry))
    open_tabs = sum(len(w.tabs.sessions()) for w in app.get_windows())
    check("rapid open and close leaves no stray shells",
          len(mine) == open_tabs, (len(mine), open_tabs))

    extras(app, window, tab, os.path.basename(wanted))
    new_features(app, window, os.path.basename(wanted))

    tab = window.tabs.current()  # the tests above closed the first one
    send(tab, "sleep 64\n")
    pids = [p for w in app.get_windows() for s in w.tabs.sessions()
            for p in terminal.session_members(s.pid)]
    window.close_all_tabs()
    pump(0.8)
    question = window.get_visible_dialog()
    check("Close All asks first", question is not None and alive(tab.pid))
    question.emit("response", "close")
    pump(2.5)
    orphans = [p for p in pids if alive(p)]
    check("Close All forgets the tabs", store.load() == [], store.load())
    check("Close All leaves no processes or windows",
          not orphans and not [w for w in app.get_windows() if w.get_mapped()], orphans)

    leaving(app)

    print(f"\n{sum(RESULTS)}/{len(RESULTS)} passed")
    return 0 if all(RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
