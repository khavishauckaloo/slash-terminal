#!/usr/bin/env bash
# Run every test on a virtual screen, away from your desktop and home folder.
#
#   bash tools/test.sh                 all tests, in each shell you have
#   bash tools/test.sh bash            only in bash
#   bash tools/test.sh --coverage bash also measure coverage
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2

coverage=
[ "${1:-}" = "--coverage" ] && { coverage=1; shift; }
shells=("$@")
if [ ${#shells[@]} -eq 0 ]; then
    for name in bash fish zsh; do
        command -v "$name" >/dev/null && shells+=("$name")
    done
fi

for tool in xvfb-run dbus-run-session openbox; do
    command -v "$tool" >/dev/null || {
        echo "Missing $tool. Run: sudo apt install xvfb xauth dbus-daemon openbox"
        exit 2
    }
done

HOME="$(mktemp -d)"
trap 'rm -rf "$HOME"' EXIT
export HOME LANG=C.UTF-8 GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none
export SLASH_TERMINAL_NO_UPDATE_CHECK=1
unset XDG_CONFIG_HOME XDG_STATE_HOME XDG_DATA_HOME WAYLAND_DISPLAY

python=(/usr/bin/python3)
if [ -n "$coverage" ]; then
    export COVERAGE_FILE="$PWD/.coverage"
    "${python[@]}" -m coverage erase
    python+=(-m coverage run -p)
fi

failed=0
echo "== Unit tests"
"${python[@]}" -m unittest tests/test_args.py tests/test_features.py \
    tests/test_project.py || failed=1

echo "== Starting the app"
SHELL=/bin/bash xvfb-run -a dbus-run-session \
    bash tests/launch_test.sh || failed=1

for name in "${shells[@]}"; do
    echo "== Window, $name"
    # shellcheck disable=SC2016  # expanded by the inner shell
    timeout 1200 xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session \
        bash -c 'openbox >/dev/null 2>&1 & sleep 1; "$@"' run \
        "${python[@]}" tests/live_test.py "$name" || failed=1
done

if [ -n "$coverage" ]; then
    /usr/bin/python3 -m coverage combine -q
    /usr/bin/python3 -m coverage report || failed=1
fi
[ "$failed" = 0 ] && echo "Everything passed." || echo "Something failed."
exit "$failed"
