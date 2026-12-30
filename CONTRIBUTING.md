# Working on Slash Terminal

[ARCHITECTURE.md](ARCHITECTURE.md) describes the code.

Run this before every commit. If it passes, CI should pass.

```bash
bash tools/test.sh && python3 tools/test-report.py --check
```

## Setting up

```bash
git clone https://github.com/khavishauckaloo/slash-terminal.git
cd slash-terminal
sudo apt install python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 gir1.2-vte-3.91 fonts-liberation
bash scripts/dev.sh
```

Close an installed copy first, or `dev.sh` will only open a window in it.

## Before you commit

| When | Do this |
|---|---|
| Always | `bash tools/test.sh` |
| You added, removed or renamed a test | `python3 tools/test-report.py`, then commit `TESTING.md` |
| You added an action or a shortcut | Add it to `application/commands.py` and to the README. A test compares them |
| You changed how something looks | Replace the picture in `docs/screenshots/` and `.github/app/` |

## What CI runs

On every push to `main` and every pull request:

1. Every test in bash, fish and zsh, with a coverage check.
2. The `.deb` is built, installed with `apt`, checked and removed again. The
   source installer is run on a bare system too.
3. `pyflakes` on the Python files and `shellcheck` on the scripts.
4. `tools/test-report.py --check`.

## Versions

`MAJOR.MINOR.PATCH`:

- **PATCH**: a bug fixed, nothing new
- **MINOR**: something new that does not break what was there
- **MAJOR**: something that breaks for existing users

Changes to documentation, CI or tests do not need a new version.

## Making a release

1. Change `VERSION` in `application/identity.py`.
2. Add a section at the top of `CHANGELOG.md`. It becomes the release notes, so
   write it for the people who use the app.
3. Commit, then push a tag:

```bash
git tag -a v1.0.1 -m "Slash Terminal 1.0.1"
git push origin v1.0.1
```

The workflow stops if the tag and `VERSION` differ, or if a test fails.
