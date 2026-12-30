#!/usr/bin/env bash
# Start the app as other programs do and check the command really ran.
# Needs a display and a session bus, like tests/live_test.py.
set -u
app="$(cd "$(dirname "$0")/.." && pwd)/main.py"
work="$(mktemp -d)"
export HOME="$work" SLASH_TERMINAL_NO_UPDATE_CHECK=1
passed=0
failed=0

wait_for() {
    for _ in $(seq 60); do [ -e "$1" ] && return 0; sleep 0.25; done
    return 1
}

check() {  # name file arguments...
    local name="$1" file="$work/$2"
    shift 2
    python3 -B "$app" "$@" >>"$work/log" 2>&1 &
    if wait_for "$file"; then
        passed=$((passed + 1)); echo "PASS $name"
    else
        failed=$((failed + 1)); echo "FAIL $name"
    fi
}

round() {  # label
    check "$1: -- command" "$1-a" -- touch "$work/$1-a"
    check "$1: -e command" "$1-b" -e touch "$work/$1-b"
    check "$1: -x command" "$1-c" -x touch "$work/$1-c"
    check "$1: folder then command" "$1-d" --working-directory="$work" -- touch "$1-d"
    check "$1: command with its own options" "$1-e" -- sh -c "touch '$work/$1-e'"
    check "$1: command with --help" "$1-f" -- sh -c 'touch "$0"' "$work/$1-f" --help
}

# The first launch starts the app; "sleep" keeps a window open so that the
# rest are handed to the running one.
round first
python3 -B "$app" -- sleep 120 >>"$work/log" 2>&1 &
keeper=$!
sleep 4
round running
kill "$keeper" 2>/dev/null
wait 2>/dev/null

if grep -E "Traceback|unknown option" "$work/log"; then failed=$((failed + 1)); fi
echo "$passed passed, $failed failed"
rm -rf "$work"
[ "$failed" -eq 0 ]
