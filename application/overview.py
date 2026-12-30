"""The "All Tabs" dialog: every open tab, searchable, with its details."""

from gi.repository import Adw, GLib, Gtk


def describe(session):
    command = session.running_command()
    if command:
        state = f"Running {command}"
    elif session.has_jobs():
        state = "Background job running"
    else:
        state = "Ready"
    return session.directory(), state


class TabOverview(Adw.Dialog):
    def __init__(self, window):
        super().__init__(title="All Tabs", content_width=520,
                         content_height=460)
        self.window = window
        self.rows = []  # (row, owner window, page)

        self.search = Gtk.SearchEntry(
            placeholder_text="Search tabs by title, folder or program")
        self.search.set_search_delay(50)
        self.search.connect("search-changed", lambda *_: self._filter())
        self.search.connect("activate", lambda *_: self._open_first())
        self.search.connect("stop-search", lambda *_: self.close())

        self.list = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE,
                                valign=Gtk.Align.START)
        self.list.add_css_class("boxed-list")
        self.empty = Gtk.Label(label="No matching tabs", visible=False,
                               margin_top=24)
        self.empty.add_css_class("dim")

        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10,
                       margin_top=6, margin_bottom=12,
                       margin_start=16, margin_end=16)
        body.append(self.list)
        body.append(self.empty)
        scroller = Gtk.ScrolledWindow(
            hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True, child=body)

        self.count = Gtk.Label(xalign=0, hexpand=True)
        self.count.add_css_class("dim")
        new_tab = Gtk.Button(label="New Tab")
        new_tab.connect("clicked", lambda _b: self._new_tab())
        close_all = Gtk.Button(label="Close All")
        close_all.add_css_class("destructive-action")
        close_all.connect("clicked", lambda _b: self.window.close_all_tabs())
        footer = Gtk.Box(spacing=8)
        footer.add_css_class("overview-footer")
        for child in (self.count, new_tab, close_all):
            footer.append(child)

        search_box = Gtk.Box(margin_start=16, margin_end=16, margin_bottom=6)
        self.search.set_hexpand(True)
        search_box.append(self.search)

        view = Adw.ToolbarView()
        view.add_top_bar(Adw.HeaderBar())
        view.add_top_bar(search_box)
        view.set_content(scroller)
        view.add_bottom_bar(footer)
        self.set_child(view)

        self._source = GLib.timeout_add(700, self._tick)
        self.connect("closed", lambda _d: self._stop())
        self.refresh()
        self.set_focus(self.search)

    def _stop(self):
        if self._source:
            GLib.source_remove(self._source)
            self._source = 0

    def _tick(self):
        self.refresh()
        return GLib.SOURCE_CONTINUE

    def _pages(self):
        windows = self.window.all_windows()
        for number, owner in enumerate(windows, 1):
            view = owner.tabs.view
            for index in range(view.get_n_pages()):
                label = f"Window {number}" if len(windows) > 1 else ""
                yield owner, view.get_nth_page(index), label

    def refresh(self):
        """Rebuild only when tabs come or go, so focus is not lost."""
        found = list(self._pages())
        if [(o, p) for o, p, _ in found] != [(o, p) for _, o, p in self.rows]:
            self.list.remove_all()
            self.rows = [(self._row(owner, page), owner, page)
                         for owner, page, _ in found]
            for row, _, _ in self.rows:
                self.list.append(row)
        for (row, owner, page), (_, _, window_name) in zip(self.rows, found):
            split = page.get_child()
            directory, state = describe(split.focused)
            title = split.label()
            row.set_title(title)
            sides = "Split view" if len(split.panes) > 1 else ""
            if split.status:
                state = ("Command finished" if split.status == "ok"
                         else "Command failed")
            details = "   ".join(filter(None, (state, sides, window_name)))
            row.set_subtitle(f"{directory}\n{details}")
            current = (owner is self.window
                       and page is owner.tabs.view.get_selected_page())
            row.badge.set_visible(current)
            row.haystack = f"{title}\n{directory}\n{state}".casefold()
        total = len(self.rows)
        self.count.set_text("1 open tab" if total == 1 else f"{total} open tabs")
        self.list.set_visible(total > 0)
        self._filter()

    def _row(self, owner, page):
        row = Adw.ActionRow(activatable=True, use_markup=False,
                            subtitle_lines=2, title_lines=1)
        row.badge = Gtk.Label(label="Current", valign=Gtk.Align.CENTER)
        row.badge.add_css_class("keycap")
        close = Gtk.Button(icon_name="window-close-symbolic",
                           tooltip_text="Close this tab",
                           valign=Gtk.Align.CENTER)
        close.add_css_class("row-close")
        close.connect("clicked", lambda _b: self._close_one(owner, page))
        row.add_suffix(row.badge)
        row.add_suffix(close)
        row.connect("activated", lambda _r: self._open(owner, page))
        return row

    def _filter(self):
        wanted = self.search.get_text().casefold().strip()
        shown = 0
        for row, _, _ in self.rows:
            match = wanted in getattr(row, "haystack", "")
            row.set_visible(match)
            shown += match
        self.empty.set_visible(bool(self.rows) and not shown)
        self.list.set_visible(shown > 0)

    def _open_first(self):
        for row, owner, page in self.rows:
            if row.get_visible():
                self._open(owner, page)
                return

    def _open(self, owner, page):
        self.force_close()
        self._stop()
        owner.tabs.view.set_selected_page(page)
        owner.present()
        page.get_child().focused.vte.grab_focus()

    def _close_one(self, owner, page):
        busy = page.get_child().has_jobs()
        only = owner.tabs.view.get_n_pages() == 1
        if owner is not self.window and busy:
            self.force_close()  # the question appears in the other window
            owner.present()
        elif owner is self.window and only:
            self.force_close()  # its window goes with it
        owner.tabs.view.close_page(page)
        self.refresh()

    def _new_tab(self):
        self.force_close()
        self.window.open_tab()
