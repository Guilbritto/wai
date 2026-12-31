//! Source Control's decisions as data: no Git, no window.

use std::rc::Rc;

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

impl Status {
    /// Added and removed lines of every file since the last commit.
    pub fn lines(&self) -> (usize, usize) {
        let files = self.files.iter().map(|f| f.lines);
        files.fold((0, 0), |sum, (a, r)| (sum.0 + a, sum.1 + r))
    }

    /// A file is staged in part.
    pub fn half_staged(&self) -> bool {
        self.files.iter().any(File::half_staged)
    }

    /// Whether `other` has the same changes since the same commit: staging moves none.
    pub fn same_changes(&self, other: &Status) -> bool {
        self.head == other.head
            && self.files.len() == other.files.len()
            && (self.files.iter().zip(&other.files))
                .all(|(a, b)| (&a.path, a.lines) == (&b.path, b.lines))
    }

    /// Reads `git diff-index --numstat -z HEAD` for the files staged in part: their two changes may
    /// touch the same lines, so their sum is not the whole.
    pub fn count_half_staged(&mut self, whole_numstat: &str) {
        let whole = numstat(whole_numstat);
        for file in self.files.iter_mut().filter(|f| f.half_staged()) {
            file.lines = whole.get(&file.path).copied().unwrap_or_default();
        }
    }
}

/// A path with its changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct File {
    /// Relative to the repository's top level.
    pub path: String,
    /// The path a renamed file had.
    pub from: Option<String>,
    /// The letter of its staged change: M, A, D or R.
    pub staged: Option<char>,
    /// The letter of its unstaged change: M, A, D, R, or U when untracked.
    pub unstaged: Option<char>,
    pub conflicted: bool,
    /// Added and removed lines of the staged change.
    pub staged_lines: (usize, usize),
    /// Added and removed lines of the unstaged change; an untracked file is all added.
    pub unstaged_lines: (usize, usize),
    /// Added and removed lines since the last commit, both changes at once.
    pub lines: (usize, usize),
}

