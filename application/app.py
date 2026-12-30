"""Application object and command line."""

import json
import os
import signal
import sys

from gi.repository import Adw, Gio, GLib, Gtk

from . import identity, integration, shortcuts, store, theme, update
from .window import Window

USAGE = f"""Usage: {identity.SLUG} [options] [-- command [args...]]

  -w, --working-directory DIR  start in DIR (default: your home directory)
  -e, -x, --                   run the command that follows instead of a shell
      --tab                    open in a new tab of the current window
      --split right|down       open beside or below the current terminal
      --title NAME             name the tab
      --toggle                 show the window, or minimise it if in front
      --version                print the version
  -h, --help                   show this help
"""


def restore_env(environ):
    """Put back the variables main.py set aside before GTK started."""
    environ = dict(environ)
    environ.update(json.loads(environ.pop("SLASH_TERMINAL_SAVED_ENV", "{}")))
    return environ


SEPARATORS = ("--", "-e", "-x", "--execute")
# GLib silently drops "--" unless something after it starts with a dash, which
# would turn "-- top" into an unknown option. This marker keeps it in place.
MARKER = "-slash-command"


def protect(argv):
    """The arguments as they must be handed to GLib."""
    index = 1
    while index < len(argv):
        if argv[index] in SEPARATORS:
            return argv[:index] + ["--", MARKER] + argv[index + 1:]
        # the value of an option is not a separator, whatever it looks like
        takes = argv[index] in ("-w", "--working-directory", "--split",
                                "--title")
        index += 2 if takes else 1
    return list(argv)


def parse_args(args):
    """Return (directory, command, options). Raise ValueError if bad."""
    directory, command = None, None
    options = {"tab": False, "split": None, "title": "", "toggle": False}
    index = 0
    while index < len(args):
        arg = args[index]
        name, equals, value = arg.partition("=")
        if arg in SEPARATORS:
            command = args[index + 1:]
            if command[:1] == [MARKER]:
                command = command[1:]
            command = command or None
            break
        if name in ("-w", "--working-directory", "--split", "--title"):
            if not equals:
                if index + 1 >= len(args):
                    raise ValueError(f"{name} needs a value")
                index += 1
                value = args[index]
            if name == "--split":
                if value not in ("right", "down"):
                    raise ValueError("--split takes right or down")
                options["split"] = value
            elif name == "--title":
                options["title"] = value[:60]
            else:
                directory = value
        elif arg in ("--tab", "--toggle"):
            options[arg[2:]] = True
        elif arg != "--new-window":
            raise ValueError(f"unknown option: {arg}")
        index += 1
    return directory, command, options


