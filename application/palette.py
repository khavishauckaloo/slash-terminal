"""The command palette: type to find any action and run it."""

from gi.repository import Adw, Gdk, GLib, Gtk, Pango

from .commands import GROUPS


class Palette(Adw.Dialog):
    def __init__(self, window, entries=None, title="Command Palette",
                 placeholder="Type a command"):
        """`entries` are (group, title, function) and replace the actions."""
        super().__init__(title=title, content_width=520,
                         content_height=440)
        self.window = window
        self.chosen = None
        self.search = Gtk.SearchEntry(placeholder_text=placeholder,
                                      hexpand=True)
        self.search.set_search_delay(0)
        self.list = Gtk.ListBox(selection_mode=Gtk.SelectionMode.BROWSE,
                                valign=Gtk.Align.START, margin_top=4,
                                margin_bottom=12, margin_start=16,
                                margin_end=16)
        self.list.add_css_class("boxed-list")
        self.rows = []
        if entries is None:
            for group, items in GROUPS:
                for name, action, keys in items:
                    if (action and action != "win.palette"
                            and window.can_run(action)):
                        self.rows.append(self._row(group, name, action, keys))
            entries = window.palette_extras()
        for group, name, function in entries:
            self.rows.append(self._row(group, name, function, ""))
        self.list.set_filter_func(
            lambda row: all(w in row.haystack for w in self._words()))
        self.list.connect("row-activated", lambda _l, row: self.run(row))
        self.search.connect("search-changed", lambda *_: self._filter())
        self.search.connect("activate", lambda *_: self.run(
            self.list.get_selected_row()))
        self.search.connect("stop-search", lambda *_: self.close())
        keys = Gtk.EventControllerKey(
            propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self._key)
        self.search.add_controller(keys)

        box = Gtk.Box(margin_start=16, margin_end=16, margin_bottom=8)
        box.append(self.search)
        view = Adw.ToolbarView()
        view.add_top_bar(Adw.HeaderBar())
        view.add_top_bar(box)
        self.scroller = Gtk.ScrolledWindow(
            hscrollbar_policy=Gtk.PolicyType.NEVER, child=self.list,
            vexpand=True)
        view.set_content(self.scroller)
        self.set_child(view)
        self.set_focus(self.search)
        self.connect("closed", self._closed)
        self._filter()

    def _row(self, group, title, action, keys):
        row = Gtk.ListBoxRow()
        box = Gtk.Box(spacing=10)
        box.add_css_class("palette-row")
        box.append(Gtk.Label(label=title, xalign=0, hexpand=True,
                             ellipsize=Pango.EllipsizeMode.END,
                             max_width_chars=50))
        if keys:
            cap = Gtk.Label(label=keys)
            cap.add_css_class("dim")
            box.append(cap)
        row.set_child(box)
        row.action = action
        row.haystack = f"{title} {group}".casefold()
        self.list.append(row)
        return row

    def _words(self):
        return self.search.get_text().casefold().split()

    def visible_rows(self):
        return [r for r in self.rows
                if all(w in r.haystack for w in self._words())]

    def _filter(self):
        self.list.invalidate_filter()
        shown = self.visible_rows()
        self.list.select_row(shown[0] if shown else None)

    def _key(self, _controller, keyval, _code, _state):
        step = {Gdk.KEY_Down: 1, Gdk.KEY_Up: -1}.get(keyval)
        shown = self.visible_rows()
        if not step or not shown:
            return False
        current = self.list.get_selected_row()
        index = shown.index(current) if current in shown else 0
        row = shown[(index + step) % len(shown)]
        self.list.select_row(row)
        point = row.compute_bounds(self.list)[1]
        adjustment = self.scroller.get_vadjustment()
        adjustment.clamp_page(point.get_y(),
                              point.get_y() + point.get_height() + 16)
        return True

    def run(self, row):
        if row is None or row not in self.visible_rows():
            return
        self.chosen = row.action
        self.force_close()

    def _closed(self, _dialog):
        action, self.chosen = self.chosen, None
        if action:  # run once the dialog is gone, so it can open another
            def run():
                if callable(action):
                    action()
                else:
                    self.window.activate_action(action, None)
                return GLib.SOURCE_REMOVE

            GLib.timeout_add(60, run)
