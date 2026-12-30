"""Ask GitHub whether a newer release exists. Nothing is downloaded."""

import json
import threading
import urllib.request

from gi.repository import GLib

from . import identity

REPOSITORY = "khavishauckaloo/slash-terminal"
LATEST = f"https://api.github.com/repos/{REPOSITORY}/releases/latest"
PAGE = f"https://github.com/{REPOSITORY}/releases/latest"


def version_tuple(text):
    parts = text.strip().lstrip("vV").split(".")
    try:
        return tuple(int(p) for p in parts)
    except ValueError:
        return ()


def is_newer(tag, current=identity.VERSION):
    found = version_tuple(tag)
    return bool(found) and found > version_tuple(current)


def fetch(url=LATEST):
    """The latest release's tag, or None if it cannot be read."""
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "User-Agent": identity.SLUG})
    try:
        with urllib.request.urlopen(request, timeout=8) as response:
            return str(json.load(response)["tag_name"])
    except (OSError, ValueError, KeyError, TypeError):
        return None


def check(done, url=LATEST):
    """Call done(tag or None) on the main loop."""
    def work():
        tag = fetch(url)
        GLib.idle_add(lambda: done(tag) and False)

    threading.Thread(target=work, daemon=True).start()
