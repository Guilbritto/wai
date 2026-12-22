//! The worktree rules the user sees (words, icons, order, what is removed) and the I/O that
//! composes Git, `gh` and repository scripts.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Lucide;
use wai_ext::panel::Tone;
use wai_settings::{SetupState, WorktreeRecord};

use crate::git::{self, Head};
use crate::{pr, proc};

/// What the page knows about one worktree.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowFacts {
    pub path: PathBuf,
    pub name: String,
    pub branch: Option<String>,
    pub main: bool,
    pub uncommitted: usize,
    pub ahead: usize,
    /// The merged pull request of the branch: its number and when it merged.
    pub merged: Option<(u64, i64)>,
    /// An open session's folder is in it.
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StatusLine {
    pub icon: Lucide,
    pub tone: Tone,
    pub text: String,
}

fn files(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// "today", "1 day ago", "<N> days ago".
pub(crate) fn merged_age(merged_at: i64, now: i64) -> String {
    match (now - merged_at).max(0) / 86_400 {
        0 => "today".into(),
        1 => "1 day ago".into(),
        n => format!("{n} days ago"),
    }
}

/// The first line that applies: uncommitted files, merged, commits ahead, none.
pub(crate) fn status_line(row: &RowFacts, default: &str, now: i64) -> StatusLine {
    let line = |icon, tone, text| StatusLine { icon, tone, text };
    if row.uncommitted > 0 {
        return line(
            Lucide::CircleAlert,
            Tone::Warning,
            format!(
                "{} uncommitted {}",
                row.uncommitted,
                if row.uncommitted == 1 {
                    "file"
                } else {
                    "files"
                }
            ),
        );
    }
    if let (Some(_), Some((n, at))) = (&row.branch, row.merged) {
        return line(
            Lucide::GitMerge,
            Tone::Success,
            format!("Merged in #{n}, {}", merged_age(at, now)),
        );
    }
    let text = match row.ahead {
        0 => format!("No commits ahead of {default}"),
        1 => format!("1 commit ahead of {default}"),
        n => format!("{n} commits ahead of {default}"),
    };
    line(Lucide::GitCommitHorizontal, Tone::Neutral, text)
}

/// Why "Delete Worktree…" is disabled, by priority: main, uncommitted files, in use.
pub(crate) fn delete_block(row: &RowFacts) -> Option<String> {
    if row.main {
        Some("Git does not allow removing the main worktree.".into())
    } else if row.uncommitted > 0 {
        Some(format!(
            "Commit or discard its {} first",
            files(row.uncommitted)
        ))
    } else if row.used {
        Some("Archive its session first".into())
    } else {
        None
    }
}

pub(crate) fn delete_title(name: &str) -> String {
    format!("Delete {name}?")
}

pub(crate) const DELETE_BODY: &str = "Deletes this worktree and its branch (kept if unmerged).";

/// The branch goes only when the default branch contains it or its pull request merged.
pub(crate) fn branch_goes(contains: bool, pr_merged: bool) -> bool {
    contains || pr_merged
}

/// A merged pull request is the branch's own only when the branch has no commit newer than the
/// merge: the name may have been reused. An unreadable tip never counts.
pub(crate) fn counts_as_merged(tip: Option<i64>, merged_at: i64) -> bool {
    tip.is_some_and(|t| t <= merged_at)
}

/// The files to copy, as the field shows them.
pub(crate) fn copy_field(copy: &[String]) -> String {
    copy.join(", ")
}

/// The field's text as patterns: split on commas, trimmed, empties dropped.
pub(crate) fn parse_copy(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// The line under a script field. `icon` is `None` for "Not set".
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Note {
    pub icon: Option<Lucide>,
    pub tone: Tone,
    pub text: &'static str,
}

pub(crate) fn script_note(command: Option<&str>, approved: bool) -> Option<Note> {
    let note = |icon, tone, text| Some(Note { icon, tone, text });
    match command.filter(|c| !c.trim().is_empty()) {
        None => note(None, Tone::Neutral, "Not set"),
        Some(_) if approved => note(Some(Lucide::CircleCheck), Tone::Success, "Approved by you"),
        Some(_) => note(
            Some(Lucide::CircleAlert),
            Tone::Warning,
            "Not approved yet. wai asks before the first run",
        ),
    }
}

/// The Clean Up popup: label and `remove_merged_after_days`.
pub(crate) const CLEANUP_OPTIONS: [(&str, Option<u32>); 5] = [
    ("Never", None),
    ("Right Away", Some(0)),
    ("After 1 Day", Some(1)),
    ("After 7 Days", Some(7)),
    ("After 30 Days", Some(30)),
];

pub(crate) fn cleanup_label(days: Option<u32>) -> String {
    match days {
        None => "Never".into(),
        Some(0) => "Right Away".into(),
        Some(1) => "After 1 Day".into(),
        Some(n) => format!("After {n} Days"),
    }
}

/// `git worktree add .worktrees/<name> -b wai/<name>`, the first step's title.
pub(crate) fn add_title(name: &str) -> String {
    format!("git worktree add .worktrees/{name} -b wai/{name}")
}

/// "0.4s" under 10 s, else "45s" or "2m 3s".
pub(crate) fn step_duration(d: Duration) -> String {
    if d < Duration::from_secs(10) {
        let ms = d.as_millis();
        format!("{}.{}s", ms / 1000, ms % 1000 / 100)
    } else {
        pr::duration(d.as_secs() as i64)
    }
}

/// "Copied `a`, `b` and `c`"; past three names "Copied `a`, `b`, `c` and <N> more".
pub(crate) fn copied_title(names: &[String]) -> String {
    let code: Vec<_> = names.iter().map(|n| format!("`{n}`")).collect();
    match code.as_slice() {
        [] => "Copied no files".into(),
        [a] => format!("Copied {a}"),
        [a, b] => format!("Copied {a} and {b}"),
        [a, b, c] => format!("Copied {a}, {b} and {c}"),
        [a, b, c, rest @ ..] => format!("Copied {a}, {b}, {c} and {} more", rest.len()),
    }
}

/// The group's head and its counter; `steps` holds whether each step is done.
pub(crate) fn prepare_head(name: &str, steps: &[bool]) -> (String, String) {
    let done = steps.iter().filter(|d| **d).count();
    (
        format!("Preparing worktree {name}"),
        format!("{done} of {} done", steps.len()),
    )
}

/// How a script ended badly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Failure {
    Code(i32),
    Timeout(Duration),
}

/// "Exited with code <N>" or "Timed out after 10m", then the last 40 lines of the output.
pub(crate) fn failure_text(failure: Failure, output: &str) -> String {
    let head = match failure {
        Failure::Code(n) => format!("Exited with code {n}"),
        Failure::Timeout(d) => proc::timed_out_minutes(d),
    };
    let lines: Vec<_> = output.trim_end().lines().collect();
    let tail = &lines[lines.len().saturating_sub(40)..];
    if tail.is_empty() {
        head
    } else {
        format!("{head}\n{}", tail.join("\n"))
    }
}

/// The inspector's Worktree rows; `None` for a main checkout or a folder not in Git.
pub(crate) fn inspector_rows(
    head: Option<&Head>,
    record: Option<&WorktreeRecord>,
    home: &Path,
) -> Option<Vec<(&'static str, String)>> {
    let head = head.filter(|h| h.worktree)?;
    let path = match head.root.strip_prefix(&head.folder) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => wai_settings::claude::short(&head.root, home),
    };
    let mut rows = vec![(
        "Branch",
        head.branch
            .clone()
            .unwrap_or_else(|| "Detached HEAD".into()),
    )];
    if let Some(r) = record {
        rows.push(("From", r.from.clone()));
    }
    rows.push(("Path", path));
    if let Some(r) = record {
        if let Some(n) = r.copied {
            rows.push(("Copied", files(n)));
        }
        if let Some(state) = r.setup {
            rows.push((
                "Setup",
                match state {
                    SetupState::Waiting => "Waiting for you",
                    SetupState::Running => "Running",
                    SetupState::Done => "Done",
                    SetupState::Failed => "Failed",
                    SetupState::Skipped => "Skipped",
                }
                .into(),
            ));
        }
    }
    Some(rows)
}

