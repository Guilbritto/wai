//! Source Control's decisions as data: no Git, no window.

/// A repository's state as `git status` and `git diff --numstat` show it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Status {
    /// `None` when `HEAD` is detached.
    pub branch: Option<String>,
    /// The commit `HEAD` is at; empty before the first commit.
    pub head: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<File>,
    /// `HEAD` is unpushed, has a parent and is not a merge.
    pub undoable: bool,
    /// The repository has a remote named `origin`.
    pub has_origin: bool,
}

/// A path with its changes. A file with both kinds is in both groups.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct File {
    /// Relative to the repository's top level.
    pub path: String,
    /// The letter of its staged change: M, A, D or R.
    pub staged: Option<char>,
    /// The letter of its unstaged change: M, A, D, R, or U when untracked.
    pub unstaged: Option<char>,
    pub conflicted: bool,
    /// Added and removed lines of the staged change.
    pub staged_lines: (usize, usize),
    /// Added and removed lines of the unstaged change; an untracked file is all added.
    pub unstaged_lines: (usize, usize),
}

/// The letter Git's `X` or `Y` column stands for; `.` is no change.
fn letter(c: &str) -> Option<char> {
    match c {
        "M" | "T" => Some('M'),
        "A" | "C" => Some('A'),
        "D" => Some('D'),
        "R" => Some('R'),
        _ => None,
    }
}

/// `added\tremoved\tpath` records of `git diff --numstat -z`, by path; binary files count 0.
fn numstat(text: &str) -> std::collections::HashMap<String, (usize, usize)> {
    let mut map = std::collections::HashMap::new();
    let mut parts = text.split('\0').filter(|p| !p.is_empty());
    while let Some(record) = parts.next() {
        let mut cols = record.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        // A rename has an empty path here, then the old and the new name as their own records.
        let path = if path.is_empty() {
            parts.next();
            parts.next().unwrap_or_default()
        } else {
            path
        };
        let n = |s: &str| s.parse().unwrap_or(0);
        map.insert(path.to_string(), (n(added), n(removed)));
    }
    map
}

