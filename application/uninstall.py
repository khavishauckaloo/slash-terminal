"""Remove the app from inside the app."""

import os
import shutil
from pathlib import Path

from gi.repository import Gio, GLib

from . import defaultterm, identity, store, userdata

APP_DIR = Path(__file__).resolve().parent.parent
PACKAGE_DIR = Path("/usr/share") / identity.SLUG
PACKAGE_COMMAND = ["pkexec", "apt-get", "remove", "--yes", identity.SLUG]


def data_home():
    return Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")


def kind():
    """'package' (.deb), 'user' (install.sh) or None (run from source)."""
    if APP_DIR == PACKAGE_DIR:
        return "package"
    if APP_DIR == (data_home() / identity.SLUG).resolve():
        return "user"
    return None


def _remove_user_files():
    data = data_home()
    for path in (
            Path.home() / ".local/bin" / identity.SLUG,
            data / "applications" / f"{identity.APP_ID}.desktop",
            data / "metainfo" / f"{identity.APP_ID}.metainfo.xml",
            data / "icons/hicolor/scalable/apps" / f"{identity.APP_ID}.svg",
            data / "nautilus-python/extensions/slash_terminal.py"):
        path.unlink(missing_ok=True)
    shutil.rmtree(data / identity.SLUG)
    icons = data / "icons/hicolor"
    if icons.is_dir():
        os.utime(icons)


def run(done):
    """Uninstall, then call done(ok, message). message is None if cancelled."""
    if kind() == "user":
        try:
            defaultterm.forget()
            _remove_user_files()
            store.forget()
            userdata.forget()
        except OSError as error:
            done(False, str(error))
            return
        done(True, "")
        return

    def finished(process, result):
        try:
            _, _, errors = process.communicate_utf8_finish(result)
        except GLib.Error as error:
            done(False, error.message)
            return
        status = process.get_exit_status() if process.get_if_exited() else -1
        if status == 0:
            defaultterm.forget()
            store.forget()
            userdata.forget()
            done(True, "")
        elif status == 126:  # the password prompt was dismissed
            done(False, None)
        else:
            last = (errors or "").strip().splitlines()[-1:]
            done(False, last[0] if last else f"apt-get ended with {status}")

    try:
        process = Gio.Subprocess.new(
            PACKAGE_COMMAND,
            Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_PIPE)
    except GLib.Error as error:
        done(False, error.message)
        return
    process.communicate_utf8_async(None, None, finished)
