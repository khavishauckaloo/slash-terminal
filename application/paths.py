"""File paths shown in the terminal, and the host of an ssh command."""

import os
import re
import shutil

from gi.repository import Gio, GLib, Gtk

# ssh options that are followed by a value
_SSH_VALUE = set("bcDEeFIiJLlmOopQRSWw")


def ssh_host(words):
    """The destination among ssh's arguments, without user name or port."""
    index = 0
    while index < len(words):
        word = words[index]
        if word.startswith("-") and len(word) > 1:
            # -p 22 takes the next word, -p22 and -4 do not
            letters = word[1:]
            for at, letter in enumerate(letters):
                if letter in _SSH_VALUE or letter == "p":
                    if at == len(letters) - 1:
                        index += 1
                    break
        elif word:
            word = word.removeprefix("ssh://").split("@")[-1]
            return word.split("/")[0] or None
        index += 1
    return None


def resolve(text, directory):
    """(absolute path, line or None) if the text names something that exists."""
    match = re.fullmatch(r"(.*?)(?::(\d+))?", text)
    name, line = match.group(1), match.group(2)
    path = os.path.expanduser(name)
    path = os.path.normpath(os.path.join(directory, path))
    if not os.path.exists(path):
        return None
    return path, int(line) if line else None


def is_text(path):
    try:
        with open(path, "rb") as handle:
            return b"\0" not in handle.read(4096)
    except OSError:
        return False


def editor_command(path, line, which=shutil.which):
    """Open a text file at a line in whichever editor is installed."""
    if which("code"):
        return ["code", "--goto", f"{path}:{line or 1}"]
    for editor in ("gnome-text-editor", "gedit"):
        if which(editor):
            return [editor] + ([f"+{line}"] if line else []) + [path]
    return None


def open_path(path, line, window):
    """Folders open in Files and text in an editor. Nothing is ever run."""
    target = Gio.File.new_for_path(path)
    if os.path.isfile(path) and is_text(path):
        command = editor_command(path, line)
        if command:
            try:
                Gio.Subprocess.new(command, Gio.SubprocessFlags.NONE)
                return
            except GLib.Error:
                pass
    launcher = Gtk.FileLauncher.new(target)
    if os.path.isdir(path):
        launcher.launch(window, None, None)
    else:  # show it in its folder instead of handing it to a program
        launcher.open_containing_folder(window, None, None)
