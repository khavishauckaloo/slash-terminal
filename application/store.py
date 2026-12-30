"""Remember open tabs between runs.

Only folders, tab titles and window sizes are written, never commands or
output, to a file that only the user can read.
"""

import json
import os
from pathlib import Path

from . import identity


def path():
    state = os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state"
    return Path(state) / identity.SLUG / "session.json"


def save(windows):
    target = path()
    try:
        target.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        temporary = target.with_suffix(".tmp")
        handle = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(handle, "w", encoding="utf-8") as stream:
            json.dump({"version": 1, "windows": windows}, stream)
        os.replace(temporary, target)  # never leaves a half-written file
    except OSError:
        pass  # a full or read-only disk must not stop the terminal


def _number(value, fallback):
    return value if isinstance(value, int) and value >= 0 else fallback


MAX_PANES = 4


def _layout(node, depth=0):
    """A checked copy of a pane tree, or None."""
    if isinstance(node, str):
        return node
    if (isinstance(node, list) and len(node) == 3 and node[0] in ("h", "v")
            and depth < MAX_PANES):
        first = _layout(node[1], depth + 1)
        second = _layout(node[2], depth + 1)
        if first is not None and second is not None:
            return [node[0], first, second]
    return None


def clean_tab(tab):
    """One saved tab with anything unexpected left out, or None."""
    if not isinstance(tab, dict) or not isinstance(tab.get("panes"), list):
        return None
    panes = [p for p in tab["panes"] if isinstance(p, str)][:MAX_PANES]
    if not panes:
        return None
    layout = _layout(tab.get("layout"))
    if layout is None or _count(layout) != len(panes):
        layout = panes[0]
        for path_ in panes[1:]:
            layout = ["h", layout, path_]
    return {"title": str(tab.get("title", ""))[:60], "panes": panes,
            "layout": layout, "pinned": tab.get("pinned") is True,
            "focused": _number(tab.get("focused"), 0)}


def _count(node):
    return 1 if isinstance(node, str) else _count(node[1]) + _count(node[2])


def load():
    """The saved windows, with anything unexpected left out."""
    try:
        data = json.loads(path().read_text(encoding="utf-8"))
        windows = []
        for window in data["windows"]:
            tabs = [t for t in map(clean_tab, window["tabs"]) if t]
            if tabs:
                windows.append({"tabs": tabs,
                                "selected": _number(window.get("selected"), 0),
                                "width": _number(window.get("width"), 940),
                                "height": _number(window.get("height"), 600)})
        return windows
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return []


def forget():
    target = path()
    for name in (target, target.with_suffix(".tmp")):
        try:
            name.unlink(missing_ok=True)
        except OSError:
            pass
    try:
        target.parent.rmdir()
    except OSError:
        pass
