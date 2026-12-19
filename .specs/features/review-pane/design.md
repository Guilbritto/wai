# Review Pane Design

**Spec**: `.specs/features/review-pane/spec.md`
**Status**: Approved - 2026-12-19 - user: "ss"

---

## Approaches

| Approach | Trade-off | Verdict |
| --- | --- | --- |
| **A. Git's own diff, streamed.** One `git diff -M <base>` per tab, read line by line on the background executor and cut at 300 files and 2,000 lines per file; untracked files read from disk and shown as all added; This Turn from the session's tool diffs through `bounded_diff` | Git does renames, binary detection (`core.bigFileThreshold=10m`) and the base; the parse stops at the limits without reading the rest; one numbering routine for Git's hunks and This Turn's | **Chosen** |
| B. List the files with `git diff --name-status`, read each old version with `git cat-file --batch`, diff them in Rust with `similar` (`bounded_diff`) | One diff routine for all three tabs, but up to 200 ms per file (`DIFF_TIMEOUT`): 300 files can take a minute, against "first file within 2 s"; renames and binaries done by hand | Rejected |
| C. libgit2 (`git2` crate) | A C dependency and a Windows build to maintain; wai runs the Git CLI everywhere else (`git.rs`) | Rejected |

## Architecture Overview

```mermaid
flowchart TD
    B[Toolbar Review button, ⌘⌥R] -->|toggle_review| W[Workspace]
    W -->|Pane::Review, placement REV-07| R[ReviewPane]
    F[focus_pane on a session pane] -->|focus_history, set_session| R
    E[ChatEvent::TurnEnded] -->|refresh| R
    D[disk_changed batch under the session folder] -->|refresh| R
    R -->|one run in flight, one pending| G[git.rs: review_base, diff_tab, counts]
    G -->|stdout stream| P[review/diff.rs: parse, numbering, limits]
    T[ChatSession items: newest turn with edits] --> P2[review/diff.rs: this_turn]
    P --> L[review/diff.rs: layout rows + comments]
    P2 --> L
    C[ChatSession.review_comments] --> L
    L --> R
    R -->|add, edit, delete| C
    C -->|ChatEvent::CommentsChanged| S[save_state: OpenSession.review_comments]
    R -->|Send| M[review/diff.rs: message] --> SS[ChatSession::send_comments: prompt, steer or queue]
    SS -->|reached transcript or queue| C
    R -->|status words| TB[Topbar activity viewer]
```

Every rule a user sees runs in Rust that `#[test]` and `#[gpui_kit::test]` reach: parsing, numbering, limits, which tab is enabled, counts, comment placement, the message format and order, every label with a number (`review/diff.rs`, plain tests), and the pane, the toolbar and the send path (window tests with the fake agent and a temporary repository, `git::tests::repo_with`).

---

## Code Reuse Analysis

| Component | Location | How to use |
| --- | --- | --- |
| `git::command` | `git.rs:36` | Every Review Git process: no prompt, no stdin, no console window, isolated config in tests. Review adds `GIT_OPTIONAL_LOCKS=0` |
| Default branch rule in `git::repo` | `git.rs:97-118` | Extract as `default_branch(root, current)`; `repo` and Review both call it |
| `diff_rows`, `hunk_start`, `DiffRow` | `chat/permission.rs:46-100` | Move to `chat/edits.rs` as `pub(crate)`, add a line offset; the chat's diffs pass 0, This Turn passes the line where the edit sits, Git's hunks number themselves |
| `bounded_diff`, `MAX_DIFF_LINES`, `CHANGED` | `chat/edits.rs:40-125` | This Turn's lines, the 2,000-line cut, the REV-25 notice |
| `only_on_lines` | `chat/edits.rs:339` | Make `pub(crate)`: where `new_text` sits once in the current file (REV-24) |
| `ChatItem::Tool` diffs, `ChatItem::User` turn split | `chat/edits.rs:60-100` | This Turn walks the same items: the newest turn with a completed tool diff, running turn included |
| `DiffView::render` look | `chat/permission.rs:142-260` | Same row heights, tints (`aurora::ok`/`erro` alpha), gutter widths, mono font and `terminal_view::ground` for the file card |
| `touches_under` | `workspace.rs:261` | `disk_changed` asks it with the reviewed session's folder |
| `editor_pane`, `show_browser` placement | `workspace.rs:4302,3096` | REV-07 follows the editor's: first empty pane, else push while `< MAX_PANES`, else the last pane that is not focused |
| `toggle_browser` | `workspace.rs:3048` | Shape of `toggle_review` |
| `tb_button`, `own_items`, hide list `own` | `topbar.rs:74,327,360` | The Review button and the "Review" hide entry |
| `status_words` | `topbar.rs:46` | Reads the Review words when REV-12 holds |
| Composer branch `send` | `chat/input.rs:398-417` | Extract `deliver(message, cx)`: prompt when idle, steer when the agent steers, else queue; the composer and Review both call it |
| `prompt_text`, `after_load` | `chat/input.rs:533`, `chat/view.rs:1335` | Send to an unloaded session: load, then send |
| `Workspace::confirm` | `workspace.rs:4017` | "Discard N comments?" |
| `Workspace::open_file` | `workspace.rs:4140` | "Open file to see all" |
| `OpenSession` | `wai-settings/src/lib.rs:685` | One more optional field |
| gpui `ListState` / `list` | as in `sidebar.rs`, `search_view.rs` | Rows of varying height (wrapped lines, cards, the box), laid out only where visible |

