"""Command line parsing and the no-appearance-settings rule."""

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("Vte", "3.91")

from application.app import parse_args, restore_env  # noqa: E402
from application import commands, menu, paste, shortcuts  # noqa: E402


class ParseArgs(unittest.TestCase):
    def test_defaults(self):
        self.assertEqual(plain([]), (None, None))

    def test_directory_and_command(self):
        self.assertEqual(plain(["-w", "/tmp", "--", "ls", "-l"]),
                         ("/tmp", ["ls", "-l"]))
        self.assertEqual(plain(["--working-directory=/a b"]), ("/a b", None))
        self.assertEqual(plain(["-e", "vim", "--help"]),
                         (None, ["vim", "--help"]))

    def test_bad_input(self):
        for args in (["--theme"], ["-w"]):
            with self.assertRaises(ValueError):
                parse_args(args)


class Environment(unittest.TestCase):
    def test_theme_variables_reach_the_shell(self):
        self.assertEqual(
            restore_env({"A": "1", "SLASH_TERMINAL_SAVED_ENV": '{"GTK_THEME": "x"}'}),
            {"A": "1", "GTK_THEME": "x"})


def plain(args):
    return parse_args(args)[:2]


def actions_in(model):
    """(label, action) for every item, including sections and submenus."""
    for i in range(model.get_n_items()):
        action = model.get_item_attribute_value(i, "action", None)
        label = model.get_item_attribute_value(i, "label", None)
        if action:
            yield label.get_string(), action.get_string()
        for link in ("section", "submenu"):
            child = model.get_item_link(i, link)
            if child:
                yield from actions_in(child)


class Menus(unittest.TestCase):
    def all_menus(self):
        return [menu.main_menu()[0], menu.context_menu(False, True),
                menu.context_menu(True, False), menu.tab_menu()]

    def test_no_appearance_entries(self):
        for model in self.all_menus():
            for label, _ in actions_in(model):
                self.assertNotRegex(label.lower(), "theme|colou?r|font|prefer")

    def test_nothing_is_listed_twice(self):
        main = {a for _, a in actions_in(menu.main_menu()[0])}
        right = {a for _, a in actions_in(menu.context_menu(False, True))}
        right |= {a for _, a in actions_in(menu.context_menu(True, True))}
        tab = {a for _, a in actions_in(menu.tab_menu())}
        self.assertFalse(main & right)
        self.assertFalse(main & {a.replace("tab-", "") for a in tab})
        self.assertFalse(right & tab)

    def test_updating_the_right_click_menu(self):
        model = menu.context_menu()
        for split, link in ((True, True), (True, True), (False, False),
                            (False, True), (True, False), (False, False)):
            menu.update_context_menu(model, split, link)
            self.assertEqual(list(actions_in(model)),
                             list(actions_in(menu.context_menu(split, link))))

    def test_no_two_actions_share_a_key(self):
        keys = [k.lower() for accels in shortcuts.ACCELS.values() for k in accels]
        self.assertEqual(len(keys), len(set(keys)))

    def test_ordinary_control_keys_are_left_alone(self):
        for accels in shortcuts.ACCELS.values():
            for key in accels:
                self.assertNotRegex(key, r"^<Control>[a-z]$")

    def test_every_listed_command_has_its_key(self):
        for _group, items in commands.GROUPS:
            for title, action, keys in items:
                if action and keys:
                    self.assertIn(action, shortcuts.ACCELS, title)


class PasteWarning(unittest.TestCase):
    def test_single_line_is_pasted_at_once(self):
        self.assertIsNone(paste.warning("ls -la"))
        self.assertIsNone(paste.warning("cat pseudo.txt sudoers"))

    def test_risky_text_asks(self):
        self.assertIn("2 lines", paste.warning("a\nb"))
        self.assertIn("run at once", paste.warning("ls\n"))
        self.assertIn("run at once", paste.warning("ls\r"))
        self.assertIn("sudo", paste.warning("sudo apt update"))
        self.assertIn("sudo", paste.warning("true && sudo reboot"))

    def test_editors_are_not_interrupted(self):
        self.assertIsNone(paste.warning("a\nb", "vim"))

    def test_preview_shows_hidden_characters(self):
        self.assertNotIn("\x1b", paste.preview("ok\x1b[31m"))


if __name__ == "__main__":
    unittest.main()
