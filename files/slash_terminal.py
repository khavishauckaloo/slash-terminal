"""Adds "Open in Slash Terminal" to the right-click menu in Files."""

import shutil
import subprocess

from gi.repository import GObject, Nautilus

COMMAND = "slash-terminal"


class SlashTerminalMenu(GObject.GObject, Nautilus.MenuProvider):
    def _items(self, info):
        folder = info.get_location().get_path() if info else None
        command = shutil.which(COMMAND)
        if not folder or not command:
            return []
        item = Nautilus.MenuItem(name="SlashTerminal::open",
                                 label="Open in Slash Terminal")
        item.connect("activate", lambda _item: subprocess.Popen(
            [command, "--working-directory=" + folder],
            start_new_session=True))
        return [item]

    def get_file_items(self, *args):
        files = args[-1]
        if len(files) != 1 or not files[0].is_directory():
            return []
        return self._items(files[0])

    def get_background_items(self, *args):
        return self._items(args[-1])