### Integration Points

| System | Integration method |
| --- | --- |
| State file (`state.json`) | `OpenSession.review_comments`, skipped when empty; older files load with none. The Review pane itself is never saved (REV-11) |
| Git | The CLI on the background executor, one Review run at a time |
| Keymap | `secondary-alt-r` → `ToggleReview`, Workspace context (`app.rs:100`); free today |
| Project watcher | `disk_changed` (`workspace.rs:1087`) hands Review the batch |
| Extension API | Unchanged |

---

## Components

### `review/diff.rs` (new, pure)

- **Purpose**: Everything Review shows that needs no window.
- **Location**: `crates/wai/src/review/diff.rs`
- **Interfaces**:
  - `enum Tab { ThisTurn, Uncommitted, Against }`
  - `struct ReviewFile { path: String, old_path: Option<String>, added: usize, removed: usize, body: Body }`; `enum Body { Rows { rows: Vec<DiffRow>, truncated: bool }, Unnumbered(Vec<DiffRow>), Binary }` (`Unnumbered` is REV-25)
  - `struct Listing { files: Vec<ReviewFile>, more: usize }` (`more`: files past 300, REV-71)
  - `fn parse(lines: impl Iterator<Item = String>) -> Listing`: Git's unified diff to files; paths from `---`/`+++`, `rename from`/`rename to`, `Binary files … differ`, C-quoted paths unquoted; stops keeping rows at 2,000 per file and stops reading at file 301, counting the rest from `diff --git` lines
  - `fn added_file(path, bytes: &[u8], size: u64) -> ReviewFile`: an untracked file as all added; over 10 MB or a NUL in the first 8,000 bytes is `Binary`
  - `fn this_turn(items: &[ChatItem], root: &Path, read: impl Fn(&Path) -> Option<String>) -> Listing`: the newest turn's diffs, numbered at `only_on_lines`'s line or `Unnumbered`
  - `fn layout(listing: &Listing, comments: &[ReviewComment]) -> Vec<Item>`: files, rows, cards after their last line, cards whose line is missing after their file's last row, then "Not in this diff" (REV-52 to REV-54)
  - `fn message(comments: &[ReviewComment]) -> String`: Orca's `formatDiffComment` text, sorted by path then first line, escaped (REV-59 to REV-61)
  - `fn status(n) -> String` "Reviewing N changed files" / "… 1 changed file"; `fn footer(n)`, `fn send_label(n, agent)`, `fn discard_question(n)`; `fn tab_label(tab, default)`; `fn empty(tab, default)`
  - `fn disabled(tab, base: &ReviewBase) -> Option<String>`: "Not a Git repository", "No commits yet", "No common commit with <default>" (REV-26 to REV-28)
- **Dependencies**: `chat::edits` (`DiffRow`, `bounded_diff`, `only_on_lines`, `CHANGED`)
- **Reuses**: the numbering routine moved out of `permission.rs`

### `git.rs` (changed)

- **Purpose**: The three bases and the diff stream.
- **Interfaces**:
  - `struct ReviewBase { root: PathBuf, has_head: bool, default: String, merge_base: Option<String> }`; `fn review_base(dir) -> Option<ReviewBase>` (`None` outside Git). `merge_base` from `merge-base HEAD origin/<default>`, else `<default>`
  - `fn diff_tab(root, base: &str) -> Result<Listing, String>`: spawns `git -c core.bigFileThreshold=10m -c core.quotePath=false diff --no-color --no-ext-diff --no-textconv -M <base>` with stdout piped, feeds `parse`, kills the child once `parse` stops reading
  - `fn untracked(root) -> Result<Vec<String>, String>`: `ls-files --others --exclude-standard -z`; with no commits, `ls-files --cached --others --exclude-standard -z` (REV-27)
  - `fn tab_count(root, base) -> Result<usize, String>`: `diff --name-only -z -M <base>` plus the untracked count
  - Errors carry Git's **first** non-empty stderr line (REV-31); `run` keeps returning the last for its callers
