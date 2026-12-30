"""Parts that need no window: paths, saved data, releases, containers."""

import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import gi  # noqa: E402

for name, version in (("Gtk", "4.0"), ("Adw", "1"), ("Vte", "3.91")):
    gi.require_version(name, version)

from application import (containers, defaultterm, identity,  # noqa: E402
                         integration, paths, releases, store, theme,
                         uninstall, userdata)
from application.app import MARKER, parse_args, protect  # noqa: E402
from application.app import run as start  # noqa: E402


class Temporary(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        patch = mock.patch.dict(os.environ, {
            "XDG_CONFIG_HOME": folder.name, "XDG_STATE_HOME": folder.name,
            "XDG_DATA_HOME": folder.name})
        patch.start()
        self.addCleanup(patch.stop)


class Options(unittest.TestCase):
    def test_new_options(self):
        _, command, options = parse_args(
            ["--tab", "--title", "Logs", "--split=down", "--", "top"])
        self.assertEqual(command, ["top"])
        self.assertEqual((options["tab"], options["title"], options["split"]),
                         (True, "Logs", "down"))
        self.assertTrue(parse_args(["--toggle"])[2]["toggle"])

    def test_bad_values(self):
        for args in (["--split", "up"], ["--title"], ["--split"]):
            with self.assertRaises(ValueError):
                parse_args(args)


class Paths(Temporary):
    def test_ssh_host(self):
        for words, host in (
                (["web"], "web"), (["me@web"], "web"),
                (["-p", "22", "me@web", "ls"], "web"), (["-p22", "web"], "web"),
                (["-4v", "-i", "key", "web"], "web"),
                (["ssh://me@web/x"], "web"), (["-v"], None), ([], None)):
            self.assertEqual(paths.ssh_host(words), host, words)

    def test_resolve(self):
        (self.folder / "a.py").write_text("x")
        here = str(self.folder)
        self.assertEqual(paths.resolve("a.py:7", here), (f"{here}/a.py", 7))
        self.assertEqual(paths.resolve("./a.py", here), (f"{here}/a.py", None))
        self.assertIsNone(paths.resolve("missing.py", here))

    def test_text_or_not(self):
        (self.folder / "t").write_text("hello")
        (self.folder / "b").write_bytes(b"\x7fELF\0\0")
        self.assertTrue(paths.is_text(self.folder / "t"))
        self.assertFalse(paths.is_text(self.folder / "b"))
        self.assertFalse(paths.is_text(self.folder / "none"))

    def test_editor(self):
        only = lambda wanted: lambda name: name if name == wanted else None
        self.assertEqual(paths.editor_command("/f", 3, only("code")),
                         ["code", "--goto", "/f:3"])
        self.assertEqual(paths.editor_command("/f", 3, only("gedit")),
                         ["gedit", "+3", "/f"])
        self.assertEqual(
            paths.editor_command("/f", None, only("gnome-text-editor")),
            ["gnome-text-editor", "/f"])
        self.assertIsNone(paths.editor_command("/f", 1, lambda _n: None))


class UserData(Temporary):
    def test_commands(self):
        self.assertTrue(userdata.add_command(" ls -l "))
        self.assertFalse(userdata.add_command("ls -l"))
        self.assertFalse(userdata.add_command("   "))
        self.assertEqual(userdata.load()["commands"], ["ls -l"])
        userdata.remove_command("ls -l")
        self.assertEqual(userdata.load()["commands"], [])
        self.assertEqual(userdata.path().stat().st_mode & 0o777, 0o600)

    def test_groups_and_switches(self):
        userdata.save_group("work", [{"panes": ["/"]}])
        userdata.set_value("update_check", False)
        data = userdata.load()
        self.assertIn("work", data["groups"])
        self.assertFalse(data["update_check"])
        userdata.remove_group("work")
        self.assertEqual(userdata.load()["groups"], {})

    def test_damaged_file(self):
        userdata.path().parent.mkdir(parents=True)
        userdata.path().write_text("[1")
        self.assertEqual(userdata.load()["commands"], [])

    def test_shell_history(self):
        (self.folder / ".bash_history").write_text("#1700000000\na\nb\na\n")
        self.assertEqual(userdata.shell_history("/bin/bash", self.folder),
                         ["a", "b"])
        (self.folder / ".zsh_history").write_text(": 17:0;make\nls\n")
        self.assertEqual(userdata.shell_history("zsh", self.folder),
                         ["ls", "make"])
        (self.folder / "fish").mkdir()
        (self.folder / "fish/fish_history").write_text(
            "- cmd: pwd\n  when: 1\n- cmd: df\n  when: 2\n")
        self.assertEqual(userdata.shell_history("fish", self.folder),
                         ["df", "pwd"])
        self.assertEqual(userdata.shell_history("sh", self.folder / "no"), [])


class Layouts(unittest.TestCase):
    def test_tree_is_kept(self):
        tab = {"panes": ["/a", "/b", "/c"],
               "layout": ["h", "/a", ["v", "/b", "/c"]], "pinned": True}
        self.assertEqual(store.clean_tab(tab)["layout"], tab["layout"])
        self.assertTrue(store.clean_tab(tab)["pinned"])

    def test_bad_tree_falls_back(self):
        for layout in (None, ["x", "/a", "/b"], ["h", "/a"], ["h", 1, "/b"],
                       "/a"):
            tab = store.clean_tab({"panes": ["/a", "/b"], "layout": layout})
            self.assertEqual(tab["layout"], ["h", "/a", "/b"], layout)
        self.assertIsNone(store.clean_tab({"panes": []}))
        self.assertIsNone(store.clean_tab("x"))


class Releases(unittest.TestCase):
    def test_compare(self):
        self.assertTrue(releases.is_newer("v1.10.0", "1.9.0"))
        self.assertFalse(releases.is_newer("v1.0.0", "1.0.0"))
        self.assertFalse(releases.is_newer("nightly", "1.0.0"))

    def test_fetch(self):
        class Answer(io.BytesIO):
            def __enter__(self):
                return self

        with mock.patch("urllib.request.urlopen", return_value=Answer(
                json.dumps({"tag_name": "v2.0.0"}).encode())):
            self.assertEqual(releases.fetch(), "v2.0.0")
        with mock.patch("urllib.request.urlopen", side_effect=OSError):
            self.assertIsNone(releases.fetch())


class Containers(unittest.TestCase):
    def test_listing(self):
        def run(argv):
            if argv[0] == "distrobox":
                return ["ID | NAME | STATUS", "1 | fedora | Up"]
            return ["fedora", "db", "-bad"]

        found = containers.find(which=lambda name: name, run=run)
        self.assertEqual([(n, k) for n, k, _ in found],
                         [("fedora", "Distrobox"), ("db", "Podman")])
        self.assertEqual(found[1][2][-1], "db")  # passed as an argument

    def test_nothing_installed(self):
        self.assertEqual(containers.find(which=lambda _n: None), [])

    def test_failing_tool(self):
        self.assertEqual(containers._lines(["false"]), [])
        self.assertEqual(containers._lines(["/no/such"]), [])


class DefaultTerminal(Temporary):
    def setUp(self):
        super().setUp()
        patch = mock.patch.dict(os.environ,
                                {"XDG_CURRENT_DESKTOP": "ubuntu:GNOME"})
        patch.start()
        self.addCleanup(patch.stop)
        self.ubuntu = self.folder / "ubuntu-xdg-terminals.list"
        self.gnome = self.folder / "gnome-xdg-terminals.list"
        self.general = self.folder / "xdg-terminals.list"

    def test_goes_first_in_every_list_that_counts(self):
        self.gnome.write_text("# mine\nother.desktop\n")
        defaultterm.set_default()
        defaultterm.set_default()  # twice adds nothing
        entry = defaultterm.ENTRY
        self.assertEqual(self.ubuntu.read_text(), f"{entry}\n")
        self.assertEqual(self.general.read_text(), f"{entry}\n")
        self.assertEqual(self.gnome.read_text(),
                         f"{entry}\n# mine\nother.desktop\n")

    def test_no_new_list_for_a_second_desktop_name(self):
        defaultterm.set_default()
        self.assertFalse(self.gnome.exists())

    def test_without_a_desktop_name(self):
        os.environ["XDG_CURRENT_DESKTOP"] = ""
        defaultterm.set_default()
        self.assertEqual(defaultterm.targets(), [self.general])
        self.assertFalse(self.ubuntu.exists())

    def test_forget_restores_what_was_there(self):
        self.ubuntu.write_text("org.gnome.Ptyxis.desktop\n")
        defaultterm.set_default()
        defaultterm.forget()
        self.assertEqual(self.ubuntu.read_text(), "org.gnome.Ptyxis.desktop\n")
        self.assertFalse(self.general.exists())
        defaultterm.forget()  # nothing left to do

    def test_unreadable_list_is_left_alone(self):
        self.general.write_bytes(b"\xff\xfe")
        defaultterm.forget()
        with self.assertRaises(UnicodeError):
            defaultterm.set_default()
        self.assertEqual(self.general.read_bytes(), b"\xff\xfe")

    def test_asking_the_system(self):
        which = "application.defaultterm.shutil.which"
        with mock.patch(which, return_value=None):
            self.assertIsNone(defaultterm.took_effect())
        for code, out, expected in (
                (0, defaultterm.ENTRY + ":new-window\n", True),
                (0, "other.desktop\n", False), (1, "", None), (0, "", None)):
            result = mock.Mock(returncode=code, stdout=out)
            with mock.patch(which, return_value="x"), \
                    mock.patch("subprocess.run", return_value=result):
                self.assertIs(defaultterm.took_effect(), expected, out)
        with mock.patch(which, return_value="x"), \
                mock.patch("subprocess.run", side_effect=OSError):
            self.assertIsNone(defaultterm.current())

    def test_script_commands(self):
        with mock.patch("builtins.print"):
            with mock.patch.object(defaultterm, "current",
                                   return_value=defaultterm.ENTRY):
                self.assertEqual(defaultterm.main(["set"]), 0)
            with mock.patch.object(defaultterm, "current",
                                   return_value="other.desktop"):
                self.assertEqual(defaultterm.main(["set"]), 1)
            self.assertEqual(defaultterm.main(["unset"]), 0)
            self.assertEqual(defaultterm.main([]), 2)
        self.assertFalse(self.ubuntu.exists())


class Separator(unittest.TestCase):
    def test_every_form_survives(self):
        for words in (["--", "top"], ["-e", "top"], ["-x", "top"],
                      ["--execute", "top"], ["--", "ls", "--help"],
                      ["--", "grep", "--", "x"], ["--", MARKER]):
            given = protect(["app", "-w", "/tmp"] + words)
            self.assertEqual(given[3:5], ["--", MARKER], words)
            self.assertEqual(parse_args(given[1:])[1], words[1:], words)

    def test_nothing_to_protect(self):
        for argv in (["app"], ["app", "--tab"], ["app", "--title", "--"]):
            self.assertEqual(protect(argv), argv)
        self.assertIsNone(parse_args(protect(["app", "--"])[1:])[1])


class Pictures(unittest.TestCase):
    def test_a_missing_picture_does_not_stop_the_app(self):
        self.assertIsNotNone(theme.picture("slash-terminal"))
        self.assertIsNone(theme.picture("no-such-picture"))


class Integration(unittest.TestCase):
    def test_each_shell(self):
        argv, _ = integration.launch("/bin/bash", {})
        self.assertIn("--rcfile", argv)
        argv, _ = integration.launch("/usr/bin/fish", {})
        self.assertIn("--init-command", argv)
        argv, env = integration.launch("/bin/zsh", {"ZDOTDIR": "/mine"})
        self.assertEqual(env["SLASH_ZDOTDIR"], "/mine")
        self.assertEqual(integration.launch("/bin/sh", {})[0], ["/bin/sh"])

    def test_files_kept_until_quit(self):
        before = integration.SHELL_DIR
        with mock.patch.object(integration, "_copy", None):
            integration.hold()
            copy = integration.SHELL_DIR
            integration.hold()  # a second call changes nothing
            self.assertTrue((copy / "gap.bash").is_file())
            integration.release()
            self.assertFalse(copy.exists())
        integration.SHELL_DIR = before


class Uninstall(Temporary):
    def run_uninstall(self):
        from gi.repository import GLib
        result, loop = [], GLib.MainLoop()

        def done(ok, message):
            result.append((ok, message))
            loop.quit()

        uninstall.run(done)
        if not result:
            GLib.timeout_add_seconds(5, loop.quit)
            loop.run()
        return result[0]

    def test_kind(self):
        with mock.patch.object(uninstall, "APP_DIR", uninstall.PACKAGE_DIR):
            self.assertEqual(uninstall.kind(), "package")
        with mock.patch.object(uninstall, "APP_DIR",
                               (self.folder / identity.SLUG).resolve()):
            self.assertEqual(uninstall.kind(), "user")
        self.assertIsNone(uninstall.kind())

    def test_user_install_is_removed(self):
        app = self.folder / identity.SLUG
        app.mkdir()
        (self.folder / "icons/hicolor").mkdir(parents=True)
        listing = self.folder / "xdg-terminals.list"
        listing.write_text(f"{identity.APP_ID}.desktop\nother.desktop\n")
        userdata.add_command("x")
        with mock.patch.dict(os.environ, {"HOME": str(self.folder)}), \
                mock.patch.object(uninstall, "kind", return_value="user"):
            self.assertEqual(self.run_uninstall(), (True, ""))
        self.assertFalse(app.exists())
        self.assertFalse(userdata.path().exists())
        self.assertEqual(listing.read_text(), "other.desktop\n")

    def test_user_install_that_cannot_be_removed(self):
        with mock.patch.dict(os.environ, {"HOME": str(self.folder)}), \
                mock.patch.object(uninstall, "kind", return_value="user"):
            ok, message = self.run_uninstall()  # nothing there to delete
        self.assertFalse(ok)
        self.assertTrue(message)

    def test_package_outcomes(self):
        for command, expected in (
                (["true"], (True, "")),
                (["sh", "-c", "exit 126"], (False, None)),
                (["sh", "-c", "echo no rights >&2; exit 1"],
                 (False, "no rights")),
                (["false"], (False, "apt-get ended with 1"))):
            with mock.patch.object(uninstall, "PACKAGE_COMMAND", command), \
                    mock.patch.object(uninstall, "kind",
                                      return_value="package"):
                self.assertEqual(self.run_uninstall(), expected, command)
        with mock.patch.object(uninstall, "PACKAGE_COMMAND", ["/no/such"]), \
                mock.patch.object(uninstall, "kind", return_value="package"):
            self.assertFalse(self.run_uninstall()[0])


class CommandLine(unittest.TestCase):
    def test_help_and_version(self):
        with mock.patch("builtins.print") as printed:
            self.assertEqual(start(["x", "--help"]), 0)
            self.assertEqual(start(["x", "--version"]), 0)
        self.assertIn(identity.VERSION, printed.call_args[0][0])
        self.assertIsNone(start(["x", "--", "--help"]))
        self.assertIsNone(start(["x"]))


if __name__ == "__main__":
    unittest.main()
