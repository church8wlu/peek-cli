//! Recursive file collection with hidden-file and depth filters.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct WalkOptions {
    pub hidden: bool,
    pub max_depth: Option<usize>,
    pub no_ignore: bool,
}

/// Collect regular files below `root`, returned relative to `root` with `/`
/// separators and sorted lexicographically. `.git` directories and symlinks
/// are always skipped.
pub fn collect(root: &Path, opts: &WalkOptions) -> Vec<String> {
    let mut out = Vec::new();
    let ignored = if opts.no_ignore {
        HashSet::new()
    } else {
        git_ignored(root)
    };
    visit(root, root, opts, &ignored, 0, &mut out);
    out.sort();
    out
}

// Ask Git for the ignored untracked entries, so nested rules and negation do
// not need a second implementation. Without Git or a work tree, walk normally.
fn git_ignored(root: &Path) -> HashSet<PathBuf> {
    let Ok(result) = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "core.fsmonitor=false",
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--directory",
            "--exclude-per-directory=.gitignore",
            "--",
            ".",
        ])
        .output()
    else {
        return HashSet::new();
    };
    if !result.status.success() {
        return HashSet::new();
    }

    result
        .stdout
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
        .filter_map(git_path)
        .collect()
}

#[cfg(unix)]
fn git_path(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
fn git_path(bytes: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(bytes).ok().map(PathBuf::from)
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn display_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().replace('\\', "/")
}

fn within_depth(opts: &WalkOptions, depth: usize) -> bool {
    opts.max_depth.map(|max| depth <= max).unwrap_or(true)
}

fn visit(
    root: &Path,
    dir: &Path,
    opts: &WalkOptions,
    ignored: &HashSet<PathBuf>,
    depth: usize,
    out: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy();
        if name == ".git" {
            continue;
        }
        if !opts.hidden && is_hidden(&name) {
            continue;
        }
        let path = entry.path();
        if ignored.contains(path.strip_prefix(root).unwrap_or(&path)) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let next_depth = depth + 1;
        if file_type.is_dir() {
            if within_depth(opts, next_depth) {
                visit(root, &path, opts, ignored, next_depth, out);
            }
        } else if file_type.is_file() && within_depth(opts, next_depth) {
            out.push(display_path(root, &path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "peek-cli-walk-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn skips_hidden_and_git_entries_by_default() {
        let root = temp_root("hidden");
        fs::write(root.join("visible.txt"), "ok").unwrap();
        fs::write(root.join(".secret"), "shh").unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/config"), "x").unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        let files = collect(&root, &WalkOptions::default());
        assert_eq!(
            files,
            vec!["src/main.rs".to_string(), "visible.txt".to_string()]
        );

        let opts = WalkOptions {
            hidden: true,
            ..WalkOptions::default()
        };
        let with_hidden = collect(&root, &opts);
        assert!(with_hidden.contains(&".secret".to_string()));
        assert!(!with_hidden.iter().any(|p| p.starts_with(".git/")));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn respects_max_depth() {
        let root = temp_root("depth");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("top.txt"), "1").unwrap();
        fs::write(root.join("a/mid.txt"), "2").unwrap();
        fs::write(root.join("a/b/deep.txt"), "3").unwrap();

        let opts = WalkOptions {
            max_depth: Some(1),
            ..WalkOptions::default()
        };
        assert_eq!(collect(&root, &opts), vec!["top.txt".to_string()]);

        let opts = WalkOptions {
            max_depth: Some(2),
            ..WalkOptions::default()
        };
        assert_eq!(
            collect(&root, &opts),
            vec!["a/mid.txt".to_string(), "top.txt".to_string()]
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn gitignore_filters_untracked_entries_but_not_tracked_files() {
        let root = temp_root("ignore");
        let template = temp_root("git-template");
        let git = |args: &[&str]| {
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        };
        assert!(git(&[
            "init",
            "-q",
            "--template",
            template.to_str().unwrap()
        ]));
        fs::create_dir(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join(".gitignore"), "target/\n*.gen\n").unwrap();
        fs::write(root.join("src/.gitignore"), "*.tmp\n!keep.tmp\n").unwrap();
        for path in [
            "src/main.rs",
            "src/generated.gen",
            "src/drop.tmp",
            "src/keep.tmp",
            "target/debug/main-copy.rs",
            "target/tracked.rs",
        ] {
            fs::write(root.join(path), "fixture").unwrap();
        }
        assert!(git(&["add", "-f", "--", "target/tracked.rs"]));

        assert_eq!(
            collect(&root, &WalkOptions::default()),
            ["src/keep.tmp", "src/main.rs", "target/tracked.rs"]
        );
        assert_eq!(
            collect(&root.join("src"), &WalkOptions::default()),
            ["keep.tmp", "main.rs"]
        );
        let files = collect(
            &root,
            &WalkOptions {
                no_ignore: true,
                ..WalkOptions::default()
            },
        );
        assert!(files.iter().any(|path| path == "target/debug/main-copy.rs"));
        assert!(files.iter().any(|path| path == "src/generated.gen"));
        assert!(!files.iter().any(|path| path.starts_with(".git")));

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(template).unwrap();
    }
}
