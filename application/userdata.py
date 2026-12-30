"""Things the user chose to keep: saved commands, tab groups and switches."""

import json
import os
from pathlib import Path

from . import identity


def path():
    base = os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config"
    return Path(base) / identity.SLUG / "saved.json"


def forget():
    """Delete the saved commands and groups."""
    try:
        path().unlink(missing_ok=True)
        path().parent.rmdir()
    except OSError:
        pass


def load():
    try:
        data = json.loads(path().read_text(encoding="utf-8"))
        commands = [c for c in data.get("commands", []) if isinstance(c, str)]
        groups = {str(k): v for k, v in data.get("groups", {}).items()
                  if isinstance(v, list)}
        return {"commands": commands, "groups": groups,
                "update_check": data.get("update_check", True) is True,
                "last_check": float(data.get("last_check", 0))}
    except (OSError, ValueError, TypeError, AttributeError):
        return {"commands": [], "groups": {}, "update_check": True,
                "last_check": 0.0}


def save(data):
    target = path()
    try:
        target.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        temporary = target.with_suffix(".tmp")
        handle = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(handle, "w", encoding="utf-8") as stream:
            json.dump(data, stream)
        os.replace(temporary, target)
        return True
    except OSError:
        return False


def add_command(text):
    text = text.strip()
    data = load()
    if not text or text in data["commands"]:
        return False
    data["commands"] = (data["commands"] + [text])[-200:]
    return save(data)


def remove_command(text):
    data = load()
    data["commands"] = [c for c in data["commands"] if c != text]
    return save(data)


def save_group(name, tabs):
    data = load()
    data["groups"][name] = tabs
    return save(data)


def remove_group(name):
    data = load()
    data["groups"].pop(name, None)
    return save(data)


def set_value(key, value):
    data = load()
    data[key] = value
    return save(data)


def shell_history(shell, home=None, limit=2000):
    """Commands from the shell's own history file, newest first."""
    home = Path(home or Path.home())
    name = os.path.basename(shell)
    if name == "fish":
        base = os.environ.get("XDG_DATA_HOME") or home / ".local/share"
        source = Path(base) / "fish/fish_history"
    elif name == "zsh":
        source = home / ".zsh_history"
    else:
        source = home / ".bash_history"
    try:
        with open(source, "rb") as handle:
            handle.seek(0, os.SEEK_END)
            handle.seek(max(0, handle.tell() - 200_000))
            lines = handle.read().decode("utf-8", "replace").split("\n")
    except OSError:
        return []
    found = []
    for line in reversed(lines):
        if name == "fish":
            if not line.startswith("- cmd: "):
                continue
            line = line[7:]
        elif name == "zsh" and line.startswith(": ") and ";" in line:
            line = line.split(";", 1)[1]
        elif line.startswith("#") and line[1:].isdigit():
            continue  # bash timestamps
        line = line.strip()
        if line and line not in found:
            found.append(line)
            if len(found) >= limit:
                break
    return found
