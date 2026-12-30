"""Notice when the app has been updated on disk, and restart into it."""

import os
import subprocess
import sys
from pathlib import Path

APP_DIR = Path(__file__).resolve().parent.parent
_MARKER = APP_DIR / "application" / "identity.py"


def fingerprint():
    """Changes whenever a new copy is installed. None while there is no copy."""
    try:
        stat = _MARKER.stat()
    except OSError:
        return None
    return stat.st_ino, stat.st_mtime_ns, stat.st_size


def relaunch_after_exit(environ):
    """Start the app again once this process has gone."""
    script = ('while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; '
              'exec "$2" -B "$3"')
    subprocess.Popen(
        ["/bin/sh", "-c", script, "sh", str(os.getpid()), sys.executable,
         str(APP_DIR / "main.py")],
        env=environ, start_new_session=True, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
