#!/usr/bin/env python3
"""Write the test list in TESTING.md from the tests. CI fails if it is stale.

    tools/test-report.py            rewrite the list
    tools/test-report.py --check    fail if it is out of date

Only the block between the two markers is changed.
"""

import argparse
import ast
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TESTS = ROOT / "tests"
REPORT = ROOT / "TESTING.md"
START = "<!-- generated: test-inventory -->"
END = "<!-- end generated -->"

AREAS = {
    "test_args.py": ("Options, menus and keys",
                     "Command line options, the paste warning, and that no "
                     "menu entry or shortcut exists twice"),
    "test_features.py": ("Files, saved data and system tools",
                         "Paths, history, layouts, releases, containers, the "
                         "default terminal, uninstalling"),
    "test_project.py": ("Documentation",
                        "Links, pictures, the version and the shortcut list"),
    "launch_test.sh": ("Starting it",
                       "The real program, run the way other programs run it"),
    "live_test.py": ("The window",
                     "Real windows with a real shell, once each in bash, "
                     "fish and zsh"),
}


def sentence(name):
    words = re.sub(r"([a-z])([A-Z])", r"\1 \2", name.removeprefix("test_"))
    words = words.replace("_", " ").strip()
    return words[:1].upper() + words[1:]


def unit_tests(path):
    names = []
    for node in ast.parse(path.read_text("utf-8")).body:
        if isinstance(node, ast.ClassDef):
            names += [f"{sentence(node.name)}: {sentence(f.name).lower()}"
                      for f in node.body if isinstance(f, ast.FunctionDef)
                      and f.name.startswith("test_")]
    return names


def label(node):
    """The name given to check(), with … where it is worked out."""
    if isinstance(node, ast.Constant):
        return str(node.value)
    if isinstance(node, ast.JoinedStr):
        return "".join(str(part.value) if isinstance(part, ast.Constant)
                       else "…" for part in node.values)
    return None


def window_checks(path):
    calls = [n for n in ast.walk(ast.parse(path.read_text("utf-8")))
             if isinstance(n, ast.Call) and n.args
             and getattr(n.func, "id", "") == "check"]
    calls.sort(key=lambda n: n.lineno)
    return [sentence(text) for n in calls if (text := label(n.args[0]))]


def launch_checks(path):
    found = re.findall(r'^    check "\$1: ([^"]+)"', path.read_text("utf-8"),
                       re.M)
    return [f"{when}: {name}" for when in ("First launch", "Already running")
            for name in found]


def collect():
    readers = {"live_test.py": window_checks, "launch_test.sh": launch_checks}
    return [(name, title, about,
             readers.get(name, unit_tests)(TESTS / name))
            for name, (title, about) in AREAS.items()]


def build():
    areas = collect()
    lines = [START, "", "| Area | What it covers | Checks |", "|---|---|---:|"]
    for _name, title, about, checks in areas:
        lines.append(f"| **{title}** | {about} | {len(checks)} |")
    lines += [f"| | **Total** | **{sum(len(a[3]) for a in areas)}** |", "",
              "Some window checks run several times with different values, so a "
              "test run", "counts more than this list.", "", "<details>",
              "<summary>Every check, by name</summary>", ""]
    for name, title, _about, checks in areas:
        lines += [f"#### {title}", "", f"`tests/{name}`", ""]
        lines += [f"- {check}" for check in checks]
        lines.append("")
    return "\n".join(lines + ["</details>", "", END])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true",
                        help="fail if TESTING.md is out of date")
    check = parser.parse_args().check
    current = REPORT.read_text("utf-8")
    head, rest = current.split(START)
    wanted = head + build() + rest.split(END)[1]
    if current == wanted:
        print("TESTING.md is up to date.")
        return 0
    if check:
        print("TESTING.md is out of date. Run: python3 tools/test-report.py",
              file=sys.stderr)
        return 1
    REPORT.write_text(wanted, "utf-8")
    print("TESTING.md updated.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
