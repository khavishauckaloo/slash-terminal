"""Choosing this app as the preferred terminal, for this user only.

xdg-terminal-exec reads a list per desktop, such as
ubuntu-xdg-terminals.list, before the general xdg-terminals.list. The entry
has to go in both, or a desktop list naming another terminal wins.
"""

import os
import shutil
import subprocess
from pathlib import Path

from . import identity

GENERAL = "xdg-terminals.list"
ENTRY = f"{identity.APP_ID}.desktop"


def config_home():
    return Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")


def desktop_names():
    names = os.environ.get("XDG_CURRENT_DESKTOP", "").lower().split(":")
    return [n for n in names if n and "/" not in n]


def targets():
    """The lists that must name this app: this desktop's, others, general."""
    config = config_home()
    names = desktop_names()
    wanted = [config / f"{names[0]}-{GENERAL}"] if names else []
    wanted += [config / f"{name}-{GENERAL}" for name in names[1:]
               if (config / f"{name}-{GENERAL}").is_file()]
    return wanted + [config / GENERAL]


def _lines(path):
    try:
        return path.read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return []


def set_default():
    """Put this app first in each list. Raises OSError or UnicodeError."""
    for path in targets():
        others = [line for line in _lines(path) if line != ENTRY]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("\n".join([ENTRY] + others) + "\n", encoding="utf-8")


def forget():
    """Take this app out of every list in the user's configuration."""
    for path in config_home().glob(f"*{GENERAL}"):
        try:
            lines = _lines(path)
            if ENTRY not in lines:
                continue
            rest = [line for line in lines if line != ENTRY]
            if rest:
                path.write_text("\n".join(rest) + "\n", encoding="utf-8")
            else:
                path.unlink()
        except (OSError, UnicodeError):
            continue


def current():
    """The terminal the system would open now, or None if it cannot say."""
    tool = shutil.which("xdg-terminal-exec")
    if not tool:
        return None
    try:
        result = subprocess.run([tool, "--print-id"], capture_output=True,
                                text=True, timeout=5)
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return None
    if result.returncode != 0:
        return None
    return result.stdout.strip() or None


def took_effect():
    """True or False, or None when it cannot be checked."""
    chosen = current()
    if chosen is None:
        return None
    return chosen.split(":")[0] == ENTRY


def main(args):
    if args == ["set"]:
        set_default()
        if took_effect() is False:
            print(f"Added to your lists, but {current()} still opens first.")
            return 1
        print("Slash Terminal is now your preferred terminal.")
        return 0
    if args == ["unset"]:
        forget()
        return 0
    print("Usage: default-terminal.sh set|unset")
    return 2