- **Reuses**: `command`, the extracted `default_branch`

### `review.rs` — `ReviewPane` (new view)

- **Purpose**: The pane: tabs, diff, gutter, comment box, cards, footer.
- **Location**: `crates/wai/src/review.rs` (with `review/diff.rs` as its module)
- **Interfaces**:
  - `ReviewPane::new(session: Option<Entity<ChatSession>>, window, cx)`
  - `fn set_session(&mut self, session: Option<Entity<ChatSession>>, cx)`: keeps the tab unless disabled there, else This Turn (REV-18); refreshes
  - `fn refresh(&mut self, cx)`: if a run is in flight, marks one pending (REV-35); if a box is open, holds the result until it closes (REV-36)
  - `fn count(&self) -> Option<usize>`: the shown tab's files, for the toolbar
  - `enum ReviewEvent { Close, OpenFile { path: PathBuf, line: u32 } }`
  - Gutter "+" (`aria_label` "Comment on line <n>") on numbered added/unchanged rows; drag on numbers sets a range within one file; the box is an `InputState` multi-line with "⌘↩ adds it" / "⌘↩ saves it", Cancel, Add Comment / Save; Escape cancels
  - Footer: count words, Discard (via `Workspace::confirm`), Send (disabled per REV-64; the click takes the comments at once, so a second click finds none, REV-68)
- **Dependencies**: `review/diff.rs`, `git.rs`, `ChatSession`
- **Reuses**: `DiffView` look, `campo` buttons, `aurora` roles, gpui `list`

### `ChatSession` (changed)

- **Purpose**: Own the comments and send them.
- **Interfaces**:
  - `review_comments: Vec<ReviewComment>`; `fn set_comments(&mut self, Vec<ReviewComment>, cx)` emits `ChatEvent::CommentsChanged`
  - `fn can_send_comments(&self) -> bool`: false while starting, NeedsYou, Error, or in the terminal
  - `fn send_comments(&mut self, window, cx) -> bool`: formats with `review::diff::message`; loaded: `deliver` and clear the comments; unloaded: `after_load` with a flag, load, and clear the comments only once the replay sent it (a failed load keeps them)
  - `fn deliver(&mut self, message: Message, cx)`: the composer's prompt/steer/queue branch, extracted
- **Reuses**: `send_message`, `steer`, `queued`, `load_restored`

### Workspace (changed)

- **Purpose**: Open, place, follow, refresh, persist.
- **Interfaces**:
  - `Pane::Review(Entity<ReviewPane>)` and its render arm
  - `ToggleReview` action; `fn toggle_review(&mut self, _, window, cx)`; `fn review(&self) -> Option<&Entity<ReviewPane>>`
  - `focus_history: Vec<WeakEntity<ChatSession>>`, pushed in `focus_pane` for a session pane; `fn reviewed_session(&self, cx)`: the newest one still open (REV-09, REV-10, edge case "session ends")
  - `ChatEvent::TurnEnded` of the reviewed session → `refresh`; `ChatEvent::CommentsChanged` → `save_state`; `disk_changed` → `refresh` when `touches_under(batch, reviewed cwd)`, ignoring paths under `.git/` other than `HEAD`, `refs/` and `packed-refs`
  - `save_state` skips `Pane::Review`; `restore` never makes one (REV-11)
- **Reuses**: `editor_pane` placement, `drop_pane`, `touches_under`, `open_file`, `confirm`

### Topbar (changed)

- Review button between Search and the Inspector button: `tb_button("topbar-review", Lucide::GitCompare, "Show/Hide Review (⌘⌥R)", review open, cx)`, gated by `shown("wai.review-toggle")`; hide list gets `("wai.review-toggle", "Review")` (REV-03, REV-04, REV-14).
- With the Review pane focused, the toolbar describes the reviewed session (title, branch, status).
- `status_words` reads `review::diff::status(n)` when the toolbar's session is the reviewed one, Active, Idle, and the tab lists `n ≥ 1` files (REV-12, REV-13).

### `docs/design-system.md` (changed)

- Layout: the capsule's Review button. Components: review diff, comment box, comment card, review footer (REV-75).

---

## Data Models

