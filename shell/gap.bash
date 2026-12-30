# Used only inside Slash Terminal. Your own ~/.bashrc is read first and not changed.
[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc"

__slash_mark() { printf '\e]666;vte.ext.slash.%s!\e\\' "$1"; }

__slash_command() {
    local line
    line=$(HISTTIMEFORMAT= history 1 | sed '1s/^ *[0-9]*[* ] //' | head -c 2000 | base64 -w0)
    printf '\e]666;vte.ext.slash.command=%s\e\\' "$line"
}

__slash_gap() {
    local status=$? last
    if [ -n "$__slash_ran" ]; then
        __slash_ran=
        __slash_command
        printf '\e]666;vte.ext.slash.status=%s\e\\' "$status"
        if [ "$status" = 0 ]; then __slash_mark ok; else __slash_mark fail; fi
        last=$(HISTTIMEFORMAT= history 1)
        [[ $last =~ ^\ *[0-9]+\*?\ +(clear|reset)($|\ ) ]] || echo
    fi
    __slash_mark prompt
    return $status
}
# PS0 is expanded only when a command is about to run, so an empty Enter
# adds no gap. It goes first: the system's own PS0 ends in a backslash that
# would eat it.
PS0='${PS0:$((__slash_ran=1,0)):0}$(__slash_mark run)'"${PS0-}"
PROMPT_COMMAND=(__slash_gap ${PROMPT_COMMAND[@]+"${PROMPT_COMMAND[@]}"})
