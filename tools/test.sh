#!/usr/bin/env bash
# Run every test on a virtual screen, away from your desktop and home folder.
#
#   bash tools/test.sh                 all tests, in each shell you have
#   bash tools/test.sh bash            only in bash
#   bash tools/test.sh --coverage bash also measure coverage
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2

least=90  # per cent of the lines that must run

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

# Cargo keeps its files in the real home folder.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
HOME="$(mktemp -d)"
trap 'rm -rf "$HOME"' EXIT
export HOME LANG=C.UTF-8 GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none
export XOREZ_TERMINAL_NO_UPDATE_CHECK=1
unset XDG_CONFIG_HOME XDG_STATE_HOME XDG_DATA_HOME WAYLAND_DISPLAY

target="${CARGO_TARGET_DIR:-target}"
if [ -n "$coverage" ]; then
    # The programs LLVM ships for the version Rust was built with.
    llvm="$(rustc --version --verbose | sed -n 's/^LLVM version: \([0-9]*\).*/\1/p')"
    profdata="$(command -v "llvm-profdata-$llvm" || command -v llvm-profdata)"
    cov="$(command -v "llvm-cov-$llvm" || command -v llvm-cov)"
    if [ -z "$profdata" ] || [ -z "$cov" ]; then
        echo "Missing LLVM's coverage tools. Run: sudo apt install llvm-$llvm"
        exit 2
    fi
    target="$target/coverage"
    export CARGO_TARGET_DIR="$target" RUSTFLAGS="-C instrument-coverage"
    export LLVM_PROFILE_FILE="$PWD/coverage/%p-%m.profraw"
    rm -rf coverage
    mkdir -p coverage
fi

cargo build --locked || exit 1
cargo test --locked --no-run 2>&1 | tee "$HOME/built" || exit 1
window="$(sed -n 's/.*tests\/window\/main.rs (\(.*\)).*/\1/p' "$HOME/built")"

failed=0
echo "== Unit tests"
cargo test --locked --test options --test parts --test project || failed=1

echo "== Starting the app"
SHELL=/bin/bash xvfb-run -a -s "-noreset" dbus-run-session \
    bash tests/launch_test.sh "$target/debug/xorez-terminal" || failed=1

for name in "${shells[@]}"; do
    echo "== Window, $name"
    # shellcheck disable=SC2016  # expanded by the inner shell
    timeout 1500 xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session \
        bash -c 'openbox >/dev/null 2>&1 & sleep 1; "$@"' run \
        "$window" "$name" || failed=1
done

if [ -n "$coverage" ]; then
    "$profdata" merge -sparse coverage/*.profraw -o coverage/all.profdata || exit 1
    objects=()
    while read -r program; do
        objects+=(--object "$program")
    done < <(sed -n 's/.*tests\/.* (\(.*\)).*/\1/p' "$HOME/built")
    "$cov" report "$target/debug/xorez-terminal" "${objects[@]}" \
        --instr-profile coverage/all.profdata \
        --sources src | tee coverage/report.txt
    lines="$(awk '$1 == "TOTAL" {print int($10)}' coverage/report.txt)"
    echo "Lines covered: ${lines:-0}%, at least $least% wanted"
    [ "${lines:-0}" -ge "$least" ] || failed=1
fi
[ "$failed" = 0 ] && echo "Everything passed." || echo "Something failed."
exit "$failed"