/// The worktrees under `<root>/.worktrees/` that are clean, unused and whose branch's pull
/// request merged at least `days` days ago. `None` selects nothing.
pub(crate) fn cleanup_selection(
    rows: &[RowFacts],
    root: &Path,
    days: Option<u32>,
    now: i64,
) -> Vec<PathBuf> {
    let Some(days) = days else {
        return Vec::new();
    };
    let folder = root.join(".worktrees");
    rows.iter()
        .filter(|r| {
            !r.main
                && r.branch.is_some()
                && r.uncommitted == 0
                && !r.used
                && r.path.starts_with(&folder)
                && r.merged
                    .is_some_and(|(_, at)| now - at >= i64::from(days) * 86_400)
        })
        .map(|r| r.path.clone())
        .collect()
}

/// Longest a repository script may run.
pub(crate) const SCRIPT_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScriptOutcome {
    Done(Duration),
    /// `failure_text` of what went wrong.
    Failed(String),
    Cancelled,
}

/// Runs `command` through the shell in `folder` with `WAI_ROOT_PATH` and `WAI_WORKTREE_PATH`
/// set. The shell is the `shell` setting, else `$SHELL`, else `/bin/sh`. Blocking: background
/// executor.
pub(crate) fn run_script(
    command: &str,
    folder: &Path,
    root: &Path,
    shell: Option<&str>,
    env: &[(String, String)],
    timeout: Duration,
    cancel: &AtomicBool,
) -> ScriptOutcome {
    let shell = shell
        .map(str::to_string)
        .or_else(|| std::env::var("SHELL").ok())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new(&shell);
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(folder)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .env("WAI_ROOT_PATH", root)
        .env("WAI_WORKTREE_PATH", folder);
    let started = Instant::now();
    match proc::run_until(cmd, timeout, None, cancel) {
        Err(proc::RunError::Cancelled) => ScriptOutcome::Cancelled,
        Err(proc::RunError::TimedOut(output)) => {
            ScriptOutcome::Failed(failure_text(Failure::Timeout(timeout), &output))
        }
        Err(proc::RunError::Spawn(e)) => {
            ScriptOutcome::Failed(format!("Could not run {shell}: {e}"))
        }
        Ok(out) if out.status.success() => ScriptOutcome::Done(started.elapsed()),
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let code = out.status.code().unwrap_or(-1);
            ScriptOutcome::Failed(failure_text(Failure::Code(code), &text))
        }
    }
}

