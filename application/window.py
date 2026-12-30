"""A window: header bar, tabs, find bar and the window actions."""

from gi.repository import Adw, Gdk, Gio, GLib, Gtk, Pango

from . import (identity, menu, paste, shortcuts, theme, uninstall,
               userdata)
from .features import Features
from .palette import Palette
from .notice import Notice
from .overview import TabOverview
from .search import SearchBar
from .tabs import Tabs
from .terminal import FULL_SCREEN_PROGRAMS

# A command must run this long before its end is worth a notification.
LONG_COMMAND = 10.0


_mark = None


def app_mark():
    """The icon, read once so that an update cannot change it underneath us."""
    global _mark
    if _mark is None:
        _mark = theme.picture("slash-terminal")
    return _mark


def duration(seconds):
    minutes, seconds = divmod(int(seconds), 60)
    hours, minutes = divmod(minutes, 60)
    if hours:
        return f"{hours} h {minutes} min"
    return f"{minutes} min {seconds} s" if minutes else f"{seconds} s"


class Window(Features, Adw.ApplicationWindow):
    def __init__(self, app, environ, persist=True):
        super().__init__(application=app, title=identity.NAME,
                         default_width=940, default_height=600)
        self.set_size_request(560, 300)
        self.add_css_class("slash")
        self.environ = environ
        self.persist = persist  # whether these tabs are remembered
        self._force_close = False
        self._closing_question = None

        self.tabs = Tabs(self.confirm, self._window_for_dragged_tab)
        self.tabs.connect("current-changed", self._update_title)
        self.tabs.connect("empty", self._on_empty)
        self.search = SearchBar(self.tabs.current)
        self.tabs.view.connect("notify::selected-page",
                               lambda *_: self.search.follow_tab())
        self.tabs.connect("closed", lambda _t, tab:
                          self.get_application().remember_closed(tab))

        self.notice = Notice()
        content = Gtk.Overlay(child=self.tabs.view)
        content.add_overlay(self.notice)
        self.tabs.connect("output", self._on_output)
        self.tabs.view.connect("notify::n-pages", self._on_tab_count)
        self.tabs.connect("layout", lambda _t: self._remember())
        self.tabs.connect("command-finished", self._on_command_finished)
        self.tabs.connect("zoom", lambda _t, step: self.set_zoom(
            self.tabs.font_scale + 0.1 * step))
        self.tabs.connect("paste-request",
                          lambda _t, primary: self.paste_clipboard(primary))

        self.banner = Adw.Banner(title=f"{identity.NAME} was updated",
                                 button_label="Restart")
        self.banner.connect("button-clicked",
                            lambda _b: self.get_application().restart(self))

        view = Adw.ToolbarView()
        self.header = self._header()
        view.add_top_bar(self.header)
        view.add_top_bar(self.banner)
        view.add_top_bar(self.search)
        view.set_content(content)
        self.set_content(view)

        self._add_actions()
        self.connect("notify::visible-dialog", lambda *_: self._sync_actions())
        for change in ("notify::focus-widget", "notify::visible-dialog"):
            self.connect(change, lambda *_: GLib.timeout_add(
                60, self._keep_focus_on_terminal))
        self._sync_actions()
        self._resize_source = 0
        for name in ("notify::default-width", "notify::maximized",
                     "notify::fullscreened"):
            self.connect(name, self._on_resized)
        self.connect("close-request", self._on_close_request)

    def _header(self):
        # Laid out by hand: Adw.HeaderBar centres its title, which leaves the
        # tabs a fraction of the free width.
        mark = Gtk.Image.new_from_paintable(app_mark())
        mark.set_pixel_size(28)
        mark.add_css_class("app-mark")

        # With one tab there is nothing to reorder, so its title is an ordinary
        # part of the header and dragging it moves the window.
        self.single = Gtk.Box(hexpand=True, valign=Gtk.Align.CENTER)
        self.single.add_css_class("single-tab")
        self.single_label = Gtk.Label(
            label="~", hexpand=True, ellipsize=Pango.EllipsizeMode.MIDDLE)
        self.lock = Gtk.Image(icon_name="changes-prevent-symbolic",
                              tooltip_text="Read-only", visible=False)
        self.single.append(self.lock)
        self.single.append(self.single_label)
        self.tabs.bar.set_visible(False)
        self._add_tab_gestures()
        # Space that always stays free for dragging when there are many tabs.
        grip = Gtk.Box(width_request=56, tooltip_text="Drag to move the window")

        def button(icon, tip, action):
            widget = Gtk.Button(icon_name=icon, tooltip_text=tip,
                                action_name=action, valign=Gtk.Align.CENTER)
            widget.update_property([Gtk.AccessibleProperty.LABEL], [tip])
            return widget

        new_tab = button("list-add-symbolic", "New tab (Ctrl+Shift+T)",
                         "win.new-tab")
        all_tabs = button("view-list-symbolic", "All tabs (Ctrl+Shift+O)",
                          "win.all-tabs")

        model, self.zoom_section = menu.main_menu()
        popover = Gtk.PopoverMenu.new_from_model(model)
        popover.add_child(self._zoom_row(), "zoom")
        menu_button = Gtk.MenuButton(icon_name="open-menu-symbolic",
                                     tooltip_text="Menu", popover=popover,
                                     valign=Gtk.Align.CENTER)
        menu_button.update_property([Gtk.AccessibleProperty.LABEL], ["Menu"])
        self.menu_button = menu_button
        controls = Gtk.WindowControls(side=Gtk.PackType.END,
                                      decoration_layout=":minimize,maximize,close",
                                      valign=Gtk.Align.CENTER)

        def fullscreen_changed(*_):
            full = self.is_fullscreen()
            controls.set_visible(not full)
            menu.show_fullscreen_state(self.zoom_section, full)

        self.connect("notify::fullscreened", fullscreen_changed)

        row = Gtk.Box(spacing=4)
        row.add_css_class("header")
        for child in (mark, self.single, self.tabs.bar, grip, new_tab,
                      all_tabs, menu_button, controls):
            row.append(child)
        return Gtk.WindowHandle(child=row)  # drag and double-click to maximise

    def _add_tab_gestures(self):
        popover = Gtk.PopoverMenu.new_from_model(menu.tab_menu())
        popover.set_parent(self.single)
        popover.set_has_arrow(False)
        self.single_menu = popover
        self.connect("destroy", lambda *_: popover.unparent())

        right = Gtk.GestureClick(button=3)

        def open_menu(gesture, _n, x, y):
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            self.tabs.menu_page = self.tabs.view.get_selected_page()
            spot = Gdk.Rectangle()
            spot.x, spot.y, spot.width, spot.height = int(x), int(y), 1, 1
            popover.set_pointing_to(spot)
            popover.popup()

        right.connect("pressed", open_menu)
        self.single.add_controller(right)

        for widget in (self.single, self.tabs.bar):
            double = Gtk.GestureClick(
                button=1, propagation_phase=Gtk.PropagationPhase.CAPTURE)

            def pressed(gesture, presses, _x, _y):
                if presses == 2:  # stops the header from maximising instead
                    gesture.set_state(Gtk.EventSequenceState.CLAIMED)
                    self.rename_tab()

            double.connect("pressed", pressed)
            widget.add_controller(double)

    def _zoom_row(self):
        row = Gtk.Box(spacing=4)
        row.add_css_class("zoom-row")
        row.append(Gtk.Label(label="Zoom", xalign=0, hexpand=True))
        self.zoom_label = Gtk.Label(label="100%", width_chars=5)
        reset = Gtk.Button(child=self.zoom_label, action_name="win.zoom-reset",
                           tooltip_text="Reset zoom (Ctrl+Shift+0)")
        reset.add_css_class("zoom-value")
        for icon, tip, action in (
                ("zoom-out-symbolic", "Zoom out (Ctrl+Shift+-)", "win.zoom-out"),
                (None, None, None),
                ("zoom-in-symbolic", "Zoom in (Ctrl+Shift++)", "win.zoom-in")):
            if icon is None:
                row.append(reset)
                continue
            step = Gtk.Button(icon_name=icon, tooltip_text=tip,
                              action_name=action)
            step.update_property([Gtk.AccessibleProperty.LABEL], [tip])
            row.append(step)
        return row

    def set_zoom(self, scale, reset=False):
        self.tabs.set_font_scale(scale)
        percent = f"{round(self.tabs.font_scale * 100)}%"
        self.zoom_label.set_text(percent)
        self.notice.show_message(
            "Zoom reset to 100%" if reset else f"Zoom {percent}")

    def _on_tab_count(self, *_):
        many = self.tabs.view.get_n_pages() > 1
        self.tabs.bar.set_visible(many)
        self.single.set_visible(not many)

    def _on_output(self, _tabs):
        if self.search.get_reveal_child():
            self.search.update_count()

    def copy_selection(self):
        session = self.tabs.current()
        if session:
            self.notice.show_message("Copied to clipboard" if session.copy()
                                     else "Select some text to copy")

    def paste_clipboard(self, primary=False):
        session = self.tabs.current()
        if not session or self.get_visible_dialog() is not None:
            return
        if session.read_only:
            self.notice.show_message("This tab is read-only")
            return

        def paste_now(text):
            if not session.closed and not session.read_only:
                session.paste_text(text)
                self.notice.show_message("Pasted from clipboard")

        def received(clipboard, result):
            try:
                text = clipboard.read_text_finish(result)
            except GLib.Error:
                text = None
            if not text:
                self.notice.show_message("The clipboard has no text")
                return
            reason = paste.warning(text, session.running_command())
            if reason:
                self._ask_to_paste(text, reason, paste_now)
            else:
                paste_now(text)

        session.clipboard(primary).read_text_async(None, received)

    def _ask_to_paste(self, text, reason, paste_now):
        sample = Gtk.Label(label=paste.preview(text), xalign=0, wrap=True,
                           wrap_mode=Pango.WrapMode.WORD_CHAR, selectable=False)
        sample.add_css_class("paste-preview")
        dialog = Adw.AlertDialog(heading="Paste this text?", body=reason,
                                 extra_child=sample)
        dialog.add_response("cancel", "Cancel")
        dialog.add_response("paste", "Paste")
        dialog.set_response_appearance("paste",
                                       Adw.ResponseAppearance.SUGGESTED)
        dialog.set_default_response("cancel")
        dialog.set_close_response("cancel")

        def answered(_dialog, response):
            if response == "paste":
                paste_now(text)
            session = self.tabs.current()
            if session:
                session.vte.grab_focus()

        dialog.connect("response", answered)
        dialog.present(self)

    def toggle_read_only(self):
        session = self.tabs.current()
        if session:
            session.set_read_only(not session.read_only)
            self._sync_read_only()
            self.tabs.current_split().emit("changed")
            self.notice.show_message(
                "Read-only on" if session.read_only else "Read-only off")

    def _sync_read_only(self):
        session = self.tabs.current()
        locked = bool(session and session.read_only)
        action = self.lookup_action("read-only")
        if action:
            action.set_state(GLib.Variant.new_boolean(locked))
        self.lock.set_visible(locked)

    def reset_terminal(self, clear=False):
        session = self.tabs.current()
        if session:
            session.reset_terminal(clear)
            self.notice.show_message(
                "Terminal reset and cleared" if clear else "Terminal reset")

    def jump_command(self, direction):
        session = self.tabs.current()
        if session and not session.jump_command(direction):
            self.notice.show_message(
                "No earlier command" if direction < 0 else "No later command")

    def copy_output(self):
        session = self.tabs.current()
        if not session:
            return
        output = session.last_output()
        if output:
            session.clipboard().set(output)
            self.notice.show_message("Last output copied")
        else:
            self.notice.show_message("No command output to copy")

    def open_folder(self):
        session = self.tabs.current()
        if session:
            Gtk.FileLauncher.new(
                Gio.File.new_for_path(session.directory())).launch(
                    self, None, None)

    def close_split(self):
        if not self.tabs.close_pane():
            self.notice.show_message("This tab is not split")

    def _on_command_finished(self, _tabs, split, session, ok, seconds):
        self.tabs.note_finished(split, ok)
        code = session.vte.get_termprop_uint("vte.ext.slash.status")[1] if not ok else 0
        long = seconds >= LONG_COMMAND
        if split is self.tabs.current_split() and (long or code not in (0, 130)):
            # 130 is Ctrl+C: the user knows
            text = f"Exit {code}" if code else "Finished"
            self.notice.show_message(f"{text} after {duration(seconds)}")
        if not long:
            return
        if self.is_active() and split is self.tabs.current_split():
            return  # the user is looking at it
        notification = Gio.Notification.new(
            "Command finished" if ok else "Command failed")
        notification.set_body(
            f"{split.label()}, after {duration(seconds)}"
            + (f", exit {code}" if code else ""))
        notification.set_icon(Gio.ThemedIcon.new(identity.APP_ID))
        notification.set_default_action_and_target(
            "app.show-tab", GLib.Variant.new_uint32(session.number))
        self.get_application().send_notification(
            f"command-{session.number}", notification)

    def show_session(self, number):
        """Bring the terminal with this number to the front."""
        for page in self.tabs.pages():
            split = page.get_child()
            for session in split.panes:
                if session.number == number:
                    self.tabs.view.set_selected_page(page)
                    self.present()
                    split.focus_pane(session)
                    return True
        return False

    def snapshot(self):
        """What is needed to open these tabs again."""
        tabs = [{"title": page.get_child().custom_title,
                 "panes": [p.directory() for p in page.get_child().panes],
                 "layout": page.get_child().layout(),
                 "pinned": page.get_pinned(),
                 "focused": page.get_child().panes.index(
                     page.get_child().focused)}
                for page in self.tabs.pages()
                if not page.get_child().closed]
        page = self.tabs.view.get_selected_page()
        width, height = self.get_default_size()
        return {"tabs": tabs, "width": width, "height": height,
                "selected": self.tabs.view.get_page_position(page) if page else 0}

    def _remember(self):
        app = self.get_application()
        if app and self.persist:
            app.schedule_save()

    def all_windows(self):
        return sorted((w for w in self.get_application().get_windows()
                       if isinstance(w, Window)), key=lambda w: w.get_id())

    def show_all_tabs(self):
        if self.get_visible_dialog() is None:
            TabOverview(self).present(self)

    def close_all_tabs(self):
        windows = self.all_windows()
        tabs = sum(w.tabs.view.get_n_pages() for w in windows)
        busy = sum(w.busy_count() for w in windows)
        body = f"{tabs} tab{'s' if tabs != 1 else ''} will be closed."
        if busy:
            body += " Running processes will be ended."

        def yes():
            self.get_application().forget_tabs()
            for window in windows:
                window.destroy_now()

        self.ask_to_close("Close all tabs?", body, yes, "Close All")

    # Actions on a tab

    def move_tab(self, page=None):
        page = page or self.tabs.view.get_selected_page()
        if self.tabs.view.get_n_pages() < 2:
            self.notice.show_message("This is the only tab")
            return
        target = self._window_for_dragged_tab()
        self.tabs.view.transfer_page(page, target, 0)

    def close_others(self, page=None):
        keep = page or self.tabs.view.get_selected_page()
        others = [p for p in self.tabs.pages() if p is not keep]
        if not others:
            self.notice.show_message("There are no other tabs")
            return
        busy = sum(p.get_child().has_jobs() for p in others)
        if busy:
            self.ask_to_close(
                "Close other tabs?",
                "Running processes in them will be ended.",
                lambda: self.tabs.close_others(keep))
        else:
            self.tabs.close_others(keep)

    def reopen_tab(self):
        tab = self.get_application().take_closed()
        if not tab:
            self.notice.show_message("No closed tab to reopen")
            return
        self.tabs.open_saved(self.environ, tab)

    def show_palette(self):
        if self.get_visible_dialog() is None:
            Palette(self).present(self)

    def _keep_focus_on_terminal(self):
        """Closing a menu or dialog leaves focus on the button or tab that
        opened it, where typing goes nowhere. Hand it back to the terminal."""
        if self.get_visible_dialog() is None and not self._force_close:
            focus = self.get_focus()
            stray = focus is None or (focus.is_ancestor(self.header)
                                      and not focus.get_ancestor(Gtk.Popover))
            session = self.tabs.current()
            if stray and session:
                session.vte.grab_focus()
        return GLib.SOURCE_REMOVE

    def can_run(self, action):
        scope, name = action.split(".", 1)
        group = self if scope == "win" else self.get_application()
        found = group.lookup_action(name)
        return bool(found) and found.get_enabled()

    def _sync_actions(self):
        """Turn off what makes no sense now, so the keys reach the program."""
        if not hasattr(self, "notice") or not self.lookup_action("copy"):
            return
        free = self.get_visible_dialog() is None
        split = self.tabs.current_split()
        divided = bool(split) and len(split.panes) > 1
        session = self.tabs.current()
        busy = session.running_command() if session else None
        for name in self.list_actions():
            enabled = free
            if name in ("pane-left", "pane-right", "close-split"):
                enabled = free and divided
            elif name in ("zoom-pane", "swap-panes", "broadcast"):
                enabled = free and divided
            elif name.startswith("resize-"):
                enabled = free and divided
            elif name in ("previous-command", "next-command"):
                enabled = free and busy not in FULL_SCREEN_PROGRAMS
            self.lookup_action(name).set_enabled(enabled)

    def open_link(self):
        session = self.tabs.current()
        if session and session.menu_link:
            session.open_link(session.menu_link)

    def copy_link(self):
        session = self.tabs.current()
        if session and session.menu_link:
            session.clipboard().set(session.menu_link)
            self.notice.show_message("Link copied")

    def rename_tab(self, page=None):
        page = page or self.tabs.view.get_selected_page()
        if not page or self.get_visible_dialog() is not None:
            return
        split = page.get_child()
        entry = Gtk.Entry(text=split.custom_title,
                          placeholder_text=split.focused.automatic_label(),
                          activates_default=True, max_length=60)
        dialog = Adw.AlertDialog(
            heading="Set Tab Title",
            body="Leave empty to show the folder or program name.",
            extra_child=entry)
        dialog.add_response("cancel", "Cancel")
        dialog.add_response("save", "Save")
        dialog.set_response_appearance("save", Adw.ResponseAppearance.SUGGESTED)
        dialog.set_default_response("save")
        dialog.set_close_response("cancel")

        def answered(_dialog, response):
            # the tab may have closed while the question was open
            if response == "save" and not split.closed:
                self.tabs.set_title(page, entry.get_text())
            current = self.tabs.current()
            if current:
                current.vte.grab_focus()

        dialog.connect("response", answered)
        dialog.present(self)
        dialog.set_focus(entry)

    def ask_to_uninstall(self):
        if self.get_visible_dialog() is not None:
            return
        how = uninstall.kind()
        if how is None:
            self.notice.show_message("Running from source: nothing to uninstall")
            return
        body = "The app will be removed from this computer and closed."
        if how == "package":
            body += " You will be asked for your password."
        if any(w.busy_count() for w in self.all_windows()):
            body += " Running processes will be ended."

        def done(ok, message):
            if not ok:
                if message is None:
                    self.notice.show_message("Uninstall cancelled")
                else:
                    self._message(
                        "Uninstall failed",
                        f"{message}\n\nYou can also run:\n"
                        f"sudo apt remove {identity.SLUG}")
                return
            app = self.get_application()
            app.forget_tabs()

            def leave(*_):
                for window in self.all_windows():
                    window.destroy_now()
                app.quit()

            self._message(f"{identity.NAME} has been uninstalled",
                          "The app will now close.", leave)

        self.confirm(f"Uninstall {identity.NAME}?", body,
                     lambda: uninstall.run(done), label="Uninstall",
                     destructive=True)

    def _message(self, heading, body, then=None):
        dialog = Adw.AlertDialog(heading=heading, body=body)
        dialog.add_response("ok", "OK")
        dialog.set_close_response("ok")
        if then:
            dialog.connect("response", then)
        dialog.present(self)

    def _on_resized(self, *_):
        if self._resize_source:
            GLib.source_remove(self._resize_source)

        def settled():
            self._resize_source = 0
            self.tabs.reveal_current()
            return GLib.SOURCE_REMOVE

        self._resize_source = GLib.timeout_add(250, settled)
        self._remember()

    def _window_for_dragged_tab(self):
        window = Window(self.get_application(), self.environ, self.persist)
        window.banner.set_revealed(self.get_application().updated)
        window.present()
        return window.tabs.view

    def _add_actions(self):
        def session_call(name):
            def run():
                session = self.tabs.current()
                if session:
                    getattr(session, name)()
            return run

        actions = {
            "new-tab": self.open_tab,
            "close-tab": self.tabs.close_current,
            "close-window": self.close,
            "next-tab": lambda: self.tabs.step(1),
            "previous-tab": lambda: self.tabs.step(-1),
            "copy": self.copy_selection,
            "paste": self.paste_clipboard,
            "reset": self.reset_terminal,
            "reset-clear": lambda: self.reset_terminal(clear=True),
            "previous-command": lambda: self.jump_command(-1),
            "next-command": lambda: self.jump_command(1),
            "copy-output": self.copy_output,
            "open-folder": self.open_folder,
            "split": self.split_view,
            **self.feature_actions(),
            "close-split": self.close_split,
            "pane-left": lambda: self.tabs.step_pane(-1),
            "pane-right": lambda: self.tabs.step_pane(1),
            "palette": self.show_palette,
            "reopen-tab": self.reopen_tab,
            "move-tab": self.move_tab,
            "close-others": self.close_others,
            "tab-rename": lambda: self.rename_tab(self.tabs.target_page()),
            "tab-move": lambda: self.move_tab(self.tabs.target_page()),
            "tab-close": lambda: self.tabs.view.close_page(
                self.tabs.target_page()),
            "tab-close-others": lambda: self.close_others(
                self.tabs.target_page()),
            "open-link": self.open_link,
            "copy-link": self.copy_link,
            "all-tabs": self.show_all_tabs,
            "set-title": self.rename_tab,
            "uninstall": self.ask_to_uninstall,
            "select-all": session_call("select_all"),
            "clear-scrollback": session_call("clear_scrollback"),
            "find": self.search.show_bar,
            "zoom-in": lambda: self.set_zoom(self.tabs.font_scale + 0.1),
            "zoom-out": lambda: self.set_zoom(self.tabs.font_scale - 0.1),
            "zoom-reset": lambda: self.set_zoom(1.0, reset=True),
            "fullscreen": self._toggle_fullscreen,
            "shortcuts": self._shortcuts,
            "about": self._about,
        }
        for name, handler in actions.items():
            action = Gio.SimpleAction.new(name, None)
            action.connect("activate", lambda _a, _p, run=handler: run())
            self.add_action(action)

        read_only = Gio.SimpleAction.new_stateful(
            "read-only", None, GLib.Variant.new_boolean(False))
        read_only.connect("activate", lambda _a, _p: self.toggle_read_only())
        self.add_action(read_only)

        for name, state, handler in (
                ("broadcast", False, self.toggle_broadcast),
                ("auto-update-check", userdata.load()["update_check"],
                 self.toggle_update_check)):
            action = Gio.SimpleAction.new_stateful(
                name, None, GLib.Variant.new_boolean(state))
            action.connect("activate", lambda _a, _p, run=handler: run())
            self.add_action(action)

        go_to = Gio.SimpleAction.new("go-to-tab", GLib.VariantType.new("i"))
        go_to.connect("activate", lambda _a, p: self.tabs.select(p.get_int32()))
        self.add_action(go_to)

    def open_tab(self, cwd=None, command=None, title=""):
        return self.tabs.open(self.environ, cwd, command, title)

    def confirm(self, heading, body, on_yes, on_no=None, label="Close",
                destructive=False):
        dialog = Adw.AlertDialog(heading=heading, body=body)
        dialog.add_response("cancel", "Cancel")
        dialog.add_response("close", label)
        dialog.set_response_appearance(
            "close", Adw.ResponseAppearance.DESTRUCTIVE if destructive
            else Adw.ResponseAppearance.SUGGESTED)
        dialog.set_default_response("cancel")
        dialog.set_close_response("cancel")

        def answered(_dialog, response):
            if response == "close":
                on_yes()
            elif on_no:
                on_no()

        dialog.connect("response", answered)
        dialog.present(self)
        return dialog

    def busy_count(self):
        return sum(1 for s in self.tabs.splits() if s.has_jobs())

    def ask_to_close(self, heading, body, on_yes, label="Close"):
        """Ask once, however often the close button or shortcut is used."""
        if self._closing_question:
            return

        def done():
            self._closing_question = None

        def yes():
            done()
            on_yes()

        self._closing_question = self.confirm(heading, body, yes, done,
                                              label)

    def destroy_now(self):
        self._force_close = True
        self.notice.cancel()
        self.tabs.close_all()
        self.destroy()
        app = Gio.Application.get_default()
        if app:
            app.schedule_save()

    def _close_anyway(self):
        self.get_application().window_closing(self)  # remember before ending
        self.destroy_now()

    def _on_close_request(self, _window):
        busy = 0 if self._force_close else self.busy_count()
        count = 0 if self._force_close else self.tabs.view.get_n_pages()
        if busy or count > 1:
            if busy:
                tabs = "1 tab has" if busy == 1 else f"{busy} tabs have"
                body = f"{tabs} a running process that will be ended."
            else:
                body = f"{count} tabs are open."
            self.ask_to_close("Close this window?", body, self._close_anyway)
            return True
        self.get_application().window_closing(self)
        self.tabs.close_all()
        return False

    def _on_empty(self, _tabs):
        self._force_close = True
        # Let the tab view finish its own signal before the window goes away.
        GLib.idle_add(lambda: self.close() or GLib.SOURCE_REMOVE)

    def _update_title(self, _tabs):
        self._sync_actions()
        self._sync_broadcast()
        self.search.follow_session()
        page = self.tabs.view.get_selected_page()
        if page:
            self.single_label.set_text(page.get_title())
            self.single.set_tooltip_text(page.get_child().focused.directory())
            self._sync_read_only()
        self.set_title(f"{page.get_title()} - {identity.NAME}"
                       if page else identity.NAME)

    def _toggle_fullscreen(self):
        if self.is_fullscreen():
            self.unfullscreen()
        else:
            self.fullscreen()

    def _shortcuts(self):
        if self.get_visible_dialog() is None:
            shortcuts.dialog().present(self)

    def _about(self):
        if self.get_visible_dialog() is not None:
            return
        Adw.AboutDialog(
            application_name=identity.NAME, application_icon=identity.APP_ID,
            version=identity.VERSION, comments=identity.SUMMARY,
            developer_name=identity.AUTHOR, website=identity.WEBSITE,
            license_type=Gtk.License.APACHE_2_0,
        ).present(self)
