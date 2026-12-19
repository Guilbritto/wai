//! What Review shows that needs no window: Git's diff parsed into files and numbered rows.

// Used by the pane in later tasks; until then only the tests reach it.
#![cfg_attr(not(test), allow(dead_code))]

use gpui_kit::SharedString;

use crate::chat::edits::{DiffRow, diff_rows};

/// Rows kept per file; the rest is "Open file to see all".
const MAX_ROWS: usize = 2000;
/// Files kept per listing; the rest are only counted.
const MAX_FILES: usize = 300;

// Unused until the pane (T5, T9) builds them.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    ThisTurn,
    Uncommitted,
    Against,
}

pub(crate) struct ReviewFile {
    /// Relative to the repository's top level.
    pub path: String,
    /// Where a renamed file came from.
    pub old_path: Option<String>,
    pub added: usize,
    pub removed: usize,
    pub body: Body,
}

pub(crate) enum Body {
    Rows {
        rows: Vec<DiffRow>,
        truncated: bool,
    },
    /// This Turn's edit whose place in the file is unknown: its rows carry no line numbers.
    #[allow(dead_code)]
    Unnumbered(Vec<DiffRow>),
    Binary,
}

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

/// Bigger than this, Git itself calls a file binary (`core.bigFileThreshold=10m`).
const BIG_FILE: u64 = 10 * 1024 * 1024;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
