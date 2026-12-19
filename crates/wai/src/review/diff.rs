//! What Review shows that needs no window: Git's diff parsed into files and numbered rows.

use std::path::Path;

use gpui_kit::SharedString;
use wai_agent::ToolStatus;
use wai_settings::ReviewComment;

use crate::chat::edits::{CHANGED, DiffLine, DiffRow, bounded_diff, diff_rows, only_on_lines};
use crate::chat::model::ChatItem;
use crate::git::ReviewBase;

/// Rows kept per file; the rest is "Open file to see all".
const MAX_ROWS: usize = 2000;
/// Files kept per listing; the rest are only counted.
pub(crate) const MAX_FILES: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    ThisTurn,
    Uncommitted,
    Against,
}

#[derive(Debug, PartialEq)]
pub(crate) struct ReviewFile {
    /// Relative to the repository's top level.
    pub path: String,
    /// Where a renamed file came from.
    pub old_path: Option<String>,
    pub added: usize,
    pub removed: usize,
    pub body: Body,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Body {
    Rows {
        rows: Vec<DiffRow>,
        truncated: bool,
    },
    /// This Turn's edit whose place in the file is unknown: its rows carry no line numbers.
    Unnumbered(Vec<DiffRow>),
    Binary,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Listing {
    pub files: Vec<ReviewFile>,
    /// Files past `MAX_FILES`, counted and not read.
    pub more: usize,
}

/// A file being read: its hunk lines until the next `diff --git`.
struct Open {
    path: String,
    old_path: Option<String>,
    added: usize,
    removed: usize,
    /// Hunk headers and the first `MAX_ROWS` lines under them.
    lines: Vec<SharedString>,
    kept: usize,
    truncated: bool,
    binary: bool,
    in_hunk: bool,
}

impl Open {
    fn finish(self) -> ReviewFile {
        let body = if self.binary {
            Body::Binary
        } else {
            Body::Rows {
                rows: diff_rows(&self.lines, 1),
                truncated: self.truncated,
            }
        };
        ReviewFile {
            path: self.path,
            old_path: self.old_path,
            added: self.added,
            removed: self.removed,
            body,
        }
    }
}

/// Git's unified diff (`diff --no-color -M`) as files, read to the end: the first `MAX_FILES`
/// files, each with its first `MAX_ROWS` lines, and a count of the files after them.
pub(crate) fn parse(lines: impl Iterator<Item = String>) -> Listing {
    let mut files = Vec::new();
    let mut more = 0;
    let mut open: Option<Open> = None;
    // Past `MAX_FILES`: lines are skipped until the next `diff --git`.
    let mut skipping = false;
    for line in lines {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            files.extend(open.take().map(Open::finish));
            skipping = files.len() == MAX_FILES;
            if skipping {
                more += 1;
                continue;
            }
            open = Some(Open {
                path: header_path(rest).unwrap_or_default(),
                old_path: None,
                added: 0,
                removed: 0,
                lines: Vec::new(),
                kept: 0,
                truncated: false,
                binary: false,
                in_hunk: false,
            });
            continue;
        }
        let Some(file) = open.as_mut().filter(|_| !skipping) else {
            continue;
        };
        if file.in_hunk {
            let sign = line.chars().next();
            match sign {
                Some('+') => file.added += 1,
                Some('-') => file.removed += 1,
                _ => {}
            }
            if line.starts_with('\\') {
                continue;
            }
            if line.starts_with("@@") {
                if !file.truncated {
                    file.lines.push(line.into());
                }
            } else if file.kept < MAX_ROWS {
                file.kept += 1;
                file.lines.push(line.into());
            } else {
                file.truncated = true;
            }
            continue;
        }
        if line.starts_with("@@") {
            file.in_hunk = true;
            file.lines.push(line.into());
        } else if let Some(from) = line.strip_prefix("rename from ") {
            file.old_path = Some(unquote(from));
        } else if let Some(to) = line.strip_prefix("rename to ") {
            file.path = unquote(to);
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            file.binary = true;
        } else if let Some(new) = line.strip_prefix("+++ ") {
            if let Some(path) = side_path(new, "b/") {
                file.path = path;
            }
        } else if let Some(old) = line.strip_prefix("--- ") {
            // A deleted file has no `+++` path: the old one names it.
            if let Some(path) = side_path(old, "a/") {
                file.path = path;
            }
        }
    }
    files.extend(open.map(Open::finish));
    Listing { files, more }
}

/// Shown after a file's rows when they were cut.
pub(crate) const OPEN_FILE: &str = "Open file to see all";
/// Shown in place of a binary file's lines.
pub(crate) const BINARY: &str = "Binary file changed";
/// The title of the comments whose file is not in the shown diff.
pub(crate) const NOT_IN_DIFF: &str = "Not in this diff";

/// The comment box being written, under line `end` of `path`.
pub(crate) struct OpenBox {
    pub path: String,
    pub end: u32,
}

/// One row of the pane's list. Indices point into the listing and the comments given to `layout`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Header(usize),
    Row {
        file: usize,
        row: usize,
    },
    Card(usize),
    Box,
    Notice(String),
    /// The "Not in this diff" title.
    NotInDiff,
    /// A file of `NotInDiff` that the tab does not list.
    MissingPath(String),
}

