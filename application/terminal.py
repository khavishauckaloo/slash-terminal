"""One terminal session: a VTE widget, its PTY and its shell."""

import itertools
import os
import pwd
import re
import shlex
import signal
import termios
import time

from gi.repository import Gdk, Gio, GLib, GObject, Gtk, Vte

from . import integration, menu, paths, theme

# PCRE2 compile flags used for plain-text search.
_PCRE2_CASELESS = 0x00000008
_PCRE2_MULTILINE = 0x00000400
_PCRE2_UTF = 0x00080000

# Variables that describe whichever terminal launched us, not this one.
_STALE_ENV = ("COLUMNS", "LINES", "TERM", "TERMCAP", "WINDOWID", "VTE_VERSION",
              "TERM_PROGRAM", "TERM_PROGRAM_VERSION", "GNOME_TERMINAL_SCREEN",
              "GNOME_TERMINAL_SERVICE", "PTYXIS_PROFILE", "PTYXIS_VERSION")

# Sent by the files in shell/ so the app knows when commands start and end.
_MARK = "vte.ext.slash."
for _name in ("run", "ok", "fail", "prompt"):
    Vte.install_termprop(_MARK + _name, Vte.PropertyType.VALUELESS,
                         Vte.PropertyFlags.NONE)
Vte.install_termprop(_MARK + "status", Vte.PropertyType.UINT,
                     Vte.PropertyFlags.NONE)
Vte.install_termprop(_MARK + "command", Vte.PropertyType.DATA,
                     Vte.PropertyFlags.NONE)

# A file or folder path, perhaps followed by :line
PATH_PATTERN = (r"(?:~|\.{1,2})?/[\w.+@%=-]+(?:/[\w.+@%=-]+)*/?(?::\d+)?"
                r"|[\w+@=-]+(?:/[\w.+@=-]+)*\.[A-Za-z0-9]{1,8}(?::\d+)?")

LINK_PATTERN = (r"(?:https?|ftp)://[^\s<>\"'`]*[^\s<>\"'`.,;:!?)\]}]"
                r"|mailto:[^\s<>\"'`]*[^\s<>\"'`.,;:!?)\]}]")
# Other schemes, such as file:, could start a program with one click.
LINK_SCHEMES = ("http", "https", "ftp", "mailto")
# Programs that use the mouse and keys themselves.
FULL_SCREEN_PROGRAMS = {"tmux", "screen", "vim", "vi", "vim.tiny", "nvim",
                        "nano", "emacs", "micro", "hx", "less", "man", "htop",
                        "btop", "mc"}

_numbers = itertools.count(1)


def user_shell(environ):
    """The login shell from the account database, then $SHELL, then sh."""
    try:
        shell = pwd.getpwuid(os.getuid()).pw_shell
    except KeyError:
        shell = ""
    for candidate in (shell, environ.get("SHELL", ""), "/bin/sh"):
        if candidate and os.access(candidate, os.X_OK):
            return candidate
    return "/bin/sh"


def session_members(leader):
    """PIDs whose session leader is `leader` (the shell and what it started)."""
    members = []
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/stat", "rb") as handle:
                fields = handle.read().rsplit(b")", 1)[1].split()
        except (OSError, IndexError):
            continue
        if int(fields[3]) == leader and fields[0] != b"Z":
            members.append(int(entry))
    return members


