"""The contents of one tab: up to four terminals side by side or stacked."""

from gi.repository import GObject, Gtk

MAX_PANES = 4
_RESIZE_STEP = 40


class Split(Gtk.Box):
    __gsignals__ = {
        "changed": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "pane-exited": (GObject.SignalFlags.RUN_FIRST, None, (object,)),
        "command-finished": (GObject.SignalFlags.RUN_FIRST, None,
                             (object, bool, float)),
        "zoom": (GObject.SignalFlags.RUN_FIRST, None, (int,)),
        "paste-request": (GObject.SignalFlags.RUN_FIRST, None, (bool,)),
    }

    def __init__(self, session, title=""):
        super().__init__(hexpand=True, vexpand=True)
        self.panes = []
        self.focused = session
        self.custom_title = title
        self.status = None  # "ok" or "fail" once a command ends out of view
        self.enlarged = False
        self.broadcast = False
        self._forwarding = False
        self._adopt(session)
        self.append(session)

    def _adopt(self, session, index=None):
        self.panes.insert(len(self.panes) if index is None else index, session)
        focus = Gtk.EventControllerFocus()
        focus.connect("enter", lambda _c: self._focus_entered(session))
        session.add_controller(focus)
        session.split_handlers = [
            session.connect("changed", lambda _s: self.emit("changed")),
            session.connect("exited",
                            lambda s: self.emit("pane-exited", s)),
            session.connect("command-finished",
                            lambda s, ok, secs:
                            self.emit("command-finished", s, ok, secs)),
            session.connect("zoom", lambda _s, step: self.emit("zoom", step)),
            session.connect("paste-request", self._paste_request),
            session.connect("typed", self._typed),
        ]
        session.focus_controller = focus

    def _typed(self, session, text):
        """With broadcasting on, what is typed in one pane goes to all."""
        if not self.broadcast or self._forwarding or session is not self.focused:
            return
        self._forwarding = True
        for pane in self.panes:
            if pane is not session:
                pane.type_text(text)
        self._forwarding = False

    def _paste_request(self, session, primary):
        self.focus_pane(session)
        self.emit("paste-request", primary)

    def _focus_entered(self, session):
        if session in self.panes and session is not self.focused:
            self.focused = session
            self._mark()
            self.emit("changed")

    def _mark(self):
        many = len(self.panes) > 1
        for pane in self.panes:
            pane.is_split = many
            pane.prepare_menu(None)
            for name, wanted in (("active-pane", many and pane is self.focused),
                                 ("broadcast-pane", many and self.broadcast)):
                if wanted:
                    pane.add_css_class(name)
                else:
                    pane.remove_css_class(name)

    # Layout: a tree of Gtk.Paned with terminals at the ends

    def _replace(self, old, new):
        """Put `new` where `old` is in the tree."""
        parent = old.get_parent()
        while parent is not self and not isinstance(parent, Gtk.Paned):
            parent = parent.get_parent()  # skip Paned's internal wrappers
        if parent is self:
            self.remove(old)
            self.append(new)
        elif parent.get_start_child() is old:
            parent.set_start_child(new)
        else:
            parent.set_end_child(new)

    def _release_focus(self):
        """GTK complains if a focused terminal is moved inside a Paned."""
        root = self.get_root()
        if root:
            root.set_focus(None)

    def add(self, session, vertical=False):
        """Split the focused terminal. False when the tab is full."""
        if len(self.panes) >= MAX_PANES:
            return False
        self.restore()
        current = self.focused
        width, height = current.get_width(), current.get_height()
        paned = Gtk.Paned(
            orientation=Gtk.Orientation.VERTICAL if vertical
            else Gtk.Orientation.HORIZONTAL,
            hexpand=True, vexpand=True, wide_handle=False,
            shrink_start_child=False, shrink_end_child=False)
        self._release_focus()
        self._replace(current, paned)
        paned.set_start_child(current)
        paned.set_end_child(session)
        self._adopt(session, self.panes.index(current) + 1)
        size = height if vertical else width
        if size:
            paned.set_position(size // 2)
        self.focus_pane(session)
        return True

    def close_pane(self, session):
        """Close one terminal and give its room to its neighbour."""
        if len(self.panes) < 2 or session not in self.panes:
            return
        self.restore()
        self._release_focus()
        session.close()
        for handler in session.split_handlers:
            session.disconnect(handler)
        session.remove_controller(session.focus_controller)
        index = self.panes.index(session)
        self.panes.remove(session)
        paned = session.get_parent()
        while not isinstance(paned, Gtk.Paned):
            paned = paned.get_parent()
        sibling = (paned.get_end_child() if paned.get_start_child() is session
                   else paned.get_start_child())
        paned.set_start_child(None)
        paned.set_end_child(None)
        self._replace(paned, sibling)
        if len(self.panes) == 1:
            self.broadcast = False
        self.focus_pane(self.panes[max(0, index - 1)])

    def swap(self):
        """Exchange the focused terminal with the next one."""
        if len(self.panes) < 2:
            return False
        self.restore()
        first = self.focused
        i = self.panes.index(first)
        j = (i + 1) % len(self.panes)
        second = self.panes[j]
        self._release_focus()
        spot_a, spot_b = Gtk.Box(), Gtk.Box()
        self._replace(first, spot_a)
        self._replace(second, spot_b)
        self._replace(spot_a, second)
        self._replace(spot_b, first)
        self.panes[i], self.panes[j] = second, first
        self.focus_pane(first)
        return True

    def resize(self, horizontal, step):
        """Move the nearest divider that runs across the given direction."""
        wanted = (Gtk.Orientation.HORIZONTAL if horizontal
                  else Gtk.Orientation.VERTICAL)
        widget = self.focused.get_parent()
        while widget is not None and widget is not self:
            if (isinstance(widget, Gtk.Paned)
                    and widget.get_orientation() == wanted):
                widget.set_position(widget.get_position() + step * _RESIZE_STEP)
                return True
            widget = widget.get_parent()
        return False

    # Enlarging one pane for a moment

    def _each_paned(self, widget=None):
        widget = widget or self.get_first_child()
        if isinstance(widget, Gtk.Paned):
            yield widget
            yield from self._each_paned(widget.get_start_child())
            yield from self._each_paned(widget.get_end_child())

    def toggle_enlarged(self):
        if self.enlarged:
            self.restore()
        elif len(self.panes) > 1:
            self.enlarged = True
            for paned in list(self._each_paned()):
                for child in (paned.get_start_child(), paned.get_end_child()):
                    child.set_visible(child is self.focused
                                      or self.focused.is_ancestor(child))
        self.focused.vte.grab_focus()
        return self.enlarged

    def restore(self):
        if not self.enlarged:
            return
        self.enlarged = False
        for paned in list(self._each_paned()):
            paned.get_start_child().set_visible(True)
            paned.get_end_child().set_visible(True)

    def set_broadcast(self, value):
        self.broadcast = bool(value) and len(self.panes) > 1
        self._mark()

    def layout(self, widget=None):
        """The tree as plain data, for saving."""
        widget = widget or self.get_first_child()
        if isinstance(widget, Gtk.Paned):
            vertical = widget.get_orientation() == Gtk.Orientation.VERTICAL
            return ["v" if vertical else "h",
                    self.layout(widget.get_start_child()),
                    self.layout(widget.get_end_child())]
        return widget.directory()

    def focus_pane(self, session):
        if self.enlarged and session is not self.focused:
            self.restore()
        self.focused = session
        self._mark()
        session.vte.grab_focus()
        self.emit("changed")

    def label(self):
        return self.custom_title or self.focused.automatic_label()

    def has_jobs(self):
        return any(pane.has_jobs() for pane in self.panes)

    def running_command(self):
        for pane in self.panes:
            name = pane.running_command()
            if name:
                return name
        return None

    @property
    def closed(self):
        return all(pane.closed for pane in self.panes)

    def close(self):
        for pane in self.panes:
            pane.close()
