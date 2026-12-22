//! peek - fuzzy file finder with live preview.

mod fuzzy;
mod preview;
mod term;
mod walk;

use preview::Preview;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use term::{Key, RawMode};
use walk::WalkOptions;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
peek - fuzzy file finder with live preview

USAGE:
    peek [OPTIONS] [ROOT]

ARGS:
    <ROOT>    Directory to search (default: .)

OPTIONS:
    -q, --query <TEXT>   Filter non-interactively and print ranked paths
    -p, --preview        With --query, print a preview of the best match
        --hidden         Include hidden files and directories
        --no-ignore      Include files ignored by .gitignore
        --max-depth <N>  Limit traversal depth (1 = direct children)
    -0, --print0         Separate printed paths with NUL bytes
    -h, --help           Print this help
    -V, --version        Print version

EXAMPLES:
    peek --query rs src
    peek --hidden --max-depth 2
    peek                  Run the interactive finder in the current directory

EXIT CODES:
    0  success (matches printed or selection confirmed)
    1  no matches, or interactive session cancelled
    2  invalid arguments
    3  root directory or output could not be read/written
";

struct Options {
    root: PathBuf,
    query: Option<String>,
    preview: bool,
    hidden: bool,
    no_ignore: bool,
    max_depth: Option<usize>,
    print0: bool,
}

enum ParseOutcome {
    Run(Options),
    Help,
    Version,
}

fn parse_args(args: &[String]) -> Result<ParseOutcome, String> {
    let mut opts = Options {
        root: PathBuf::from("."),
        query: None,
        preview: false,
        hidden: false,
        no_ignore: false,
        max_depth: None,
        print0: false,
    };
    let mut positional: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "-V" | "--version" => return Ok(ParseOutcome::Version),
            "-p" | "--preview" => opts.preview = true,
            "--hidden" => opts.hidden = true,
            "--no-ignore" => opts.no_ignore = true,
            "-0" | "--print0" => opts.print0 = true,
            "-q" | "--query" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| "--query requires a value".to_string())?;
                opts.query = Some(value.clone());
            }
            "--max-depth" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| "--max-depth requires a number".to_string())?;
                let depth = value
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --max-depth value: {value}"))?;
                opts.max_depth = Some(depth);
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("unknown option: {other}"));
            }
            other => {
                if positional.is_some() {
                    return Err(format!("unexpected argument: {other}"));
                }
                positional = Some(other.to_string());
            }
        }
        i += 1;
    }
    if let Some(root) = positional {
        opts.root = PathBuf::from(root);
    }
    Ok(ParseOutcome::Run(opts))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(ParseOutcome::Help) => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(ParseOutcome::Version) => {
            println!("peek {VERSION}");
            return ExitCode::SUCCESS;
        }
        Ok(ParseOutcome::Run(opts)) => opts,
        Err(msg) => {
            eprintln!("peek: {msg}\nTry 'peek --help'.");
            return ExitCode::from(2);
        }
    };
    if !opts.root.is_dir() {
        eprintln!(
            "peek: root is not a readable directory: {}",
            opts.root.display()
        );
        return ExitCode::from(3);
    }
    let walk_opts = WalkOptions {
        hidden: opts.hidden,
        max_depth: opts.max_depth,
        no_ignore: opts.no_ignore,
    };
    let files = walk::collect(&opts.root, &walk_opts);
    match opts.query.clone() {
        Some(query) => run_query(&opts, &files, &query),
        None => run_interactive(&opts, &files),
    }
}

fn run_query(opts: &Options, files: &[String], query: &str) -> ExitCode {
    let matches = fuzzy::rank(query, files);
    if matches.is_empty() {
        return ExitCode::from(1);
    }
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let sep: &[u8] = if opts.print0 { b"\0" } else { b"\n" };
    for m in &matches {
        if out.write_all(m.path.as_bytes()).is_err() || out.write_all(sep).is_err() {
            return ExitCode::from(3);
        }
    }
    if opts.preview {
        let best = &matches[0].path;
        let preview = Preview::read(&opts.root.join(best), 12, 100);
        if opts.print0 {
            eprintln!("--- preview: {best} ---");
            for line in preview.render(100) {
                eprintln!("{line}");
            }
        } else {
            let _ = writeln!(out, "--- preview: {best} ---");
            for line in preview.render(100) {
                let _ = writeln!(out, "{line}");
            }
        }
    }
    if out.flush().is_err() {
        return ExitCode::from(3);
    }
    ExitCode::SUCCESS
}

