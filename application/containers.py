"""Podman and Distrobox containers on this computer."""

import shutil
import subprocess


def _lines(argv):
    try:
        result = subprocess.run(argv, capture_output=True, text=True, timeout=3)
    except (OSError, subprocess.SubprocessError):
        return []
    return result.stdout.splitlines() if result.returncode == 0 else []


def find(which=shutil.which, run=_lines):
    """[(name, kind, command that opens a shell inside it)]"""
    found = []
    boxes = set()
    if which("distrobox"):
        for line in run(["distrobox", "list", "--no-color"])[1:]:
            parts = [p.strip() for p in line.split("|")]
            if len(parts) > 1 and parts[1]:
                boxes.add(parts[1])
                found.append((parts[1], "Distrobox",
                              ["distrobox", "enter", parts[1]]))
    if which("podman"):
        for name in run(["podman", "ps", "-a", "--format", "{{.Names}}"]):
            name = name.strip()
            if name and name not in boxes and not name.startswith("-"):
                found.append((name, "Podman", [
                    "/bin/sh", "-c",
                    'podman start "$1" >/dev/null && exec podman exec -it "$1" '
                    'sh -c "command -v bash >/dev/null && exec bash; exec sh"',
                    "sh", name]))
    return found