/// The pane's list: each file's header and rows with the comments under them, then the comments
/// of files the listing lacks. A card sits under the row of its last line (an added or unchanged
/// one: removed rows have old numbers); when that line is not in the rows, after them.
pub(crate) fn layout(
    listing: &Listing,
    comments: &[ReviewComment],
    open_box: Option<&OpenBox>,
) -> Vec<Item> {
    let mut items = Vec::new();
    for (file_ix, file) in listing.files.iter().enumerate() {
        items.push(Item::Header(file_ix));
        let mine: Vec<usize> = (0..comments.len())
            .filter(|&c| comments[c].path == file.path)
            .collect();
        let mut placed = vec![false; mine.len()];
        let mut box_open = open_box.filter(|b| b.path == file.path);
        let (rows, numbered): (&[DiffRow], bool) = match &file.body {
            Body::Rows { rows, .. } => (rows, true),
            Body::Unnumbered(rows) => (rows, false),
            Body::Binary => (&[], false),
        };
        for (row_ix, row) in rows.iter().enumerate() {
            items.push(Item::Row {
                file: file_ix,
                row: row_ix,
            });
            let DiffRow::Line { number, sign, .. } = row else {
                continue;
            };
            if !numbered || *sign == '-' {
                continue;
            }
            for (n, &c) in mine.iter().enumerate() {
                if !placed[n] && comments[c].end as usize == *number {
                    placed[n] = true;
                    items.push(Item::Card(c));
                }
            }
            if box_open.is_some_and(|b| b.end as usize == *number) {
                box_open = None;
                items.push(Item::Box);
            }
        }
        match &file.body {
            Body::Rows {
                truncated: true, ..
            } => items.push(Item::Notice(OPEN_FILE.into())),
            Body::Unnumbered(_) => items.push(Item::Notice(CHANGED.into())),
            Body::Binary => items.push(Item::Notice(BINARY.into())),
            Body::Rows { .. } => {}
        }
        items.extend(
            (mine.iter().zip(&placed))
                .filter(|(_, p)| !**p)
                .map(|(&c, _)| Item::Card(c)),
        );
        if box_open.is_some() {
            items.push(Item::Box);
        }
    }
    let listed = |path: &str| listing.files.iter().any(|f| f.path == path);
    let mut missing: Vec<usize> = (0..comments.len())
        .filter(|&c| !listed(&comments[c].path))
        .collect();
    missing.sort_by(|&a, &b| comments[a].path.cmp(&comments[b].path));
    if !missing.is_empty() {
        items.push(Item::NotInDiff);
        let mut last = None;
        for c in missing {
            if last != Some(&comments[c].path) {
                last = Some(&comments[c].path);
                items.push(Item::MissingPath(comments[c].path.clone()));
            }
            items.push(Item::Card(c));
        }
    }
    if listing.more > 0 {
        let files = if listing.more == 1 { "file" } else { "files" };
        items.push(Item::Notice(format!(
            "{} more {files} not shown",
            listing.more
        )));
    }
    items
}

/// Bigger than this, Git itself calls a file binary (`core.bigFileThreshold=10m`).
pub(crate) const BIG_FILE: u64 = 10 * 1024 * 1024;
/// A NUL in this many first bytes makes a file binary, as in Git.
const SNIFF: usize = 8000;

/// An untracked file as all added lines, numbered from 1. `size` is its size on disk: over 10 MB
/// its `bytes` are not looked at.
pub(crate) fn added_file(path: &str, bytes: &[u8], size: u64) -> ReviewFile {
    let binary = size > BIG_FILE || bytes[..bytes.len().min(SNIFF)].contains(&0);
    let mut file = ReviewFile {
        path: path.to_string(),
        old_path: None,
        added: 0,
        removed: 0,
        body: Body::Binary,
    };
    if binary {
        return file;
    }
    let text = String::from_utf8_lossy(bytes);
    file.added = text.lines().count();
    let lines: Vec<SharedString> = (text.lines().take(MAX_ROWS))
        .map(|line| format!("+{line}").into())
        .collect();
    file.body = Body::Rows {
        rows: diff_rows(&lines, 1),
        truncated: file.added > MAX_ROWS,
    };
    file
}

