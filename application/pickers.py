"""Dialogs that list or show text: search every tab, and select by keyboard."""

from gi.repository import Adw, Gtk

LIMIT = 200


def find_in_tabs(windows, needle):
    """[(window, page, pane, label, line)] for lines containing the text."""
    needle = needle.casefold()
    found = []
    if not needle:
        return found
    for window in windows:
        for page in window.tabs.pages():
            split = page.get_child()
            for pane in split.panes:
                for line in reversed(pane.all_text().split("\n")):
                    if needle in line.casefold():
                        found.append((window, page, pane, split.label(),
                                      line.strip()))
                        if len(found) >= LIMIT:
                            return found
    return found


def _dialog(title, body, top=None, width=620, height=480):
    view = Adw.ToolbarView()
    view.add_top_bar(Adw.HeaderBar())
    if top:
        view.add_top_bar(top)
    view.set_content(body)
    return Adw.Dialog(title=title, child=view, content_width=width,
                      content_height=height)


class FindAll:
    def __init__(self, window):
        self.window = window
        self.results = []
        self.entry = Gtk.SearchEntry(placeholder_text="Find in every tab",
                                     margin_start=16, margin_end=16,
                                     margin_bottom=8, search_delay=150)
        self.list = Gtk.ListBox(selection_mode=Gtk.SelectionMode.BROWSE,
                                valign=Gtk.Align.START, margin_start=16,
                                margin_end=16, margin_bottom=12)
        self.list.add_css_class("boxed-list")
        scroller = Gtk.ScrolledWindow(
            hscrollbar_policy=Gtk.PolicyType.NEVER, child=self.list,
            vexpand=True)
        self.dialog = _dialog("Find in All Tabs", scroller, self.entry)
        self.dialog.set_focus(self.entry)
        self.entry.connect("search-changed", lambda _e: self.search())
        self.entry.connect("activate", lambda _e: self.open(0))
        self.entry.connect("stop-search", lambda _e: self.dialog.close())
        self.list.connect("row-activated",
                          lambda _l, row: self.open(row.get_index()))

    def present(self):
        self.dialog.present(self.window)

    def search(self):
        self.list.remove_all()
        self.results = find_in_tabs(self.window.all_windows(),
                                    self.entry.get_text())
        for _window, _page, _pane, label, line in self.results:
            row = Adw.ActionRow(use_markup=False, title_lines=1,
                                subtitle_lines=1, activatable=True,
                                title=line, subtitle=label)
            self.list.append(row)

    def open(self, index):
        if not 0 <= index < len(self.results):
            return
        window, page, pane, _label, _line = self.results[index]
        needle = self.entry.get_text()
        self.dialog.force_close()
        window.tabs.view.set_selected_page(page)
        window.present()
        page.get_child().focus_pane(pane)
        window.search.entry.set_text(needle)
        window.search.show_bar()


def select_text(window, text):
    """The scrollback as ordinary text, so it can be selected with the keyboard."""
    view = Gtk.TextView(editable=False, cursor_visible=True, monospace=True,
                        left_margin=16, right_margin=16, top_margin=8,
                        bottom_margin=8)
    view.add_css_class("select-text")
    view.update_property([Gtk.AccessibleProperty.LABEL], ["Terminal output"])
    buffer = view.get_buffer()
    buffer.set_text(text.rstrip("\n"))
    buffer.place_cursor(buffer.get_end_iter())
    scroller = Gtk.ScrolledWindow(child=view, vexpand=True)
    hint = Gtk.Label(label="Arrows move, Shift selects, Ctrl+C copies, "
                           "Esc closes", xalign=0, margin_start=16,
                     margin_bottom=6)
    hint.add_css_class("dim")
    dialog = _dialog("Select Text", scroller, hint, 720, 520)
    dialog.set_focus(view)
    dialog.present(window)
    view.scroll_to_mark(buffer.get_insert(), 0.0, False, 0, 0)
    return dialog, view