/// What the Worktrees page shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Page {
    NotGit,
    Listed {
        name: String,
        default: String,
        rows: Vec<RowFacts>,
    },
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Reads the project's worktrees: prunes, lists, counts and matches merged pull requests.
/// `used` stays false for the caller to fill. Blocking: background executor.
pub(crate) fn read_page(project: &Path, gh: Option<&Path>) -> Page {
    let Some(repo) = git::repo(project) else {
        return Page::NotGit;
    };
    let entries = git::worktree_list(&repo.root).unwrap_or_default();
    let merged = gh
        .and_then(|gh| pr::merged(gh, &repo.root).ok())
        .unwrap_or_default();
    let rows = entries
        .into_iter()
        .map(|e| {
            let branch = e.branch.as_deref();
            RowFacts {
                name: folder_name(&e.path),
                uncommitted: git::uncommitted(&e.path),
                ahead: branch.map_or(0, |b| git::ahead(&repo.root, &repo.default, b)),
                merged: branch
                    .filter(|_| !e.main)
                    .and_then(|b| {
                        let tip = git::tip_time(&repo.root, b);
                        merged
                            .iter()
                            .filter(|p| p.head == b && counts_as_merged(tip, p.merged_at))
                            .max_by_key(|p| p.merged_at)
                    })
                    .map(|p| (p.number, p.merged_at)),
                used: false,
                main: e.main,
                branch: e.branch,
                path: e.path,
            }
        })
        .collect::<Vec<_>>();
    Page::Listed {
        name: rows
            .first()
            .map_or_else(|| folder_name(&repo.root), |r| r.name.clone()),
        default: repo.default,
        rows,
    }
}

/// Removes the worktree, without force, then its branch when the default branch contains it
/// or its pull request merged. A branch Git refuses (checked out elsewhere) stays.
pub(crate) fn remove(root: &Path, row: &RowFacts, default: &str) -> Result<(), String> {
    git::remove_worktree(root, &row.path)?;
    if let Some(branch) = &row.branch
        && branch_goes(git::contains(root, default, branch), row.merged.is_some())
    {
        git::delete_branch(root, branch).ok();
    }
    Ok(())
}