/// Reads `git status --porcelain=v2 --branch -z`, both `git diff --numstat -z` outputs and the
/// line counts of the untracked files.
pub(crate) fn parse_status(
    porcelain: &str,
    unstaged_numstat: &str,
    staged_numstat: &str,
    untracked_lines: &[(String, usize)],
) -> Status {
    let (unstaged_counts, staged_counts) = (numstat(unstaged_numstat), numstat(staged_numstat));
    let mut status = Status::default();
    let mut records = porcelain.split('\0').filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" if value != "(initial)" => status.head = value.to_string(),
                "branch.head" if value != "(detached)" => status.branch = Some(value.to_string()),
                "branch.upstream" => status.upstream = Some(value.to_string()),
                "branch.ab" => {
                    let n = |s: &str| s.trim_start_matches(['+', '-']).parse().unwrap_or(0);
                    let (ahead, behind) = value.split_once(' ').unwrap_or_default();
                    (status.ahead, status.behind) = (n(ahead), n(behind));
                }
                _ => {}
            }
            continue;
        }
        let kind = record.split(' ').next().unwrap_or_default();
        let fields = match kind {
            "1" => 8,
            // A rename or copy is followed by the name it came from.
            "2" => {
                records.next();
                9
            }
            "u" => 10,
            "?" => {
                let path = &record[2..];
                let lines = untracked_lines.iter().find(|(p, _)| p == path);
                status.files.push(File {
                    path: path.to_string(),
                    unstaged: Some('U'),
                    unstaged_lines: (lines.map_or(0, |(_, n)| *n), 0),
                    ..File::default()
                });
                continue;
            }
            _ => continue,
        };
        // The path is everything after the fixed fields, so it may hold spaces.
        let mut it = record.splitn(fields + 1, ' ');
        let xy = it.nth(1).unwrap_or("..");
        let path = it.last().unwrap_or_default().to_string();
        let (x, y) = xy.split_at(1);
        let conflicted = kind == "u";
        status.files.push(File {
            staged: letter(x).filter(|_| !conflicted),
            unstaged: letter(y).filter(|_| !conflicted),
            conflicted,
            staged_lines: staged_counts.get(&path).copied().unwrap_or_default(),
            unstaged_lines: unstaged_counts.get(&path).copied().unwrap_or_default(),
            path,
        });
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    const OID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn z(records: &[&str]) -> String {
        records.iter().map(|r| format!("{r}\0")).collect()
    }

    fn one(xy: &str, path: &str) -> String {
        format!("1 {xy} N... 100644 100644 100644 {OID} {OID} {path}")
    }

    fn parse(records: &[&str]) -> Status {
        parse_status(&z(records), "", "", &[])
    }

    #[test]
    fn cpr_parse_reads_branch_upstream_ahead_and_behind() {
        let s = parse(&[
            &format!("# branch.oid {OID}"),
            "# branch.head feat/x",
            "# branch.upstream origin/feat/x",
            "# branch.ab +3 -2",
        ]);
        assert_eq!(s.branch.as_deref(), Some("feat/x"));
        assert_eq!(s.head, OID);
        assert_eq!(s.upstream.as_deref(), Some("origin/feat/x"));
        assert_eq!((s.ahead, s.behind), (3, 2));
        let none = parse(&["# branch.oid (initial)", "# branch.head main"]);
        assert_eq!((none.upstream, none.ahead, none.behind), (None, 0, 0));
        assert_eq!(none.head, "");
    }

    #[test]
    fn cpr_parse_reads_a_detached_head() {
        let s = parse(&[&format!("# branch.oid {OID}"), "# branch.head (detached)"]);
        assert_eq!(s.branch, None);
        assert_eq!(s.head, OID);
    }

    #[test]
    fn cpr_parse_reads_each_status_letter() {
        let rename = format!("2 R. N... 100644 100644 100644 {OID} {OID} R100 new.txt");
        let conflict = format!("u UU N... 100644 100644 100644 100644 {OID} {OID} {OID} both.txt");
        let s = parse(&[
            &one("M.", "staged-m"),
            &one("A.", "staged-a"),
            &one("D.", "staged-d"),
            &rename,
            "old.txt",
            &one(".M", "work-m"),
            &one(".D", "work-d"),
            &conflict,
            "? loose.txt",
        ]);
        let get = |p: &str| s.files.iter().find(|f| f.path == p).unwrap().clone();
        assert_eq!(get("staged-m").staged, Some('M'));
        assert_eq!(get("staged-a").staged, Some('A'));
        assert_eq!(get("staged-d").staged, Some('D'));
        assert_eq!(get("new.txt").staged, Some('R'));
        assert_eq!(get("work-m").unstaged, Some('M'));
        assert_eq!(get("work-d").unstaged, Some('D'));
        assert_eq!(get("work-m").staged, None);
        let both = get("both.txt");
        assert!(both.conflicted && both.staged.is_none() && both.unstaged.is_none());
        assert_eq!(get("loose.txt").unstaged, Some('U'));
        assert_eq!(s.files.len(), 9 - 1, "the rename's old name is not a file");
        assert!(!s.files.iter().any(|f| f.path == "old.txt"));
    }

    #[test]
    fn cpr_parse_puts_a_file_with_both_changes_in_both_groups() {
        let s = parse(&[&one("MM", "a.rs")]);
        assert_eq!(s.files.len(), 1);
        assert_eq!(
            (s.files[0].staged, s.files[0].unstaged),
            (Some('M'), Some('M'))
        );
    }

    #[test]
    fn cpr_parse_counts_lines_per_group() {
        let porcelain = z(&[&one("MM", "a.rs"), &one(".M", "b.rs"), "? c.txt"]);
        let unstaged = "4\t1\ta.rs\0-\t-\tb.rs\0";
        let staged = "10\t2\ta.rs\0";
        let s = parse_status(&porcelain, unstaged, staged, &[("c.txt".into(), 7)]);
        let get = |p: &str| s.files.iter().find(|f| f.path == p).unwrap();
        assert_eq!(get("a.rs").staged_lines, (10, 2));
        assert_eq!(get("a.rs").unstaged_lines, (4, 1));
        assert_eq!(get("b.rs").unstaged_lines, (0, 0), "binary counts nothing");
        assert_eq!(get("c.txt").unstaged_lines, (7, 0));
    }

    #[test]
    fn cpr_parse_keeps_paths_with_spaces_and_accents() {
        let porcelain = z(&[
            &one(".M", "my dir/caf\u{e9} au lait.txt"),
            "? n\u{e3}o existe.md",
        ]);
        let unstaged = "2\t0\tmy dir/caf\u{e9} au lait.txt\0";
        let s = parse_status(
            &porcelain,
            unstaged,
            "",
            &[("n\u{e3}o existe.md".into(), 3)],
        );
        assert_eq!(s.files[0].path, "my dir/caf\u{e9} au lait.txt");
        assert_eq!(s.files[0].unstaged_lines, (2, 0));
        assert_eq!(s.files[1].path, "n\u{e3}o existe.md");
        assert_eq!(s.files[1].unstaged_lines, (3, 0));
    }
}
