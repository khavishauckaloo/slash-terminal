# Used only inside Xorez Terminal. Hand back to your own zsh files, then add a
# blank line after each command.
if [[ -n $XOREZ_ZDOTDIR ]]; then ZDOTDIR=$XOREZ_ZDOTDIR; else unset ZDOTDIR; fi
unset XOREZ_ZDOTDIR
[[ -f ${ZDOTDIR:-$HOME}/.zshenv ]] && source ${ZDOTDIR:-$HOME}/.zshenv

if [[ -o interactive ]]; then
    __xorez_mark() { printf '\e]666;vte.ext.xorez.%s!\e\\' $1 }
    __xorez_preexec() { __xorez_last=$1; __xorez_mark run }
    __xorez_precmd() {
        local code=$?
        if (( ${+__xorez_last} )); then
            printf '\e]666;vte.ext.xorez.command=%s\e\\' "$(print -rn -- $__xorez_last | head -c 2000 | base64 -w0)"
            printf '\e]666;vte.ext.xorez.status=%s\e\\' $code
            if (( code == 0 )); then __xorez_mark ok; else __xorez_mark fail; fi
            [[ $__xorez_last =~ '^[[:space:]]*(clear|reset)([[:space:]]|$)' ]] || print
            unset __xorez_last
        fi
        __xorez_mark prompt
    }
    autoload -Uz add-zsh-hook
    add-zsh-hook preexec __xorez_preexec
    add-zsh-hook precmd __xorez_precmd
fi
