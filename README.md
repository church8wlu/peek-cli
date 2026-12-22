# peek-cli

`peek` is a small fuzzy file finder with a live preview pane, written in Rust
with no external dependencies. It is built for the moment you half-remember a
filename: type a few letters, see the ranked matches, glance at the file
contents, and get on with your work.

![peek demo](docs/demo.gif)

> Demo GIF placeholder: record a short terminal session with `asciinema` or
> `vhs` and commit it as `docs/demo.gif`.

## Why

Most finders either score matches without showing you anything useful or
require a full-blown TUI stack. `peek` stays close to the shell:

- subsequence fuzzy matching with bonuses for word boundaries and consecutive
  characters, so `mmrs` finds `src/main.rs` and `mcfg` finds
  `Cargo.toml`-adjacent files quickly;
- a preview pane with line numbers, binary detection, and an honest
  "N more lines" marker;
- a non-interactive `--query` mode that composes with `xargs`, `fzf`, and
  shell scripts via `--print0`;
- sensible defaults: skip hidden entries and `.git`, deterministic ordering.

In a Git working tree, `peek` uses Git to skip untracked paths matched by
`.gitignore`. Tracked files remain searchable. Use `--no-ignore` to include
ignored files; hidden paths still need `--hidden`. Without Git, or outside a
Git working tree, `peek` falls back to its normal directory walk.

## Install

```sh
# from a checkout
cargo install --path .

# or build and run in place
cargo build --release
./target/release/peek --help
```

Requires Rust 1.70 or newer. On Unix-like systems `stty` is used for raw
terminal input; without a TTY, `peek` reads a single query line from stdin.

## Usage

```sh
# interactive: type to filter, Tab cycles matches, Enter prints the selection
peek

# search another directory, including hidden files, two levels deep
peek --hidden --max-depth 2 ~/projects

# scripted: print ranked matches for a query
peek --query rs src

# scripted with a preview of the best match
peek --query main --preview

# NUL-separated output for safe pipelines
peek --query test --print0 | xargs -0 wc -l
```

### Interactive keys

| Key         | Action                          |
| ----------- | ------------------------------- |
| printable   | extend the query                |
| Backspace   | remove the last query character |
| Tab         | select the next match           |
| Enter       | print the selected path and exit |
| Esc, Ctrl-C | cancel and exit                 |

### Options

| Flag                    | Description                                       |
| ----------------------- | ------------------------------------------------- |
| `-q, --query <TEXT>`    | filter non-interactively and print ranked paths   |
| `-p, --preview`         | with `--query`, print a preview of the best match |
| `--hidden`              | include hidden files and directories              |
| `--no-ignore`           | include files ignored by `.gitignore`               |
| `--max-depth <N>`       | limit traversal depth (1 = direct children)       |
| `-0, --print0`          | separate printed paths with NUL bytes             |
| `-h, --help`            | print help                                        |
| `-V, --version`         | print version                                     |

### Exit codes

| Code | Meaning                                               |
| ---- | ----------------------------------------------------- |
| `0`  | success: matches printed or selection confirmed       |
| `1`  | no matches, or the interactive session was cancelled  |
| `2`  | invalid arguments                                     |
| `3`  | root directory or output could not be read/written    |

## Shell completions

Bash and Zsh completion scripts live in `completions/`:

```sh
# bash
source completions/peek.bash

# zsh (after adding completions/ to your $fpath)
autoload -Uz compinit && compinit
```

## Layout

```
.
├── Cargo.toml
├── LICENSE
├── README.md
├── completions/
│   ├── peek.bash        # bash completion for flags and root directory
│   └── peek.zsh         # zsh completion
└── src/
    ├── main.rs          # argument parsing, query and interactive modes
    ├── fuzzy.rs         # subsequence scoring and ranking
    ├── preview.rs       # preview reading and rendering
    ├── term.rs          # raw-mode terminal helpers and key decoding
    └── walk.rs          # recursive file collection with filters
```

## License

MIT, see [LICENSE](LICENSE).
