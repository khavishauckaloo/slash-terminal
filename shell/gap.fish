# Used only inside Slash Terminal: a blank line after each command, and markers
# that tell the app when a command starts and ends.
function __slash_mark
    printf '\e]666;vte.ext.slash.%s!\e\\' $argv[1]
end
function __slash_run --on-event fish_preexec
    __slash_mark run
end
function __slash_done --on-event fish_postexec
    set -l code $status
    printf '\e]666;vte.ext.slash.command=%s\e\\' (string join \n -- $argv[1] | head -c 2000 | base64 -w0)
    printf '\e]666;vte.ext.slash.status=%s\e\\' $code
    if test $code -eq 0
        __slash_mark ok
    else
        __slash_mark fail
    end
    string match -qr '^\s*(clear|reset)(\s|$)' -- $argv[1]; or echo
end
function __slash_prompt --on-event fish_prompt
    __slash_mark prompt
end
