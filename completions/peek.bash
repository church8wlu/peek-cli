# bash completion for peek -*- shell-script -*-

_peek() {
    local cur prev
    COMPREPLY=()
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"

    case "$prev" in
        -q|--query)
            return 0
            ;;
        --max-depth)
            COMPREPLY=( $(compgen -W "1 2 3" -- "$cur") )
            return 0
            ;;
    esac

    if [[ "$cur" == -* ]]; then
        COMPREPLY=( $(compgen -W "--query --preview --hidden --no-ignore --max-depth --print0 --help --version -q -p -0 -h -V" -- "$cur") )
        return 0
    fi

    compopt -o filenames 2>/dev/null
    COMPREPLY=( $(compgen -d -- "$cur") )
}

complete -F _peek peek