/// Removes the clean, unused worktrees under `.worktrees/` whose pull request merged at least
/// `days` days ago; `used` holds the open sessions' folders. Returns the removed names, none
/// when `gh` is missing or fails. Blocking: background executor.
pub(crate) fn cleanup_merged(
    project: &Path,
    gh: Option<&Path>,
    days: Option<u32>,
    used: &[PathBuf],
    now: i64,
) -> Vec<String> {
    if days.is_none() || gh.is_none() {
        return Vec::new();
    }
    let Page::Listed {
        default, mut rows, ..
    } = read_page(project, gh)
    else {
        return Vec::new();
    };
    let Some(root) = rows.first().map(|r| r.path.clone()) else {
        return Vec::new();
    };
    for r in &mut rows {
        r.used = used.iter().any(|u| u.starts_with(&r.path));
    }
    cleanup_selection(&rows, &root, days, now)
        .iter()
        .filter_map(|path| rows.iter().find(|r| &r.path == path))
        .filter(|r| remove(&root, r, &default).is_ok())
        .map(|r| r.name.clone())
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn row() -> RowFacts {
        RowFacts {
            path: "/p/.worktrees/dock".into(),
            name: "dock".into(),
            branch: Some("wai/dock".into()),
            main: false,
            uncommitted: 0,
            ahead: 0,
            merged: None,
            used: false,
        }
    }

    fn line(r: &RowFacts) -> (Lucide, Tone, String) {
        let l = status_line(r, "main", NOW);
        (l.icon, l.tone, l.text)
    }

    #[test]
    fn wt_status_line_follows_the_ladder() {
        let mut r = row();
        assert_eq!(
            line(&r),
            (
                Lucide::GitCommitHorizontal,
                Tone::Neutral,
                "No commits ahead of main".into()
            )
        );
        r.ahead = 1;
        assert_eq!(line(&r).2, "1 commit ahead of main");
        r.ahead = 2;
        assert_eq!(line(&r).2, "2 commits ahead of main");
        r.merged = Some((7, NOW - 2 * 86_400));
        assert_eq!(
            line(&r),
            (
                Lucide::GitMerge,
                Tone::Success,
                "Merged in #7, 2 days ago".into()
            )
        );
        r.uncommitted = 1;
        assert_eq!(
            line(&r),
            (
                Lucide::CircleAlert,
                Tone::Warning,
                "1 uncommitted file".into()
            )
        );
        r.uncommitted = 4;
        assert_eq!(line(&r).2, "4 uncommitted files");
        // A detached row has no merged line.
        let mut d = row();
        d.branch = None;
        d.merged = Some((7, NOW));
        assert_eq!(line(&d).2, "No commits ahead of main");
    }

    #[test]
    fn wt_merged_age_words() {
        assert_eq!(merged_age(NOW, NOW), "today");
        assert_eq!(merged_age(NOW - 86_399, NOW), "today");
        assert_eq!(merged_age(NOW - 86_400, NOW), "1 day ago");
        assert_eq!(merged_age(NOW - 5 * 86_400, NOW), "5 days ago");
    }

    #[test]
    fn wt_delete_block_tooltips() {
        let mut r = row();
        assert_eq!(delete_block(&r), None);
        r.used = true;
        assert_eq!(delete_block(&r).unwrap(), "Archive its session first");
        r.uncommitted = 1;
        assert_eq!(
            delete_block(&r).unwrap(),
            "Commit or discard its 1 file first"
        );
        r.uncommitted = 4;
        assert_eq!(
            delete_block(&r).unwrap(),
            "Commit or discard its 4 files first"
        );
        r.main = true;
        assert_eq!(
            delete_block(&r).unwrap(),
            "Git does not allow removing the main worktree."
        );
    }

    #[test]
    fn wt_delete_dialog_words() {
        assert_eq!(delete_title("dock"), "Delete dock?");
        assert_eq!(
            DELETE_BODY,
            "Deletes this worktree and its branch (kept if unmerged)."
        );
    }

    #[test]
    fn wt_branch_goes_only_when_merged() {
        assert!(!branch_goes(false, false));
        assert!(branch_goes(true, false));
        assert!(branch_goes(false, true));
        assert!(branch_goes(true, true));
    }

    #[test]
    fn wt_pr_counts_only_without_a_newer_commit() {
        assert!(counts_as_merged(Some(NOW - 1), NOW));
        assert!(counts_as_merged(Some(NOW), NOW));
        assert!(!counts_as_merged(Some(NOW + 1), NOW));
        assert!(!counts_as_merged(None, NOW));
    }

    #[test]
    fn wt_copy_field_joins_and_parses() {
        assert_eq!(copy_field(&[]), "");
        assert_eq!(
            copy_field(&[".env".into(), "config/*.json".into()]),
            ".env, config/*.json"
        );
        assert_eq!(
            parse_copy(" .env ,config/*.json,, ,node_modules "),
            [".env", "config/*.json", "node_modules"]
        );
        assert!(parse_copy(" , ").is_empty());
    }

    #[test]
    fn wt_script_note_words() {
        let note = |c, a| script_note(c, a).unwrap();
        let approved = note(Some("pnpm i"), true);
        assert_eq!(
            (approved.icon, approved.tone, approved.text),
            (Some(Lucide::CircleCheck), Tone::Success, "Approved by you")
        );
        let pending = note(Some("pnpm i"), false);
        assert_eq!(
            (pending.icon, pending.tone, pending.text),
            (
                Some(Lucide::CircleAlert),
                Tone::Warning,
                "Not approved yet. wai asks before the first run"
            )
        );
        assert_eq!(note(None, false).text, "Not set");
        assert_eq!(note(Some(""), true).text, "Not set");
    }

    #[test]
    fn wt_cleanup_labels() {
        let got: Vec<_> = CLEANUP_OPTIONS
            .iter()
            .map(|(l, d)| (*l, *d, cleanup_label(*d)))
            .collect();
        assert_eq!(
            got.iter().map(|(l, d, _)| (*l, *d)).collect::<Vec<_>>(),
            [
                ("Never", None),
                ("Right Away", Some(0)),
                ("After 1 Day", Some(1)),
                ("After 7 Days", Some(7)),
                ("After 30 Days", Some(30)),
            ]
        );
        assert!(got.iter().all(|(l, _, w)| l == w));
        assert_eq!(cleanup_label(Some(14)), "After 14 Days");
    }

    #[test]
    fn wt_step_duration_words() {
        let ms = Duration::from_millis;
        assert_eq!(
            add_title("dock"),
            "git worktree add .worktrees/dock -b wai/dock"
        );
        assert_eq!(step_duration(ms(400)), "0.4s");
        assert_eq!(step_duration(ms(9950)), "9.9s");
        assert_eq!(step_duration(Duration::from_secs(45)), "45s");
        assert_eq!(step_duration(Duration::from_secs(123)), "2m 3s");
    }

    #[test]
    fn wt_copied_title_words() {
        let names = |n: usize| -> Vec<String> {
            ["a", "b", "c", "d", "e"][..n]
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        assert_eq!(copied_title(&names(0)), "Copied no files");
        assert_eq!(copied_title(&names(1)), "Copied `a`");
        assert_eq!(copied_title(&names(2)), "Copied `a` and `b`");
        assert_eq!(copied_title(&names(3)), "Copied `a`, `b` and `c`");
        assert_eq!(copied_title(&names(5)), "Copied `a`, `b`, `c` and 2 more");
    }

    #[test]
    fn wt_prepare_head_counts_done() {
        assert_eq!(
            prepare_head("dock", &[true, false, false]),
            ("Preparing worktree dock".into(), "1 of 3 done".into())
        );
        assert_eq!(prepare_head("dock", &[true, true]).1, "2 of 2 done");
    }

    #[test]
    fn wt_failure_text_keeps_the_last_40_lines() {
        let out: String = (1..=60).map(|n| format!("line {n}\n")).collect();
        let text = failure_text(Failure::Code(3), &out);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "Exited with code 3");
        assert_eq!(lines.len(), 41);
        assert_eq!(lines[1], "line 21");
        assert_eq!(lines[40], "line 60");
        assert_eq!(failure_text(Failure::Code(3), ""), "Exited with code 3");
        assert_eq!(
            failure_text(Failure::Timeout(Duration::from_secs(600)), "hi\n"),
            "Timed out after 10m\nhi"
        );
    }

    fn head(root: &str, worktree: bool) -> Head {
        Head {
            root: root.into(),
            folder: "/home/me/repo".into(),
            branch: Some("wai/dock".into()),
            worktree,
        }
    }

    #[test]
    fn wt_inspector_path_relative_or_home() {
        let home = Path::new("/home/me");
        let path = |h: &Head| inspector_rows(Some(h), None, home).unwrap()[1].clone();
        assert_eq!(
            path(&head("/home/me/repo/.worktrees/dock-dark", true)),
            ("Path", ".worktrees/dock-dark".into())
        );
        assert_eq!(
            path(&head("/home/me/trees/dock", true)),
            ("Path", "~/trees/dock".into())
        );
        assert_eq!(
            path(&head("/srv/trees/dock", true)),
            ("Path", "/srv/trees/dock".into())
        );
    }

    #[test]
    fn wt_inspector_rows_follow_the_record() {
        let home = Path::new("/home/me");
        let h = head("/home/me/repo/.worktrees/dock", true);
        let rows = |r: Option<&WorktreeRecord>| inspector_rows(Some(&h), r, home).unwrap();
        let keys = |r: Option<&WorktreeRecord>| rows(r).iter().map(|(k, _)| *k).collect::<Vec<_>>();
        assert_eq!(
            rows(None),
            [
                ("Branch", "wai/dock".to_string()),
                ("Path", ".worktrees/dock".to_string())
            ]
        );
        let mut r = WorktreeRecord {
            from: "main".into(),
            copied: None,
            setup: None,
        };
        assert_eq!(keys(Some(&r)), ["Branch", "From", "Path"]);
        r.copied = Some(1);
        assert_eq!(rows(Some(&r))[3], ("Copied", "1 file".to_string()));
        r.copied = Some(3);
        assert_eq!(rows(Some(&r))[3], ("Copied", "3 files".to_string()));
        for (state, word) in [
            (SetupState::Waiting, "Waiting for you"),
            (SetupState::Running, "Running"),
            (SetupState::Done, "Done"),
            (SetupState::Failed, "Failed"),
            (SetupState::Skipped, "Skipped"),
        ] {
            r.setup = Some(state);
            assert_eq!(
                keys(Some(&r)),
                ["Branch", "From", "Path", "Copied", "Setup"]
            );
            assert_eq!(rows(Some(&r))[4], ("Setup", word.to_string()));
        }
        assert_eq!(rows(Some(&r))[1], ("From", "main".to_string()));
    }

    #[test]
    fn wt_inspector_none_for_main_or_non_git() {
        let home = Path::new("/home/me");
        assert_eq!(inspector_rows(None, None, home), None);
        assert_eq!(
            inspector_rows(Some(&head("/home/me/repo", false)), None, home),
            None
        );
    }

    fn merged_row(name: &str, days_ago: i64) -> RowFacts {
        RowFacts {
            path: format!("/p/repo/.worktrees/{name}").into(),
            name: name.into(),
            merged: Some((1, NOW - days_ago * 86_400)),
            ..row()
        }
    }

    #[test]
    fn wt_cleanup_selection_follows_the_rules() {
        let root = Path::new("/p/repo");
        let picked = |rows: &[RowFacts], days| cleanup_selection(rows, root, Some(days), NOW);
        let two = merged_row("two", 2);
        assert_eq!(
            picked(std::slice::from_ref(&two), 1),
            std::slice::from_ref(&two.path)
        );
        assert!(picked(std::slice::from_ref(&two), 7).is_empty());
        let today = merged_row("today", 0);
        assert_eq!(
            picked(std::slice::from_ref(&today), 0),
            std::slice::from_ref(&today.path)
        );
        let dirty = RowFacts {
            uncommitted: 1,
            ..merged_row("dirty", 9)
        };
        let used = RowFacts {
            used: true,
            ..merged_row("used", 9)
        };
        let outside = RowFacts {
            path: "/elsewhere/outside".into(),
            ..merged_row("outside", 9)
        };
        let main = RowFacts {
            main: true,
            path: "/p/repo".into(),
            ..merged_row("main", 9)
        };
        let unmerged = RowFacts {
            merged: None,
            ..merged_row("unmerged", 9)
        };
        assert!(picked(&[dirty, used, outside, main, unmerged], 1).is_empty());
    }

    #[test]
    fn wt_cleanup_never_selects_nothing() {
        let rows = [merged_row("old", 90)];
        assert!(cleanup_selection(&rows, Path::new("/p/repo"), None, NOW).is_empty());
    }

    #[cfg(unix)]
    fn run(command: &str, dir: &Path, timeout: Duration, cancel: &AtomicBool) -> ScriptOutcome {
        run_script(
            command,
            dir,
            Path::new("/root"),
            Some("/bin/sh"),
            &[],
            timeout,
            cancel,
        )
    }

    #[cfg(unix)]
    #[test]
    fn wt_script_runs_in_the_worktree_with_its_env() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, tree) = (
            tmp.path().join("repo"),
            tmp.path().join("repo/.worktrees/a"),
        );
        std::fs::create_dir_all(&tree).unwrap();
        let (root, tree) = (
            wai_settings::canonical(&root),
            wai_settings::canonical(&tree),
        );
        let out = run_script(
            "printf '%s\\n%s\\n%s\\n%s\\n' \"$(pwd -P)\" \"$WAI_ROOT_PATH\" \"$WAI_WORKTREE_PATH\" \"$EXTRA\" > out",
            &tree,
            &root,
            Some("/bin/sh"),
            &[("EXTRA".into(), "yes".into())],
            Duration::from_secs(10),
            &AtomicBool::new(false),
        );
        assert!(matches!(out, ScriptOutcome::Done(_)), "{out:?}");
        assert_eq!(
            std::fs::read_to_string(tree.join("out")).unwrap(),
            format!(
                "{}\n{}\n{}\nyes\n",
                tree.display(),
                root.display(),
                tree.display()
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn wt_script_failure_reports_code_and_tail() {
        let tmp = tempfile::tempdir().unwrap();
        let out = run(
            "echo building; echo broken >&2; exit 3",
            tmp.path(),
            Duration::from_secs(10),
            &AtomicBool::new(false),
        );
        assert_eq!(
            out,
            ScriptOutcome::Failed("Exited with code 3\nbuilding\nbroken".into())
        );
        let quiet = run(
            "exit 4",
            tmp.path(),
            Duration::from_secs(10),
            &AtomicBool::new(false),
        );
        assert_eq!(quiet, ScriptOutcome::Failed("Exited with code 4".into()));
    }

    #[cfg(unix)]
    #[test]
    fn wt_script_timeout_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let out = run(
            "echo building; echo broken >&2; exec sleep 30",
            tmp.path(),
            Duration::from_millis(500),
            &AtomicBool::new(false),
        );
        let ScriptOutcome::Failed(text) = out else {
            panic!("{out:?}");
        };
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "Timed out after 0m", "{text}");
        assert_eq!(lines[1..], ["building", "broken"], "{text}");
    }

    #[test]
    fn wt_script_timeout_is_ten_minutes() {
        assert_eq!(SCRIPT_TIMEOUT, Duration::from_secs(600));
        assert_eq!(
            failure_text(Failure::Timeout(SCRIPT_TIMEOUT), ""),
            "Timed out after 10m"
        );
        assert_eq!(
            failure_text(Failure::Timeout(SCRIPT_TIMEOUT), "last\n"),
            "Timed out after 10m\nlast"
        );
    }

    #[cfg(unix)]
    #[test]
    fn wt_script_cancel_kills_it() {
        let tmp = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let out = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(150));
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            run("sleep 30", tmp.path(), Duration::from_secs(30), &cancel)
        });
        assert_eq!(out, ScriptOutcome::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// A repository with the worktrees `a` (clean), `b` (an uncommitted file) and `c` (two
    /// commits ahead), each on `wai/<name>`.
    #[cfg(unix)]
    pub(crate) fn repo_with_worktrees(tmp: &Path) -> PathBuf {
        use crate::git::tests::{commit_all, git, repo_with};
        let root = repo_with(&tmp.join("repo"), &[]);
        for n in ["a", "b", "c"] {
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &format!("wai/{n}"),
                    &format!(".worktrees/{n}"),
                ],
            );
        }
        std::fs::write(root.join(".worktrees/b/new.txt"), "x").unwrap();
        for (i, f) in ["one", "two"].into_iter().enumerate() {
            std::fs::write(root.join(".worktrees/c").join(f), f).unwrap();
            commit_all(&root.join(".worktrees/c"), 10 + i, f);
        }
        root
    }

    #[cfg(unix)]
    fn listed(page: Page) -> (String, String, Vec<RowFacts>) {
        match page {
            Page::Listed {
                name,
                default,
                rows,
            } => (name, default, rows),
            Page::NotGit => panic!("not git"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn wt_read_page_lists_rows_with_their_facts() {
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "api",
            r#"[{"number":4,"headRefName":"wai/a","mergedAt":"2026-12-01T10:00:00Z"},
                {"number":5,"headRefName":"wai/a","mergedAt":"2026-12-03T10:00:00Z"}]"#,
            "",
            0,
        );
        let (name, default, rows) = listed(read_page(&root, Some(&gh)));
        assert_eq!((name.as_str(), default.as_str()), ("repo", "main"));
        assert_eq!(rows.len(), 4);
        assert!(rows[0].main && rows[0].path == root && rows[0].branch.as_deref() == Some("main"));
        let by = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
        assert_eq!(by("a").merged, Some((5, 1_796_292_000)));
        assert_eq!((by("a").uncommitted, by("a").ahead), (0, 0));
        assert_eq!((by("b").uncommitted, by("b").merged), (1, None));
        assert_eq!((by("c").uncommitted, by("c").ahead), (0, 2));
        assert_eq!(by("c").branch.as_deref(), Some("wai/c"));
        assert!(rows.iter().all(|r| !r.used));
    }

    #[cfg(unix)]
    #[test]
    fn wt_read_page_without_gh_has_no_merged_line() {
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        let (_, _, rows) = listed(read_page(&root, None));
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.merged.is_none()));
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api", "", "gh: not logged in", 1);
        let (_, _, rows) = listed(read_page(&root, Some(&gh)));
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.merged.is_none()));
    }

    #[test]
    fn wt_read_page_outside_git_is_not_git() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_page(tmp.path(), None), Page::NotGit);
    }

    #[cfg(unix)]
    fn branches(root: &Path) -> Vec<String> {
        crate::git::tests::git(root, &["branch", "--format=%(refname:short)"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn wt_remove_deletes_the_branch_only_when_merged() {
        use crate::git::tests::{commit_all, git, repo_with};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&tmp.path().join("repo"), &[]);
        let mut rows = Vec::new();
        for (i, n) in ["merged", "unmerged", "squashed"].into_iter().enumerate() {
            let path = root.join(".worktrees").join(n);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &format!("wai/{n}"),
                    path.to_str().unwrap(),
                ],
            );
            std::fs::write(path.join(n), n).unwrap();
            commit_all(&path, 20 + i, n);
            rows.push(RowFacts {
                path,
                name: n.into(),
                branch: Some(format!("wai/{n}")),
                ..row()
            });
        }
        git(&root, &["merge", "--no-edit", "wai/merged"]);
        rows[2].merged = Some((9, NOW));
        for r in &rows {
            assert_eq!(remove(&root, r, "main"), Ok(()));
            assert!(!r.path.exists());
        }
        assert_eq!(branches(&root), ["main", "wai/unmerged"]);
    }

    #[cfg(unix)]
    pub(crate) fn merged_json(branches: &[&str]) -> String {
        let prs: Vec<_> = branches
            .iter()
            .enumerate()
            .map(|(i, b)| {
                format!(
                    r#"{{"number":{},"headRefName":"{b}","mergedAt":"2026-12-01T10:00:00Z"}}"#,
                    i + 1
                )
            })
            .collect();
        format!("[{}]", prs.join(","))
    }

    #[cfg(unix)]
    #[test]
    fn wt_cleanup_removes_merged_clean_unused() {
        use crate::git::tests::git;
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        git(&root, &["worktree", "add", "-b", "wai/d", ".worktrees/d"]);
        git(&root, &["worktree", "add", "-b", "wai/e", ".worktrees/e"]);
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "api",
            &merged_json(&["wai/a", "wai/b", "wai/c", "wai/d"]),
            "",
            0,
        );
        // 2026-12-01 is far past 7 days before NOW (2027-01-15).
        let used = [root.join(".worktrees/d/src")];
        let mut removed = cleanup_merged(&root, Some(&gh), Some(7), &used, NOW);
        removed.sort();
        // b has an uncommitted file, d is in use, e has no merged pull request.
        assert_eq!(removed, ["a", "c"]);
        assert!(!root.join(".worktrees/a").exists() && !root.join(".worktrees/c").exists());
        assert!(
            ["b", "d", "e"]
                .iter()
                .all(|n| root.join(".worktrees").join(n).exists())
        );
        assert_eq!(branches(&root), ["main", "wai/b", "wai/d", "wai/e"]);
        let log = std::fs::read_to_string(tmp.path().join("log")).unwrap();
        assert_eq!(log.lines().count(), 1, "{log}");
        // Never selects nothing.
        assert!(cleanup_merged(&root, Some(&gh), None, &[], NOW).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn wt_cleanup_without_gh_removes_nothing() {
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        assert!(cleanup_merged(&root, None, Some(0), &[], NOW).is_empty());
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api", "", "gh: not logged in", 1);
        assert!(cleanup_merged(&root, Some(&gh), Some(0), &[], NOW).is_empty());
        assert!(
            ["a", "b", "c"]
                .iter()
                .all(|n| root.join(".worktrees").join(n).exists())
        );
    }

    /// Commit 200 000 000 s after the fixtures' epoch: past any merge the tests answer.
    #[cfg(unix)]
    fn commit_after_the_merge(tree: &Path) {
        std::fs::write(tree.join("again"), "again").unwrap();
        crate::git::tests::commit_all(tree, 200_000_000, "again");
    }

    #[cfg(unix)]
    #[test]
    fn wt_reused_branch_name_is_not_merged() {
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        commit_after_the_merge(&root.join(".worktrees/a"));
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api", &merged_json(&["wai/a", "wai/c"]), "", 0);
        let (_, default, rows) = listed(read_page(&root, Some(&gh)));
        let by = |n: &str| rows.iter().find(|r| r.name == n).unwrap().clone();
        assert_eq!(by("a").merged, None, "a commit after the merge");
        assert!(by("c").merged.is_some());
        assert_eq!(
            status_line(&by("a"), &default, NOW).icon,
            Lucide::GitCommitHorizontal
        );
        // The branch rule: nothing deletes the reused branch.
        assert_eq!(remove(&root, &by("a"), &default), Ok(()));
        assert!(branches(&root).contains(&"wai/a".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn wt_cleanup_keeps_a_reused_branch_name() {
        use crate::pr::tests::{answer, fake_gh};
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with_worktrees(tmp.path());
        commit_after_the_merge(&root.join(".worktrees/a"));
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api", &merged_json(&["wai/a", "wai/c"]), "", 0);
        assert_eq!(cleanup_merged(&root, Some(&gh), Some(0), &[], NOW), ["c"]);
        assert!(root.join(".worktrees/a").exists());
        assert!(branches(&root).contains(&"wai/a".to_string()));
    }
}
