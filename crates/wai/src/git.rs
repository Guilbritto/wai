use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::proc;
use crate::review::diff::{BIG_FILE, Body, Listing, MAX_FILES, added_file, parse};
use crate::source_control::rules::{Status, parse_status};

pub(crate) const SUBMODULE_HINT: &str = "Pick the submodule's folder to work in a worktree";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Repo {
    pub root: PathBuf,
    pub current: Option<String>,
    pub default: String,
    pub branches: Vec<String>,
    pub dirty: usize,
    pub submodules: bool,
    pub origin: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Head {
    /// `--show-toplevel` of the folder: a linked worktree's own root.
    pub root: PathBuf,
    /// The repository's main working tree.
    pub folder: PathBuf,
    pub branch: Option<String>,
    pub worktree: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    pub from: String,
    pub fetch_failed: Option<String>,
}

/// The only place a git process is built: never prompts, never reads stdin.
pub(crate) fn command(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    // wai has no console on Windows: without this every git call flashes one.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    #[cfg(test)]
    c.env(
        "GIT_CONFIG_GLOBAL",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
    )
    .env("GIT_CONFIG_NOSYSTEM", "1");
    c
}

fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out =
        proc::output(command(dir).args(args)).map_err(|e| format!("could not run git: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    Err(stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map_or_else(|| out.status.to_string(), |l| l.trim().to_string()))
}

fn ok(dir: &Path, args: &[&str]) -> bool {
    run(dir, args).is_ok()
}

fn current_branch(dir: &Path) -> Option<String> {
    run(dir, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .filter(|b| !b.is_empty())
}

/// The repository's default branch: `origin/HEAD`, else a local `main` or `master`, else the
/// branch checked out.
pub(crate) fn default_branch(root: &Path, current: Option<&str>) -> String {
    run(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|b| b.strip_prefix("origin/").map(str::to_string))
    .or_else(|| {
        ["main", "master"]
            .into_iter()
            .find(|b| {
                ok(
                    root,
                    &[
                        "rev-parse",
                        "--verify",
                        "--quiet",
                        &format!("refs/heads/{b}"),
                    ],
                )
            })
            .map(str::to_string)
    })
    .or_else(|| current.map(str::to_string))
    .unwrap_or_else(|| "HEAD".to_string())
}

pub(crate) fn repo(folder: &Path) -> Option<Repo> {
    let top = run(folder, &["rev-parse", "--show-toplevel"]).ok()?;
    let root = wai_settings::try_canonical(Path::new(&top)).ok()?;
    let current = current_branch(&root);
    let branches = run(
        &root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)",
            "refs/heads",
        ],
    )
    .unwrap_or_default()
    .lines()
    .map(str::to_string)
    .collect();
    let default = default_branch(&root, current.as_deref());
    let dirty = run(&root, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    Some(Repo {
        submodules: root.join(".gitmodules").exists(),
        origin: ok(&root, &["remote", "get-url", "origin"]),
        root,
        current,
        default,
        branches,
        dirty,
    })
}

/// Where Review's tabs start from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewBase {
    /// The repository's top level, also when the session's folder is a subfolder.
    pub root: PathBuf,
    pub has_head: bool,
    pub default: String,
    /// `HEAD` and the default branch's merge base; `None` when they share no commit.
    pub merge_base: Option<String>,
}

/// A Review Git process: `command` that takes no optional locks, so reading never wakes the
/// project watcher.
fn review_command(dir: &Path) -> Command {
    let mut c = command(dir);
    c.env("GIT_OPTIONAL_LOCKS", "0");
    c
}

/// Review's `run`, untrimmed: stdout, or Git's first non-empty stderr line.
fn review_out(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = proc::output(review_command(dir).args(args))
        .map_err(|e| format!("could not run git: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    Err(first_error_line(&out.stderr, out.status))
}

fn review_run(dir: &Path, args: &[&str]) -> Result<String, String> {
    review_out(dir, args).map(|out| String::from_utf8_lossy(&out).trim().to_string())
}

fn first_error_line(stderr: &[u8], status: std::process::ExitStatus) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .find(|l| !l.trim().is_empty())
        .map_or_else(|| status.to_string(), |l| l.trim().to_string())
}

/// The bases of Review's tabs for a session folder; `None` outside Git. Blocking: background
/// executor.
pub(crate) fn review_base(dir: &Path) -> Option<ReviewBase> {
    let top = review_run(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let root = wai_settings::try_canonical(Path::new(&top)).ok()?;
    let verify = |rev: &str| review_run(&root, &["rev-parse", "--verify", "--quiet", rev]).is_ok();
    let has_head = verify("HEAD");
    let default = default_branch(&root, current_branch(&root).as_deref());
    let merge_base = has_head
        .then(|| {
            let origin = format!("origin/{default}");
            let against = if verify(&format!("refs/remotes/{origin}")) {
                origin
            } else {
                default.clone()
            };
            review_run(&root, &["merge-base", "HEAD", &against]).ok()
        })
        .flatten()
        .filter(|b| !b.is_empty());
    Some(ReviewBase {
        root,
        has_head,
        default,
        merge_base,
    })
}

fn has_head(root: &Path) -> bool {
    review_run(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
}

/// Files Git does not track and does not ignore, relative to `root`; with no commits, every file
/// Git does not ignore (they all count as added).
pub(crate) fn untracked(root: &Path) -> Result<Vec<String>, String> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
    if !has_head(root) {
        args.insert(1, "--cached");
    }
    Ok(String::from_utf8_lossy(&review_out(root, &args)?)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect())
}

/// A tab's diff against `base` (a commit) plus the untracked files as added, held to
/// `MAX_FILES` files. With no commits there is no diff: every file is added. Blocking:
/// background executor.
pub(crate) fn diff_tab(root: &Path, base: &str) -> Result<Listing, String> {
    let mut listing = if has_head(root) {
        let mut listing = diff_listing(root, base)?;
        // Git compares two files over 10 MB by hash, so an edit that keeps the size reads as text.
        for file in &mut listing.files {
            if std::fs::metadata(root.join(&file.path)).is_ok_and(|m| m.len() > BIG_FILE) {
                (file.added, file.removed, file.body) = (0, 0, Body::Binary);
            }
        }
        listing
    } else {
        Listing {
            files: Vec::new(),
            more: 0,
        }
    };
    for path in untracked(root)? {
        let Ok(meta) = std::fs::metadata(root.join(&path)) else {
            continue;
        };
        let bytes = if meta.len() > BIG_FILE {
            Vec::new()
        } else if let Ok(bytes) = std::fs::read(root.join(&path)) {
            bytes
        } else {
            continue;
        };
        if listing.files.len() < MAX_FILES {
            listing.files.push(added_file(&path, &bytes, meta.len()));
        } else {
            listing.more += 1;
        }
    }
    Ok(listing)
}

/// `git diff -M <base>`, streamed into `parse`.
fn diff_listing(root: &Path, base: &str) -> Result<Listing, String> {
    let running = proc::Running::start(review_command(root).args([
        "-c",
        "core.bigFileThreshold=10m",
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "-M",
        base,
    ]))
    .map_err(|e| format!("could not run git: {e}"))?;
    let mut out = BufReader::new(running);
    let lines = std::iter::from_fn(|| {
        let mut buf = Vec::new();
        match out.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => None,
            Ok(_) => {
                if buf.ends_with(b"\n") {
                    buf.pop();
                }
                Some(String::from_utf8_lossy(&buf).into_owned())
            }
        }
    });
    let listing = parse(lines);
    let (status, stderr) = out.into_inner().finish().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(listing)
    } else {
        Err(first_error_line(&stderr, status))
    }
}

/// How many files `diff_tab` would list, without reading them.
pub(crate) fn tab_count(root: &Path, base: &str) -> Result<usize, String> {
    let changed = if has_head(root) {
        String::from_utf8_lossy(&review_out(
            root,
            &["diff", "--name-only", "-z", "-M", base],
        )?)
        .split('\0')
        .filter(|p| !p.is_empty())
        .count()
    } else {
        0
    };
    Ok(changed + untracked(root)?.len())
}

/// The Files tree's status letters: `M` modified, `A` added, `D` deleted, `R` renamed, `U`
/// untracked, by absolute path (an untracked folder is one entry). Empty outside a repository.
/// Blocking: background executor.
pub(crate) fn status_letters(folder: &Path) -> std::collections::HashMap<PathBuf, char> {
    let Ok(top) = run(folder, &["rev-parse", "--show-toplevel"]) else {
        return Default::default();
    };
    let Ok(top) = wai_settings::try_canonical(Path::new(&top)) else {
        return Default::default();
    };
    // Reading must not rewrite the index: that wakes the watcher, which reads again.
    let mut status = review_command(&top);
    let Ok(out) = proc::output(status.args(["status", "--porcelain=v1", "-z"])) else {
        return Default::default();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut fields = text.split('\0');
    let mut letters = std::collections::HashMap::new();
    while let Some(entry) = fields.next() {
        let mut chars = entry.chars();
        let (Some(x), Some(y)) = (chars.next(), chars.next()) else {
            continue;
        };
        if matches!(x, 'R' | 'C') {
            fields.next(); // the original path
        }
        let letter = match (x, y) {
            ('?', _) => 'U',
            ('A', _) => 'A',
            (_, 'D') | ('D', _) => 'D',
            ('R', _) => 'R',
            _ => 'M',
        };
        let path = entry.get(3..).unwrap_or_default().trim_end_matches('/');
        letters.insert(top.join(path), letter);
    }
    letters
}

pub(crate) fn head(folder: &Path) -> Option<Head> {
    let out = run(
        folder,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ],
    )
    .ok()?;
    let mut lines = out.lines();
    let (top, git_dir, common) = (lines.next()?, lines.next()?, lines.next()?);
    let canon = |p: &str| wai_settings::canonical(Path::new(p));
    let root = canon(top);
    let worktree = git_dir != common;
    let main_dir = if worktree {
        main_folder(folder, common)
    } else {
        None
    };
    let main = main_dir.map_or_else(|| root.clone(), |m| canon(&m));
    Some(Head {
        branch: current_branch(&root),
        root,
        folder: main,
        worktree,
    })
}

/// The main working tree of the repository `folder` is in, as `head` names it, read from Git's
/// own files: no process, so a new session's project is known at once. `None` outside a repository.
pub(crate) fn main_checkout(folder: &Path) -> Option<PathBuf> {
    let folder = wai_settings::canonical(folder);
    let root = folder.ancestors().find(|dir| {
        let git = dir.join(".git");
        git.is_file() || git.join("HEAD").exists()
    })?;
    Some(linked_to(root).unwrap_or_else(|| wai_settings::canonical(root)))
}

/// The main working tree when `root` is a linked worktree: its `.git` is a file that names its
/// folder in the common dir. A submodule's common dir names its own folder in `core.worktree`; a
/// bare repository has none.
fn linked_to(root: &Path) -> Option<PathBuf> {
    let file = std::fs::read_to_string(root.join(".git")).ok()?;
    let dir = root.join(file.lines().next()?.strip_prefix("gitdir:")?.trim());
    let common = std::fs::read_to_string(dir.join("commondir")).ok()?;
    let common = wai_settings::canonical(&dir.join(common.trim()));
    if common.ends_with(".git") {
        return common.parent().map(Path::to_path_buf);
    }
    let config = std::fs::read_to_string(common.join("config")).ok()?;
    let worktree = config.lines().find_map(|line| {
        let value = line.trim().strip_prefix("worktree")?.trim_start();
        Some(value.strip_prefix('=')?.trim().trim_matches('"'))
    })?;
    Some(wai_settings::canonical(&common.join(worktree)))
}

/// The first entry of `worktree list` is the main working tree; for a submodule it names
/// the git dir itself, whose `core.worktree` gives the real folder.
fn main_folder(dir: &Path, common: &str) -> Option<String> {
    let list = run(dir, &["worktree", "list", "--porcelain"]).ok()?;
    let first = list.lines().find_map(|l| l.strip_prefix("worktree "))?;
    if Path::new(first) == Path::new(common) {
        run(dir, &["--git-dir", common, "rev-parse", "--show-toplevel"]).ok()
    } else {
        Some(first.to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorktreeEntry {
    pub path: PathBuf,
    /// `None` for a detached `HEAD`.
    pub branch: Option<String>,
    pub main: bool,
}

/// The repository's worktrees, after pruning those whose folder is gone: the main one first,
/// then Git's order. Blocking: background executor.
pub(crate) fn worktree_list(root: &Path) -> Result<Vec<WorktreeEntry>, String> {
    run(root, &["worktree", "prune"])?;
    let list = run(root, &["worktree", "list", "--porcelain"])?;
    Ok(list
        .split("\n\n")
        .filter_map(|block| {
            let path = block.lines().find_map(|l| l.strip_prefix("worktree "))?;
            let branch = block
                .lines()
                .find_map(|l| l.strip_prefix("branch refs/heads/"))
                .map(str::to_string);
            Some((wai_settings::canonical(Path::new(path)), branch))
        })
        .enumerate()
        .map(|(i, (path, branch))| WorktreeEntry {
            path,
            branch,
            main: i == 0,
        })
        .collect())
}

/// Lines of `status --porcelain`, untracked files included one by one (`-uall`).
pub(crate) fn uncommitted(path: &Path) -> usize {
    run(path, &["status", "--porcelain", "-uall"]).map_or(0, |s| s.lines().count())
}

/// Commits `branch` holds that `default` does not.
pub(crate) fn ahead(root: &Path, default: &str, branch: &str) -> usize {
    run(
        root,
        &["rev-list", "--count", &format!("{default}..{branch}")],
    )
    .ok()
    .and_then(|n| n.parse().ok())
    .unwrap_or(0)
}

/// When `branch`'s tip was committed, in Unix seconds.
pub(crate) fn tip_time(root: &Path, branch: &str) -> Option<i64> {
    run(root, &["log", "-1", "--format=%ct", branch])
        .ok()?
        .parse()
        .ok()
}

/// Whether `default` holds every commit of `branch`.
pub(crate) fn contains(root: &Path, default: &str, branch: &str) -> bool {
    ok(root, &["merge-base", "--is-ancestor", branch, default])
}

/// Removes the worktree at `path`, never with `--force`: Git's first error line when it refuses.
pub(crate) fn remove_worktree(root: &Path, path: &Path) -> Result<(), String> {
    let path = path.to_string_lossy();
    // A big `node_modules` takes a while to go.
    run_with(
        root,
        &["worktree", "remove", &path],
        Duration::from_secs(600),
        None,
    )
    .map(drop)
}

/// Deletes the local branch, merged or not.
pub(crate) fn delete_branch(root: &Path, branch: &str) -> Result<(), String> {
    run(root, &["branch", "-D", branch]).map(drop)
}

/// Copies the main checkout's untracked and ignored files matching the pathspec `patterns` to
/// the same paths in `worktree`, never over a file there. Absolute patterns and ones holding
/// `..` are skipped. Returns the relative paths copied, sorted.
pub(crate) fn copy_untracked(main: &Path, worktree: &Path, patterns: &[String]) -> Vec<String> {
    let patterns: Vec<&str> = patterns
        .iter()
        .map(String::as_str)
        .filter(|p| {
            !p.starts_with(['/', '\\'])
                && !Path::new(p).is_absolute()
                && !p.split(['/', '\\']).any(|c| c == "..")
        })
        .collect();
    if patterns.is_empty() {
        return Vec::new();
    }
    let mut found = std::collections::BTreeSet::new();
    for extra in [&[][..], &["--ignored", "--exclude-standard"][..]] {
        let mut list = command(main);
        list.args(["ls-files", "--others", "-z"]).args(extra);
        let out = proc::output(list.arg("--").args(&patterns));
        if let Some(out) = out.ok().filter(|o| o.status.success()) {
            found.extend(
                String::from_utf8_lossy(&out.stdout)
                    .split('\0')
                    .filter(|p| !p.is_empty())
                    .map(str::to_string),
            );
        }
    }
    found
        .into_iter()
        .filter(|rel| copy_new(&main.join(rel), &worktree.join(rel)).is_ok())
        .collect()
}

/// Copies `from` to `to`, creating its folders; an existing `to` is an error.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::io::copy(&mut src, &mut dst).map(drop)
}

pub(crate) fn worktree_blocked(repo: &Repo) -> Option<&'static str> {
    repo.submodules.then_some(SUBMODULE_HINT)
}

pub(crate) fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(4)
        .map(str::to_lowercase)
        .collect();
    let joined: String = words.join("-").chars().take(40).collect();
    let joined = joined.trim_end_matches('-');
    if joined.is_empty() {
        "session".to_string()
    } else {
        joined.to_string()
    }
}

pub(crate) fn create_worktree(repo: &Repo, slug: &str, base: &str) -> Result<Worktree, String> {
    let root = &repo.root;
    let remote = format!("origin/{base}");
    let pushed = ok(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/remotes/{remote}"),
        ],
    );
    let fetch_failed = if repo.origin && pushed {
        run(root, &["fetch", "origin", base]).err()
    } else {
        None
    };
    let from = if fetch_failed.is_none() && pushed {
        remote
    } else {
        base.to_string()
    };
    let (branch, path) = (1..)
        .map(|n| {
            let name = if n == 1 {
                slug.to_string()
            } else {
                format!("{slug}-{n}")
            };
            (format!("wai/{name}"), root.join(".worktrees").join(name))
        })
        .find(|(branch, path)| {
            !path.exists()
                && !ok(
                    root,
                    &[
                        "rev-parse",
                        "--verify",
                        "--quiet",
                        &format!("refs/heads/{branch}"),
                    ],
                )
        })
        .expect("an unbounded range always yields");
    if !ok(root, &["check-ignore", "-q", ".worktrees/"]) {
        let common = run(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|e| format!("Could not create the worktree: {e}"))?;
        add_exclude(&PathBuf::from(common).join("info/exclude"))
            .map_err(|e| format!("Could not create the worktree: {e}"))?;
    }
    let path_arg = path.to_string_lossy().into_owned();
    run(
        root,
        &[
            "worktree",
            "add",
            "--no-track",
            "-b",
            &branch,
            &path_arg,
            &from,
        ],
    )
    .map_err(|e| format!("Could not create the worktree: {e}"))?;
    Ok(Worktree {
        path,
        branch,
        from,
        fetch_failed,
    })
}

