//! The worktree rules the user sees (words, icons, order, what is removed) and the I/O that
//! composes Git, `gh` and repository scripts.
#![allow(dead_code)] // ponytail: no caller until the settings page and start flow land; drop then

use std::path::PathBuf;

use gpui_kit::assets::IconName as Lucide;
use wai_ext::panel::Tone;

use crate::pr;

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
            Lucide::TriangleAlert,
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

#[cfg(test)]
mod tests {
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
                Lucide::TriangleAlert,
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
}
