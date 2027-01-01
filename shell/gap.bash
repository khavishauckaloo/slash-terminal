# Used only inside Xorez Terminal. Your own ~/.bashrc is read first and not changed.
[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc"

__xorez_mark() { printf '\e]666;vte.ext.xorez.%s!\e\\' "$1"; }

__xorez_command() {
    local line
    line=$(HISTTIMEFORMAT= history 1 | sed '1s/^ *[0-9]*[* ] //' | head -c 2000 | base64 -w0)
    printf '\e]666;vte.ext.xorez.command=%s\e\\' "$line"
}

__xorez_gap() {
    local status=$? last
    if [ -n "$__xorez_ran" ]; then
        __xorez_ran=
        __xorez_command
        printf '\e]666;vte.ext.xorez.status=%s\e\\' "$status"
        if [ "$status" = 0 ]; then __xorez_mark ok; else __xorez_mark fail; fi
        last=$(HISTTIMEFORMAT= history 1)
        [[ $last =~ ^\ *[0-9]+\*?\ +(clear|reset)($|\ ) ]] || echo
    fi
    __xorez_mark prompt
    return $status
}
# PS0 is expanded only when a command is about to run, so an empty Enter
# adds no gap. It goes first: the system's own PS0 ends in a backslash that
# would eat it.
PS0='${PS0:$((__xorez_ran=1,0)):0}$(__xorez_mark run)'"${PS0-}"
PROMPT_COMMAND=(__xorez_gap ${PROMPT_COMMAND[@]+"${PROMPT_COMMAND[@]}"})