/// The newest turn that edited files, the running one included: each file the completed tool
/// calls of that turn changed, with paths relative to `root`. `read` gives a file's current text;
/// an edit whose new text is not on exactly one place there shows without line numbers.
pub(crate) fn this_turn(
    items: &[ChatItem],
    root: &Path,
    read: impl Fn(&Path) -> Option<String>,
) -> Listing {
    // The tool calls after each user message; steering does not start a turn.
    let mut turns: Vec<Vec<&wai_agent::FileDiff>> = Vec::new();
    for item in items {
        match item {
            ChatItem::User { .. } => turns.push(Vec::new()),
            ChatItem::Tool(tool) if tool.status == ToolStatus::Completed => {
                if let Some(turn) = turns.last_mut() {
                    turn.extend(&tool.diffs);
                }
            }
            _ => {}
        }
    }
    // Each file with whether every one of its edits was found in it.
    let mut files: Vec<(ReviewFile, bool)> = Vec::new();
    for diff in turns
        .into_iter()
        .rev()
        .find(|t| !t.is_empty())
        .unwrap_or_default()
    {
        let abs = root.join(&diff.path);
        let path = abs
            .strip_prefix(root)
            .unwrap_or(&abs)
            .to_string_lossy()
            .replace('\\', "/");
        let at = read(&abs).and_then(|now| {
            let at = only_on_lines(&now, &diff.new_text)?;
            Some(now[..at].matches('\n').count() + 1)
        });
        let mut truncated = false;
        let lines: Vec<SharedString> =
            bounded_diff(diff.old_text.as_deref().unwrap_or(""), &diff.new_text)
                .into_iter()
                .filter_map(|line| match line {
                    DiffLine::Text(text) => Some(text.into()),
                    DiffLine::Truncated => {
                        truncated = true;
                        None
                    }
                })
                .collect();
        let rows = diff_rows(&lines, at.unwrap_or(1));
        let count = |sign| {
            rows.iter()
                .filter(|r| matches!(r, DiffRow::Line { sign: s, .. } if *s == sign))
                .count()
        };
        let (added, removed) = (count('+'), count('-'));
        let ix = files
            .iter()
            .position(|(f, _)| f.path == path)
            .unwrap_or_else(|| {
                let body = Body::Rows {
                    rows: Vec::new(),
                    truncated: false,
                };
                let file = ReviewFile {
                    path,
                    old_path: None,
                    added: 0,
                    removed: 0,
                    body,
                };
                files.push((file, true));
                files.len() - 1
            });
        let (file, numbered) = &mut files[ix];
        *numbered &= at.is_some();
        file.added += added;
        file.removed += removed;
        let Body::Rows {
            rows: all,
            truncated: cut,
        } = &mut file.body
        else {
            unreachable!("built as rows");
        };
        if !all.is_empty() {
            all.push(DiffRow::Gap);
        }
        all.extend(rows);
        *cut |= truncated;
    }
    let files = (files.into_iter())
        .map(|(mut file, numbered)| {
            if let (false, Body::Rows { rows, .. }) = (numbered, &mut file.body) {
                file.body = Body::Unnumbered(std::mem::take(rows));
            }
            file
        })
        .collect();
    Listing { files, more: 0 }
}

/// The path of one side of `---`/`+++` (`None` for `/dev/null`), without its `a/` or `b/`.
fn side_path(text: &str, prefix: &str) -> Option<String> {
    // Git ends a name holding a space with a tab.
    let text = text.trim_end_matches('\t');
    if text == "/dev/null" {
        return None;
    }
    let path = unquote(text);
    Some(
        path.strip_prefix(prefix)
            .map_or(path.clone(), str::to_string),
    )
}

/// The new path from `a/<path> b/<path>` after `diff --git `, for files that have no `+++` line
/// (binary, empty, mode-only). A rename's own lines override it.
fn header_path(rest: &str) -> Option<String> {
    if rest.starts_with('"') {
        let end = quoted_end(rest)?;
        let second = rest[end..].trim_start();
        return side_path(second, "b/");
    }
    if rest.ends_with('"') {
        let at = rest.find(" \"b/")?;
        return side_path(&rest[at + 1..], "b/");
    }
    for (at, _) in rest.match_indices(' ') {
        let (a, b) = (&rest[..at], &rest[at + 1..]);
        if let (Some(a), Some(b)) = (a.strip_prefix("a/"), b.strip_prefix("b/"))
            && a == b
        {
            return Some(b.to_string());
        }
    }
    side_path(rest.rsplit_once(' ')?.1, "b/")
}