```rust
// wai-settings
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewComment {
    /// Relative to the repository's top level; outside Git, to the session's folder.
    pub path: String,
    /// New-file line numbers, 1-based, start <= end.
    pub start: u32,
    pub end: u32,
    pub text: String,
}

// OpenSession
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub review_comments: Vec<ReviewComment>,
```

A comment's identity is its index in the session's list; the list changes only on the main thread. Comment states: none → box → saved → editing → saved; saved → deleted, sent or discarded. Ending the session removes its `OpenSession`, comments included (REV-56).

---

## Error Handling Strategy

| Error scenario | Handling | User impact |
| --- | --- | --- |
| Git missing or failing | `Err(first stderr line)` from `diff_tab`/`tab_count` | "Could not read the changes: <line>" (REV-31) |
| Folder outside Git | `review_base` is `None` | This Turn selected; the other tabs disabled, "Not a Git repository" |
| No commits | `has_head` false | Uncommitted lists every non-ignored file as added; Against disabled, "No commits yet" |
| No merge base | `merge_base` `None` | Against disabled, "No common commit with <default>" |
| Untracked file unreadable (removed meanwhile, permissions) | Skipped from the listing | It does not show; the next refresh settles it |
| A refresh result arrives for a session no longer shown | Dropped by comparing the session it ran for | None |
| Send to an unloaded session whose load fails | Comments stay | The user can send again later |
| State file from an older wai | `review_comments` defaults to empty | None |

---

## Risks & Concerns

| Concern | Location (file:line) | Impact | Mitigation |
| --- | --- | --- | --- |
| The watcher reports ignored paths too (`target/`, `node_modules/`) | `wai-project/src/watch.rs:16` | A build would start Git again and again | One run in flight, one pending (REV-35); a 300 ms settle before a run; an unchanged result redraws nothing |
| Review's own Git runs could touch `.git/` and wake the watcher | `git.rs:36` | A refresh loop | `GIT_OPTIONAL_LOCKS=0`; batches only under `.git/` (other than `HEAD`, `refs/`, `packed-refs`) are ignored |
| `git::run` returns the last stderr line; REV-31 wants the first | `git.rs:54` | Wrong error text | Review's runs read stderr themselves; `run` unchanged for its callers |
| The project watcher follows the focused session's folder; a session whose folder is gone is not followed | `workspace.rs:1774` | REV-33 cannot see that folder's changes | Turn end and every `set_session` refresh too; a missing folder has nothing to watch |
| Paths with spaces, quotes or non-ASCII in Git's headers | Git output | Wrong or split paths | `core.quotePath=false`, paths from `---`/`+++` and `rename` lines, C-quote unescaping; tests with such names |
| 300 files × 2,000 rows in one list | `review.rs` | Slow first paint against "first file within 2 s" | The stream stops at the limits; `list` lays out visible rows only; window test on a generated 300-file branch |
| The running turn has no `ChatItem::Edits` yet | `chat/edits.rs:60` | This Turn would show the previous turn | `this_turn` reads completed tool diffs after the last user message directly |
| `workspace.rs` is 10.7k lines | `workspace.rs` | Merge pain | Rules in `review/diff.rs`, the view in `review.rs`; the workspace holds call sites only |
| Moving `diff_rows` out of `permission.rs` | `chat/permission.rs:68` | Chat diffs could change numbering | Offset 0 keeps today's numbers; existing chat diff tests stay green |
| A saved pane index skips over the Review pane | `workspace.rs:1309` | A session restored into a later pane | `restore` already closes panes left empty |

---

## Tech Decisions

| Decision | Choice | Rationale |
| --- | --- | --- |
| Diff source | Git CLI, streamed (A) | Fast first file, Git's own renames and binaries; wai already runs the CLI |
| Large-file threshold | `core.bigFileThreshold=10m` on the diff; `stat` for untracked | Git then prints "Binary files … differ" for it (checked with git 2.50) |
| Where comments live | `ChatSession`, saved in `OpenSession` | They belong to the session (REV-55, REV-56); the toolbar and the footer read them without the pane |
| Comment path | Repository-relative (session-folder-relative outside Git) | The same path in every tab and in the message (edge case: subfolder sessions) |
| Which session Review follows | `focus_history` in the workspace | REV-09 and the "session ends" edge case need the order of focus |
| Toolbar while Review is focused | Describes the reviewed session | REV-12 reads the reviewed session's status wherever the focus is |
| Refresh settle | 300 ms | Bursts collapse; still within REV-33's 2 s |
| Send double-click | The click takes the comments synchronously | The second click sees none (REV-68) with no extra flag |
| Rows | gpui `list` with variable heights | Wrapped lines (REV-37), cards and the box differ in height |
