#compdef peek

_peek() {
  _arguments -s \
    '(-q --query)'{-q,--query}'[filter non-interactively and print ranked paths]:query:' \
    '(-p --preview)'{-p,--preview}'[print a preview of the best match]' \
    '--hidden[include hidden files and directories]' \
    '--no-ignore[include files ignored by .gitignore]' \
    '--max-depth[limit traversal depth]:depth:(1 2 3)' \
    '(-0 --print0)'{-0,--print0}'[separate printed paths with NUL bytes]' \
    '(-h --help)'{-h,--help}'[print help]' \
    '(-V --version)'{-V,--version}'[print version]' \
    '*:root directory:_files -/'
}

_peek "$@"
