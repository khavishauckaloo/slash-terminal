"""The find bar."""

from gi.repository import Gdk, Gtk


class SearchBar(Gtk.Revealer):
    def __init__(self, current_session):
        super().__init__(transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN,
                         transition_duration=150)
        self._current = current_session
        self._searched = None  # the terminal the count belongs to

        self.entry = Gtk.SearchEntry(placeholder_text="Find in terminal",
                                     hexpand=True, search_delay=100)
        self.status = Gtk.Label(width_chars=22, xalign=1)
        self.status.add_css_class("status")

        box = Gtk.Box(spacing=6)
        box.add_css_class("search-bar")
        box.append(self.entry)
        self.case = Gtk.ToggleButton(label="Aa", tooltip_text="Match case")
        self.regex = Gtk.ToggleButton(label=".*",
                                      tooltip_text="Regular expression")
        for toggle, name in ((self.case, "Match case"),
                             (self.regex, "Regular expression")):
            toggle.update_property([Gtk.AccessibleProperty.LABEL], [name])
            toggle.connect("toggled", self._changed)
            box.append(toggle)
        box.append(self.status)
        self.status.set_width_chars(20)
        for icon, tip, handler in (
                ("go-up-symbolic", "Previous match", self.previous),
                ("go-down-symbolic", "Next match", self.next),
                ("window-close-symbolic", "Close search", self.hide_bar)):
            button = Gtk.Button(icon_name=icon, tooltip_text=tip)
            button.update_property([Gtk.AccessibleProperty.LABEL], [tip])
            button.connect("clicked", lambda _b, run=handler: run())
            box.append(button)
        self.set_child(box)

        self.entry.connect("search-changed", self._changed)
        keys = Gtk.EventControllerKey(
            propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self._key)
        self.entry.add_controller(keys)

    def show_bar(self):
        self.set_reveal_child(True)
        self.entry.grab_focus()
        self.entry.select_region(0, -1)
        if self.entry.get_text():
            self._changed()

    def follow_session(self):
        """Move the search to the other side of a split, keeping focus there."""
        session = self._current()
        if (self.get_reveal_child() and session and self._searched
                and session is not self._searched):
            if not self._searched.closed:
                self._searched.search("")
            self._changed()

    def follow_tab(self):
        """Apply the current search to the tab that was just selected."""
        if self.get_reveal_child():
            self._changed()
            self.entry.grab_focus()

    def hide_bar(self):
        self.set_reveal_child(False)
        session = self._current()
        if session:
            session.search("")
            session.vte.grab_focus()

    def update_count(self):
        session = self._current()
        if not session or not self.entry.get_text():
            self.status.set_text("")
            return
        total, lines = session.match_count()
        position = session.match_position()
        if not total:
            text = "No matches"
        elif total == lines:
            word = "match" if total == 1 else "matches"
            text = (f"{position} of {total}" if position
                    else f"{total} {word}")
        else:  # several on one line: navigation moves a line at a time
            text = f"{total} matches"
            if position:
                text += f", line {position}/{lines}"
        self.status.set_text(text)

    def _changed(self, *_):
        session = self._current()
        if session:
            self._searched = session
            found = session.search(self.entry.get_text(),
                                   self.case.get_active(),
                                   self.regex.get_active())
            if found is None and self.entry.get_text():
                self.status.set_text("Not a valid expression")
            else:
                self.update_count()

    def next(self):
        session = self._current()
        if session:
            session.find_next()
            self.update_count()

    def previous(self):
        session = self._current()
        if session:
            session.find_previous()
            self.update_count()

    def _key(self, _controller, keyval, _code, state):
        if keyval == Gdk.KEY_Escape:
            self.hide_bar()
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            # Enter walks back through history; Shift+Enter walks forward.
            if state & Gdk.ModifierType.SHIFT_MASK:
                self.next()
            else:
                self.previous()
            return True
        return False
