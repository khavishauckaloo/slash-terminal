# Used only inside Slash Terminal. Hand back to your own zsh files, then add a
# blank line after each command.
if [[ -n $SLASH_ZDOTDIR ]]; then ZDOTDIR=$SLASH_ZDOTDIR; else unset ZDOTDIR; fi
unset SLASH_ZDOTDIR
[[ -f ${ZDOTDIR:-$HOME}/.zshenv ]] && source ${ZDOTDIR:-$HOME}/.zshenv

if [[ -o interactive ]]; then
    __slash_mark() { printf '\e]666;vte.ext.slash.%s!\e\\' $1 }
    __slash_preexec() { __slash_last=$1; __slash_mark run }
    __slash_precmd() {
        local code=$?
        if (( ${+__slash_last} )); then
            printf '\e]666;vte.ext.slash.command=%s\e\\' "$(print -rn -- $__slash_last | head -c 2000 | base64 -w0)"
            printf '\e]666;vte.ext.slash.status=%s\e\\' $code
            if (( code == 0 )); then __slash_mark ok; else __slash_mark fail; fi
            [[ $__slash_last =~ '^[[:space:]]*(clear|reset)([[:space:]]|$)' ]] || print
            unset __slash_last
        fi
        __slash_mark prompt
    }
    autoload -Uz add-zsh-hook
    add-zsh-hook preexec __slash_preexec
    add-zsh-hook precmd __slash_precmd
fi
