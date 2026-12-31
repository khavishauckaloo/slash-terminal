#!/usr/bin/env bash
# Start the app as other programs do and check the command really ran.
# Needs a display and a session bus, like the window tests.
set -u
app="${1:?the program to test}"
work="$(mktemp -d)"
export HOME="$work" XDG_RUNTIME_DIR="$work" SLASH_TERMINAL_NO_UPDATE_CHECK=1
passed=0
failed=0

wait_for() {
    for _ in $(seq 300); do [ -e "$1" ] && return 0; sleep 0.05; done
    return 1
}

result() {  # name status
    if [ "$2" = 0 ]; then
        passed=$((passed + 1)); echo "PASS $1"
    else
        failed=$((failed + 1)); echo "FAIL $1"
    fi
}

check() {  # name file arguments...
    local name="$1" file="$work/$2"
    shift 2
    "$app" "$@" >>"$work/log" 2>&1 &
    wait_for "$file"
    result "$name" $?
}

round() {  # label
    check "$1: -- command" "$1-a" -- touch "$work/$1-a"
    check "$1: -e command" "$1-b" -e touch "$work/$1-b"
    check "$1: -x command" "$1-c" -x touch "$work/$1-c"
    check "$1: folder then command" "$1-d" --working-directory="$work" -- touch "$1-d"
    check "$1: command with its own options" "$1-e" -- sh -c "touch '$work/$1-e'"
    check "$1: command with --help" "$1-f" -- sh -c 'touch "$0"' "$work/$1-f" --help
}

# Start it again and again just as the last window closes.
opened=0
for n in $(seq 30); do
    "$app" -- touch "$work/again-$n" >>"$work/log" 2>&1 &
    wait_for "$work/again-$n" && opened=$((opened + 1))
done
[ "$opened" = 30 ] || echo "Only $opened of 30 opened"
result "opens while an older copy is closing" $((30 - opened))

# The first launch starts the app; "sleep" keeps a window open so that the
# rest are handed to the running one.
round first
"$app" -- sleep 120 >>"$work/log" 2>&1 &
keeper=$!
sleep 4
round running

# A second launch reports a bad option to its own caller.
"$app" --nope >"$work/said" 2>&1
[ $? = 2 ] && grep -q "unknown option" "$work/said"
result "a bad option ends with an error" $?

# Logging out sends this. The shell files must not be left behind.
kill "$keeper" 2>/dev/null
wait "$keeper"
result "leaves cleanly when the session ends" $?
wait
[ -z "$(find "$work" -maxdepth 1 -name 'slash-terminal-*')" ]
result "leaves no temporary files" $?

"$app" --version | grep -q "^Slash Terminal "
result "says its version without a window" $?

if grep -E "panicked|unknown option|CRITICAL" "$work/log"; then failed=$((failed + 1)); fi
echo "$passed passed, $failed failed"
rm -rf "$work"
[ "$failed" -eq 0 ]
