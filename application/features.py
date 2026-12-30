"""Window actions beyond the basics: panes, tabs, commands and saved things."""

import os
import time

from gi.repository import Adw, Gio, GLib, Gtk

from . import (containers, defaultterm, identity, pickers, releases,
               userdata)
from .palette import Palette

DAY = 24 * 60 * 60


class Features:
    """Mixed into Window."""

    def feature_actions(self):
        return {
            "split-down": lambda: self.split_view(vertical=True),
            "zoom-pane": self.enlarge_pane,
            "swap-panes": self.swap_panes,
            "resize-left": lambda: self.resize_pane(True, -1),
            "resize-right": lambda: self.resize_pane(True, 1),
            "resize-up": lambda: self.resize_pane(False, -1),
            "resize-down": lambda: self.resize_pane(False, 1),
            "duplicate-tab": self.duplicate_tab,
            "tab-duplicate": lambda: self.duplicate_tab(
                self.tabs.target_page()),
            "pin-tab": self.pin_tab,
            "tab-pin": lambda: self.pin_tab(self.tabs.target_page()),
            "move-tab-left": lambda: self.tabs.reorder(-1),
            "move-tab-right": lambda: self.tabs.reorder(1),
            "save-group": self.save_group,
            "save-output": self.save_output,
            "export-html": lambda: self.save_output(html=True),
            "copy-command": self.copy_command,
            "run-last": self.run_last,
            "previous-failure": lambda: self.jump_failure(-1),
            "next-failure": lambda: self.jump_failure(1),
            "save-command": self.save_last_command,
            "add-command": self.add_command,
            "history": self.show_history,
            "find-all": self.show_find_all,
            "select-mode": self.show_select_text,
            "default-terminal": self.make_default,
            "check-updates": lambda: self.check_releases(asked=True),
        }

    # Panes

    def split_view(self, vertical=False):
        if not self.tabs.current():
            return
        if self.tabs.split_view(self.environ, vertical=vertical) is None:
            self.notice.show_message("A tab holds up to four terminals")
        self._sync_actions()

    def enlarge_pane(self):
        split = self.tabs.current_split()
        if split and len(split.panes) > 1:
            self.notice.show_message("Pane enlarged" if split.toggle_enlarged()
                                     else "Panes restored")

    def swap_panes(self):
        split = self.tabs.current_split()
        if split and split.swap():
            self._remember()

    def resize_pane(self, horizontal, step):
        split = self.tabs.current_split()
        if split:
            split.resize(horizontal, step)

    def toggle_broadcast(self):
        split = self.tabs.current_split()
        if not split:
            return
        split.set_broadcast(not split.broadcast)
        self._sync_broadcast()
        self.notice.show_message(
            "Typing goes to every pane" if split.broadcast
            else "Typing goes to one pane")

    def _sync_broadcast(self):
        split = self.tabs.current_split()
        action = self.lookup_action("broadcast")
        if action:
            action.set_state(GLib.Variant.new_boolean(
                bool(split and split.broadcast)))

    # Tabs

    def duplicate_tab(self, page=None):
        page = page or self.tabs.view.get_selected_page()
        if page:
            split = page.get_child()
            self.open_tab(split.focused.directory(), title=split.custom_title)

    def pin_tab(self, page=None):
        page = page or self.tabs.view.get_selected_page()
        if page:
            pinned = self.tabs.toggle_pinned(page)
            self.notice.show_message("Tab pinned" if pinned
                                     else "Tab unpinned")

    def save_group(self):
        def done(name):
            tabs = self.snapshot()["tabs"]
            if userdata.save_group(name, tabs):
                self.notice.show_message(f"Group “{name}” saved")

        self.ask_text("Save Tab Group",
                      "The tabs in this window, to open again later.",
                      "Group name", done)

    def open_group(self, name):
        for tab in userdata.load()["groups"].get(name, []):
            self.tabs.open_saved(self.environ, tab)

    def remove_group(self, name):
        userdata.remove_group(name)
        self.notice.show_message(f"Group “{name}” removed")

    # Commands

    def copy_command(self):
        session = self.tabs.current()
        text = session.command_and_output() if session else None
        if text:
            session.clipboard().set(text)
            self.notice.show_message("Command and output copied")
        else:
            self.notice.show_message("No command output to copy")

    def type_command(self, text, enter=False):
        session = self.tabs.current()
        if session and not session.run_command(text, enter):
            self.notice.show_message("Wait for the prompt first")

    def _last_command(self):
        session = self.tabs.current()
        commands = session.commands if session else []
        return commands[-1]["text"] if commands else ""

    def run_last(self):
        text = self._last_command()
        if text:
            self.type_command(text, enter=True)
        else:
            self.notice.show_message("No command to run again")

    def jump_failure(self, direction):
        session = self.tabs.current()
        if session and not session.jump_failure(direction):
            self.notice.show_message(
                "No earlier failed command" if direction < 0
                else "No later failed command")

    def save_last_command(self):
        text = self._last_command()
        if not text:
            self.notice.show_message("No command to save")
        elif userdata.add_command(text):
            self.notice.show_message("Command saved")
        else:
            self.notice.show_message("Already saved")

    def add_command(self):
        def done(text):
            self.notice.show_message("Command saved" if userdata.add_command(
                text) else "Already saved")

        self.ask_text("Add Saved Command",
                      "Find it later in the command palette.", "Command", done,
                      limit=2000)

    def history_entries(self):
        session = self.tabs.current()
        if not session:
            return []
        # This terminal first, then the other open ones, then the history file
        # (which most shells only write when they close).
        panes = [session] + [p for w in self.all_windows()
                             for p in w.tabs.sessions() if p is not session]
        seen = [c["text"] for pane in panes
                for c in reversed(pane.commands) if c["text"]]
        seen += userdata.shell_history(session.shell)
        unique = list(dict.fromkeys(seen))[:500]
        return [("History", text, lambda t=text: self.type_command(t))
                for text in unique]

    def show_history(self):
        if self.get_visible_dialog() is None:
            entries = self.history_entries()
            if not entries:
                self.notice.show_message("No command history yet")
                return
            Palette(self, entries, title="Command History",
                    placeholder="Search history").present(self)

    def palette_extras(self):
        """Palette entries that depend on what the user has saved or has."""
        data = userdata.load()
        entries = []
        for text in data["commands"]:
            entries.append(("Saved commands", f"Run: {text}",
                            lambda t=text: self.type_command(t)))
            entries.append(("Saved commands", f"Remove saved command: {text}",
                            lambda t=text: userdata.remove_command(t)))
        for name in data["groups"]:
            entries.append(("Tab groups", f"Open group: {name}",
                            lambda n=name: self.open_group(n)))
            entries.append(("Tab groups", f"Remove group: {name}",
                            lambda n=name: self.remove_group(n)))
        for name, kind, command in containers.find():
            entries.append(("Containers", f"Open {kind} container: {name}",
                            lambda c=command, n=name: self.open_tab(
                                None, c, n)))
        return entries

    # Text

    def save_output(self, html=False):
        session = self.tabs.current()
        if not session or self.get_visible_dialog() is not None:
            return
        text = session.output_text(html)  # as it is now, not after the dialog
        chooser = Gtk.FileDialog(
            title="Export as HTML" if html else "Save Output",
            initial_name="terminal-output." + ("html" if html else "txt"),
            initial_folder=Gio.File.new_for_path(session.directory()))

        def chosen(dialog, result):
            try:
                target = dialog.save_finish(result)
            except GLib.Error:
                return  # cancelled
            self.write_output(target.get_path(), text)

        chooser.save(self, None, chosen)

    def write_output(self, path, text):
        try:
            with open(path, "w", encoding="utf-8") as handle:
                handle.write(text)
        except (OSError, TypeError) as error:
            self._message("Could not save", str(error))
            return False
        self.notice.show_message("Output saved")
        return True

    def show_find_all(self):
        if self.get_visible_dialog() is None:
            pickers.FindAll(self).present()

    def show_select_text(self):
        session = self.tabs.current()
        if session and self.get_visible_dialog() is None:
            pickers.select_text(self, session.all_text())

    # The app

    def ask_text(self, heading, body, placeholder, done, limit=40):
        if self.get_visible_dialog() is not None:
            return
        entry = Gtk.Entry(placeholder_text=placeholder, max_length=limit,
                          activates_default=True)
        entry.update_property([Gtk.AccessibleProperty.LABEL], [placeholder])
        dialog = Adw.AlertDialog(heading=heading, body=body, extra_child=entry)
        dialog.add_response("cancel", "Cancel")
        dialog.add_response("save", "Save")
        dialog.set_response_appearance("save", Adw.ResponseAppearance.SUGGESTED)
        dialog.set_default_response("save")
        dialog.set_close_response("cancel")

        def answered(_dialog, response):
            text = entry.get_text().strip()
            if response == "save" and text:
                done(text)

        dialog.connect("response", answered)
        dialog.present(self)
        dialog.set_focus(entry)

    def make_default(self):
        def yes():
            try:
                defaultterm.set_default()
            except (OSError, UnicodeError) as error:
                self._message("Could not change it", str(error))
                return
            worked = defaultterm.took_effect()
            if worked:
                self.notice.show_message("Set as your default terminal")
            elif worked is None:
                self._message(
                    "Added to your terminal list",
                    "Could not check that your desktop will use it, because "
                    "xdg-terminal-exec did not answer.")
            else:
                self._message(
                    "Not the default yet",
                    f"Your lists name {identity.NAME}, but the system still "
                    f"picks {defaultterm.current()}.")

        self.confirm(
            "Use as default terminal?",
            f"This puts {identity.NAME} first in your terminal lists in "
            "~/.config. Your other terminals stay installed.", yes,
            label="Set as Default")

    def check_releases(self, asked=False):
        def done(tag):
            if tag and releases.is_newer(tag):
                self.banner_release(tag)
            elif asked:
                self.notice.show_message(
                    "You have the newest version" if tag
                    else "Could not check for updates")

        releases.check(done)

    def banner_release(self, tag):
        def answered(_dialog, response):
            if response == "open":
                Gtk.UriLauncher.new(releases.PAGE).launch(self, None, None)

        if self.get_visible_dialog() is not None:
            self.notice.show_message(f"Version {tag.lstrip('v')} is available")
            return
        dialog = Adw.AlertDialog(
            heading=f"Version {tag.lstrip('v')} is available",
            body="Download it from the releases page, then install it from "
                 "this terminal.")
        dialog.add_response("later", "Later")
        dialog.add_response("open", "Open Releases")
        dialog.set_close_response("later")
        dialog.connect("response", answered)
        dialog.present(self)

    def check_releases_daily(self):
        data = userdata.load()
        if (not data["update_check"]
                or os.environ.get("SLASH_TERMINAL_NO_UPDATE_CHECK")
                or time.time() - data["last_check"] < DAY):
            return False
        userdata.set_value("last_check", time.time())
        self.check_releases()
        return True

    def toggle_update_check(self):
        value = not userdata.load()["update_check"]
        userdata.set_value("update_check", value)
        self.lookup_action("auto-update-check").set_state(
            GLib.Variant.new_boolean(value))
        self.notice.show_message("Daily update check on" if value
                                 else "Daily update check off")