/// The byte after the closing quote of the quoted name at the start of `text`.
fn quoted_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// A C-quoted name (`"caf\303\251"`) as the text it names; a name without quotes is itself.
fn unquote(text: &str) -> String {
    let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else {
        return text.to_string();
    };
    let mut out = Vec::with_capacity(inner.len());
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 == bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        let escaped = match bytes[i] {
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            b'0'..=b'7' => {
                let digits = bytes[i..]
                    .iter()
                    .take(3)
                    .take_while(|d| (b'0'..=b'7').contains(d));
                let digits = digits.count();
                let value = bytes[i..i + digits]
                    .iter()
                    .fold(0u32, |n, d| n * 8 + u32::from(d - b'0'));
                i += digits - 1;
                value as u8
            }
            other => other,
        };
        out.push(escaped);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The one message that sends every comment: per comment `File:`, `Line:` or `Lines:` and the
/// quoted text, a blank line between, sorted by path then first line.
pub(crate) fn message(comments: &[ReviewComment]) -> String {
    let mut sorted: Vec<&ReviewComment> = comments.iter().collect();
    sorted.sort_by(|a, b| (&a.path, a.start).cmp(&(&b.path, b.start)));
    sorted
        .iter()
        .map(|c| {
            let lines = if c.start == c.end {
                format!("Line: {}", c.start)
            } else {
                format!("Lines: {}-{}", c.start, c.end)
            };
            let text = c
                .text
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\r', "\\r")
                .replace('\n', "\\n");
            format!("File: {}\n{lines}\nUser comment: \"{text}\"", c.path)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The activity viewer's words while Review lists `n` files.
pub(crate) fn status(n: usize) -> String {
    format!("Reviewing {}", plural(n, "changed file", "changed files"))
}

/// The footer's count words.
pub(crate) fn footer(n: usize) -> String {
    format!("{}, sent as one message", plural(n, "comment", "comments"))
}

pub(crate) fn send_label(n: usize, agent: &str) -> String {
    format!("Send {} to {agent}", plural(n, "Comment", "Comments"))
}

pub(crate) fn discard_question(n: usize) -> String {
    format!("Discard {}?", plural(n, "comment", "comments"))
}

pub(crate) fn tab_label(tab: Tab, default: &str) -> String {
    match tab {
        Tab::ThisTurn => "This Turn".into(),
        Tab::Uncommitted => "Uncommitted".into(),
        Tab::Against => format!("Against {default}"),
    }
}

/// What a tab with no files says.
pub(crate) fn empty(tab: Tab, default: &str) -> String {
    match tab {
        Tab::ThisTurn => "No turn has changed files yet.".into(),
        Tab::Uncommitted => "No uncommitted changes.".into(),
        Tab::Against => format!("No changes against {default}."),
    }
}

/// Why a tab cannot be chosen; `base` is `None` outside Git.
pub(crate) fn disabled(tab: Tab, base: Option<&ReviewBase>) -> Option<String> {
    match (tab, base) {
        (Tab::ThisTurn, _) => None,
        (_, None) => Some("Not a Git repository".into()),
        (Tab::Uncommitted, Some(_)) => None,
        (Tab::Against, Some(b)) if !b.has_head => Some("No commits yet".into()),
        (Tab::Against, Some(b)) => b
            .merge_base
            .is_none()
            .then(|| format!("No common commit with {}", b.default)),
    }
}

/// A file's header: `old → new` for a rename.
pub(crate) fn title(file: &ReviewFile) -> String {
    match &file.old_path {
        Some(old) => format!("{old} \u{2192} {}", file.path),
        None => file.path.clone(),
    }
}

/// A comment card's range.
pub(crate) fn range_words(start: u32, end: u32) -> String {
    if start == end {
        format!("Line {start}")
    } else {
        format!("Lines {start} to {end}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use wai_agent::FileDiff;

    use super::*;
    use crate::chat::model::ToolItem;

    fn said(path: &str, start: u32, end: u32, text: &str) -> ReviewComment {
        ReviewComment {
            path: path.into(),
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn rev_message_lists_file_lines_and_text() {
        let one = message(&[said("src/a.rs", 16, 16, "rename this")]);
        assert_eq!(
            one,
            "File: src/a.rs\nLine: 16\nUser comment: \"rename this\""
        );
        let two = message(&[
            said("src/a.rs", 16, 16, "one"),
            said("src/a.rs", 58, 60, "two"),
        ]);
        assert_eq!(
            two,
            "File: src/a.rs\nLine: 16\nUser comment: \"one\"\n\nFile: src/a.rs\nLines: 58-60\nUser comment: \"two\""
        );
    }

    #[test]
    fn rev_message_sorts_by_path_then_line() {
        let text = message(&[
            said("b.rs", 1, 1, "d"),
            said("a.rs", 30, 31, "c"),
            said("a.rs", 2, 9, "b"),
            said("a.rs", 1, 1, "a"),
        ]);
        let order: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("User comment: \""))
            .collect();
        assert_eq!(order, ["a\"", "b\"", "c\"", "d\""]);
    }

    #[test]
    fn rev_message_escapes_text() {
        let text = message(&[said("a.rs", 1, 1, "a\\b \"q\"\r\nnext")]);
        assert_eq!(
            text,
            "File: a.rs\nLine: 1\nUser comment: \"a\\\\b \\\"q\\\"\\r\\nnext\""
        );
        assert_eq!(text.lines().count(), 3);
    }

    fn base(has_head: bool, merge_base: Option<&str>) -> ReviewBase {
        ReviewBase {
            root: PathBuf::from("/r"),
            has_head,
            default: "main".into(),
            merge_base: merge_base.map(str::to_string),
        }
    }

    #[test]
    fn rev_status_words_count_files() {
        assert_eq!(status(3), "Reviewing 3 changed files");
        assert_eq!(status(1), "Reviewing 1 changed file");
    }

    #[test]
    fn rev_footer_and_send_words_count_comments() {
        assert_eq!(footer(2), "2 comments, sent as one message");
        assert_eq!(footer(1), "1 comment, sent as one message");
        assert_eq!(send_label(2, "Claude"), "Send 2 Comments to Claude");
        assert_eq!(send_label(1, "Claude"), "Send 1 Comment to Claude");
    }

    #[test]
    fn rev_discard_question_counts_comments() {
        assert_eq!(discard_question(4), "Discard 4 comments?");
        assert_eq!(discard_question(1), "Discard 1 comment?");
    }

    #[test]
    fn rev_tab_labels_name_the_default_branch() {
        assert_eq!(tab_label(Tab::ThisTurn, "develop"), "This Turn");
        assert_eq!(tab_label(Tab::Uncommitted, "develop"), "Uncommitted");
        assert_eq!(tab_label(Tab::Against, "develop"), "Against develop");
    }

    #[test]
    fn rev_empty_words_per_tab() {
        assert_eq!(
            empty(Tab::ThisTurn, "main"),
            "No turn has changed files yet."
        );
        assert_eq!(empty(Tab::Uncommitted, "main"), "No uncommitted changes.");
        assert_eq!(empty(Tab::Against, "main"), "No changes against main.");
    }

    #[test]
    fn rev_disabled_tabs_say_why() {
        let outside = Some("Not a Git repository".to_string());
        assert_eq!(disabled(Tab::ThisTurn, None), None);
        assert_eq!(disabled(Tab::Uncommitted, None), outside);
        assert_eq!(disabled(Tab::Against, None), outside);
        let fresh = base(false, None);
        assert_eq!(disabled(Tab::ThisTurn, Some(&fresh)), None);
        assert_eq!(disabled(Tab::Uncommitted, Some(&fresh)), None);
        assert_eq!(
            disabled(Tab::Against, Some(&fresh)),
            Some("No commits yet".to_string())
        );
        let unrelated = base(true, None);
        assert_eq!(disabled(Tab::Uncommitted, Some(&unrelated)), None);
        assert_eq!(
            disabled(Tab::Against, Some(&unrelated)),
            Some("No common commit with main".to_string())
        );
        assert_eq!(disabled(Tab::Against, Some(&base(true, Some("abc")))), None);
    }

    #[test]
    fn rev_rename_title_reads_old_arrow_new() {
        let file = |old: Option<&str>| ReviewFile {
            path: "src/new.rs".into(),
            old_path: old.map(str::to_string),
            added: 0,
            removed: 0,
            body: Body::Binary,
        };
        assert_eq!(
            title(&file(Some("src/old.rs"))),
            "src/old.rs \u{2192} src/new.rs"
        );
        assert_eq!(title(&file(None)), "src/new.rs");
    }

    #[test]
    fn rev_card_range_words() {
        assert_eq!(range_words(16, 16), "Line 16");
        assert_eq!(range_words(58, 60), "Lines 58 to 60");
    }

    fn input(text: &str) -> impl Iterator<Item = String> + '_ {
        text.lines().map(str::to_string)
    }

    /// `(sign, number, text)` of each line row; gaps are `None`.
    fn rows(file: &ReviewFile) -> Vec<Option<(char, usize, String)>> {
        let Body::Rows { rows, .. } = &file.body else {
            panic!("not rows");
        };
        rows.iter()
            .map(|row| match row {
                DiffRow::Gap => None,
                DiffRow::Line { number, sign, text } => Some((*sign, *number, text.to_string())),
            })
            .collect()
    }

    fn line(sign: char, number: usize, text: &str) -> Option<(char, usize, String)> {
        Some((sign, number, text.to_string()))
    }

    const EDIT: &str = "\
diff --git a/src/a.rs b/src/a.rs
index 111..222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -10,4 +10,5 @@ fn x() {
 keep
-old one
-old two
+new one
+new two
+new three
 tail
@@ -40,2 +41,2 @@ fn y() {
 ctx
-gone
+here
";

    #[test]
    fn rev_parse_numbers_new_and_old_lines() {
        let listing = parse(input(EDIT));
        assert_eq!(listing.files.len(), 1);
        assert_eq!(
            rows(&listing.files[0]),
            [
                line(' ', 10, "keep"),
                line('-', 11, "old one"),
                line('-', 12, "old two"),
                line('+', 11, "new one"),
                line('+', 12, "new two"),
                line('+', 13, "new three"),
                line(' ', 14, "tail"),
                None,
                line(' ', 41, "ctx"),
                line('-', 41, "gone"),
                line('+', 42, "here"),
            ]
        );
    }

    #[test]
    fn rev_parse_counts_added_and_removed() {
        let file = &parse(input(EDIT)).files[0];
        assert_eq!((file.added, file.removed), (4, 3));
        assert_eq!(file.path, "src/a.rs");
        assert_eq!(file.old_path, None);
    }

    #[test]
    fn rev_parse_reads_renames() {
        let text = "\
diff --git a/old name.rs b/new name.rs
similarity index 90%
rename from old name.rs
rename to new name.rs
index 111..222 100644
--- a/old name.rs\t
+++ b/new name.rs\t
@@ -1 +1 @@
-a
+b
diff --git a/same.rs b/moved.rs
similarity index 100%
rename from same.rs
rename to moved.rs
";
        let listing = parse(input(text));
        let (first, second) = (&listing.files[0], &listing.files[1]);
        assert_eq!(first.path, "new name.rs");
        assert_eq!(first.old_path.as_deref(), Some("old name.rs"));
        assert_eq!((first.added, first.removed), (1, 1));
        // A pure rename has no hunk: no rows, still listed.
        assert_eq!(second.path, "moved.rs");
        assert_eq!(second.old_path.as_deref(), Some("same.rs"));
        assert_eq!(rows(second), []);
    }

    #[test]
    fn rev_parse_unquotes_paths() {
        let text = "\
diff --git a/dir/with space.txt b/dir/with space.txt
--- a/dir/with space.txt\t
+++ b/dir/with space.txt\t
@@ -1 +1 @@
-a
+b
diff --git \"a/say \\\"hi\\\".txt\" \"b/say \\\"hi\\\".txt\"
--- \"a/say \\\"hi\\\".txt\"
+++ \"b/say \\\"hi\\\".txt\"
@@ -1 +1 @@
-a
+b
diff --git \"a/caf\\303\\251.txt\" \"b/caf\\303\\251.txt\"
--- \"a/caf\\303\\251.txt\"
+++ \"b/caf\\303\\251.txt\"
@@ -1 +1 @@
-a
+b
diff --git \"a/tab\\there.bin\" \"b/tab\\there.bin\"
Binary files \"a/tab\\there.bin\" and \"b/tab\\there.bin\" differ
diff --git a/plain é.bin b/plain é.bin
Binary files a/plain é.bin and b/plain é.bin differ
";
        let paths: Vec<_> = parse(input(text))
            .files
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(
            paths,
            [
                "dir/with space.txt",
                "say \"hi\".txt",
                "café.txt",
                "tab\there.bin",
                "plain é.bin"
            ]
        );
    }

    #[test]
    fn rev_parse_marks_binary_files() {
        let text = "\
diff --git a/logo.png b/logo.png
index 111..222 100644
Binary files a/logo.png and b/logo.png differ
diff --git a/b.rs b/b.rs
--- a/b.rs
+++ b/b.rs
@@ -1 +1 @@
-a
+b
";
        let listing = parse(input(text));
        assert_eq!(listing.files[0].path, "logo.png");
        assert!(matches!(listing.files[0].body, Body::Binary));
        assert_eq!((listing.files[0].added, listing.files[0].removed), (0, 0));
        assert_eq!(listing.files[1].path, "b.rs");
        assert!(matches!(listing.files[1].body, Body::Rows { .. }));
    }

    #[test]
    fn rev_parse_deleted_file_is_all_removed() {
        let text = "\
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index 111..000
--- a/gone.txt
+++ /dev/null
@@ -1,3 +0,0 @@
-one
-two
-three
";
        let file = &parse(input(text)).files[0];
        assert_eq!(file.path, "gone.txt");
        assert_eq!((file.added, file.removed), (0, 3));
        assert_eq!(
            rows(file),
            [
                line('-', 1, "one"),
                line('-', 2, "two"),
                line('-', 3, "three")
            ]
        );
    }

    #[test]
    fn rev_parse_cuts_a_file_at_2000_lines() {
        let file_of = |n: usize| {
            let mut text = format!(
                "diff --git a/big.txt b/big.txt\n--- a/big.txt\n+++ b/big.txt\n@@ -0,0 +1,{n} @@\n"
            );
            for i in 1..=n {
                text.push_str(&format!("+line {i}\n"));
            }
            parse(input(&text)).files.remove(0)
        };
        let file = file_of(2500);
        let Body::Rows { rows, truncated } = &file.body else {
            panic!("not rows");
        };
        assert!(truncated);
        assert_eq!(rows.len(), 2000);
        // The counts are the file's, not the shown rows'.
        assert_eq!(file.added, 2500);
        let file = file_of(2000);
        let Body::Rows { rows, truncated } = &file.body else {
            panic!("not rows");
        };
        assert!(!truncated, "2,000 lines fit");
        assert_eq!(rows.len(), 2000);
    }

    #[test]
    fn rev_parse_keeps_300_files_and_counts_the_rest() {
        let mut text = String::new();
        for n in 0..305 {
            text.push_str(&format!(
                "diff --git a/f{n}.txt b/f{n}.txt\n--- a/f{n}.txt\n+++ b/f{n}.txt\n@@ -1 +1 @@\n-a\n+b\n"
            ));
        }
        let listing = parse(input(&text));
        assert_eq!(listing.files.len(), 300);
        assert_eq!(listing.more, 5);
        assert_eq!(listing.files[299].path, "f299.txt");
    }

    #[test]
    fn rev_added_file_is_all_added() {
        let file = added_file("new.txt", b"one\ntwo\r\nthree", 15);
        assert_eq!(file.path, "new.txt");
        assert_eq!((file.added, file.removed), (3, 0));
        assert_eq!(
            rows(&file),
            [
                line('+', 1, "one"),
                line('+', 2, "two"),
                line('+', 3, "three")
            ]
        );
        let empty = added_file("empty.txt", b"", 0);
        assert_eq!((empty.added, rows(&empty).len()), (0, 0));
    }

    #[test]
    fn rev_added_file_over_10_mb_is_binary() {
        // Its bytes are not read: none are given.
        let file = added_file("big.dat", b"", 10 * 1024 * 1024 + 1);
        assert!(matches!(file.body, Body::Binary));
        let at_the_limit = added_file("ok.dat", b"x\n", 10 * 1024 * 1024);
        assert!(matches!(at_the_limit.body, Body::Rows { .. }));
    }

    #[test]
    fn rev_added_file_with_a_nul_is_binary() {
        let file = added_file("a.bin", b"text\0more\n", 10);
        assert!(matches!(file.body, Body::Binary));
        // A NUL past the first 8,000 bytes does not count, as in Git.
        let mut late = vec![b'a'; 8000];
        late.extend_from_slice(b"\0\n");
        assert!(matches!(
            added_file("l.txt", &late, 8002).body,
            Body::Rows { .. }
        ));
    }

    #[test]
    fn rev_added_file_cuts_at_2000_lines() {
        let text: String = (1..=2500).map(|n| format!("l{n}\n")).collect();
        let file = added_file("long.txt", text.as_bytes(), text.len() as u64);
        let Body::Rows { rows, truncated } = &file.body else {
            panic!("not rows");
        };
        assert!(truncated);
        assert_eq!(rows.len(), 2000);
        assert_eq!(file.added, 2500);
        let text: String = (1..=2000).map(|n| format!("l{n}\n")).collect();
        let Body::Rows { truncated, .. } = added_file("x", text.as_bytes(), 1).body else {
            panic!("not rows");
        };
        assert!(!truncated);
    }

    fn user() -> ChatItem {
        ChatItem::User { text: "go".into() }
    }

    fn edit(status: ToolStatus, path: &str, old: Option<&str>, new: &str) -> ChatItem {
        ChatItem::Tool(ToolItem {
            id: "t".into(),
            title: String::new(),
            kind: "edit".into(),
            status,
            text: String::new(),
            diffs: vec![FileDiff {
                path: PathBuf::from(path),
                old_text: old.map(str::to_string),
                new_text: new.into(),
            }],
            locations: vec![],
            first_sight: vec![],
            expanded: false,
            subagent: None,
        })
    }

    fn done(path: &str, old: Option<&str>, new: &str) -> ChatItem {
        edit(ToolStatus::Completed, path, old, new)
    }

    fn paths(listing: &Listing) -> Vec<&str> {
        listing.files.iter().map(|f| f.path.as_str()).collect()
    }

    fn file_text(n: usize) -> String {
        (1..=n).map(|i| format!("l{i}\n")).collect()
    }

    #[test]
    fn rev_this_turn_shows_the_newest_editing_turn() {
        let root = Path::new("/p");
        let items = [
            user(),
            done("/p/old.rs", Some("a\n"), "b\n"),
            user(),
            done("/p/new.rs", Some("a\n"), "b\n"),
            user(),
            // The latest turn edits nothing: the one before it stays shown.
        ];
        let listing = this_turn(&items, root, |_| None);
        assert_eq!(paths(&listing), ["new.rs"]);
        assert_eq!((listing.files[0].added, listing.files[0].removed), (1, 1));
        assert_eq!(this_turn(&[user()], root, |_| None).files.len(), 0);
    }

    #[test]
    fn rev_this_turn_includes_the_running_turn() {
        let items = [
            user(),
            done("/p/before.rs", Some("a\n"), "b\n"),
            user(),
            // No `Edits` item yet: the turn is running.
            done("src/now.rs", None, "x\ny\n"),
            edit(ToolStatus::InProgress, "/p/later.rs", None, "z\n"),
        ];
        let listing = this_turn(&items, Path::new("/p"), |_| None);
        // A relative path names a file under the root; a call not completed is not shown yet.
        assert_eq!(paths(&listing), ["src/now.rs"]);
        assert_eq!((listing.files[0].added, listing.files[0].removed), (2, 0));
    }

    #[test]
    fn rev_this_turn_numbers_from_the_current_file() {
        let now = file_text(60).replace("l58\n", "new58\n");
        let items = [user(), done("/p/f.rs", Some("l58\n"), "new58\n")];
        let listing = this_turn(&items, Path::new("/p"), |path| {
            assert_eq!(path, Path::new("/p/f.rs"));
            Some(now.clone())
        });
        assert_eq!(
            rows(&listing.files[0]),
            [line('-', 58, "l58"), line('+', 58, "new58")]
        );
    }

    #[test]
    fn rev_this_turn_unnumbered_when_the_text_moved() {
        let items = [user(), done("/p/f.rs", Some("a\n"), "same\n")];
        for now in [
            Some("other\n".to_string()),
            Some("same\nsame\n".to_string()),
            None,
        ] {
            let listing = this_turn(&items, Path::new("/p"), |_| now.clone());
            assert!(
                matches!(listing.files[0].body, Body::Unnumbered(_)),
                "found as {now:?}"
            );
            assert_eq!((listing.files[0].added, listing.files[0].removed), (1, 1));
        }
        let once = this_turn(&items, Path::new("/p"), |_| Some("x\nsame\n".into()));
        assert!(matches!(once.files[0].body, Body::Rows { .. }));
    }

    fn comment(path: &str, start: u32, end: u32) -> ReviewComment {
        ReviewComment {
            path: path.into(),
            start,
            end,
            text: "t".into(),
        }
    }

    /// A file of `rows` (`(sign, number)`), as `diff_rows` would number them.
    fn file(path: &str, rows: &[(char, usize)], body: fn(Vec<DiffRow>) -> Body) -> ReviewFile {
        let rows = rows
            .iter()
            .map(|&(sign, number)| DiffRow::Line {
                number,
                sign,
                text: "x".into(),
            })
            .collect();
        ReviewFile {
            path: path.into(),
            old_path: None,
            added: 0,
            removed: 0,
            body: body(rows),
        }
    }

    fn plain(rows: Vec<DiffRow>) -> Body {
        Body::Rows {
            rows,
            truncated: false,
        }
    }

    fn listing(files: Vec<ReviewFile>, more: usize) -> Listing {
        Listing { files, more }
    }

    /// The layout as short words: `H0` header of file 0, `R0.2` row 2 of file 0, `C1` card of
    /// comment 1, `BOX`, `N:` a notice, `S` the section title, `P:` a missing path.
    fn words(items: Vec<Item>) -> Vec<String> {
        items
            .into_iter()
            .map(|item| match item {
                Item::Header(f) => format!("H{f}"),
                Item::Row { file, row } => format!("R{file}.{row}"),
                Item::Card(c) => format!("C{c}"),
                Item::Box => "BOX".into(),
                Item::Notice(text) => format!("N:{text}"),
                Item::NotInDiff => "S".into(),
                Item::MissingPath(path) => format!("P:{path}"),
            })
            .collect()
    }

    const ROWS: [(char, usize); 5] = [(' ', 1), ('-', 2), ('+', 2), ('+', 3), (' ', 4)];

    #[test]
    fn rev_layout_puts_a_card_under_the_last_line_of_its_range() {
        let l = listing(vec![file("a.rs", &ROWS, plain)], 0);
        // Lines 2 to 3: under line 3. Line 2 alone: under the added row, not the removed one.
        let comments = [
            comment("a.rs", 2, 3),
            comment("a.rs", 2, 2),
            comment("a.rs", 4, 4),
        ];
        assert_eq!(
            words(layout(&l, &comments, None)),
            [
                "H0", "R0.0", "R0.1", "R0.2", "C1", "R0.3", "C0", "R0.4", "C2"
            ]
        );
        // The open box sits under its line too.
        let open = OpenBox {
            path: "a.rs".into(),
            end: 1,
        };
        assert_eq!(
            words(layout(&l, &[], Some(&open))),
            ["H0", "R0.0", "BOX", "R0.1", "R0.2", "R0.3", "R0.4"]
        );
    }

    #[test]
    fn rev_layout_puts_a_missing_line_after_the_file() {
        let l = listing(
            vec![file("a.rs", &ROWS, plain), file("b.rs", &[(' ', 1)], plain)],
            0,
        );
        // Line 99 is not in a.rs's rows, so the card closes a.rs, before b.rs starts.
        assert_eq!(
            words(layout(&l, &[comment("a.rs", 99, 99)], None)),
            [
                "H0", "R0.0", "R0.1", "R0.2", "R0.3", "R0.4", "C0", "H1", "R1.0"
            ]
        );
    }

    #[test]
    fn rev_layout_lists_missing_files_under_not_in_this_diff() {
        let l = listing(vec![file("a.rs", &[(' ', 1)], plain)], 0);
        let comments = [
            comment("z.rs", 1, 1),
            comment("m.rs", 5, 6),
            comment("z.rs", 9, 9),
        ];
        assert_eq!(
            words(layout(&l, &comments, None)),
            ["H0", "R0.0", "S", "P:m.rs", "C1", "P:z.rs", "C0", "C2"]
        );
        assert_eq!(NOT_IN_DIFF, "Not in this diff");
        // With nothing to show there is no section.
        assert_eq!(words(layout(&l, &[], None)), ["H0", "R0.0"]);
    }

    #[test]
    fn rev_layout_adds_open_file_to_see_all() {
        let cut = |rows| Body::Rows {
            rows,
            truncated: true,
        };
        let l = listing(
            vec![
                file("a.rs", &[(' ', 1)], cut),
                file("b.rs", &[(' ', 1)], plain),
            ],
            0,
        );
        assert_eq!(
            words(layout(&l, &[], None)),
            ["H0", "R0.0", "N:Open file to see all", "H1", "R1.0"]
        );
        // The unnumbered rows of This Turn say the file changed, and take no card by number.
        let l = listing(vec![file("a.rs", &[('+', 1)], Body::Unnumbered)], 0);
        assert_eq!(
            words(layout(&l, &[comment("a.rs", 1, 1)], None)),
            ["H0", "R0.0", format!("N:{CHANGED}").as_str(), "C0"]
        );
    }

    #[test]
    fn rev_layout_says_binary_file_changed() {
        let binary = ReviewFile {
            path: "logo.png".into(),
            old_path: None,
            added: 0,
            removed: 0,
            body: Body::Binary,
        };
        assert_eq!(
            words(layout(&listing(vec![binary], 0), &[], None)),
            ["H0", "N:Binary file changed"]
        );
    }

    #[test]
    fn rev_layout_says_more_files_not_shown() {
        let l = listing(vec![file("a.rs", &[(' ', 1)], plain)], 17);
        assert_eq!(
            words(layout(&l, &[], None)),
            ["H0", "R0.0", "N:17 more files not shown"]
        );
        let l = listing(vec![file("a.rs", &[(' ', 1)], plain)], 1);
        assert_eq!(
            words(layout(&l, &[], None)),
            ["H0", "R0.0", "N:1 more file not shown"]
        );
        assert_eq!(
            words(layout(&listing(vec![], 0), &[], None)),
            Vec::<String>::new()
        );
    }
}