class Application(Adw.Application):
    def __init__(self):
        super().__init__(application_id=identity.APP_ID,
                         flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE)
        self.environ = restore_env(os.environ)
        self._save_source = 0
        self._saved = None
        self._frozen = False  # set once the saved tabs must not change
        self._remembering = False  # a window worth saving has existed
        self._closed = []  # recently closed tabs, newest last
        self._closed_windows = []
        self._alerted = set()  # terminals already reported as waiting
        self._version_seen = update.fingerprint()
        self.updated = False

    def do_startup(self):
        Adw.Application.do_startup(self)
        GLib.set_application_name(identity.NAME)
        Gtk.Window.set_default_icon_name(identity.APP_ID)
        theme.install()
        integration.hold()
        GLib.timeout_add_seconds(3, self.check_for_update)
        GLib.timeout_add_seconds(2, self.check_passwords)
        GLib.timeout_add_seconds(20, self._check_releases)
        for name, handler in (("new-window", self._new_window_here),
                              ("quit", self._request_quit),
                              ("reopen-window", self.reopen_window)):
            action = Gio.SimpleAction.new(name, None)
            action.connect("activate", lambda _a, _p, run=handler: run())
            self.add_action(action)
        show = Gio.SimpleAction.new("show-tab", GLib.VariantType.new("u"))
        show.connect("activate", lambda _a, p: any(
            w.show_session(p.get_uint32()) for w in self._windows()))
        self.add_action(show)
        shortcuts.register(self)
        for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, number, self._terminate)

    def do_command_line(self, command_line):
        try:
            directory, command, options = parse_args(
                command_line.get_arguments()[1:])
        except ValueError as error:
            command_line.printerr_literal(f"{error}\n{USAGE}")
            return 2
        caller_cwd = command_line.get_cwd()
        if directory and caller_cwd:
            directory = os.path.join(caller_cwd, os.path.expanduser(directory))
        # A second launch is handled here, so use that caller's environment.
        environ = dict(item.split("=", 1) for item in
                       (command_line.get_environ() or []) if "=" in item)
        environ = restore_env(environ) if environ else self.environ
        self._run_options(environ, directory, command, options)
        return 0

    def _run_options(self, environ, directory, command, options):
        if options["toggle"] and self._windows():
            self.toggle_window()
            return
        plain = not directory and not command and not options["title"]
        window = self._front_window()
        if window and options["split"]:
            session = window.tabs.split_view(
                environ, directory, options["split"] == "down", command)
            if session is not None:
                window.present()
                return
        if window and (options["tab"] or options["split"]):
            window.tabs.open(environ, directory, command, options["title"])
            window.present()
        elif not (plain and not self._windows() and self.restore(environ)):
            window = self.open_window(environ, directory, command,
                                      persist=not directory and not command)
            if options["title"]:
                window.tabs.set_title(window.tabs.view.get_selected_page(),
                                      options["title"])

    def _front_window(self):
        active = self.get_active_window()
        windows = self._windows()
        return active if active in windows else (windows[-1] if windows
                                                 else None)

    def toggle_window(self):
        window = self._front_window()
        if window.is_active():
            window.minimize()
        else:
            window.unminimize()
            window.present()

    def open_window(self, environ, directory=None, command=None, persist=True):
        window = self._make_window(environ, persist)
        window.open_tab(directory, command)
        window.present()
        return window

    def _make_window(self, environ, persist):
        if persist:
            self._remembering = True
            self._frozen = False
        window = Window(self, environ, persist)
        window.banner.set_revealed(self.updated)
        return window

    # Closed tabs

    def remember_closed(self, tab):
        self._closed = (self._closed + [tab])[-10:]

    def take_closed(self):
        return self._closed.pop() if self._closed else None

    def reopen_window(self):
        if not self._closed_windows:
            window = self._front_window()
            if window:
                window.notice.show_message("No closed window to reopen")
            return
        self._open_layout(self.environ, self._closed_windows.pop(), True)

    # Password prompts out of view

    def check_passwords(self):
        for window in self._windows():
            for page in window.tabs.pages():
                split = page.get_child()
                seen = (window.is_active()
                        and split is window.tabs.current_split())
                for pane in split.panes:
                    if not pane.waiting_for_password():
                        self._alerted.discard(pane.number)
                    elif not seen and pane.number not in self._alerted:
                        self._alerted.add(pane.number)
                        self._notify_password(split, pane)
        return GLib.SOURCE_CONTINUE

    def _notify_password(self, split, pane):
        notification = Gio.Notification.new("Waiting for a password")
        notification.set_body(split.label())
        notification.set_icon(Gio.ThemedIcon.new(identity.APP_ID))
        notification.set_default_action_and_target(
            "app.show-tab", GLib.Variant.new_uint32(pane.number))
        self.send_notification(f"password-{pane.number}", notification)

    def _check_releases(self):
        window = self._front_window()
        if window:
            window.check_releases_daily()
        return GLib.SOURCE_REMOVE

    # Updates

    def check_for_update(self):
        current = update.fingerprint()
        if current and current != self._version_seen and not self.updated:
            self.updated = True
            for window in self._windows():
                window.banner.set_revealed(True)
        return GLib.SOURCE_CONTINUE

    def restart(self, window):
        def now():
            self.save_now()
            self._frozen = True
            update.relaunch_after_exit(self.environ)
            for each in self._windows():
                each.destroy_now()
            self.quit()

        if any(w.busy_count() for w in self._windows()):
            window.ask_to_close(
                f"Restart {identity.NAME}?",
                "Tabs and folders come back. Running processes will be ended.",
                now, "Restart")
        else:
            now()

    def restore(self, environ):
        """Open the tabs from last time. False if there are none."""
        saved = store.load()
        for layout in saved:
            self._open_layout(environ, layout, True)
        return bool(saved)

    def _open_layout(self, environ, layout, persist):
        window = self._make_window(environ, persist)
        window.set_default_size(layout["width"], layout["height"])
        for tab in layout["tabs"]:
            window.tabs.open_saved(environ, tab)
        window.tabs.select(min(layout["selected"], len(layout["tabs"]) - 1))
        window.present()
        GLib.timeout_add(400, window.tabs.show_selected)
        return window

    # Remembering tabs

    def schedule_save(self):
        """Save soon, so a freeze or power cut loses very little."""
        if not self._save_source and not self._frozen and self._remembering:
            self._save_source = GLib.timeout_add(1500, self._save_later)

    def _save_later(self):
        self._save_source = 0
        self.save_now()
        return GLib.SOURCE_REMOVE

    def save_now(self):
        if self._frozen or not self._remembering:
            return
        layouts = [w.snapshot() for w in self._windows() if w.persist]
        layouts = [layout for layout in layouts if layout["tabs"]]
        if layouts == self._saved:
            return
        self._saved = layouts
        if layouts:
            store.save(layouts)
        else:
            store.forget()

    def window_closing(self, window):
        layout = window.snapshot()
        if layout["tabs"]:
            self._closed_windows = (self._closed_windows + [layout])[-5:]
        others = [w for w in self._windows()
                  if w is not window and w.persist and w.tabs.sessions()]
        if window.persist and not others:
            # The last one: keep its tabs, or forget them if it has none left.
            self.save_now()
            self._frozen = True

    def forget_tabs(self):
        self._frozen = True
        self._saved = None
        store.forget()

    def do_shutdown(self):
        if self._save_source:
            GLib.source_remove(self._save_source)
            self._save_source = 0
        for window in self._windows():
            window.tabs.close_all()
        integration.release()
        Adw.Application.do_shutdown(self)

    def _windows(self):
        return [w for w in self.get_windows() if isinstance(w, Window)]

    def _new_window_here(self):
        active = self.get_active_window()
        directory, environ, persist = None, self.environ, True
        if isinstance(active, Window):
            persist = active.persist
            session = active.tabs.current()
            directory = session.directory() if session else None
            environ = active.environ
        self.open_window(environ, directory, persist=persist)

    def _request_quit(self):
        windows = self._windows()
        busy = sum(w.busy_count() for w in windows)

        def finish():
            self.save_now()
            self._frozen = True
            for window in windows:
                window.destroy_now()
            self.quit()

        if busy and windows:
            target = self.get_active_window()
            if not isinstance(target, Window):
                target = windows[0]
            what = ("1 running process" if busy == 1
                    else f"{busy} tabs with running processes")
            target.ask_to_close(f"Quit {identity.NAME}?",
                                f"Quitting will end {what}.", finish)
        else:
            finish()

    def _terminate(self):  # includes logging out and shutting down
        self.save_now()
        self._frozen = True
        for window in self._windows():
            window.destroy_now()
        self.quit()
        return GLib.SOURCE_REMOVE


def run(argv=None):
    argv = sys.argv if argv is None else argv
    for arg in argv[1:]:
        if arg in ("--", "-e", "-x", "--execute"):
            break
        if arg in ("-h", "--help"):
            print(USAGE, end="")
            return 0
        if arg == "--version":
            print(f"{identity.NAME} {identity.VERSION}")
            return 0
    return None