fn add_exclude(file: &Path) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    if !old.is_empty() && !old.ends_with('\n') {
        f.write_all(b"\n")?;
    }
    f.write_all(b".worktrees/\n")
}

pub(crate) fn checkout(folder: &Path, branch: &str) -> Result<(), String> {
    let dirty = run(folder, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    if dirty > 0 {
        let name = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        return Err(format!(
            "Can't switch to {branch}: {name} has {dirty} uncommitted files. Pick New worktree to work on {branch} without touching them."
        ));
    }
    run(folder, &["checkout", branch, "--"])
        .map(|_| ())
        .map_err(|e| format!("git checkout {branch} failed: {e}"))
}

/// Clones `url` into `parent`, in a folder named after the repository.
pub(crate) fn clone(url: &str, parent: &Path) -> Result<PathBuf, String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') {
        return Err("Enter a repository URL".into());
    }
    let name = url.trim_end_matches('/');
    let name = name.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    let name = name.strip_suffix(".git").unwrap_or(name);
    if name.is_empty() || name == ".." {
        return Err("Enter a repository URL".into());
    }
    let dest = parent.join(name);
    if dest.exists() {
        return Err(format!("{} already exists", dest.display()));
    }
    run(parent, &["clone", "--", url, &dest.to_string_lossy()]).map(|_| dest)
}