impl File {
    pub fn half_staged(&self) -> bool {
        self.staged.is_some() && self.unstaged.is_some()
    }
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
    let untracked_lines: std::collections::HashMap<&str, usize> =
        (untracked_lines.iter().map(|(p, n)| (p.as_str(), *n))).collect();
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
        let mut from = None;
        let fields = match kind {
            "1" => 8,
            // A rename or copy is followed by the name it came from.
            "2" => {
                from = records.next().map(str::to_string);
                9
            }
            "u" => 10,
            "?" => {
                let path = &record[2..];
                let lines = (untracked_lines.get(path).copied().unwrap_or_default(), 0);
                status.files.push(File {
                    path: path.to_string(),
                    unstaged: Some('U'),
                    unstaged_lines: lines,
                    lines,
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
        let staged_lines = staged_counts.get(&path).copied().unwrap_or_default();
        let unstaged_lines = unstaged_counts.get(&path).copied().unwrap_or_default();
        status.files.push(File {
            staged: letter(x).filter(|_| !conflicted),
            unstaged: letter(y).filter(|_| !conflicted),
            conflicted,
            staged_lines,
            unstaged_lines,
            lines: (
                staged_lines.0 + unstaged_lines.0,
                staged_lines.1 + unstaged_lines.1,
            ),
            path,
            from,
        });
    }
    status
}

/// One file row of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub path: String,
    /// The path a renamed file had.
    pub from: Option<String>,
    pub name: String,
    /// Relative to the repository's top level; empty at the top.
    pub folder: String,
    pub added: usize,
    pub removed: usize,
    /// None in a diff's list, which Source control does not sort.
    pub letter: Option<char>,
    /// What the counts are made of, for a file staged in part.
    pub parts: Option<String>,
}

impl Row {
    pub fn new(path: &str, from: Option<&String>, (added, removed): (usize, usize)) -> Self {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        Self {
            path: path.to_string(),
            from: from.cloned(),
            name: name.to_string(),
            folder: folder.to_string(),
            added,
            removed,
            letter: None,
            parts: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupKind {
    Conflicts,
    Staged,
    /// Staged, and changed again since.
    Partly,
    Changes,
    /// The files of a diff that Source control does not sort: no heading, nothing to stage.
    Diff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub kind: GroupKind,
    pub title: &'static str,
    /// Every file of the group, past the cap too.
    pub count: usize,
    /// At most `GROUP_CAP` rows.
    pub rows: Vec<Row>,
    /// Files past the cap, only counted.
    pub more: usize,
    /// What an empty group reads.
    pub empty: Option<&'static str>,
    /// Its heading has Unstage all.
    pub unstages: bool,
    /// Its heading has Discard all and Stage all.
    pub stages: bool,
}

impl Group {
    /// "<N> more files not shown", when the group passes the cap.
    pub fn more_label(&self) -> Option<String> {
        let files = if self.more == 1 { "file" } else { "files" };
        (self.more > 0).then(|| format!("{} more {files} not shown", self.more))
    }
}

pub(crate) const GROUP_CAP: usize = 300;

/// The listed groups, each file in one: Conflicts and Partly staged only when there are any. None
/// for a clean tree, which the line over the button tells. What a heading does it does to every
/// file it can, so the buttons are on one heading: Partly staged has those of an absent group.
pub(crate) fn groups(status: &Status) -> Vec<Group> {
    if status.files.is_empty() {
        return Vec::new();
    }
    type Pick = fn(&File) -> Option<(char, (usize, usize))>;
    let group = |kind, title, empty, pick: Pick| {
        let mut files = (status.files.iter()).filter_map(|f| Some((f, pick(f)?)));
        let rows: Vec<Row> = (files.by_ref().take(GROUP_CAP))
            .map(|(f, (letter, lines))| Row {
                letter: Some(letter),
                parts: (kind == GroupKind::Partly).then(|| {
                    let ((a, r), (b, s)) = (f.staged_lines, f.unstaged_lines);
                    format!("+{a} \u{2212}{r} staged, +{b} \u{2212}{s} not staged")
                }),
                ..Row::new(&f.path, f.from.as_ref(), lines)
            })
            .collect();
        let more = files.count();
        Group {
            kind,
            title,
            count: rows.len() + more,
            rows,
            more,
            empty,
            unstages: false,
            stages: false,
        }
    };
    let conflicts = group(GroupKind::Conflicts, "Conflicts", None, |f| {
        f.conflicted.then_some(('C', (0, 0)))
    });
    let mut staged = group(GroupKind::Staged, "Staged", Some("Nothing staged"), |f| {
        Some((f.staged.filter(|_| !f.half_staged())?, f.staged_lines))
    });
    let mut partly = group(GroupKind::Partly, "Partly staged", None, |f| {
        let gone = f.unstaged.filter(|l| *l == 'D');
        f.half_staged().then_some((gone.or(f.staged)?, f.lines))
    });
    let mut changes = group(GroupKind::Changes, "Changes", Some("No changes"), |f| {
        Some((f.unstaged.filter(|_| !f.half_staged())?, f.unstaged_lines))
    });
    (staged.unstages, partly.unstages) = (staged.count > 0, staged.count == 0);
    (changes.stages, partly.stages) = (changes.count > 0, changes.count == 0);
    let half = partly.count > 0;
    let shown = |g: &Group| g.count > 0 || (g.empty.is_some() && !half);
    let mut out = vec![conflicts, staged, partly, changes];
    out.retain(shown);
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchLine {
    pub label: String,
    pub ahead: usize,
    pub behind: usize,
}

pub(crate) fn branch_line(status: &Status) -> BranchLine {
    let label = match &status.branch {
        Some(branch) => branch.clone(),
        None => format!(
            "Detached at {}",
            status.head.chars().take(7).collect::<String>()
        ),
    };
    BranchLine {
        label,
        ahead: status.ahead,
        behind: status.behind,
    }
}

/// What the button and the menu need beyond the repository's status.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    pub status: Rc<Status>,
    /// The message box's text.
    pub message: String,
    /// The label of the Git action that is running.
    pub running: Option<String>,
    pub creating_pr: bool,
    pub gh_installed: bool,
    pub default_branch: String,
    pub pr: Option<wai_settings::PullRequest>,
}

impl Facts {
    fn has_message(&self) -> bool {
        !self.message.trim().is_empty()
    }

    fn staged(&self) -> bool {
        self.status.files.iter().any(|f| f.staged.is_some())
    }

    fn conflicted(&self) -> bool {
        self.status.files.iter().any(|f| f.conflicted)
    }

    /// Staged files and a message, with no conflict and nothing running: what every Commit item
    /// needs.
    fn can_commit(&self) -> bool {
        self.staged()
            && self.has_message()
            && !self.conflicted()
            && self.running.is_none()
            && !self.creating_pr
    }

    fn on_default_branch(&self) -> bool {
        self.status.branch.as_deref() == Some(self.default_branch.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    Commit,
    StageAll,
    Pull,
    Push,
    Publish,
    CreatePr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Primary {
    pub label: String,
    pub hint: String,
    pub enabled: bool,
    pub action: Action,
    /// The button shows a spinner before its label.
    pub spinner: bool,
}

const NO_ORIGIN: &str = "Add a remote named origin to publish";

/// `1 commit`, `3 commits`.
fn commits(n: usize) -> String {
    match n {
        1 => "1 commit".into(),
        n => format!("{n} commits"),
    }
}

/// The primary button: the first rule that applies.
pub(crate) fn primary(facts: &Facts) -> Primary {
    let st = &facts.status;
    let button = |label: &str, hint: &str, enabled, action| Primary {
        label: label.to_string(),
        hint: hint.to_string(),
        enabled,
        action,
        spinner: false,
    };
    if let Some(label) = &facts.running {
        return Primary {
            spinner: true,
            ..button(label, "", false, Action::None)
        };
    }
    if facts.creating_pr {
        return Primary {
            spinner: true,
            ..button("Creating PR\u{2026}", "", false, Action::None)
        };
    }
    if facts.conflicted() {
        return button("Commit", "Resolve conflicts first", false, Action::None);
    }
    if facts.staged() {
        return if facts.has_message() {
            button("Commit", "Commit the staged files", true, Action::Commit)
        } else {
            button(
                "Commit",
                "Write or draft a message first",
                false,
                Action::None,
            )
        };
    }
    if !st.files.is_empty() {
        return button("Stage all", "", true, Action::StageAll);
    }
    if st.behind > 0 {
        let label = format!("Pull {}", commits(st.behind));
        return button(&label, "Pull from origin", true, Action::Pull);
    }
    if st.ahead > 0 {
        return if st.upstream.is_some() {
            let label = format!("Push {}", commits(st.ahead));
            button(&label, "Push to origin", true, Action::Push)
        } else if st.has_origin {
            let hint = "Push and set origin as upstream";
            button("Publish branch", hint, true, Action::Publish)
        } else {
            button("Publish branch", NO_ORIGIN, false, Action::None)
        };
    }
    if st.upstream.is_some()
        && st.branch.is_some()
        && !facts.on_default_branch()
        && facts.pr.is_none()
    {
        return if facts.gh_installed {
            let hint = format!("Open a pull request into {} with gh", facts.default_branch);
            button("Create PR", &hint, true, Action::CreatePr)
        } else {
            button(
                "Create PR",
                "Install gh to create a pull request",
                false,
                Action::None,
            )
        };
    }
    match &facts.pr {
        Some(pr) if pr.watching => {
            let hint = format!("Nothing to commit. wai is watching #{}", pr.number);
            button("Commit", &hint, false, Action::None)
        }
        _ => button("Commit", "Nothing to commit", false, Action::None),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuAction {
    Commit,
    CommitPush,
    CommitPushPr,
    Push,
    Pull,
    Fetch,
    Undo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuItem {
    pub label: &'static str,
    pub action: MenuAction,
    pub enabled: bool,
    /// Why it is disabled, shown at the row's right.
    pub note: Option<&'static str>,
}

/// Items between two separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuGroup {
    pub items: Vec<MenuItem>,
}

/// The chevron's menu, in the groups of `captures/r03-source-control-menu.png`.
pub(crate) fn menu(facts: &Facts) -> Vec<MenuGroup> {
    let st = &facts.status;
    let item = |label, action, enabled, note| MenuItem {
        label,
        action,
        enabled,
        note: if enabled { None } else { note },
    };
    let no_remote = st.upstream.is_none() && !st.has_origin;
    let commit = facts.can_commit();
    let push_note = if st.ahead == 0 {
        Some("Nothing to push")
    } else {
        Some(NO_ORIGIN)
    };
    vec![
        MenuGroup {
            items: vec![
                item("Commit", MenuAction::Commit, commit, None),
                item(
                    "Commit & push",
                    MenuAction::CommitPush,
                    commit && !no_remote,
                    commit.then_some(NO_ORIGIN),
                ),
                item(
                    "Commit, push & create PR",
                    MenuAction::CommitPushPr,
                    commit && !no_remote && !facts.on_default_branch(),
                    commit.then_some(if no_remote {
                        NO_ORIGIN
                    } else {
                        "On the default branch"
                    }),
                ),
            ],
        },
        MenuGroup {
            items: vec![
                item(
                    "Push",
                    MenuAction::Push,
                    st.ahead > 0 && !no_remote,
                    push_note,
                ),
                item(
                    "Pull",
                    MenuAction::Pull,
                    st.behind > 0,
                    Some("Nothing to pull"),
                ),
                item("Fetch", MenuAction::Fetch, true, None),
            ],
        },
        MenuGroup {
            items: vec![item(
                "Undo last commit",
                MenuAction::Undo,
                st.undoable,
                Some("Nothing to undo"),
            )],
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dialog {
    pub title: String,
    pub body: String,
    pub confirm: &'static str,
}

/// The confirmation before discarding `files`: one tracked file, one untracked file, or all.
pub(crate) fn discard_dialog(files: &[File]) -> Dialog {
    if let [file] = files {
        let name = file.path.rsplit('/').next().unwrap_or(&file.path);
        return if file.unstaged == Some('U') {
            Dialog {
                title: format!("Delete \"{name}\"?"),
                body: "This will permanently delete this file. This cannot be undone.".into(),
                confirm: "Delete",
            }
        } else {
            Dialog {
                title: format!("Discard changes to \"{name}\"?"),
                body: "This will revert the unstaged changes to this file. This cannot be undone."
                    .into(),
                confirm: "Discard",
            }
        };
    }
    Dialog {
        title: "Discard all unstaged changes?".into(),
        body: format!(
            "This will revert unstaged changes and permanently delete any untracked files among these {} files. This cannot be undone.",
            files.len()
        ),
        confirm: "Discard all",
    }
}

/// The patch is cut at this many characters.
const PATCH_CHARS: usize = 200_000;
/// A patch over this many bytes is left out: the file list only.
const PATCH_BYTES: usize = 10 * 1024 * 1024;

/// The first line marks a request wai makes on the agent's behalf, apart from the chat.
pub(crate) const DRAFT_MARK: &str = "wai draft:";

pub(crate) fn draft_prompt(branch: &str, name_status: &str, patch: &str) -> String {
    let mut out = format!(
        "{DRAFT_MARK}\nWrite a single git commit message for the staged changes below. First line: imperative mood, at most 72 characters, no trailing period. Then a blank line and a short body when the change needs one. Reply with the message only.\n\nBranch: {branch}\n\nChanged files:\n{name_status}\n"
    );
    if patch.len() <= PATCH_BYTES {
        out.push_str("\nPatch:\n");
        out.extend(patch.chars().take(PATCH_CHARS));
        out.push('\n');
    }
    out
}

pub(crate) fn pr_prompt(base: &str, log: &str) -> String {
    format!(
        "{DRAFT_MARK}\nWrite a pull request title and body for the commits below, which merge into {base}. First line: the title, at most 72 characters, no trailing period. Then a blank line and the body in Markdown. Reply with the text only.\n\nCommits since {base}:\n{log}\n"
    )
}

/// The title (first line) and the body (after the blank line) of the agent's reply.
pub(crate) fn pr_text(reply: &str) -> Option<(String, String)> {
    let (title, body) = reply.trim().split_once('\n').unwrap_or((reply.trim(), ""));
    let title = title.trim();
    (!title.is_empty()).then(|| (title.to_string(), body.trim().to_string()))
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
        assert_eq!(get("new.txt").from.as_deref(), Some("old.txt"));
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
    fn cpr_parse_keeps_both_changes_of_a_file() {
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
        assert_eq!((get("a.rs").lines, get("c.txt").lines), ((14, 3), (7, 0)));
        assert_eq!(s.lines(), (21, 3));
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

    fn file(path: &str, staged: Option<char>, unstaged: Option<char>) -> File {
        File {
            path: path.into(),
            staged,
            unstaged,
            ..File::default()
        }
    }

    fn status_of(files: Vec<File>) -> Status {
        Status {
            files,
            ..Status::default()
        }
    }

    #[test]
    fn cpr_groups_put_conflicts_above_staged() {
        let both = File {
            conflicted: true,
            ..file("both.txt", None, None)
        };
        let g = groups(&status_of(vec![
            file("a.rs", Some('M'), None),
            file("b.rs", None, Some('M')),
            both,
        ]));
        let titles: Vec<_> = g.iter().map(|g| g.title).collect();
        assert_eq!(titles, ["Conflicts", "Staged", "Changes"]);
        assert_eq!(g[0].rows[0].letter, Some('C'));
        assert_eq!(g[0].rows[0].name, "both.txt");
        let clean = groups(&status_of(vec![file("a.rs", Some('M'), None)]));
        let titles: Vec<_> = clean.iter().map(|g| g.title).collect();
        assert_eq!(
            titles,
            ["Staged", "Changes"],
            "no Conflicts group without conflicts"
        );
    }

    #[test]
    fn cpr_groups_count_and_name_each_group() {
        let g = groups(&status_of(vec![
            file("a.rs", Some('M'), Some('M')),
            file("b.rs", Some('A'), None),
            file("c.rs", None, Some('U')),
        ]));
        assert_eq!((g[0].title, g[0].count), ("Staged", 1));
        assert_eq!((g[1].title, g[1].count), ("Partly staged", 1));
        assert_eq!((g[2].title, g[2].count), ("Changes", 1));
        let paths = |g: &Group| g.rows.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
        let all: Vec<_> = g.iter().flat_map(paths).collect();
        assert_eq!(all, ["b.rs", "a.rs", "c.rs"], "each file once");
    }

    /// What a heading does it does to every file it can: its buttons are on the page once, also
    /// while the files are all staged in part.
    #[test]
    fn cpr_each_bulk_action_is_on_one_heading() {
        let half = || file("half.rs", Some('M'), Some('M'));
        let (staged, changed) = (staged_file(), file("b.rs", None, Some('M')));
        let on = |files: Vec<File>| {
            let groups = groups(&status_of(files));
            let titles = |pick: fn(&Group) -> bool| {
                let picked = groups.iter().filter(|g| pick(g)).map(|g| g.title);
                picked.collect::<Vec<_>>()
            };
            (
                titles(|_| true),
                titles(|g| g.unstages),
                titles(|g| g.stages),
            )
        };
        assert_eq!(
            on(vec![staged.clone(), half(), changed.clone()]),
            (
                vec!["Staged", "Partly staged", "Changes"],
                vec!["Staged"],
                vec!["Changes"]
            )
        );
        let partly = || vec!["Partly staged"];
        assert_eq!(on(vec![half()]), (partly(), partly(), partly()));
        assert_eq!(
            on(vec![staged.clone(), half()]),
            (vec!["Staged", "Partly staged"], vec!["Staged"], partly())
        );
        assert_eq!(
            on(vec![staged, changed]),
            (vec!["Staged", "Changes"], vec!["Staged"], vec!["Changes"])
        );
    }

    /// A file staged in part counts what it changed since the last commit, and says how much of it
    /// is staged; its letter is of what it is now.
    #[test]
    fn cpr_a_file_staged_in_part_says_what_its_counts_are_made_of() {
        let half = File {
            staged_lines: (3, 1),
            unstaged_lines: (2, 0),
            lines: (4, 1),
            ..file("a.rs", Some('A'), Some('M'))
        };
        let gone = file("b.rs", Some('M'), Some('D'));
        let g = groups(&status_of(vec![half, gone]));
        let [half, gone] = &g[0].rows[..] else {
            panic!("two rows");
        };
        assert_eq!((half.added, half.removed), (4, 1));
        assert_eq!(
            half.parts.as_deref(),
            Some("+3 \u{2212}1 staged, +2 \u{2212}0 not staged")
        );
        assert_eq!((half.letter, gone.letter), (Some('A'), Some('D')));
    }

    /// Staging moves no line: the diff since the last commit is the same one.
    #[test]
    fn cpr_staging_is_the_same_changes() {
        let change = File {
            lines: (2, 1),
            ..file("a.rs", None, Some('M'))
        };
        let staged = File {
            staged: Some('M'),
            unstaged: None,
            ..change.clone()
        };
        let more = File {
            lines: (3, 1),
            ..change.clone()
        };
        let before = status_of(vec![change.clone()]);
        assert!(before.same_changes(&status_of(vec![staged])));
        assert!(!before.same_changes(&status_of(vec![more])));
        assert!(!before.same_changes(&status_of(vec![])));
        let committed = Status {
            head: OID.into(),
            ..status_of(vec![change])
        };
        assert!(!before.same_changes(&committed));
    }

    #[test]
    fn cpr_empty_groups_read_nothing_staged_and_no_changes() {
        let g = groups(&status_of(vec![file("a.rs", None, Some('M'))]));
        assert_eq!((g[0].count, g[0].empty), (0, Some("Nothing staged")));
        let g = groups(&status_of(vec![file("a.rs", Some('M'), None)]));
        assert_eq!((g[1].count, g[1].empty), (0, Some("No changes")));
        assert!(
            groups(&Status::default()).is_empty(),
            "a clean tree has none"
        );
    }

    #[test]
    fn cpr_groups_cap_at_300_with_n_more_files() {
        let files = (0..305)
            .map(|i| file(&format!("f{i}.rs"), None, Some('M')))
            .collect();
        let g = groups(&status_of(files));
        let changes = &g[1];
        assert_eq!(changes.rows.len(), 300);
        assert_eq!(changes.count, 305);
        let more = changes.more_label();
        assert_eq!(more.as_deref(), Some("5 more files not shown"));
        assert_eq!(changes.rows[299].path, "f299.rs");
        let exact = groups(&status_of(
            (0..300)
                .map(|i| file(&format!("f{i}"), None, Some('M')))
                .collect(),
        ));
        assert_eq!(exact[1].more_label(), None);
        let one = groups(&status_of(
            (0..301)
                .map(|i| file(&format!("f{i}"), None, Some('M')))
                .collect(),
        ));
        let more = one[1].more_label();
        assert_eq!(more.as_deref(), Some("1 more file not shown"));
    }

    #[test]
    fn cpr_rows_show_name_folder_counts_and_letter() {
        let moved = File {
            from: Some("src/panel.rs".into()),
            staged_lines: (10, 2),
            ..file("src/ui/panel.rs", Some('R'), None)
        };
        let gone = File {
            unstaged_lines: (0, 5),
            ..file("src/old.rs", None, Some('D'))
        };
        let top = file("README.md", None, Some('U'));
        let g = groups(&status_of(vec![moved, gone, top]));
        assert_eq!(
            g[0].rows[0],
            Row {
                path: "src/ui/panel.rs".into(),
                from: Some("src/panel.rs".into()),
                name: "panel.rs".into(),
                folder: "src/ui".into(),
                added: 10,
                removed: 2,
                letter: Some('R'),
                parts: None,
            }
        );
        let changed = &g[1].rows[0];
        assert_eq!(
            (changed.added, changed.removed, changed.letter),
            (0, 5, Some('D'))
        );
        let untracked = &g[1].rows[1];
        assert_eq!(
            (untracked.name.as_str(), untracked.folder.as_str()),
            ("README.md", "")
        );
        assert_eq!(untracked.letter, Some('U'));
    }

    #[test]
    fn cpr_branch_line_reads_branch_ahead_behind() {
        let s = Status {
            branch: Some("fix/updater-502".into()),
            ahead: 2,
            behind: 1,
            ..Status::default()
        };
        assert_eq!(
            branch_line(&s),
            BranchLine {
                label: "fix/updater-502".into(),
                ahead: 2,
                behind: 1
            }
        );
    }

    #[test]
    fn cpr_branch_line_reads_detached_at_hash() {
        let s = Status {
            head: OID.into(),
            ..Status::default()
        };
        assert_eq!(branch_line(&s).label, "Detached at 0123456");
    }

    fn facts(files: Vec<File>) -> Facts {
        Facts {
            status: Rc::new(Status {
                branch: Some("feat/x".into()),
                upstream: Some("origin/feat/x".into()),
                has_origin: true,
                files,
                ..Status::default()
            }),
            gh_installed: true,
            default_branch: "main".into(),
            ..Facts::default()
        }
    }

    fn st(facts: &mut Facts) -> &mut Status {
        Rc::make_mut(&mut facts.status)
    }

    fn staged_file() -> File {
        file("a.rs", Some('M'), None)
    }

    fn shows(p: &Primary, label: &str, hint: &str, enabled: bool) {
        assert_eq!(
            (p.label.as_str(), p.hint.as_str(), p.enabled),
            (label, hint, enabled)
        );
    }

    #[test]
    fn cpr_primary_running_action_disables_with_its_label() {
        let f = Facts {
            running: Some("Pushing".into()),
            message: "m".into(),
            ..facts(vec![staged_file()])
        };
        let p = primary(&f);
        assert_eq!(
            (p.label.as_str(), p.enabled, p.spinner),
            ("Pushing", false, true)
        );
        assert_eq!(p.action, Action::None);
    }

    #[test]
    fn cpr_primary_conflicts_read_resolve_conflicts_first() {
        let conflict = File {
            conflicted: true,
            ..file("c.rs", None, None)
        };
        let f = Facts {
            message: "m".into(),
            ..facts(vec![conflict, staged_file()])
        };
        shows(&primary(&f), "Commit", "Resolve conflicts first", false);
    }

    #[test]
    fn cpr_primary_staged_with_message_commits() {
        let f = Facts {
            message: "fix: it".into(),
            ..facts(vec![staged_file()])
        };
        let p = primary(&f);
        shows(&p, "Commit", "Commit the staged files", true);
        assert_eq!(p.action, Action::Commit);
    }

    #[test]
    fn cpr_primary_staged_without_message_asks_for_one() {
        let blank = Facts {
            message: "  \n".into(),
            ..facts(vec![staged_file()])
        };
        shows(
            &primary(&blank),
            "Commit",
            "Write or draft a message first",
            false,
        );
        shows(
            &primary(&facts(vec![staged_file()])),
            "Commit",
            "Write or draft a message first",
            false,
        );
    }

    #[test]
    fn cpr_primary_unstaged_only_stages_all() {
        let p = primary(&facts(vec![file("b.rs", None, Some('U'))]));
        shows(&p, "Stage all", "", true);
        assert_eq!(p.action, Action::StageAll);
    }

    #[test]
    fn cpr_primary_behind_pulls() {
        let mut f = facts(vec![]);
        st(&mut f).behind = 3;
        st(&mut f).ahead = 1;
        let p = primary(&f);
        shows(&p, "Pull 3 commits", "Pull from origin", true);
        assert_eq!(p.action, Action::Pull);
    }

    #[test]
    fn cpr_primary_ahead_with_upstream_pushes() {
        let mut f = facts(vec![]);
        st(&mut f).ahead = 2;
        let p = primary(&f);
        shows(&p, "Push 2 commits", "Push to origin", true);
        assert_eq!(p.action, Action::Push);
    }

    #[test]
    fn cpr_primary_ahead_without_upstream_publishes() {
        let mut f = facts(vec![]);
        st(&mut f).upstream = None;
        st(&mut f).ahead = 4;
        let p = primary(&f);
        shows(
            &p,
            "Publish branch",
            "Push and set origin as upstream",
            true,
        );
        assert_eq!(p.action, Action::Publish);
    }

    #[test]
    fn cpr_primary_pushed_branch_creates_pr() {
        let p = primary(&facts(vec![]));
        shows(
            &p,
            "Create PR",
            "Open a pull request into main with gh",
            true,
        );
        assert_eq!(p.action, Action::CreatePr);
    }

    #[test]
    fn cpr_primary_gh_missing_disables_create_pr() {
        let f = Facts {
            gh_installed: false,
            ..facts(vec![])
        };
        shows(
            &primary(&f),
            "Create PR",
            "Install gh to create a pull request",
            false,
        );
    }

    #[test]
    fn cpr_primary_creating_pr_reads_creating_pr() {
        let f = Facts {
            creating_pr: true,
            ..facts(vec![])
        };
        let p = primary(&f);
        assert_eq!(
            (p.label.as_str(), p.enabled, p.spinner),
            ("Creating PR\u{2026}", false, true)
        );
    }

    #[test]
    fn cpr_primary_watched_pr_reads_watching() {
        let f = Facts {
            pr: Some(wai_settings::PullRequest {
                number: 41,
                watching: true,
                ..Default::default()
            }),
            ..facts(vec![])
        };
        shows(
            &primary(&f),
            "Commit",
            "Nothing to commit. wai is watching #41",
            false,
        );
    }

    #[test]
    fn cpr_primary_otherwise_nothing_to_commit() {
        let mut on_default = facts(vec![]);
        st(&mut on_default).branch = Some("main".into());
        shows(&primary(&on_default), "Commit", "Nothing to commit", false);
        let mut unpublished = facts(vec![]);
        st(&mut unpublished).upstream = None;
        shows(&primary(&unpublished), "Commit", "Nothing to commit", false);
    }

    fn find(groups: &[MenuGroup], label: &str) -> MenuItem {
        groups
            .iter()
            .flat_map(|g| g.items.clone())
            .find(|i| i.label == label)
            .unwrap()
    }

    fn ready() -> Facts {
        Facts {
            message: "fix: it".into(),
            ..facts(vec![staged_file()])
        }
    }

    #[test]
    fn cpr_menu_lists_items_in_the_captures_groups() {
        let m = menu(&ready());
        let labels: Vec<Vec<_>> = m
            .iter()
            .map(|g| g.items.iter().map(|i| i.label).collect())
            .collect();
        assert_eq!(
            labels,
            [
                vec!["Commit", "Commit & push", "Commit, push & create PR"],
                vec!["Push", "Pull", "Fetch"],
                vec!["Undo last commit"],
            ]
        );
    }

    #[test]
    fn cpr_menu_commit_items_need_staged_files_and_a_message() {
        let commits = ["Commit", "Commit & push", "Commit, push & create PR"];
        for label in commits {
            assert!(find(&menu(&ready()), label).enabled, "{label} with both");
        }
        let no_message = facts(vec![staged_file()]);
        let nothing_staged = Facts {
            message: "fix: it".into(),
            ..facts(vec![file("b.rs", None, Some('M'))])
        };
        for f in [no_message, nothing_staged] {
            for label in commits {
                assert!(!find(&menu(&f), label).enabled, "{label} without one");
            }
        }
    }

    #[test]
    fn cpr_menu_commit_items_wait_for_conflicts_and_running_actions() {
        let conflict = File {
            conflicted: true,
            ..file("c.rs", None, None)
        };
        let conflicted = Facts {
            message: "fix: it".into(),
            ..facts(vec![conflict, staged_file()])
        };
        let running = Facts {
            running: Some("Pushing\u{2026}".into()),
            ..ready()
        };
        let creating = Facts {
            creating_pr: true,
            ..ready()
        };
        for f in [conflicted, running, creating] {
            for label in ["Commit", "Commit & push", "Commit, push & create PR"] {
                assert!(!find(&menu(&f), label).enabled, "{label}: {f:?}");
            }
        }
    }

    #[test]
    fn cpr_menu_pull_needs_behind() {
        let mut f = ready();
        let pull = find(&menu(&f), "Pull");
        assert_eq!((pull.enabled, pull.note), (false, Some("Nothing to pull")));
        st(&mut f).behind = 2;
        let pull = find(&menu(&f), "Pull");
        assert_eq!((pull.enabled, pull.note), (true, None));
    }

    #[test]
    fn cpr_menu_push_needs_ahead() {
        let mut f = ready();
        let push = find(&menu(&f), "Push");
        assert_eq!((push.enabled, push.note), (false, Some("Nothing to push")));
        st(&mut f).ahead = 1;
        let push = find(&menu(&f), "Push");
        assert_eq!((push.enabled, push.note), (true, None));
        assert!(find(&menu(&f), "Fetch").enabled);
    }

    #[test]
    fn cpr_no_origin_disables_publish_and_push() {
        let mut f = facts(vec![]);
        st(&mut f).upstream = None;
        st(&mut f).has_origin = false;
        st(&mut f).ahead = 1;
        let p = primary(&f);
        shows(
            &p,
            "Publish branch",
            "Add a remote named origin to publish",
            false,
        );
        let push = &menu(&f)[1].items[0];
        assert_eq!((push.label, push.enabled), ("Push", false));
        assert_eq!(push.note, Some("Add a remote named origin to publish"));
    }

    #[test]
    fn cpr_menu_undo_needs_an_unpushed_plain_commit() {
        let mut f = ready();
        let undo = find(&menu(&f), "Undo last commit");
        assert_eq!((undo.enabled, undo.note), (false, Some("Nothing to undo")));
        st(&mut f).undoable = true;
        assert!(find(&menu(&f), "Undo last commit").enabled);
    }

    #[test]
    fn cpr_menu_default_branch_disables_create_pr_chain() {
        let mut f = ready();
        st(&mut f).branch = Some("main".into());
        let m = menu(&f);
        assert!(!find(&m, "Commit, push & create PR").enabled);
        assert!(find(&m, "Commit & push").enabled);
        assert!(find(&m, "Commit").enabled);
    }

    fn tracked(path: &str) -> File {
        file(path, None, Some('M'))
    }

    #[test]
    fn cpr_discard_dialog_for_a_tracked_file() {
        let d = discard_dialog(&[tracked("src/panel.rs")]);
        assert_eq!(d.title, "Discard changes to \"panel.rs\"?");
        assert_eq!(
            d.body,
            "This will revert the unstaged changes to this file. This cannot be undone."
        );
        assert_eq!(d.confirm, "Discard");
    }

    #[test]
    fn cpr_discard_dialog_for_an_untracked_file() {
        let d = discard_dialog(&[file("notes/todo.md", None, Some('U'))]);
        assert_eq!(d.title, "Delete \"todo.md\"?");
        assert_eq!(
            d.body,
            "This will permanently delete this file. This cannot be undone."
        );
        assert_eq!(d.confirm, "Delete");
    }

    #[test]
    fn cpr_discard_all_dialog_counts_files() {
        let files = [tracked("a"), tracked("b"), file("c", None, Some('U'))];
        let d = discard_dialog(&files);
        assert_eq!(d.title, "Discard all unstaged changes?");
        assert_eq!(
            d.body,
            "This will revert unstaged changes and permanently delete any untracked files among these 3 files. This cannot be undone."
        );
        assert_eq!(d.confirm, "Discard all");
    }

    #[test]
    fn cpr_draft_prompt_holds_branch_files_and_patch() {
        let p = draft_prompt("fix/x", "M\tsrc/a.rs\n", "+let a = 1;\n");
        assert_eq!(p.lines().next(), Some("wai draft:"));
        assert!(p.contains(
            "Write a single git commit message for the staged changes below. First line: imperative mood, at most 72 characters, no trailing period. Then a blank line and a short body when the change needs one. Reply with the message only."
        ));
        assert!(p.contains("fix/x"));
        assert!(p.contains("M\tsrc/a.rs"));
        assert!(p.contains("+let a = 1;"));
    }

    #[test]
    fn cpr_draft_prompt_cuts_the_patch_at_200000_characters() {
        let patch = "\u{e9}".repeat(200_001);
        let p = draft_prompt("b", "M\ta", &patch);
        assert_eq!(p.matches('\u{e9}').count(), 200_000);
    }

    #[test]
    fn cpr_draft_prompt_over_10_mb_lists_files_only() {
        let patch = "x".repeat(10 * 1024 * 1024 + 1);
        let p = draft_prompt("b", "M\tbig.bin", &patch);
        assert!(p.contains("M\tbig.bin"));
        assert!(!p.contains("xxxx"));
        assert!(p.len() < 2_000);
    }

    #[test]
    fn cpr_pr_prompt_lists_commits_since_base() {
        let p = pr_prompt("main", "abc1234 feat: one\ndef5678 fix: two");
        assert_eq!(p.lines().next(), Some("wai draft:"));
        assert!(p.contains("main"));
        assert!(p.contains("abc1234 feat: one\ndef5678 fix: two"));
        assert!(p.contains("First line: the title"));
        assert!(p.contains("a blank line and the body"));
    }

    #[test]
    fn cpr_pr_text_reads_title_and_body() {
        let (title, body) =
            pr_text("Retry the updater\n\nIt retries three times.\nThen it fails.\n").unwrap();
        assert_eq!(title, "Retry the updater");
        assert_eq!(body, "It retries three times.\nThen it fails.");
        assert_eq!(
            pr_text("Only a title"),
            Some(("Only a title".into(), String::new()))
        );
        assert_eq!(pr_text("  \n "), None);
    }
}