class TerminalSession(Gtk.Overlay):
    """Emits `changed` when the label may differ and `exited` when done."""

    __gsignals__ = {
        "changed": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "exited": (GObject.SignalFlags.RUN_FIRST, None, ()),
        "command-finished": (GObject.SignalFlags.RUN_FIRST, None,
                             (bool, float)),
        "zoom": (GObject.SignalFlags.RUN_FIRST, None, (int,)),
        "paste-request": (GObject.SignalFlags.RUN_FIRST, None, (bool,)),
        "typed": (GObject.SignalFlags.RUN_FIRST, None, (str,)),
    }

    def __init__(self, environ, cwd=None, command=None):
        super().__init__(hexpand=True, vexpand=True)
        self.add_css_class("terminal-area")
        self.pid = 0
        self.closed = False
        self.custom_title = ""
        self._needle = ""
        self._position = 0  # which matching line is selected, 0 if unknown
        self.number = next(_numbers)
        self.read_only = False
        self._started = None  # when the running command began
        self._prompts = []  # prompt texts seen, to find commands again
        self._prompt_source = 0
        self.commands = []  # finished commands: text, code, seconds, row
        self._pending = None  # the one that just ended, waiting for its row
        self._prompt_row = None  # where the present prompt is
        self._failure = None  # the failed command last jumped to
        self.ssh_host = None
        self.is_root = False
        self._case = False
        self._regex = False
        self._jumping = False
        self._scrolled = 0.0
        self.start_dir = cwd if cwd and os.path.isdir(cwd) else GLib.get_home_dir()
        self._refresh_source = 0

        self.vte = Vte.Terminal(hexpand=True, vexpand=True)
        theme.style_terminal(self.vte)
        self.vte.set_scrollback_lines(theme.SCROLLBACK_LINES)
        self.vte.set_scroll_on_keystroke(True)
        self.vte.set_scroll_on_output(False)
        self.vte.set_audible_bell(False)
        self.vte.set_allow_hyperlink(True)
        self.vte.set_mouse_autohide(True)
        self.vte.search_set_wrap_around(True)
        # One model for the life of the terminal. Handing VTE a different one
        # while its menu is opening crashes it, so only the items change.
        self._menu = menu.context_menu()
        self.vte.set_context_menu_model(self._menu)
        self.menu_link = None  # the link under the last right-click
        self.is_split = False
        self._prompt_height = 0
        self._click = None
        right = Gtk.GestureClick(
            button=3, propagation_phase=Gtk.PropagationPhase.CAPTURE)
        right.connect("pressed", lambda _g, _n, x, y:
                      setattr(self, "_click", (x, y)))
        self.vte.add_controller(right)
        self._after_command = False
        self._add_input_handling()

        scroller = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER)
        scroller.set_child(self.vte)
        self.set_child(scroller)

        # Shown only if the shell takes a noticeable moment to start.
        self._spinner = Gtk.Spinner(halign=Gtk.Align.CENTER,
                                    valign=Gtk.Align.CENTER, visible=False)
        self._spinner.add_css_class("loading")
        self.add_overlay(self._spinner)
        self._spinner_source = GLib.timeout_add(300, self._show_spinner)

        self._vte_handlers = [
            self.vte.connect("child-exited", self._on_child_exited),
            self.vte.connect("window-title-changed",
                             lambda *_: self.queue_refresh()),
            self.vte.connect("current-directory-uri-changed",
                             lambda *_: self.queue_refresh()),
            self.vte.connect("contents-changed", lambda *_: self.queue_refresh()),
            self.vte.connect("termprop-changed", self._on_mark),
            self.vte.connect("setup-context-menu", self._on_context_menu),
            self.vte.connect("commit", self._on_typed),
        ]

        self._spawn(environ, command)

    # Mouse and keys

    def _add_input_handling(self):
        tag = self.vte.match_add_regex(Vte.Regex.new_for_match(
            LINK_PATTERN, -1, _PCRE2_UTF | _PCRE2_MULTILINE), 0)
        self.vte.match_set_cursor_name(tag, "pointer")
        self._path_tag = self.vte.match_add_regex(Vte.Regex.new_for_match(
            PATH_PATTERN, -1, _PCRE2_UTF | _PCRE2_MULTILINE), 0)
        capture = Gtk.PropagationPhase.CAPTURE

        click = Gtk.GestureClick(button=1, propagation_phase=capture)
        click.connect("pressed", self._on_click)
        self.vte.add_controller(click)

        middle = Gtk.GestureClick(button=2, propagation_phase=capture)
        middle.connect("pressed", self._on_middle_click)
        self.vte.add_controller(middle)

        keys = Gtk.EventControllerKey(propagation_phase=capture)
        keys.connect("key-pressed", self._on_key)
        self.vte.add_controller(keys)

        scroll = Gtk.EventControllerScroll(
            flags=Gtk.EventControllerScrollFlags.VERTICAL,
            propagation_phase=capture)
        scroll.connect("scroll", self._on_scroll)
        self.vte.add_controller(scroll)

        drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
        drop.connect("drop", lambda _t, files, _x, _y:
                     self.insert_paths(files.get_files()))
        self.add_controller(drop)

    def _on_context_menu(self, _terminal, context):
        if context is None:  # closing; the menu's actions still need the link
            return
        # context.get_coordinates() crashes from Python, so use the click that
        # was noted below. The menu key has no click, and so no link.
        click, self._click = self._click, None
        self.prepare_menu(self.link_at(*click) if click else None)

    def prepare_menu(self, link):
        self.menu_link = link
        menu.update_context_menu(self._menu, self.is_split, bool(link))

    def link_at(self, x, y):
        uri = self.vte.check_hyperlink_at(x, y)
        if uri:
            return uri
        text, tag = self.vte.check_match_at(x, y)
        return None if tag == self._path_tag else text

    def path_at(self, x, y):
        """(path, line) for an existing file under the pointer, or None."""
        text, tag = self.vte.check_match_at(x, y)
        if not text or tag != self._path_tag:
            return None
        return paths.resolve(text, self.directory())

    def open_link(self, uri):
        if (GLib.uri_parse_scheme(uri) or "").lower() not in LINK_SCHEMES:
            return False
        Gtk.UriLauncher.new(uri).launch(self.get_root(), None, None)
        return True

    def _on_click(self, gesture, _presses, x, y):
        if gesture.get_current_event_state() & Gdk.ModifierType.CONTROL_MASK:
            uri = self.link_at(x, y)
            if uri and self.open_link(uri):
                gesture.set_state(Gtk.EventSequenceState.CLAIMED)
                return
            found = self.path_at(x, y)
            if found:
                paths.open_path(*found, window=self.get_root())
                gesture.set_state(Gtk.EventSequenceState.CLAIMED)

    def _on_middle_click(self, gesture, *_):
        if (self.get_settings().get_property("gtk-enable-primary-paste")
                and self.running_command() not in FULL_SCREEN_PROGRAMS):
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            self.emit("paste-request", True)

    def _on_key(self, _controller, keyval, _code, state):
        if (keyval in (Gdk.KEY_Insert, Gdk.KEY_KP_Insert)
                and state & Gdk.ModifierType.SHIFT_MASK
                and not state & Gdk.ModifierType.CONTROL_MASK):
            self.emit("paste-request", False)
            return True
        return False

    def _on_scroll(self, controller, _dx, dy):
        if not controller.get_current_event_state() & Gdk.ModifierType.CONTROL_MASK:
            return False
        self._scrolled += dy  # touchpads report fractions of a step
        while abs(self._scrolled) >= 1:
            direction = 1 if self._scrolled > 0 else -1
            self._scrolled -= direction
            self.emit("zoom", -direction)
        return True

    def insert_paths(self, files):
        """Type the paths of dropped files, quoted for the shell."""
        paths = [f.get_path() for f in files]
        words = " ".join(shlex.quote(p) for p in paths if p)
        if not words or self.read_only:
            return False
        self.vte.paste_text(words + " ")
        self.vte.grab_focus()
        return True

    # Commands as the shell reports them

    def _on_mark(self, _terminal, name):
        if not name.startswith(_MARK):
            return
        mark = name[len(_MARK):]
        if mark == "run":
            self._started = time.monotonic()
        elif mark in ("ok", "fail") and self._started is not None:
            self._after_command = True
            seconds = time.monotonic() - self._started
            self._started = None
            self._record(seconds, mark == "ok")
            self.emit("command-finished", mark == "ok", seconds)
        elif mark == "prompt" and not self._prompt_source:
            # The mark comes just before the prompt is drawn.
            self._prompt_source = GLib.timeout_add(150, self._note_prompt)

    def _record(self, seconds, ok):
        found, code = self.vte.get_termprop_uint(_MARK + "status")
        data = self.vte.get_termprop_data(_MARK + "command")
        text = bytes(data or b"").decode("utf-8", "replace").strip("\n")
        self._pending = {"text": text, "seconds": seconds,
                         "code": code if found else int(not ok),
                         "row": self._prompt_row}

    def _note_prompt(self):
        self._prompt_source = 0
        column, row = self.vte.get_cursor_position()
        text = self.vte.get_text_range_format(
            Vte.Format.TEXT, row, 0, row, column)[0] or ""
        text = text.strip("\n").rstrip()
        self.commands = [c for c in self.commands
                         if c["row"] is not None and c["row"] < row]
        if self._pending:
            if self._pending["row"] is not None and self._pending["row"] < row:
                self.commands = (self.commands + [self._pending])[-500:]
            self._pending = None
        self._prompt_row = row
        self._failure = None
        # A prompt can have several lines. Right after a command it follows a
        # blank line (or an empty screen), so it is measured only then.
        if self._after_command:
            self._after_command = False
            above = self.vte.get_text_range_format(
                Vte.Format.TEXT, max(0, row - 8), 0, row, column)[0] or ""
            height = 0
            for line in reversed(above.rstrip("\n").split("\n")):
                if not line.strip():
                    break
                height += 1
            self._prompt_height = height
        if text and text not in self._prompts:
            self._prompts = (self._prompts + [text])[-200:]
        return GLib.SOURCE_REMOVE

    def _on_typed(self, _terminal, text, _size):
        self._jumping = False
        self.emit("typed", text)

    def type_text(self, text):
        if not self.read_only and not self.closed:
            self.vte.feed_child(text.encode())

    def run_command(self, text, enter=False):
        """Type a command at the prompt. False if something else is in front."""
        if self.read_only or self.running_command():
            return False
        self.vte.paste_text(text)
        if enter:
            self.vte.feed_child(b"\r")
        self.vte.grab_focus()
        return True

    def jump_failure(self, direction):
        """Scroll to the previous (-1) or next (1) command that failed."""
        rows = [c["row"] for c in self.commands if c["code"] != 0]
        here = self._failure
        if direction < 0:
            rows = [r for r in rows if here is None or r < here]
        else:
            rows = [r for r in rows if here is not None and r > here]
        if not rows:
            return False
        self._failure = rows[-1] if direction < 0 else rows[0]
        self.scroll_to_row(self._failure)
        return True

    def scroll_to_row(self, row):
        adjustment = self.vte.get_vadjustment()
        bottom = adjustment.get_upper() - adjustment.get_page_size()
        cursor = self.vte.get_cursor_position()[1]
        rows = self.vte.get_row_count()
        first = max(0, cursor - rows + 1)  # top row of the screen
        adjustment.set_value(max(adjustment.get_lower(),
                                 min(bottom, bottom - (first - row))))

    def jump_command(self, direction):
        """Scroll to the previous (-1) or next (1) command."""
        if not self._prompts:
            return False
        choices = "|".join(GLib.Regex.escape_string(p, -1)
                           for p in self._prompts)
        self.vte.search_set_regex(Vte.Regex.new_for_search(
            f"^(?:{choices})", -1, _PCRE2_UTF | _PCRE2_MULTILINE), 0)
        self.vte.search_set_wrap_around(False)
        if not self._jumping:
            self.vte.unselect_all()
            adjustment = self.vte.get_vadjustment()
            adjustment.set_value(
                adjustment.get_upper() - adjustment.get_page_size())
            if direction < 0:  # the first match is the prompt being typed at
                self.vte.search_find_previous()
        find = (self.vte.search_find_previous if direction < 0
                else self.vte.search_find_next)
        found = find()
        self._jumping = True
        self.vte.search_set_wrap_around(True)
        return found

    def command_and_output(self):
        return self.last_output(with_command=True)

    def last_output(self, with_command=False):
        """What the last finished command printed, or None.

        With `with_command`, the line it was typed on is kept as well.
        """
        lines = self.all_text().split("\n")
        starts = [i for i, line in enumerate(lines)
                  if any(line.startswith(p) for p in self._prompts)]
        if len(starts) < 2:
            return None
        end = starts[-1] - max(0, self._prompt_height - 1)
        output = lines[starts[-2] + (0 if with_command else 1):end]
        while output and not output[-1].strip():
            output.pop()
        return "\n".join(output) or None

    def set_read_only(self, value):
        self.read_only = bool(value)
        self.vte.set_input_enabled(not self.read_only)
        self.queue_refresh()

    def reset_terminal(self, clear=False):
        """Repair the display; with `clear`, erase it and the scrollback."""
        self.vte.reset(True, clear)
        self.vte.search_set_wrap_around(True)
        if clear and self.pid and not self.read_only and not self.running_command():
            self.vte.feed_child(b"\x0c")  # ask the shell to redraw its prompt
        if clear:
            # Rows noted before no longer point at anything.
            self.commands, self._pending, self._prompt_row = [], None, None
            if not self._prompt_source:
                self._prompt_source = GLib.timeout_add(300, self._note_prompt)

    # Process lifecycle

    def _spawn(self, environ, command):
        env = {k: v for k, v in environ.items() if k not in _STALE_ENV}
        self.shell = user_shell(env)
        env["SHELL"] = self.shell
        env["COLORTERM"] = "truecolor"
        env["TERM"] = "xterm-256color"
        if command:
            argv = list(command)
        else:
            argv, env = integration.launch(self.shell, env)
        self.vte.spawn_async(
            Vte.PtyFlags.DEFAULT, self.start_dir, argv,
            [f"{k}={v}" for k, v in env.items()],
            GLib.SpawnFlags.SEARCH_PATH_FROM_ENVP,
            None, None, -1, None, self._on_spawned)

    def _on_spawned(self, _terminal, pid, error, *_):
        self._stop_spinner()
        if error is not None:
            message = f"\r\nCould not start the shell: {error.message}\r\n"
            self.vte.feed(message.encode())
            return
        self.pid = pid
        if self.closed:  # the tab was closed while the shell was starting
            self._hang_up()
        self.queue_refresh()

    def _show_spinner(self):
        self._spinner_source = 0
        self._spinner.set_visible(True)
        self._spinner.start()
        return GLib.SOURCE_REMOVE

    def _stop_spinner(self):
        if self._spinner_source:
            GLib.source_remove(self._spinner_source)
            self._spinner_source = 0
        self._spinner.stop()
        self._spinner.set_visible(False)

    def _on_child_exited(self, _terminal, _status):
        self.pid = 0
        if not self.closed:
            self.emit("exited")

    def _hang_up(self):
        """Do what closing a terminal does: SIGHUP the whole session."""
        if not self.pid:
            return
        for pid in session_members(self.pid):
            try:
                os.kill(pid, signal.SIGHUP)
                os.kill(pid, signal.SIGCONT)  # wake stopped jobs so they exit
            except (ProcessLookupError, PermissionError):
                pass  # already gone, or owned by another user (sudo)

    def close(self):
        if self.closed:
            return
        self.closed = True
        self._stop_spinner()
        for name in ("_refresh_source", "_prompt_source"):
            if getattr(self, name):
                GLib.source_remove(getattr(self, name))
                setattr(self, name, 0)
        self._hang_up()
        # The PTY closes when the widget is disposed. Do not detach it by hand
        # with set_pty(None): VTE 0.84 crashes. Dropping our handlers breaks the
        # reference cycle so the widget can be freed.
        for handler in self._vte_handlers:
            self.vte.disconnect(handler)
        self._vte_handlers = []

    # State

    def foreground_pid(self):
        pty = self.vte.get_pty()
        if not self.pid or pty is None:
            return 0
        try:
            return os.tcgetpgrp(pty.get_fd())
        except OSError:
            return 0

    def running_command(self):
        """Name of the program in front of the shell, or None at the prompt."""
        group = self.foreground_pid()
        if group <= 0 or group == self.pid:
            members = []
        else:
            members = [group]
        if not members:
            return None
        try:
            with open(f"/proc/{group}/comm", encoding="utf-8",
                      errors="replace") as handle:
                # tmux calls itself "tmux: client"
                return handle.read().strip().split(":")[0]
        except OSError:
            return "a process"

    def who(self):
        """Note whether the program in front is an ssh session or runs as root."""
        name = self.running_command()
        host, root = None, False
        if name:
            group = self.foreground_pid()
            try:
                root = os.getuid() != 0 and (
                    name in ("sudo", "su", "doas", "pkexec")
                    or os.stat(f"/proc/{group}").st_uid == 0)
                if name in ("ssh", "mosh-client"):
                    with open(f"/proc/{group}/cmdline", "rb") as handle:
                        words = handle.read().decode(errors="replace").split("\0")
                    host = paths.ssh_host(words[1:])
            except OSError:
                pass
        self.ssh_host, self.is_root = host, bool(root)

    def waiting_for_password(self):
        """True while a program reads a line without showing what is typed."""
        pty = self.vte.get_pty()
        if pty is None or not self.running_command():
            return False
        try:
            flags = termios.tcgetattr(pty.get_fd())[3]
        except termios.error:
            return False
        return bool(flags & termios.ICANON) and not flags & termios.ECHO

    def output_text(self, html=False):
        """Everything kept, as text or as HTML with its colours."""
        if not html:
            return self.all_text().rstrip("\n") + "\n"
        adjustment = self.vte.get_vadjustment()
        cursor = self.vte.get_cursor_position()[1]
        kept = int(adjustment.get_upper() - adjustment.get_lower())
        body = self.vte.get_text_range_format(
            Vte.Format.HTML, max(0, cursor - kept), 0,
            cursor + self.vte.get_row_count(), self.vte.get_column_count())[0]
        return ('<!doctype html>\n<meta charset="utf-8">\n'
                '<body style="background:#131313;color:#eeeeee">\n'
                + (body or "") + "\n")

    def has_jobs(self):
        """True if closing would end something besides an idle shell."""
        return bool(self.pid) and any(
            p != self.pid for p in session_members(self.pid))

    def directory(self):
        # The shell reports its folder at each prompt. While a command runs
        # that report can be old (`cd x; make`), so ask the system instead.
        uri = self.vte.get_current_directory_uri()
        if uri and not self.running_command():
            path = Gio.File.new_for_uri(uri).get_path()
            if path:
                return path
        try:
            return os.readlink(f"/proc/{self.pid}/cwd") if self.pid else self.start_dir
        except OSError:
            return self.start_dir

    def automatic_label(self):
        self.who()
        command = self.running_command()
        if command:
            if self.ssh_host:
                return f"ssh: {self.ssh_host}"
            if command in ("ssh", "tmux", "screen", "mosh-client"):
                return self.vte.get_window_title() or command
            return command
        path = self.directory()
        home = GLib.get_home_dir()
        if path == home:
            return "~"
        if path.startswith(home + os.sep):
            path = "~" + path[len(home):]
        parts = path.split(os.sep)
        return os.sep.join(parts[-2:]) if len(parts) > 3 else path

    def queue_refresh(self):
        """Coalesce bursts of output into one label update (no polling)."""
        if not self._refresh_source and not self.closed:
            self._refresh_source = GLib.timeout_add(200, self._refresh)

    def _refresh(self):
        self._refresh_source = 0
        self.emit("changed")
        return GLib.SOURCE_REMOVE

    # Commands

    def search(self, text, case=False, regex=False):
        """Start a new search from the newest output."""
        self._needle = text
        self._case, self._regex = case, regex
        if text and regex:
            try:
                re.compile(text)
            except re.error:
                self._needle = ""
                self.vte.search_set_regex(None, 0)
                return None  # not a finished expression yet
        self._position = 0
        self._jumping = False
        self.vte.unselect_all()
        if not text:
            self.vte.search_set_regex(None, 0)
            return False
        try:
            self._use_needle()
        except GLib.Error:
            self._needle = ""
            return None
        adjustment = self.vte.get_vadjustment()
        adjustment.set_value(adjustment.get_upper() - adjustment.get_page_size())
        found = self.vte.search_find_previous()
        if found:
            self._position = self.match_count()[1]
        return found

    def _use_needle(self):
        pattern = (self._needle if self._regex
                   else GLib.Regex.escape_string(self._needle, -1))
        flags = _PCRE2_UTF | _PCRE2_MULTILINE
        if not self._case:
            flags |= _PCRE2_CASELESS
        self.vte.search_set_regex(
            Vte.Regex.new_for_search(pattern, -1, flags), 0)

    def _step(self, find, offset):
        if self._jumping and self._needle:  # jumping replaced the expression
            self._jumping = False
            self._use_needle()
        found = find()
        lines = self.match_count()[1]
        if found and self._position and lines:
            self._position = (self._position - 1 + offset) % lines + 1
        return found

    def find_next(self):
        return self._step(self.vte.search_find_next, 1)

    def find_previous(self):
        return self._step(self.vte.search_find_previous, -1)

    def all_text(self):
        """Scrollback and screen, with wrapped lines joined."""
        # The scrollbar counts from 0 but the text rows do not, so work
        # backwards from the cursor, which is reported in text rows.
        adjustment = self.vte.get_vadjustment()
        cursor = self.vte.get_cursor_position()[1]
        kept = int(adjustment.get_upper() - adjustment.get_lower())
        rows = self.vte.get_row_count()
        text = self.vte.get_text_range_format(
            Vte.Format.TEXT, max(0, cursor - kept), 0,
            cursor + rows, self.vte.get_column_count())[0]
        return text or ""

    def match_count(self):
        """(occurrences, lines that contain one). VTE steps line by line."""
        if not self._needle:
            return 0, 0
        pattern = re.compile(
            self._needle if self._regex else re.escape(self._needle),
            0 if self._case else re.IGNORECASE)
        counts = [sum(1 for m in pattern.finditer(line) if m.group())
                  for line in self.all_text().split("\n")]
        return sum(counts), sum(1 for c in counts if c)

    def match_position(self):
        return self._position

    def copy(self):
        """Copy the selection. False if there was nothing selected."""
        if not self.vte.get_has_selection():
            return False
        self.vte.copy_clipboard_format(Vte.Format.TEXT)
        return True

    def paste_text(self, text):
        self.vte.paste_text(text)

    def select_all(self):
        self.vte.select_all()

    def clear_scrollback(self):
        self.vte.feed(b"\x1b[3J")

    def clipboard(self, primary=False):
        return (self.vte.get_primary_clipboard() if primary
                else self.vte.get_clipboard())
