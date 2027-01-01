# Used only inside Xorez Terminal: a blank line after each command, and markers
# that tell the app when a command starts and ends.
function __xorez_mark
    printf '\e]666;vte.ext.xorez.%s!\e\\' $argv[1]
end
function __xorez_run --on-event fish_preexec
    __xorez_mark run
end
function __xorez_done --on-event fish_postexec
    set -l code $status
    printf '\e]666;vte.ext.xorez.command=%s\e\\' (string join \n -- $argv[1] | head -c 2000 | base64 -w0)
    printf '\e]666;vte.ext.xorez.status=%s\e\\' $code
    if test $code -eq 0
        __xorez_mark ok
    else
        __xorez_mark fail
    end
    string match -qr '^\s*(clear|reset)(\s|$)' -- $argv[1]; or echo
end
function __xorez_prompt --on-event fish_prompt
    __xorez_mark prompt
end
