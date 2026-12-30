"""The tab bar and the terminals behind it."""

from gi.repository import Adw, Gio, GLib, GObject

from . import menu, theme
from .split import MAX_PANES, Split
from .terminal import TerminalSession



class Tabs(GObject.Object):
    __gsignals__ = {
        "current-changed": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "output": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "layout": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "empty": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "command-finished": (GObject.SignalFlags.RUN_FIRST, None,
                             (object, object, bool, float)),
        "zoom": (GObject.SignalFlags.RUN_FIRST, None, (int,)),
        "paste-request": (GObject.SignalFlags.RUN_FIRST, None, (bool,)),
        "closed": (GObject.SignalFlags.RUN_FIRST, None, (object,)),
    }

    def __init__(self, confirm, new_view):
        super().__init__()
        self._confirm = confirm  # confirm(heading, body, on_yes, on_no)
        self._new_view = new_view  # returns the tab view of a new window
        self.font_scale = 1.0
        self._asking = {}  # page -> open "close this tab?" dialog

        self.menu_page = None  # the tab last right-clicked
        self.view = Adw.TabView()
        self.view.set_menu_model(menu.tab_menu())
        self.view.connect("setup-menu", self._on_setup_menu)
        self._dots = {name: theme.picture(f"dot-{name}")
                      for name in ("ok", "fail", "pin")}
        # The built-in shortcuts would take Ctrl+Home, Ctrl+End and others
        # away from programs running in the terminal.
        self.view.remove_shortcuts(Adw.TabViewShortcuts.ALL_SHORTCUTS)
        self.bar = Adw.TabBar(view=self.view, autohide=False,
                              expand_tabs=True, hexpand=True)

        self.view.connect("create-window", lambda _v: self._new_view())
        self.view.connect("close-page", self._on_close_page)
        self.view.connect("page-detached", self._on_page_detached)
        self.view.connect("page-attached", self._on_page_attached)
        self.view.connect("page-reordered", lambda *_: self.emit("layout"))
        self.view.connect("notify::selected-page", self._on_selected)

    def pages(self):
        return [self.view.get_nth_page(i)
                for i in range(self.view.get_n_pages())]

    def splits(self):
        return [page.get_child() for page in self.pages()]

    def sessions(self):
        return [pane for split in self.splits() for pane in split.panes]

    def current_split(self):
        page = self.view.get_selected_page()
        return page.get_child() if page else None

    def current(self):
        """The terminal with the keyboard."""
        split = self.current_split()
        return split.focused if split else None

    def _new_session(self, environ, cwd, command=None):
        session = TerminalSession(environ, cwd, command)
        session.vte.set_font_scale(self.font_scale)
        return session

    def open(self, environ, cwd=None, command=None, title=""):
        current = self.current()
        if cwd is None and current is not None:
            cwd = current.directory()
        session = self._new_session(environ, cwd, command)
        split = Split(session, title)
        page = self.view.append(split)
        page.set_title(title or "~")
        self.view.set_selected_page(page)
        session.vte.grab_focus()
        return session

    def split_view(self, environ, cwd=None, vertical=False, command=None):
        """Split the current terminal. None if the tab is full."""
        split = self.current_split()
        if split is None or len(split.panes) >= MAX_PANES:
            return None
        session = self._new_session(environ, cwd or split.focused.directory(),
                                    command)
        split.add(session, vertical)
        self.emit("layout")
        return session

    def step_pane(self, offset):
        split = self.current_split()
        if split:
            index = split.panes.index(split.focused) + offset
            if 0 <= index < len(split.panes):
                split.focus_pane(split.panes[index])

    def open_saved(self, environ, tab):
        """Open a tab as it was saved: folders, split layout, title and pin."""
        def first(node):
            return node if isinstance(node, str) else first(node[1])

        layout = tab.get("layout") or tab["panes"][0]
        self.open(environ, first(layout), title=tab.get("title", ""))
        split = self.current_split()

        def build(node, pane):
            if isinstance(node, str):
                return
            split.focus_pane(pane)
            other = self.split_view(environ, first(node[2]),
                                    vertical=node[0] == "v")
            build(node[1], pane)
            build(node[2], other)

        build(layout, split.panes[0])
        split.focus_pane(split.panes[min(tab.get("focused", 0),
                                         len(split.panes) - 1)])
        if tab.get("pinned"):
            self.toggle_pinned(self.view.get_selected_page())

    def toggle_pinned(self, page):
        pinned = not page.get_pinned()
        self.view.set_page_pinned(page, pinned)
        self._update_icon(page)
        self.emit("layout")
        return pinned

    def show_selected(self):
        """Scroll the tab bar to the selected tab once it has been drawn."""
        page = self.view.get_selected_page()
        pages = self.pages()
        if page and len(pages) > 1:
            self.view.set_selected_page(
                pages[0] if page is not pages[0] else pages[1])
            self.view.set_selected_page(page)
        return False

    def reorder(self, direction):
        page = self.view.get_selected_page()
        if page:
            (self.view.reorder_backward if direction < 0
             else self.view.reorder_forward)(page)

    def _update_icon(self, page):
        """A status dot comes first; a pinned tab always needs some icon."""
        status = page.get_child().status
        name = status or ("pin" if page.get_pinned() else None)
        page.set_icon(self._dots.get(name))

    def close_pane(self):
        """Close the focused half of a split tab. False if not split."""
        split = self.current_split()
        if split is None or len(split.panes) < 2:
            return False
        session = split.focused

        def close():
            if not split.closed:
                split.close_pane(session)
                self.emit("layout")

        if session.has_jobs():
            name = session.running_command() or "A background job"
            self._confirm("Close this side?",
                          f"{name} is still running and will be ended.",
                          close, None)
        else:
            close()
        return True

    def close_current(self):
        page = self.view.get_selected_page()
        if page:
            self.view.close_page(page)

    def reveal_current(self):
        """Scroll the tab bar back to the selected tab after a resize.

        The bar only scrolls when the selection changes, so change it and back.
        """
        page = self.view.get_selected_page()
        count = self.view.get_n_pages()
        if page and count > 1:
            index = self.view.get_page_position(page)
            self.view.set_selected_page(
                self.view.get_nth_page((index + 1) % count))
            self.view.set_selected_page(page)

    def step(self, offset):
        count = self.view.get_n_pages()
        page = self.view.get_selected_page()
        if count and page:
            index = (self.view.get_page_position(page) + offset) % count
            self.view.set_selected_page(self.view.get_nth_page(index))

    def select(self, index):
        if 0 <= index < self.view.get_n_pages():
            self.view.set_selected_page(self.view.get_nth_page(index))

    def set_font_scale(self, scale):
        self.font_scale = min(3.0, max(0.5, round(scale, 2)))
        for session in self.sessions():
            session.vte.set_font_scale(self.font_scale)

    def close_all(self):
        for split in self.splits():
            split.close()

    def _on_setup_menu(self, _view, page):
        if page is not None:
            self.menu_page = page

    def target_page(self):
        """The right-clicked tab if it is still here, else the selected one."""
        if self.menu_page in self.pages():
            return self.menu_page
        return self.view.get_selected_page()

    def note_finished(self, split, ok):
        """Put a dot on a tab whose command ended while it was not in view."""
        for page in self.pages():
            if page.get_child() is split and page is not self.view.get_selected_page():
                split.status = "ok" if ok else "fail"
                self._update_icon(page)

    def close_others(self, keep):
        for page in self.pages():
            if page is not keep:
                split = page.get_child()
                self._record(split)
                split.close()
                self.view.close_page(page)

    def _record(self, split):
        if not split.closed:
            self.emit("closed", {"title": split.custom_title,
                                 "panes": [p.directory() for p in split.panes],
                                 "layout": split.layout(), "focused": 0})

    def set_title(self, page, title):
        """A title chosen by the user; empty goes back to the automatic one."""
        split = page.get_child()
        split.custom_title = title.strip()
        self._update_page(split, page)

    # Signal handlers

    def _on_page_attached(self, _view, page, _position):
        split = page.get_child()
        split.tab_handlers = (
            split.connect("changed", self._update_page, page),
            split.connect("pane-exited", self._on_exited, page),
            split.connect("command-finished",
                          lambda s, pane, ok, secs:
                          self.emit("command-finished", s, pane, ok, secs)),
            split.connect("zoom", lambda _s, step: self.emit("zoom", step)),
            split.connect("paste-request",
                          lambda _s, primary:
                          self.emit("paste-request", primary)),
        )
        self.emit("layout")

    def _on_page_detached(self, _view, page, _position):
        split = page.get_child()
        for handler in getattr(split, "tab_handlers", ()):
            split.disconnect(handler)
        if self.view.get_n_pages() == 0:
            self.emit("empty")
        else:
            self.emit("layout")

    def _update_page(self, split, page):
        page.set_title(split.label())
        page.set_tooltip(GLib.markup_escape_text(split.focused.directory()))
        pane = split.focused
        pane.who()
        icon, tip = None, ""
        if pane.read_only:
            icon, tip = "changes-prevent-symbolic", "Read-only"
        elif pane.is_root:
            icon, tip = "security-high-symbolic", "Running as administrator"
        elif pane.ssh_host:
            icon, tip = "network-server-symbolic", f"On {pane.ssh_host}"
        page.set_indicator_icon(Gio.ThemedIcon.new(icon) if icon else None)
        page.set_indicator_tooltip(tip)
        if page is self.view.get_selected_page():
            self.emit("current-changed")
            self.emit("output")
        self.emit("layout")

    def _on_exited(self, split, session, page):
        if len(split.panes) == 1:
            self._record(split)
        session.close()
        if len(split.panes) > 1:
            split.close_pane(session)
            self.emit("layout")
            return
        dialog = self._asking.pop(page, None)
        if dialog is None:
            self.view.close_page(page)
        else:  # it ended while we were asking about it
            dialog.force_close()
            self.view.close_page_finish(page, True)

    def _on_selected(self, *_):
        session = self.current()
        if session:
            page = self.view.get_selected_page()
            page.get_child().status = None
            self._update_icon(page)
            session.vte.grab_focus()
            self.emit("current-changed")
            self.emit("layout")

    def _on_close_page(self, view, page):
        split = page.get_child()
        if split.closed or not split.has_jobs():
            self._record(split)
            split.close()
            view.close_page_finish(page, True)
            return True

        def yes():
            if self._asking.pop(page, None):
                self._record(split)
                split.close()
                view.close_page_finish(page, True)

        def no():
            if self._asking.pop(page, None):
                view.close_page_finish(page, False)

        name = split.running_command() or "A background job"
        self._asking[page] = self._confirm(
            "Close this tab?", f"{name} is still running and will be ended.",
            yes, no)
        return True