fn run_interactive(opts: &Options, files: &[String]) -> ExitCode {
    let mut raw = match RawMode::enter() {
        Ok(raw) => raw,
        Err(_) => return run_piped_query(opts, files),
    };
    let mut query = String::new();
    let mut selected: usize = 0;
    let mut stdin = io::stdin();
    let mut stdout = io::stdout();
    let width = term::terminal_width();
    let result;
    loop {
        let matches = fuzzy::rank(&query, files);
        if selected >= matches.len() {
            selected = matches.len().saturating_sub(1);
        }
        draw(&mut stdout, opts, &query, &matches, selected, width);
        match term::read_key(&mut stdin) {
            Ok(Key::Char(ch)) => {
                query.push(ch);
                selected = 0;
            }
            Ok(Key::Backspace) => {
                query.pop();
                selected = 0;
            }
            Ok(Key::Tab) => {
                if !matches.is_empty() {
                    selected = (selected + 1) % matches.len();
                }
            }
            Ok(Key::Enter) => {
                if matches.is_empty() {
                    continue;
                }
                let chosen = matches[selected].path.clone();
                raw.restore();
                let _ = write!(stdout, "\r\x1b[2K{chosen}\r\n");
                let _ = stdout.flush();
                result = ExitCode::SUCCESS;
                break;
            }
            Ok(Key::Escape) | Ok(Key::CtrlC) | Err(_) => {
                raw.restore();
                let _ = write!(stdout, "\r\x1b[2K");
                let _ = stdout.flush();
                result = ExitCode::from(1);
                break;
            }
            Ok(Key::Unknown) => {}
        }
    }
    result
}

fn run_piped_query(opts: &Options, files: &[String]) -> ExitCode {
    let mut line = String::new();
    let stdin = io::stdin();
    if stdin.lock().read_line(&mut line).is_err() {
        eprintln!("peek: no terminal available and stdin is unreadable");
        return ExitCode::from(3);
    }
    let query = line.trim_end_matches(['\r', '\n']).to_string();
    run_query(opts, files, &query)
}

fn draw(
    stdout: &mut io::Stdout,
    opts: &Options,
    query: &str,
    matches: &[fuzzy::Match],
    selected: usize,
    width: usize,
) {
    const LIST_ROWS: usize = 8;
    const PREVIEW_ROWS: usize = 10;

    let mut screen = String::new();
    screen.push_str("\x1b[2J\x1b[H");
    screen.push_str(&format!("peek> {query}\r\n"));
    screen.push_str("type to filter | Tab next match | Enter select | Esc quit\r\n\r\n");

    for (i, m) in matches.iter().take(LIST_ROWS).enumerate() {
        let line = render_match(query, &m.path, width.saturating_sub(8));
        if i == selected {
            screen.push_str(&format!("\x1b[7m> {line}\x1b[0m\r\n"));
        } else {
            screen.push_str(&format!("  {line}\r\n"));
        }
    }
    if matches.is_empty() {
        screen.push_str("  (no matches)\r\n");
    } else if matches.len() > LIST_ROWS {
        screen.push_str(&format!("  ... {} more\r\n", matches.len() - LIST_ROWS));
    }

    screen.push_str("\r\n");
    if let Some(m) = matches.get(selected) {
        let full = opts.root.join(&m.path);
        let preview = Preview::read(&full, PREVIEW_ROWS, width.saturating_sub(8));
        screen.push_str(&format!("--- {} ---\r\n", m.path));
        for line in preview.render(width) {
            screen.push_str(&format!("{line}\r\n"));
        }
    }

    let _ = stdout.write_all(screen.as_bytes());
    let _ = stdout.flush();
}

fn render_match(query: &str, path: &str, max_chars: usize) -> String {
    let positions = fuzzy::matched_positions(query, path);
    let mut out = String::new();
    let mut visible = 0usize;
    let mut bold = false;
    for (i, ch) in path.chars().enumerate() {
        if visible >= max_chars {
            break;
        }
        let is_hit = positions.contains(&i);
        match (is_hit, bold) {
            (true, false) => {
                out.push_str("\x1b[1m");
                bold = true;
            }
            (false, true) => {
                out.push_str("\x1b[0m");
                bold = false;
            }
            _ => {}
        }
        out.push(ch);
        visible += 1;
    }
    if bold {
        out.push_str("\x1b[0m");
    }
    out
}
