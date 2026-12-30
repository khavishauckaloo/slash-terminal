"""The README, the website details and the version agree with the files."""

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ("README.md", "ARCHITECTURE.md", "CONTRIBUTING.md", "TESTING.md",
        "CHANGELOG.md")


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


def slug(heading):
    """The anchor GitHub gives a heading."""
    kept = re.sub(r"[^\w\- ]", "", heading.strip().lower())
    return kept.replace(" ", "-")


class Project(unittest.TestCase):
    def test_every_picture_and_file_link_exists(self):
        for name in DOCS:
            text = read(name)
            links = re.findall(r'(?:src|href)="([^"]+)"', text)
            links += re.findall(r"\]\(([^)]+)\)", text)
            for link in links:
                if link.startswith(("http", "#")):
                    continue
                self.assertTrue((ROOT / link.split("#")[0]).exists(),
                                f"{name}: {link}")

    def test_every_link_inside_a_page_has_its_heading(self):
        for name in DOCS:
            text = re.sub(r"```.*?```", "", read(name), flags=re.S)
            anchors = {slug(h) for h in re.findall(r"^#+ (.+)$", text, re.M)}
            for link in re.findall(r'(?:\]\(|href=")#([^)"]+)', text):
                self.assertIn(link, anchors, name)

    def test_the_changelog_starts_with_this_version(self):
        version = re.search(r'^VERSION = "(.+)"$',
                            read("application/identity.py"), re.M)[1]
        self.assertEqual(re.search(r"^## (\S+)", read("CHANGELOG.md"),
                                   re.M)[1], version)

    def test_the_website_details_point_at_real_files(self):
        data = json.loads(read("project-store.json"))
        for path in [data["icon"], *data["screenshots"]]:
            self.assertTrue((ROOT / path).is_file(), path)

    def test_every_shortcut_in_the_app_is_in_the_readme(self):
        from application.commands import GROUPS
        text = read("README.md")
        for _group, items in GROUPS:
            for title, _action, keys in items:
                if keys:
                    self.assertIn(f"`{keys}`", text, title)


if __name__ == "__main__":
    unittest.main()
