"""Decide whether pasted text deserves a second look."""

import re

# Editors take several lines as ordinary text.
EDITORS = {"vim", "vi", "vim.tiny", "nvim", "nano", "emacs", "micro", "hx"}
_SUDO = re.compile(r"(?:^|[\s;&|(`])sudo(?=\s|$)", re.MULTILINE)


def warning(text, program=None):
    """Return why to ask before pasting `text`, or None to paste at once."""
    if program in EDITORS:
        return None
    reasons = []
    body = text.replace("\r\n", "\n").replace("\r", "\n")
    lines = body.rstrip("\n").count("\n") + 1
    if lines > 1:
        reasons.append(f"It has {lines} lines.")
    elif body.endswith("\n"):
        reasons.append("It ends with a new line, so it may run at once.")
    if _SUDO.search(body):
        reasons.append("It uses sudo, which runs with full system rights.")
    return " ".join(reasons) or None


def preview(text, rows=8, width=72):
    """The start of the text, with hidden control characters made visible."""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").rstrip("\n").split("\n")
    shown = []
    for line in lines[:rows]:
        line = "".join(c if c.isprintable() else
                       "    " if c == "\t" else "\ufffd" for c in line)
        shown.append(line if len(line) <= width else line[:width - 1] + "…")
    if len(lines) > rows:
        shown.append(f"… and {len(lines) - rows} more lines")
    return "\n".join(shown)