/// Lines in a file Git does not track; a binary or a file over `BIG_FILE` counts none.
fn count_lines(path: &Path) -> usize {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if meta.len() > BIG_FILE {
        return 0;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return 0;
    };
    if bytes.contains(&0) {
        return 0;
    }
    let breaks = bytes.iter().filter(|b| **b == b'\n').count();
    breaks + usize::from(bytes.last().is_some_and(|b| *b != b'\n'))
}

/// The state of the repository around `dir`, whole, whichever folder `dir` is in it. Never
/// writes the index: Source Control reads often, and a write would wake the project watcher.
/// Blocking: background executor.
pub(crate) fn status(dir: &Path) -> Result<Status, String> {
    let top = review_run(dir, &["rev-parse", "--show-toplevel"])?;
    let root = wai_settings::try_canonical(Path::new(&top)).map_err(|e| e.to_string())?;
    let read = |args: &[&str]| -> Result<String, String> {
        Ok(String::from_utf8_lossy(&review_out(&root, args)?).into_owned())
    };
    let porcelain = read(&[
        "--no-optional-locks",
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "-uall",
    ])?;
    // `diff-files`, not `diff`: `git diff` rewrites the index to refresh it, even without locks.
    let unstaged = read(&["diff-files", "--numstat", "-z"])?;
    let staged = read(&["--no-optional-locks", "diff", "--cached", "--numstat", "-z"])?;
    let untracked: Vec<(String, usize)> = porcelain
        .split('\0')
        .filter_map(|r| r.strip_prefix("? "))
        .map(|p| (p.to_string(), count_lines(&root.join(p))))
        .collect();
    let mut status = parse_status(&porcelain, &unstaged, &staged, &untracked);
    if has_head(&root) {
        if status.half_staged() {
            status.count_half_staged(&read(&["diff-index", "-M", "--numstat", "-z", "HEAD"])?);
        }
        // Commits no remote branch holds: `HEAD` is unpushed when there are any.
        let unpushed: usize = review_run(
            &root,
            &["rev-list", "--count", "HEAD", "--not", "--remotes"],
        )?
        .parse()
        .unwrap_or(0);
        if status.upstream.is_none() {
            status.ahead = unpushed;
        }
        let parents = review_run(&root, &["rev-list", "--parents", "-n", "1", "HEAD"])?;
        // `HEAD`'s own hash and one parent: not a root commit and not a merge.
        status.undoable = unpushed > 0 && parents.split(' ').count() == 2;
    }
    status.has_origin = review_run(&root, &["remote", "get-url", "origin"]).is_ok();
    Ok(status)
}

/// `git <args> -- <paths>` in `root`; nothing to do without paths.
fn on_paths(root: &Path, args: &[&str], paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let args: Vec<&str> = (args.iter().copied())
        .chain(["--"])
        .chain(paths.iter().map(String::as_str))
        .collect();
    run(root, &args).map(drop)
}

/// Stages every change to `paths`: new files, deletions, and the resolution of a conflict.
pub(crate) fn stage(root: &Path, paths: &[String]) -> Result<(), String> {
    on_paths(root, &["add", "-A"], paths)
}

/// Takes `paths` out of the index, keeping their changes in the files.
pub(crate) fn unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    if has_head(root) {
        on_paths(root, &["restore", "--staged"], paths)
    } else {
        // No commit to restore from: forget the paths, keep the files.
        on_paths(root, &["rm", "--cached", "-r", "-f", "-q"], paths)
    }
}

/// Reverts the unstaged changes of `tracked` and deletes `untracked`; staged changes stay.
pub(crate) fn discard(root: &Path, tracked: &[String], untracked: &[String]) -> Result<(), String> {
    on_paths(root, &["restore", "--worktree"], tracked)?;
    on_paths(root, &["clean", "-f"], untracked)
}

/// The staged changes as a draft prompt reads them: the files with their status letters, and
/// the patch. Blocking: background executor.
pub(crate) fn staged_diff(root: &Path) -> Result<(String, String), String> {
    let names = review_run(root, &["diff", "--cached", "--name-status"])?;
    let patch = review_run(root, &["diff", "--cached", "--no-color"])?;
    Ok((names, patch))
}

/// The commits `HEAD` has that `base` has not (the remote's copy of it when there is one), one
/// `<hash> <subject>` per line: what a pull request into `base` would carry.
pub(crate) fn commits_since(root: &Path, base: &str) -> Result<String, String> {
    let remote = format!("origin/{base}");
    let verify = ["rev-parse", "--verify", "--quiet", &remote];
    let base = if ok(root, &verify) {
        remote
    } else {
        base.to_string()
    };
    review_run(
        root,
        &[
            "log",
            "--format=%h %s",
            "--max-count=50",
            &format!("{base}..HEAD"),
        ],
    )
}

/// Longest a commit may take: its hooks may run a build.
const COMMIT_TIMEOUT: Duration = Duration::from_secs(600);

/// Runs `args` in `root` through `proc::run`, with `stdin`: Git's first error line on failure.
fn run_with(
    root: &Path,
    args: &[&str],
    timeout: Duration,
    stdin: Option<&[u8]>,
) -> Result<String, String> {
    let mut cmd = command(root);
    cmd.args(args);
    let out = proc::run(cmd, timeout, stdin).map_err(|e| match e {
        proc::RunError::Spawn(e) => format!("could not run git: {e}"),
        proc::RunError::TimedOut(_) => proc::timed_out(timeout),
        proc::RunError::Cancelled => "Cancelled".into(),
    })?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    Err(first_error_line(&out.stderr, out.status))
}

/// Commits the staged files with `message`, running the repository's hooks. Blocking:
/// background executor.
pub(crate) fn commit(root: &Path, message: &str) -> Result<(), String> {
    run_with(
        root,
        &["commit", "-F", "-"],
        COMMIT_TIMEOUT,
        Some(message.as_bytes()),
    )
    .map(drop)
}

/// Undoes `HEAD`, keeping its changes staged; returns its message.
pub(crate) fn undo_last(root: &Path) -> Result<String, String> {
    let message = run(root, &["log", "-1", "--format=%B"])?;
    run(root, &["reset", "--soft", "HEAD~1"])?;
    Ok(message)
}

/// Longest a push, pull or fetch may run before it is stopped.
pub(crate) const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);

/// Sends the branch to its upstream.
pub(crate) fn push(root: &Path, timeout: Duration) -> Result<(), String> {
    run_with(root, &["push"], timeout, None).map(drop)
}

/// Sends `HEAD` to `origin` and makes that its upstream.
pub(crate) fn publish(root: &Path, timeout: Duration) -> Result<(), String> {
    run_with(
        root,
        &["push", "--set-upstream", "origin", "HEAD"],
        timeout,
        None,
    )
    .map(drop)
}

/// Brings in the upstream's commits when `HEAD` can fast-forward; never makes a merge.
pub(crate) fn pull(root: &Path, timeout: Duration) -> Result<(), String> {
    run_with(root, &["pull", "--ff-only"], timeout, None).map(drop)
}

