# Working on Xorez Terminal

[ARCHITECTURE.md](ARCHITECTURE.md) describes the code.

Run this before every commit. If it passes, CI should pass.

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
bash tools/test.sh
```

## Setting up

```bash
git clone https://github.com/khavishauckaloo/xorez-terminal.git
cd xorez-terminal
sudo apt install cargo rustfmt rust-clippy build-essential libgtk-4-dev libadwaita-1-dev libvte-2.91-gtk4-dev glib-networking fonts-liberation
bash scripts/dev.sh
```

Close an installed copy first, or `dev.sh` will only open a window in it.

## Before you commit

| When | Do this |
|---|---|
| Always | `bash tools/test.sh` |
| You added, removed or renamed a test | `UPDATE_TEST_LIST=1 cargo test --test project`, then commit `TESTING.md` |
| You added an action or a shortcut | Add it to `src/commands.rs` and to the README. A test compares them |
| You added or removed a dependency | Update its licence in `data/third-party.txt` |
| You changed how something looks | Replace the picture in `docs/screenshots/` and `.github/app/` |

## What CI runs

On every push to `main` and every pull request:

1. Every test in bash, fish and zsh, with a coverage check.
2. The `.deb` is built, installed with `apt`, checked and removed again. The
   source installer is run on a bare system too.
3. `cargo fmt`, `cargo clippy` and `shellcheck`. A warning fails the run.

## Versions

`MAJOR.MINOR.PATCH`:

- **PATCH**: a bug fixed, nothing new
- **MINOR**: something new that does not break what was there
- **MAJOR**: something that breaks for existing users

Changes to documentation, CI or tests do not need a new version.

## Making a release

1. Change `version` in `Cargo.toml` and `files-menu/Cargo.toml`, run `cargo check`
   so `Cargo.lock` follows, and add the version to `data/*.metainfo.xml`.
2. Add a section at the top of `CHANGELOG.md`. It becomes the release notes, so
   write it for the people who use the app.
3. Commit, then push a tag:

```bash
git tag -a v1.0.1 -m "Xorez Terminal 1.0.1"
git push origin v1.0.1
```

The workflow stops if the tag and the version differ, or if a test fails.
