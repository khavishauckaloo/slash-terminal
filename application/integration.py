"""Start the user's shell so that commands are separated by a blank line.

Only the shell started by this app is affected. No file of the user's is
edited, and other shells start exactly as usual.
"""

import os
import shutil
import tempfile
from pathlib import Path

SHELL_DIR = Path(__file__).resolve().parent.parent / "shell"


_copy = None


def hold():
    """Keep the shell files this version started with, until it quits."""
    global _copy, SHELL_DIR
    if _copy:
        return
    try:
        _copy = tempfile.mkdtemp(prefix="slash-terminal-",
                                 dir=os.environ.get("XDG_RUNTIME_DIR"))
        shutil.copytree(SHELL_DIR, _copy, dirs_exist_ok=True)
        SHELL_DIR = Path(_copy)
    except OSError:
        pass  # use the installed files


def release():
    if _copy:
        shutil.rmtree(_copy, ignore_errors=True)


def _fish_quote(text):
    return "'" + text.replace("\\", "\\\\").replace("'", "\\'") + "'"


def launch(shell, env):
    """Return (argv, env) for an interactive shell."""
    name = os.path.basename(shell)
    env = dict(env)
    if name == "bash":
        return [shell, "--rcfile", str(SHELL_DIR / "gap.bash")], env
    if name == "fish":
        source = "source " + _fish_quote(str(SHELL_DIR / "gap.fish"))
        return [shell, "--init-command", source], env
    if name == "zsh":
        env["SLASH_ZDOTDIR"] = env.get("ZDOTDIR", "")
        env["ZDOTDIR"] = str(SHELL_DIR / "zsh")
    return [shell], env