/// Updates the remote branches from the upstream's remote, `origin` without an upstream.
pub(crate) fn fetch(root: &Path, timeout: Duration) -> Result<(), String> {
    let remote = run(root, &["symbolic-ref", "-q", "HEAD"])
        .and_then(|head| {
            run(
                root,
                &["for-each-ref", "--format=%(upstream:remotename)", &head],
            )
        })
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "origin".to_string());
    run_with(root, &["fetch", &remote], timeout, None).map(drop)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
        let out = command(dir)
            .args([
                "-c",
                "user.name=wai",
                "-c",
                "user.email=wai@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Commit number `n` of a fixture, one second after the one before it.
    fn dated_commit(dir: &Path, n: usize, message: &str) {
        let date = format!("@{} +0000", 1_700_000_000 + n);
        let out = command(dir)
            .args([
                "-c",
                "user.name=wai",
                "-c",
                "user.email=wai@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                message,
            ])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    pub(crate) fn repo_with(dir: &Path, branches: &[&str]) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        git(dir, &["add", "."]);
        dated_commit(dir, 0, "first");
        for (n, b) in branches.iter().enumerate() {
            git(dir, &["checkout", "-b", b]);
            std::fs::write(dir.join(format!("{b}.txt")), b).unwrap();
            git(dir, &["add", "."]);
            dated_commit(dir, n + 1, b);
        }
        wai_settings::canonical(dir)
    }

    /// A superproject with the submodule `inventories` and a linked worktree of that submodule.
    pub(crate) fn submodule_worktree(tmp: &Path) -> (PathBuf, PathBuf) {
        let src = repo_with(&tmp.join("inv-src"), &[]);
        let sup = repo_with(&tmp.join("super"), &[]);
        git(
            &sup,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                src.to_str().unwrap(),
                "inventories",
            ],
        );
        git(&sup, &["commit", "-m", "add submodule"]);
        let sub = sup.join("inventories");
        git(
            &sub,
            &["worktree", "add", "-b", "feat-x", ".claude/worktrees/x"],
        );
        (
            wai_settings::canonical(&sup),
            wai_settings::canonical(&sub.join(".claude/worktrees/x")),
        )
    }

    /// A bare origin (HEAD main) and a clone of it.
    pub(crate) fn cloned(tmp: &Path) -> (PathBuf, PathBuf) {
        let src = repo_with(&tmp.join("src"), &[]);
        let bare = tmp.join("origin.git");
        git(
            tmp,
            &[
                "clone",
                "--bare",
                src.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
        let clone = tmp.join("clone");
        git(
            tmp,
            &["clone", bare.to_str().unwrap(), clone.to_str().unwrap()],
        );
        (bare, wai_settings::canonical(&clone))
    }

    fn exclude_count(root: &Path) -> usize {
        let common = git(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        );
        std::fs::read_to_string(PathBuf::from(common).join("info/exclude"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.trim() == ".worktrees/")
            .count()
    }

    #[test]
    fn rev_review_base_outside_git_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(review_base(tmp.path()), None);
    }

    #[test]
    fn rev_review_base_without_commits() {
        let tmp = tempfile::tempdir().unwrap();
        git(tmp.path(), &["init", "-b", "main"]);
        let base = review_base(tmp.path()).unwrap();
        assert!(!base.has_head);
        assert_eq!(base.merge_base, None);
        assert_eq!(base.default, "main");
    }

    #[test]
    fn rev_review_base_prefers_origin_default() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(tmp.path());
        let origin_tip = git(&clone, &["rev-parse", "origin/main"]);
        std::fs::write(clone.join("ahead.txt"), "x").unwrap();
        git(&clone, &["add", "."]);
        dated_commit(&clone, 5, "local main moves on");
        git(&clone, &["checkout", "-b", "feat"]);
        std::fs::write(clone.join("feat.txt"), "x").unwrap();
        git(&clone, &["add", "."]);
        dated_commit(&clone, 6, "feat");
        let base = review_base(&clone).unwrap();
        assert!(base.has_head);
        assert_eq!(base.default, "main");
        assert_eq!(base.merge_base, Some(origin_tip));
    }

    #[test]
    fn rev_review_base_falls_back_to_the_local_default() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &["feat"]);
        let base = review_base(&root).unwrap();
        assert_eq!(base.default, "main");
        assert_eq!(base.merge_base, Some(git(&root, &["rev-parse", "main"])));
    }

    #[test]
    fn rev_review_base_unrelated_history_has_no_merge_base() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        git(&root, &["checkout", "--orphan", "other"]);
        git(&root, &["rm", "-rf", "--quiet", "."]);
        std::fs::write(root.join("o.txt"), "o").unwrap();
        git(&root, &["add", "."]);
        dated_commit(&root, 9, "unrelated");
        let base = review_base(&root).unwrap();
        assert!(base.has_head);
        assert_eq!(base.default, "main");
        assert_eq!(base.merge_base, None);
    }

    #[test]
    fn rev_review_base_from_a_subfolder_is_the_top_level() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        let sub = root.join("deep/er");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(review_base(&sub).unwrap().root, root);
    }

    use crate::review::diff::ReviewFile;

    fn paths(listing: &Listing) -> Vec<&str> {
        let mut p: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
        p.sort();
        p
    }

    fn file<'a>(listing: &'a Listing, path: &str) -> &'a ReviewFile {
        listing.files.iter().find(|f| f.path == path).unwrap()
    }

    pub(crate) fn commit_all(dir: &Path, n: usize, message: &str) {
        git(dir, &["add", "."]);
        dated_commit(dir, n, message);
    }

    #[test]
    fn rev_uncommitted_lists_staged_unstaged_and_untracked() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        commit_all(&root, 2, "b");
        std::fs::write(root.join("a.txt"), "staged").unwrap();
        git(&root, &["add", "a.txt"]);
        std::fs::write(root.join("b.txt"), "unstaged").unwrap();
        std::fs::write(root.join("new.txt"), "one\ntwo\n").unwrap();
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert_eq!(paths(&listing), ["a.txt", "b.txt", "new.txt"]);
        let new = file(&listing, "new.txt");
        assert_eq!((new.added, new.removed), (2, 0));
        assert_eq!(file(&listing, "a.txt").added, 1);
    }

    #[test]
    fn rev_untracked_skips_ignored_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join(".gitignore"), "skip.txt\nbuild/\n").unwrap();
        commit_all(&root, 2, "ignore");
        std::fs::write(root.join("skip.txt"), "x").unwrap();
        std::fs::create_dir(root.join("build")).unwrap();
        std::fs::write(root.join("build/out.txt"), "x").unwrap();
        std::fs::write(root.join("keep.txt"), "x").unwrap();
        assert_eq!(untracked(&root).unwrap(), ["keep.txt"]);
        assert_eq!(paths(&diff_tab(&root, "HEAD").unwrap()), ["keep.txt"]);
    }

    #[test]
    fn rev_against_uses_the_merge_base_with_origin_default() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(tmp.path());
        git(&clone, &["checkout", "-b", "feat"]);
        std::fs::write(clone.join("branch.txt"), "b").unwrap();
        commit_all(&clone, 5, "branch commit");
        git(&clone, &["checkout", "main"]);
        std::fs::write(clone.join("later.txt"), "l").unwrap();
        commit_all(&clone, 6, "later default commit");
        git(&clone, &["push", "origin", "main"]);
        git(&clone, &["checkout", "feat"]);
        let base = review_base(&clone).unwrap();
        let listing = diff_tab(&clone, &base.merge_base.unwrap()).unwrap();
        assert_eq!(paths(&listing), ["branch.txt"]);
    }

    #[test]
    fn rev_no_commits_lists_every_file_as_added() {
        let tmp = tempfile::tempdir().unwrap();
        git(tmp.path(), &["init", "-b", "main"]);
        std::fs::write(tmp.path().join("one.txt"), "1\n2\n").unwrap();
        std::fs::write(tmp.path().join("two.txt"), "x\n").unwrap();
        git(tmp.path(), &["add", "one.txt"]);
        let listing = diff_tab(tmp.path(), "HEAD").unwrap();
        assert_eq!(paths(&listing), ["one.txt", "two.txt"]);
        assert_eq!(file(&listing, "one.txt").added, 2);
        assert_eq!(file(&listing, "one.txt").removed, 0);
        assert_eq!(tab_count(tmp.path(), "HEAD"), Ok(2));
    }

    #[test]
    fn rev_tracked_file_over_10_mb_is_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        let big = |tail: &str| format!("{}{tail}\n", "line\n".repeat(2_200_000));
        std::fs::write(root.join("big.txt"), big("one")).unwrap();
        commit_all(&root, 2, "big");
        std::fs::write(root.join("big.txt"), big("longer")).unwrap();
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert!(matches!(file(&listing, "big.txt").body, Body::Binary));
        std::fs::write(root.join("big.txt"), big("two")).unwrap();
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert!(matches!(file(&listing, "big.txt").body, Body::Binary));
    }

    #[test]
    fn rev_diff_paths_ignore_the_prefix_config() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        std::fs::write(root.join("b.txt"), "b").unwrap();
        git(&root, &["add", "b.txt"]);
        for key in ["diff.mnemonicPrefix", "diff.noprefix"] {
            git(&root, &["config", key, "true"]);
            let listing = diff_tab(&root, "HEAD").unwrap();
            assert_eq!(paths(&listing), ["a.txt", "b.txt"], "{key}");
            git(&root, &["config", "--unset", key]);
        }
    }

    #[test]
    fn rev_diff_tab_keeps_300_files_and_counts_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        for n in 0..300 {
            std::fs::write(root.join(format!("f{n:03}.txt")), "old").unwrap();
        }
        commit_all(&root, 2, "many");
        for n in 0..300 {
            std::fs::write(root.join(format!("f{n:03}.txt")), "new").unwrap();
        }
        for n in 0..5 {
            std::fs::write(root.join(format!("u{n}.txt")), "u").unwrap();
        }
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert_eq!((listing.files.len(), listing.more), (300, 5));
        std::fs::write(root.join("f300.txt"), "x").unwrap();
        git(&root, &["add", "f300.txt"]);
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert_eq!((listing.files.len(), listing.more), (300, 6));
    }

    #[test]
    fn rev_tab_count_matches_the_listing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        commit_all(&root, 2, "b");
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        git(&root, &["mv", "b.txt", "c.txt"]);
        std::fs::write(root.join("new.txt"), "n").unwrap();
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert_eq!(paths(&listing), ["a.txt", "c.txt", "new.txt"]);
        assert_eq!(tab_count(&root, "HEAD"), Ok(listing.files.len()));
    }

    #[test]
    fn rev_diff_error_is_the_first_stderr_line() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        let err = diff_tab(&root, "no-such-ref").err().unwrap();
        assert_eq!(
            err,
            "fatal: ambiguous argument 'no-such-ref': unknown revision or path not in the working tree."
        );
        assert!(tab_count(&root, "no-such-ref").is_err());
    }

    #[test]
    fn rev_subfolder_session_lists_repository_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::create_dir_all(root.join("pkg/inner")).unwrap();
        std::fs::write(root.join("pkg/inner/x.txt"), "x").unwrap();
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        let base = review_base(&root.join("pkg/inner")).unwrap();
        assert_eq!(base.root, root);
        let listing = diff_tab(&base.root, "HEAD").unwrap();
        assert_eq!(paths(&listing), ["a.txt", "pkg/inner/x.txt"]);
    }

    #[test]
    fn rev_paths_with_spaces_and_accents() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("old name.txt"), "tracked").unwrap();
        std::fs::write(root.join("café é.txt"), "tracked").unwrap();
        commit_all(&root, 2, "names");
        std::fs::write(root.join("old name.txt"), "changed").unwrap();
        std::fs::write(root.join("café é.txt"), "changed").unwrap();
        std::fs::write(root.join("novo ção.txt"), "new").unwrap();
        let listing = diff_tab(&root, "HEAD").unwrap();
        assert_eq!(
            paths(&listing),
            ["café é.txt", "novo ção.txt", "old name.txt"]
        );
        assert_eq!(tab_count(&root, "HEAD"), Ok(3));
    }

    #[test]
    fn clone_makes_a_folder_named_after_the_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, _) = cloned(tmp.path());
        let parent = tmp.path().join("parent");
        std::fs::create_dir(&parent).unwrap();
        let dest = clone(bare.to_str().unwrap(), &parent).unwrap();
        assert_eq!(dest, parent.join("origin"));
        assert!(repo(&dest).is_some());
    }

    #[test]
    fn clone_refuses_an_existing_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, _) = cloned(tmp.path());
        let parent = tmp.path().join("parent");
        std::fs::create_dir_all(parent.join("origin")).unwrap();
        let err = clone(bare.to_str().unwrap(), &parent).unwrap_err();
        assert!(err.ends_with("already exists"), "{err}");
    }

    #[test]
    fn clone_refuses_an_option_as_url() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(clone("-u x", tmp.path()).is_err());
        assert!(clone("  ", tmp.path()).is_err());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn status_letters_mark_modified_added_and_untracked() {
        let tmp = tempfile::tempdir().unwrap();
        let root = wai_settings::canonical(&repo_with(tmp.path(), &[]));
        std::fs::write(root.join("a.txt"), "1").unwrap();
        std::fs::write(root.join("b.txt"), "1").unwrap();
        git(&root, &["add", "."]);
        git(
            &root,
            &[
                "-c",
                "user.email=a@b",
                "-c",
                "user.name=x",
                "commit",
                "-qm",
                "two",
            ],
        );
        std::fs::write(root.join("a.txt"), "2").unwrap();
        std::fs::write(root.join("c.txt"), "1").unwrap();
        std::fs::write(root.join("d.txt"), "1").unwrap();
        git(&root, &["add", "d.txt"]);
        let letters = status_letters(&root);
        assert_eq!(letters.get(&root.join("a.txt")), Some(&'M'));
        assert_eq!(letters.get(&root.join("c.txt")), Some(&'U'));
        assert_eq!(letters.get(&root.join("d.txt")), Some(&'A'));
        assert_eq!(letters.get(&root.join("b.txt")), None);
        assert!(status_letters(tmp.path().join("nope").as_path()).is_empty());
    }

    #[test]
    fn slug_takes_the_first_words() {
        assert_eq!(
            slug("Add a tag filter to the energy dashboard!"),
            "add-a-tag-filter"
        );
        assert_eq!(slug("  ?? "), "session");
        assert_eq!(
            slug("Adicionar validação de CPF"),
            "adicionar-validação-de-cpf"
        );
        assert_eq!(slug(&"x".repeat(60)).len(), 40);
    }

    #[test]
    fn not_a_repository_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(repo(tmp.path()), None);
    }

    #[test]
    fn repo_reads_branches_dirty_and_default() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &["feature"]);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        std::fs::write(root.join("new.txt"), "new").unwrap();
        let r = repo(&root).unwrap();
        assert_eq!(r.current.as_deref(), Some("feature"));
        assert_eq!(r.branches[0], "feature");
        assert!(r.branches.contains(&"main".to_string()));
        assert_eq!(r.dirty, 2);
        assert_eq!(r.default, "main");
        assert!(!r.origin);
        assert!(!r.submodules);
    }

    #[test]
    fn detached_head_has_no_current_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        git(&root, &["checkout", "--detach"]);
        assert_eq!(repo(&root).unwrap().current, None);
    }

    #[test]
    fn default_branch_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "trunk"]);
        std::fs::write(root.join("a.txt"), "a").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "first"]);
        assert_eq!(repo(&root).unwrap().default, "trunk");
    }

    #[test]
    fn default_branch_prefers_origin_head() {
        let tmp = tempfile::tempdir().unwrap();
        let src = repo_with(&tmp.path().join("src"), &[]);
        git(&src, &["branch", "-m", "main", "development"]);
        let bare = tmp.path().join("origin.git");
        git(
            tmp.path(),
            &[
                "init",
                "--bare",
                "-b",
                "development",
                bare.to_str().unwrap(),
            ],
        );
        git(&src, &["push", bare.to_str().unwrap(), "development"]);
        let clone = tmp.path().join("clone");
        git(
            tmp.path(),
            &["clone", bare.to_str().unwrap(), clone.to_str().unwrap()],
        );
        let r = repo(&clone).unwrap();
        assert_eq!(r.default, "development");
        assert!(r.origin);
    }

    #[test]
    fn submodules_block_worktrees() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        assert_eq!(worktree_blocked(&repo(&root).unwrap()), None);
        std::fs::write(root.join(".gitmodules"), "").unwrap();
        assert_eq!(
            worktree_blocked(&repo(&root).unwrap()),
            Some(SUBMODULE_HINT)
        );
    }

    #[test]
    fn worktree_starts_from_the_fetched_base() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, clone) = cloned(tmp.path());
        let other = tmp.path().join("other");
        git(
            tmp.path(),
            &["clone", bare.to_str().unwrap(), other.to_str().unwrap()],
        );
        std::fs::write(other.join("c2.txt"), "c2").unwrap();
        git(&other, &["add", "."]);
        git(&other, &["commit", "-m", "c2"]);
        git(&other, &["push", "origin", "main"]);
        let c2 = git(&other, &["rev-parse", "HEAD"]);

        let r = repo(&clone).unwrap();
        let w = create_worktree(&r, "x", "main").unwrap();
        assert_eq!(w.path, r.root.join(".worktrees/x"));
        assert_eq!(w.branch, "wai/x");
        assert_eq!(w.from, "origin/main");
        assert_eq!(w.fetch_failed, None);
        assert_eq!(git(&w.path, &["rev-parse", "HEAD"]), c2);
        assert_eq!(exclude_count(&r.root), 1);
        create_worktree(&r, "x", "main").unwrap();
        assert_eq!(exclude_count(&r.root), 1);
        assert_eq!(git(&r.root, &["status", "--porcelain"]), "");
    }

    #[test]
    fn worktree_name_clash_gets_a_suffix() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        let r = repo(&root).unwrap();
        create_worktree(&r, "x", "main").unwrap();
        let w = create_worktree(&r, "x", "main").unwrap();
        assert_eq!(w.path, r.root.join(".worktrees/x-2"));
        assert_eq!(w.branch, "wai/x-2");
    }

    #[test]
    fn offline_fetch_starts_from_the_local_base() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(tmp.path());
        let missing = tmp.path().join("missing");
        git(
            &clone,
            &["remote", "set-url", "origin", missing.to_str().unwrap()],
        );
        let r = repo(&clone).unwrap();
        let w = create_worktree(&r, "x", "main").unwrap();
        assert!(w.fetch_failed.is_some());
        assert_eq!(w.from, "main");
        assert!(w.path.is_dir());
    }

    #[test]
    fn never_pushed_base_does_not_report_a_fetch_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(tmp.path());
        git(&clone, &["checkout", "-b", "local-only"]);
        std::fs::write(clone.join("l.txt"), "l").unwrap();
        git(&clone, &["add", "."]);
        git(&clone, &["commit", "-m", "local"]);
        let w = create_worktree(&repo(&clone).unwrap(), "x", "local-only").unwrap();
        assert_eq!(w.fetch_failed, None);
        assert_eq!(w.from, "local-only");
    }

    #[test]
    fn worktree_branch_tracks_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(tmp.path());
        let w = create_worktree(&repo(&clone).unwrap(), "x", "main").unwrap();
        assert_eq!(w.from, "origin/main");
        let out = command(&clone)
            .args(["rev-parse", "--abbrev-ref", "wai/x@{upstream}"])
            .output()
            .unwrap();
        assert!(!out.status.success());
    }

    #[test]
    fn repo_with_orders_branches_by_creation() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &["x", "y"]);
        assert_eq!(repo(&root).unwrap().branches, ["y", "x", "main"]);
    }

    #[test]
    fn ignored_worktrees_dir_leaves_exclude_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        std::fs::write(root.join(".gitignore"), ".worktrees/\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "ignore"]);
        create_worktree(&repo(&root).unwrap(), "x", "main").unwrap();
        assert_eq!(exclude_count(&root), 0);
    }

    #[test]
    fn checkout_refuses_uncommitted_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &["feature"]);
        git(&root, &["checkout", "main"]);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        let e = checkout(&root, "feature").unwrap_err();
        assert!(e.contains("uncommitted files"), "{e}");
        assert_eq!(repo(&root).unwrap().current.as_deref(), Some("main"));
        git(&root, &["checkout", "--", "a.txt"]);
        checkout(&root, "feature").unwrap();
        assert_eq!(repo(&root).unwrap().current.as_deref(), Some("feature"));
    }

    #[test]
    fn head_tells_a_worktree_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        assert_eq!(
            head(&root),
            Some(Head {
                root: root.clone(),
                folder: root.clone(),
                branch: Some("main".into()),
                worktree: false
            })
        );
        let w = create_worktree(&repo(&root).unwrap(), "x", "main").unwrap();
        let h = head(&w.path).unwrap();
        assert_eq!(h.root, wai_settings::canonical(&w.path));
        assert_eq!(h.folder, root);
        assert_eq!(h.branch.as_deref(), Some("wai/x"));
        assert!(h.worktree);
    }

    #[test]
    fn head_names_the_submodule_of_a_submodule_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, wt) = submodule_worktree(tmp.path());
        let sub = wai_settings::canonical(&sup.join("inventories"));
        assert_eq!(
            head(&wt),
            Some(Head {
                root: wt.clone(),
                folder: sub.clone(),
                branch: Some("feat-x".into()),
                worktree: true
            })
        );
        let h = head(&sub).unwrap();
        assert_eq!(h.root, sub);
        assert_eq!(h.folder, sub);
        assert!(!h.worktree);
    }

    /// Whatever the repository, the main folder read from Git's files is the one Git names.
    #[test]
    fn main_checkout_is_the_folder_head_names() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("r"), &[]);
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        let inside = create_worktree(&repo(&root).unwrap(), "x", "main").unwrap();
        let outside = tmp.path().join("beside");
        let beside = outside.to_str().unwrap();
        git(&root, &["worktree", "add", "-b", "beside", beside]);
        let (sup, wt) = submodule_worktree(&tmp.path().join("s"));
        let (bare, clone) = cloned(&tmp.path().join("c"));
        let of_bare = tmp.path().join("of-bare");
        git(&bare, &["worktree", "add", of_bare.to_str().unwrap()]);
        for folder in [
            root.clone(),
            root.join("src/deep"),
            inside.path,
            outside,
            sup.join("inventories"),
            wt,
            sup,
            clone,
            of_bare.clone(),
        ] {
            let head = head(&folder).unwrap();
            assert_eq!(main_checkout(&folder), Some(head.folder), "{folder:?}");
        }
        assert_eq!(main_checkout(&root.join("gone/away")), Some(root));
        assert_eq!(
            main_checkout(&of_bare),
            Some(wai_settings::canonical(&of_bare))
        );
        // An empty `.git` is no repository, for Git either.
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(plain.join(".git")).unwrap();
        assert_eq!((main_checkout(&plain), head(&plain)), (None, None));
    }

    #[test]
    fn detached_submodule_has_no_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _wt) = submodule_worktree(tmp.path());
        let sub = wai_settings::canonical(&sup.join("inventories"));
        git(&sub, &["checkout", "--detach"]);
        let h = head(&sub).unwrap();
        assert_eq!(h.branch, None);
        assert_eq!(h.folder, sub);
    }

    fn file_of<'a>(s: &'a Status, path: &str) -> &'a crate::source_control::rules::File {
        s.files.iter().find(|f| f.path == path).unwrap()
    }

    #[test]
    fn cpr_status_lists_staged_unstaged_and_untracked() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join(".gitignore"), "ignored.log\n").unwrap();
        git(&root, &["add", ".gitignore"]);
        commit_all(&root, 9, "ignore");
        std::fs::write(root.join("a.txt"), "a\nstaged\n").unwrap();
        git(&root, &["add", "a.txt"]);
        std::fs::write(root.join("a.txt"), "a\nstaged\nunstaged\nmore\n").unwrap();
        std::fs::write(root.join("new.txt"), "x\ny\n").unwrap();
        std::fs::write(root.join("ignored.log"), "noise").unwrap();
        let s = status(&root).unwrap();
        assert_eq!(s.branch.as_deref(), Some("main"));
        let a = file_of(&s, "a.txt");
        assert_eq!((a.staged, a.unstaged), (Some('M'), Some('M')));
        assert_eq!(a.staged_lines, (2, 1));
        assert_eq!(a.unstaged_lines, (2, 0));
        let new = file_of(&s, "new.txt");
        assert_eq!((new.staged, new.unstaged), (None, Some('U')));
        assert_eq!(new.unstaged_lines, (2, 0));
        assert!(!s.files.iter().any(|f| f.path == "ignored.log"));
        assert_eq!(s.files.len(), 2);
    }

    /// A line staged, then changed again, is one line since the last commit, not two.
    #[test]
    fn cpr_status_counts_a_half_staged_file_once() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("a.txt"), "a\nstaged\n").unwrap();
        git(&root, &["add", "a.txt"]);
        std::fs::write(root.join("a.txt"), "a\nagain\n").unwrap();
        std::fs::write(root.join("new.txt"), "x\n").unwrap();
        let s = status(&root).unwrap();
        let a = file_of(&s, "a.txt");
        assert_eq!((a.staged_lines, a.unstaged_lines), ((2, 1), (1, 1)));
        assert_eq!(a.lines, (2, 1), "as `git diff HEAD` counts it");
        assert_eq!(s.lines(), (3, 1));
    }

    #[test]
    fn cpr_status_from_a_subfolder_lists_the_whole_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::create_dir_all(root.join("sub/deep")).unwrap();
        std::fs::write(root.join("sub/deep/in.txt"), "1\n").unwrap();
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        let s = status(&root.join("sub/deep")).unwrap();
        let paths: Vec<&str> = s.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.txt", "sub/deep/in.txt"]);
        assert_eq!(file_of(&s, "sub/deep/in.txt").unstaged_lines, (1, 0));
    }

    #[test]
    fn cpr_status_counts_ahead_without_an_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &["feat", "feat2"]);
        let s = status(&root).unwrap();
        assert_eq!(s.upstream, None);
        assert_eq!(s.ahead, 3);
        assert!(!s.has_origin);
        git(&root, &["remote", "add", "origin", "/nowhere"]);
        assert!(status(&root).unwrap().has_origin);
    }

    #[test]
    fn cpr_status_reads_a_detached_head() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        git(&root, &["checkout", "--detach"]);
        let s = status(&root).unwrap();
        assert_eq!(s.branch, None);
        assert_eq!(s.head, git(&root, &["rev-parse", "HEAD"]));
    }

    #[test]
    fn cpr_status_lists_conflicted_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        git(&root, &["checkout", "-b", "other"]);
        std::fs::write(root.join("a.txt"), "other").unwrap();
        commit_all(&root, 5, "other");
        git(&root, &["checkout", "main"]);
        std::fs::write(root.join("a.txt"), "main").unwrap();
        commit_all(&root, 6, "main");
        let merge = command(&root)
            .args([
                "-c",
                "user.name=wai",
                "-c",
                "user.email=wai@example.invalid",
            ])
            .args(["merge", "other"])
            .output()
            .unwrap();
        assert!(!merge.status.success());
        let s = status(&root).unwrap();
        assert_eq!(s.files.len(), 1);
        let a = file_of(&s, "a.txt");
        assert!(a.conflicted && a.staged.is_none() && a.unstaged.is_none());
    }

    #[test]
    fn cpr_status_leaves_the_index_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        // Same content, new mtime: a plain `git status` would refresh and rewrite the index.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(root.join("a.txt"), "a").unwrap();
        let index = root.join(".git/index");
        let before = std::fs::metadata(&index).unwrap().modified().unwrap();
        let bytes = std::fs::read(&index).unwrap();
        status(&root).unwrap();
        assert_eq!(
            std::fs::metadata(&index).unwrap().modified().unwrap(),
            before
        );
        assert_eq!(std::fs::read(&index).unwrap(), bytes);
    }

    #[test]
    fn cpr_status_says_whether_head_can_be_undone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &["feat"]);
        assert!(
            status(&root).unwrap().undoable,
            "an unpushed commit with a parent"
        );
        // Pushed: a remote branch holds it.
        git(&root, &["update-ref", "refs/remotes/origin/feat", "HEAD"]);
        assert!(!status(&root).unwrap().undoable);
        git(&root, &["update-ref", "-d", "refs/remotes/origin/feat"]);
        // A merge commit.
        git(&root, &["checkout", "-b", "side", "main"]);
        std::fs::write(root.join("side.txt"), "s").unwrap();
        commit_all(&root, 7, "side");
        git(&root, &["checkout", "feat"]);
        git(&root, &["merge", "--no-ff", "-m", "merge", "side"]);
        assert!(!status(&root).unwrap().undoable, "a merge");
        // A root commit.
        let tmp2 = tempfile::tempdir().unwrap();
        let first = repo_with(tmp2.path(), &[]);
        assert!(!status(&first).unwrap().undoable, "no parent");
    }

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn letters(s: &Status, path: &str) -> (Option<char>, Option<char>) {
        let f = file_of(s, path);
        (f.staged, f.unstaged)
    }

    #[test]
    fn cpr_stage_moves_a_file_to_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        std::fs::write(root.join("keep.txt"), "k").unwrap();
        stage(&root, &owned(&["a.txt"])).unwrap();
        let s = status(&root).unwrap();
        assert_eq!(letters(&s, "a.txt"), (Some('M'), None));
        assert_eq!(letters(&s, "keep.txt"), (None, Some('U')));
    }

    #[test]
    fn cpr_unstage_keeps_the_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        git(&root, &["add", "a.txt"]);
        unstage(&root, &owned(&["a.txt"])).unwrap();
        let s = status(&root).unwrap();
        assert_eq!(letters(&s, "a.txt"), (None, Some('M')));
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "changed"
        );
    }

    #[test]
    fn cpr_unstage_before_the_first_commit() {
        let tmp = tempfile::tempdir().unwrap();
        git(tmp.path(), &["init", "-b", "main"]);
        let root = wai_settings::canonical(tmp.path());
        std::fs::write(root.join("x.txt"), "x").unwrap();
        git(&root, &["add", "x.txt"]);
        assert_eq!(letters(&status(&root).unwrap(), "x.txt"), (Some('A'), None));
        unstage(&root, &owned(&["x.txt"])).unwrap();
        assert_eq!(letters(&status(&root).unwrap(), "x.txt"), (None, Some('U')));
        assert_eq!(std::fs::read_to_string(root.join("x.txt")).unwrap(), "x");
    }

    #[test]
    fn cpr_stage_all_includes_untracked() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        commit_all(&root, 3, "b");
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        std::fs::create_dir_all(root.join("d")).unwrap();
        std::fs::write(root.join("d/new.txt"), "n").unwrap();
        std::fs::remove_file(root.join("b.txt")).unwrap();
        let all = owned(&["a.txt", "d/new.txt", "b.txt"]);
        stage(&root, &all).unwrap();
        let s = status(&root).unwrap();
        assert_eq!(letters(&s, "a.txt"), (Some('M'), None));
        assert_eq!(letters(&s, "d/new.txt"), (Some('A'), None));
        assert_eq!(letters(&s, "b.txt"), (Some('D'), None));
    }

    #[test]
    fn cpr_discard_reverts_unstaged_and_deletes_untracked_keeping_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        std::fs::write(root.join("a.txt"), "staged").unwrap();
        git(&root, &["add", "a.txt"]);
        std::fs::write(root.join("a.txt"), "unstaged").unwrap();
        std::fs::write(root.join("loose.txt"), "l").unwrap();
        discard(&root, &owned(&["a.txt"]), &owned(&["loose.txt"])).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "staged"
        );
        assert!(!root.join("loose.txt").exists());
        let s = status(&root).unwrap();
        assert_eq!(letters(&s, "a.txt"), (Some('M'), None));
        assert_eq!(s.files.len(), 1);
    }

    #[test]
    fn cpr_staging_a_conflicted_file_resolves_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        git(&root, &["checkout", "-b", "other"]);
        std::fs::write(root.join("a.txt"), "other").unwrap();
        commit_all(&root, 5, "other");
        git(&root, &["checkout", "main"]);
        std::fs::write(root.join("a.txt"), "main").unwrap();
        commit_all(&root, 6, "main");
        command(&root)
            .args([
                "-c",
                "user.name=wai",
                "-c",
                "user.email=wai@example.invalid",
            ])
            .args(["merge", "other"])
            .output()
            .unwrap();
        assert!(file_of(&status(&root).unwrap(), "a.txt").conflicted);
        std::fs::write(root.join("a.txt"), "resolved").unwrap();
        stage(&root, &owned(&["a.txt"])).unwrap();
        let s = status(&root).unwrap();
        assert!(!file_of(&s, "a.txt").conflicted);
        assert_eq!(letters(&s, "a.txt"), (Some('M'), None));
    }

    /// Git's own identity answer would depend on the machine: this repository has none or one.
    pub(crate) fn identity(root: &Path, set: bool) {
        git(root, &["config", "user.useConfigOnly", "true"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        if set {
            git(root, &["config", "user.name", "wai"]);
            git(root, &["config", "user.email", "wai@example.invalid"]);
        }
    }

    #[cfg(unix)]
    pub(crate) fn hook(root: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt as _;
        let path = root.join(".git/hooks/pre-commit");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn cpr_commit_runs_hooks_and_takes_the_message() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        identity(&root, true);
        hook(&root, "echo ran > hook-ran.txt");
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        git(&root, &["add", "a.txt"]);
        let message = "feat: say \"hi\"\n\nBody line one.\nBody line two.";
        commit(&root, message).unwrap();
        assert_eq!(git(&root, &["log", "-1", "--format=%B"]), message);
        assert!(
            root.join("hook-ran.txt").exists(),
            "the pre-commit hook ran"
        );
        assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]), "2");
    }

    #[cfg(unix)]
    #[test]
    fn cpr_a_failing_hook_returns_its_first_line() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        identity(&root, true);
        hook(
            &root,
            "echo 'lint failed: unused import' >&2\necho 'second line' >&2\nexit 1",
        );
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        git(&root, &["add", "a.txt"]);
        assert_eq!(
            commit(&root, "feat: x").unwrap_err(),
            "lint failed: unused import"
        );
        assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]), "1");
    }

    #[test]
    fn cpr_commit_without_identity_fails_with_gits_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        identity(&root, false);
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        git(&root, &["add", "a.txt"]);
        let err = commit(&root, "feat: x").unwrap_err();
        assert!(err.contains("identity unknown"), "{err}");
        assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]), "1");
    }

    #[test]
    fn cpr_undo_last_keeps_changes_staged_and_returns_the_message() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &["feat"]);
        let message = git(&root, &["log", "-1", "--format=%B"]);
        let undone = undo_last(&root).unwrap();
        assert_eq!(undone, message);
        assert_eq!(undone, "feat");
        assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]), "1");
        let s = status(&root).unwrap();
        assert_eq!(letters(&s, "feat.txt"), (Some('A'), None));
        assert_eq!(
            std::fs::read_to_string(root.join("feat.txt")).unwrap(),
            "feat"
        );
    }

    /// `root` with a bare `origin` it has pushed `main` to, and a second clone of it.
    pub(crate) fn with_origin(tmp: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let root = repo_with(&tmp.join("work"), &[]);
        identity(&root, true);
        let bare = tmp.join("origin.git");
        git(
            tmp,
            &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
        );
        git(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&root, &["push", "--set-upstream", "origin", "main"]);
        let other = tmp.join("other");
        git(
            tmp,
            &["clone", bare.to_str().unwrap(), other.to_str().unwrap()],
        );
        identity(&other, true);
        (root, bare, other)
    }

    pub(crate) fn commit_file(dir: &Path, name: &str, n: usize) {
        std::fs::write(dir.join(name), name).unwrap();
        commit_all(dir, n, name);
    }

    const SECS: Duration = Duration::from_secs(30);

    #[test]
    fn cpr_push_sends_the_branch_to_its_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, bare, _) = with_origin(tmp.path());
        commit_file(&root, "one.txt", 5);
        assert_eq!(status(&root).unwrap().ahead, 1);
        push(&root, SECS).unwrap();
        assert_eq!(
            git(&bare, &["rev-parse", "main"]),
            git(&root, &["rev-parse", "HEAD"])
        );
        assert_eq!(status(&root).unwrap().ahead, 0);
    }

    #[test]
    fn cpr_publish_sets_origin_as_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, bare, _) = with_origin(tmp.path());
        git(&root, &["checkout", "-b", "feat/new"]);
        commit_file(&root, "one.txt", 5);
        assert_eq!(status(&root).unwrap().upstream, None);
        publish(&root, SECS).unwrap();
        assert_eq!(
            git(&bare, &["rev-parse", "feat/new"]),
            git(&root, &["rev-parse", "HEAD"])
        );
        let s = status(&root).unwrap();
        assert_eq!(s.upstream.as_deref(), Some("origin/feat/new"));
        assert_eq!(s.ahead, 0);
    }

    #[test]
    fn cpr_pull_fast_forwards_only() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, _, other) = with_origin(tmp.path());
        commit_file(&other, "remote.txt", 5);
        git(&other, &["push"]);
        fetch(&root, SECS).unwrap();
        pull(&root, SECS).unwrap();
        assert!(root.join("remote.txt").exists());
        // Diverged: a local commit and a remote one.
        commit_file(&other, "remote2.txt", 6);
        git(&other, &["push"]);
        commit_file(&root, "local.txt", 7);
        let head = git(&root, &["rev-parse", "HEAD"]);
        fetch(&root, SECS).unwrap();
        assert!(pull(&root, SECS).is_err());
        assert_eq!(git(&root, &["rev-parse", "HEAD"]), head, "no merge commit");
        assert!(!root.join("remote2.txt").exists());
    }

    #[test]
    fn cpr_fetch_updates_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, _, other) = with_origin(tmp.path());
        commit_file(&other, "remote.txt", 5);
        git(&other, &["push"]);
        fetch(&root, SECS).unwrap();
        assert_eq!(status(&root).unwrap().behind, 1);
        // Without an upstream, `origin` is fetched.
        git(&root, &["checkout", "-b", "local-only"]);
        commit_file(&other, "remote2.txt", 6);
        git(&other, &["push"]);
        fetch(&root, SECS).unwrap();
        git(&root, &["checkout", "main"]);
        assert_eq!(status(&root).unwrap().behind, 2);
    }

    #[test]
    fn cpr_behind_changes_only_after_fetch_pull_or_push() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, _, other) = with_origin(tmp.path());
        commit_file(&other, "remote.txt", 5);
        git(&other, &["push"]);
        assert_eq!(status(&root).unwrap().behind, 0);
        std::fs::write(root.join("a.txt"), "edit").unwrap();
        stage(&root, &["a.txt".to_string()]).unwrap();
        assert_eq!(
            status(&root).unwrap().behind,
            0,
            "staging and reading do not fetch"
        );
        fetch(&root, SECS).unwrap();
        assert_eq!(status(&root).unwrap().behind, 1);
        pull(&root, SECS).unwrap();
        assert_eq!(status(&root).unwrap().behind, 0);
        // A push updates what the remote holds too.
        commit_file(&root, "mine.txt", 6);
        push(&root, SECS).unwrap();
        assert_eq!(status(&root).unwrap().behind, 0);
    }

    #[cfg(unix)]
    #[test]
    fn cpr_a_hung_push_times_out_after_120s() {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(NETWORK_TIMEOUT, Duration::from_secs(120));
        assert_eq!(proc::timed_out(NETWORK_TIMEOUT), "Timed out after 120s");
        let tmp = tempfile::tempdir().unwrap();
        let (root, bare, _) = with_origin(tmp.path());
        // The remote's transport sleeps: the push gets no answer.
        let hook = bare.join("hooks/pre-receive");
        std::fs::write(&hook, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        commit_file(&root, "one.txt", 5);
        let limit = Duration::from_millis(300);
        let start = std::time::Instant::now();
        assert_eq!(push(&root, limit).unwrap_err(), proc::timed_out(limit));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn cpr_a_missing_credential_fails_without_a_prompt() {
        use std::io::{Read as _, Write as _};
        // A server that wants a password for everything (plain http: the prompt is the same).
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0; 4096];
                let _ = stream.read(&mut buf);
                let reply = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
                             Content-Length: 0\r\nConnection: close\r\n\r\n";
                stream.write_all(reply.as_bytes()).ok();
            }
        });
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(tmp.path(), &[]);
        identity(&root, true);
        git(
            &root,
            &[
                "remote",
                "add",
                "origin",
                &format!("http://127.0.0.1:{port}/r.git"),
            ],
        );
        let start = std::time::Instant::now();
        let err = publish(&root, SECS).unwrap_err();
        assert!(err.contains("could not read Username"), "{err}");
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "it did not wait for input"
        );
    }

    #[test]
    fn wt_worktree_list_prunes_and_puts_main_first() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("repo"), &[]);
        let add = |name: &str| {
            let path = tmp.path().join(name);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &format!("wai/{name}"),
                    path.to_str().unwrap(),
                ],
            );
            wai_settings::canonical(&path)
        };
        let (a, b, c) = (add("a"), add("b"), add("c"));
        std::fs::remove_dir_all(&b).unwrap();
        let got = worktree_list(&root).unwrap();
        let entry = |path: &Path, branch: &str, main| WorktreeEntry {
            path: path.to_path_buf(),
            branch: Some(branch.to_string()),
            main,
        };
        assert_eq!(
            got,
            [
                entry(&root, "main", true),
                entry(&a, "wai/a", false),
                entry(&c, "wai/c", false)
            ]
        );
    }

    #[test]
    fn wt_uncommitted_and_ahead_counts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("repo"), &[]);
        let wt = tmp.path().join("wt");
        git(
            &root,
            &["worktree", "add", "-b", "wai/x", wt.to_str().unwrap()],
        );
        assert_eq!((uncommitted(&wt), ahead(&root, "main", "wai/x")), (0, 0));
        assert!(contains(&root, "main", "wai/x"));
        std::fs::write(wt.join("one.txt"), "1").unwrap();
        commit_all(&wt, 1, "one");
        std::fs::write(wt.join("two.txt"), "2").unwrap();
        commit_all(&wt, 2, "two");
        assert_eq!(ahead(&root, "main", "wai/x"), 2);
        assert!(!contains(&root, "main", "wai/x"));
        std::fs::write(wt.join("a.txt"), "edited").unwrap();
        for f in ["u1", "u2", "u3"] {
            std::fs::write(wt.join(f), f).unwrap();
        }
        assert_eq!(uncommitted(&wt), 4);
        std::fs::create_dir(wt.join("dir")).unwrap();
        for f in ["d1", "d2", "d3"] {
            std::fs::write(wt.join("dir").join(f), f).unwrap();
        }
        assert_eq!(uncommitted(&wt), 7, "an untracked folder counts its files");
        std::fs::remove_dir_all(wt.join("dir")).unwrap();
        git(&root, &["merge", "wai/x"]);
        assert_eq!(ahead(&root, "main", "wai/x"), 0);
        assert!(contains(&root, "main", "wai/x"));
    }

    #[test]
    fn wt_remove_refuses_uncommitted_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("repo"), &[]);
        let add = |name: &str| {
            let path = tmp.path().join(name);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &format!("wai/{name}"),
                    path.to_str().unwrap(),
                ],
            );
            path
        };
        let dirty = add("dirty");
        std::fs::write(dirty.join("a.txt"), "edited").unwrap();
        let err = remove_worktree(&root, &dirty).unwrap_err();
        assert!(
            err.contains("contains modified or untracked files"),
            "{err}"
        );
        assert!(!err.contains('\n') && dirty.exists());
        let clean = add("clean");
        std::fs::write(root.join(".gitignore"), "*.log\nnode_modules/\n").unwrap();
        commit_all(&root, 1, "ignore");
        git(&clean, &["merge", "main"]);
        std::fs::create_dir_all(clean.join("node_modules")).unwrap();
        std::fs::write(clean.join("node_modules/x"), "x").unwrap();
        std::fs::write(clean.join("debug.log"), "x").unwrap();
        remove_worktree(&root, &clean).unwrap();
        assert!(!clean.exists());
        let listed: Vec<_> = worktree_list(&root)
            .unwrap()
            .into_iter()
            .filter_map(|e| e.branch)
            .collect();
        assert_eq!(listed, ["main", "wai/dirty"]);
    }

    #[test]
    fn wt_delete_branch_refused_when_checked_out() {
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("repo"), &[]);
        let wt = tmp.path().join("wt");
        git(
            &root,
            &["worktree", "add", "-b", "wai/x", wt.to_str().unwrap()],
        );
        assert!(delete_branch(&root, "wai/x").is_err());
        assert!(ok(
            &root,
            &["rev-parse", "--verify", "--quiet", "refs/heads/wai/x"]
        ));
        remove_worktree(&root, &wt).unwrap();
        delete_branch(&root, "wai/x").unwrap();
        assert!(!ok(
            &root,
            &["rev-parse", "--verify", "--quiet", "refs/heads/wai/x"]
        ));
    }

    fn main_and_worktree(tmp: &Path) -> (PathBuf, PathBuf) {
        let root = repo_with(&tmp.join("repo"), &[]);
        std::fs::write(root.join(".gitignore"), ".env\nbuild/\n").unwrap();
        commit_all(&root, 1, "ignore");
        let wt = tmp.join("wt");
        git(
            &root,
            &["worktree", "add", "-b", "wai/x", wt.to_str().unwrap()],
        );
        (root, wt)
    }

    #[test]
    fn wt_copy_copies_matches_without_overwriting() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, wt) = main_and_worktree(tmp.path());
        std::fs::write(root.join(".env"), "SECRET=1").unwrap();
        std::fs::write(root.join(".env.local"), "LOCAL=1").unwrap();
        let patterns: Vec<String> = [".env", ".env.local", "a.txt"].map(String::from).into();
        assert_eq!(
            copy_untracked(&root, &wt, &patterns),
            [".env", ".env.local"]
        );
        assert_eq!(
            std::fs::read_to_string(wt.join(".env")).unwrap(),
            "SECRET=1"
        );
        assert_eq!(
            std::fs::read_to_string(wt.join(".env.local")).unwrap(),
            "LOCAL=1"
        );
        // The tracked file is the worktree's own checkout, never a copy of the main's edit.
        std::fs::write(root.join("a.txt"), "edited in main").unwrap();
        std::fs::write(wt.join(".env"), "mine").unwrap();
        assert!(copy_untracked(&root, &wt, &patterns).is_empty());
        assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(wt.join("a.txt")).unwrap(), "a");
    }

    #[test]
    fn wt_copy_skips_absolute_and_parent_patterns() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, wt) = main_and_worktree(tmp.path());
        std::fs::write(root.join(".env"), "SECRET=1").unwrap();
        std::fs::write(tmp.path().join("x"), "outside").unwrap();
        let patterns: Vec<String> = ["/etc/hosts", "../x", "a/../../b"].map(String::from).into();
        assert!(copy_untracked(&root, &wt, &patterns).is_empty());
        assert!(!wt.join(".env").exists() && !tmp.path().join("b").exists());
        // A skipped pattern does not stop the valid ones beside it.
        let mixed: Vec<String> = [".env", "../x"].map(String::from).into();
        assert_eq!(copy_untracked(&root, &wt, &mixed), [".env"]);
        assert!(!wt.join("x").exists());
    }

    #[test]
    fn wt_copy_folder_pattern_copies_its_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, wt) = main_and_worktree(tmp.path());
        std::fs::create_dir_all(root.join("config/deep")).unwrap();
        std::fs::write(root.join("config/a.json"), "1").unwrap();
        std::fs::write(root.join("config/deep/b.json"), "2").unwrap();
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::write(root.join("build/out.js"), "3").unwrap();
        let got = copy_untracked(&root, &wt, &["config/".to_string(), "build/".to_string()]);
        assert_eq!(got, ["build/out.js", "config/a.json", "config/deep/b.json"]);
        assert_eq!(
            std::fs::read_to_string(wt.join("config/deep/b.json")).unwrap(),
            "2"
        );
    }
}
