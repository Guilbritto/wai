# Review Pane Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/review-pane/design.md`
**Status**: Approved
**Approved**: 2026-12-19 - user: "aprovado, pose seguir ate o final,"
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 rev_`

Every new test in `crates/wai` and `crates/wai-settings` is named `rev_<what it shows>`, so `Run wai` selects the feature's tests and nothing else (no existing test name contains `rev_`). `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); this worktree builds in its own `target/`, removed with `cargo clean` at the end.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`); no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Pure review rules (`review/diff.rs`) | unit (`#[test]`) | All branches; 1:1 to the parse, numbering, limit, layout, message and wording criteria; quoted paths, renames, binaries, deletes, the 2,000-line and 300-file cuts | `#[cfg(test)] mod tests` in `crates/wai/src/review/diff.rs` | `Run wai` |
| Diff numbering (`chat/edits.rs`) | unit | The new offset; the chat's numbers unchanged (existing `chat::permission::` and `chat::edits::` tests green) | `mod tests` in `crates/wai/src/chat/edits.rs` | `Run wai` |
| Git (`git.rs`) | integration (temporary repositories, `git::tests::repo_with`) | Each base: uncommitted, merge base with `origin/<default>` and the local fallback, no commits, unrelated history, outside Git, a subfolder; untracked and ignored files; renames; the 10 MB threshold; the 300-file stop; Git's first error line; paths with spaces and accents | `mod tests` in `crates/wai/src/git.rs` | `Run wai` |
| State file (`wai-settings` `OpenSession`) | unit | Round trip of `review_comments`; a file without it loads | `mod tests` in `crates/wai-settings/src/lib.rs` | `cargo test -p wai-settings -- rev_` (T2 gate) |
| Chat session (`chat/view.rs`, `chat/input.rs`) | integration (`#[gpui_kit::test]` + `wai-fake-agent`) | Each send criterion: idle prompt, steer, queue, unloaded load, failed load, refused states; the composer's behaviour unchanged | `mod tests` in `crates/wai/src/chat/view.rs` | `Run wai` |
| Review pane (`review.rs`) | integration (`#[gpui_kit::test]`, temporary repository, fake agent) | Each criterion: the gesture, the words on screen and the state after; loading, empty, error, coalescing, the held refresh | `mod tests` in `crates/wai/src/review.rs` | `Run wai` |
| Workspace and toolbar wiring (`workspace.rs`, `topbar.rs`) | integration (`#[gpui_kit::test]` + `wai-fake-agent`) | Placement, toggling, following, refresh triggers, persistence, Discard, the status words, the hide list | `mod tests` in `workspace.rs`, `topbar.rs` | `Run wai` |
| Actions and keymap (`app.rs` `actions!`, `bind_keys`) | none | build gate only; ⌘⌥R is exercised by T16's test | - | build gate only |
| Screenshot trigger (`app.rs`, `screenshot` feature) | none | build gate only; its output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/design-system.md`) | none | build gate only; a `grep` proof | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Pure, numbering, Git and settings tasks | `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_` / `cargo test -p wai-settings -- rev_` |
| Full | Chat, pane, workspace and toolbar tasks | `Run wai` line above |
| Build | End of each phase, keymap, screenshot and docs tasks | `**Build**` line above, plus the quick or full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.

### Phase 1: Numbering, state and the pure diff rules

```
T1 → T2 → T3 → T4 → T5 → T6
```

### Phase 2: Message, Git and words

```
T7 → T8 → T9 → T10
```

### Phase 3: Comments on the session and sending them

```
T11 → T12 → T13
```

### Phase 4: The pane in the workspace

```
T14 → T15 → T16 → T17
```

### Phase 5: Diffs in the pane

```
T18 → T19 → T20 → T21
```

### Phase 6: Comments and the footer

```
T22 → T23 → T24 → T25 → T26
```

### Phase 7: Toolbar, design system and pictures

```
T27 → T28 → T29 → T30
```

---

## Task Breakdown

### T1: Shared diff numbering

**What**: Move `DiffRow`, `hunk_start` and `diff_rows` from `chat/permission.rs` to `chat/edits.rs` as `pub(crate)`; `diff_rows` takes the number of the first line (the chat passes what it passes today, so its numbers stay); make `only_on_lines` `pub(crate)`. `permission.rs` imports them.
**Where**: `crates/wai/src/chat/edits.rs`
**Depends on**: None
**Reuses**: `chat/permission.rs:46-100`, `chat/edits.rs:339`
**Requirement**: REV-23, REV-24

**Done when**:

- [x] `chat::edits::tests::rev_diff_rows_number_from_the_given_line` passes (first line 1 gives 1, 2, 3…; first line 58 gives 58, 59, 60…; removed rows take no new number)
- [x] The existing `chat::permission::` and `chat::edits::` tests pass unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_ chat::permission chat::edits`
- [x] Test count: 1 `rev_` test passes (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `refactor: share the diff row numbering`

---

### T2: Review comments in the state file

**What**: Add `ReviewComment { path: String, start: u32, end: u32, text: String }` and `OpenSession.review_comments: Vec<ReviewComment>` with `#[serde(default, skip_serializing_if = "Vec::is_empty")]`; every `OpenSession { .. }` literal in `crates/wai` gets `review_comments: Vec::new()` so the workspace builds.
**Where**: `crates/wai-settings/src/lib.rs`
**Depends on**: T1
**Reuses**: the `OpenSession` field pattern (`snoozed_until`, `done`)
**Requirement**: REV-55

**Done when**:

- [x] `rev_open_session_keeps_review_comments` (two comments survive a JSON round trip) and `rev_open_session_without_review_comments_loads` (an older file loads with none, and an empty list is not written) pass
- [x] Gate check passes: `cargo test -p wai-settings -- rev_`
- [x] Test count: 2 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: save review comments with the open session`

---

### T3: Parse Git's diff

**What**: Add `crates/wai/src/review.rs` (registered with `mod review;` in `main.rs`, holding `pub(crate) mod diff;` for now) and `review/diff.rs` with `Tab`, `ReviewFile { path, old_path, added, removed, body }`, `Body { Rows { rows, truncated }, Unnumbered(rows), Binary }`, `Listing { files, more }` and `parse(lines) -> Listing`: paths from `---`/`+++` and `rename from`/`rename to`, C-quoted paths unquoted, `Binary files … differ` is `Binary`, added and removed counts, rows numbered from each hunk header (current-file numbers for added and unchanged lines, old-file numbers for removed ones); rows kept up to 2,000 per file, then `truncated`; files kept up to 300, the rest counted from their `diff --git` lines into `more`.
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: T2
**Reuses**: `chat::edits::DiffRow`
**Requirement**: REV-22, REV-23, REV-69, REV-70, REV-71, REV-72, REV-73

**Done when**:

- [x] `review::diff::tests::rev_parse_numbers_new_and_old_lines`, `rev_parse_counts_added_and_removed`, `rev_parse_reads_renames`, `rev_parse_unquotes_paths` (a space, a quote, an accent), `rev_parse_marks_binary_files`, `rev_parse_deleted_file_is_all_removed`, `rev_parse_cuts_a_file_at_2000_lines` and `rev_parse_keeps_300_files_and_counts_the_rest` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 9 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: parse git's diff into review files`

---

### T4: Untracked files as added

**What**: `added_file(path, bytes, size) -> ReviewFile`: every line added and numbered from 1, cut at 2,000 rows; a file over 10 MB (its bytes not read) or with a NUL in its first 8,000 bytes is `Binary`.
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: T3
**Reuses**: T3's row building
**Requirement**: REV-20, REV-27, REV-69, REV-70

**Done when**:

- [x] `review::diff::tests::rev_added_file_is_all_added`, `rev_added_file_over_10_mb_is_binary`, `rev_added_file_with_a_nul_is_binary` and `rev_added_file_cuts_at_2000_lines` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 13 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: show untracked files as added in review`

---

### T5: This Turn

**What**: `this_turn(items, root, read) -> Listing`: the newest turn that edited files (the running turn included, read from its completed tool diffs, since it has no `ChatItem::Edits` yet), each diff through `bounded_diff`; where `only_on_lines` finds the new text exactly once in the file `read` returns, rows numbered from that line; else `Body::Unnumbered` (the pane shows `CHANGED`). Paths relative to `root`.
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: T4
**Reuses**: `chat::edits::{bounded_diff, only_on_lines, diff_rows, CHANGED}`, the turn split in `chat/edits.rs:60-100`
**Requirement**: REV-19, REV-24, REV-25

**Done when**:

- [x] `review::diff::tests::rev_this_turn_shows_the_newest_editing_turn` (a later turn without edits leaves the earlier one shown), `rev_this_turn_includes_the_running_turn`, `rev_this_turn_numbers_from_the_current_file` and `rev_this_turn_unnumbered_when_the_text_moved` (text found 0 or 2 times) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 17 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: collect the newest turn's edits for review`

---

### T6: Layout with comments

**What**: `layout(listing, comments, open_box) -> Vec<Item>`: each file's header and rows; a comment's card after the added or unchanged row whose current number is the comment's `end`; a comment whose line is not in its file's rows after that file's last row; a comment whose file is not listed under its path in a "Not in this diff" section after the last file; the open box after its line; "Open file to see all" after a cut file, "Binary file changed" for a binary one, `CHANGED` for an unnumbered one, "<N> more files not shown" at the end when `more > 0`.
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: T5
**Reuses**: `wai_settings::ReviewComment`
**Requirement**: REV-43, REV-52, REV-53, REV-54, REV-69, REV-70, REV-71

**Done when**:

- [x] `review::diff::tests::rev_layout_puts_a_card_under_the_last_line_of_its_range`, `rev_layout_puts_a_missing_line_after_the_file`, `rev_layout_lists_missing_files_under_not_in_this_diff`, `rev_layout_adds_open_file_to_see_all`, `rev_layout_says_binary_file_changed` and `rev_layout_says_more_files_not_shown` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 23 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: lay out review rows with their comments`

---

### T7: The message

**What**: `message(comments) -> String`: comments sorted by path, then first line; each as `File: <path>`, `Line: <n>` or `Lines: <a>-<b>`, `User comment: "<text>"` on their own lines, a blank line between comments; `\`, `"`, CR and LF in the text written `\\`, `\"`, `\r`, `\n`.
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: None - starts once Phase 1 is done
**Reuses**: none
**Requirement**: REV-59, REV-60, REV-61

**Done when**:

- [x] `review::diff::tests::rev_message_lists_file_lines_and_text`, `rev_message_sorts_by_path_then_line` and `rev_message_escapes_text` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 26 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: format review comments as one message`

---

### T8: The three bases

**What**: Extract `default_branch(root, current)` from `git::repo` (which keeps calling it) and add `ReviewBase { root, has_head, default, merge_base }` and `review_base(dir) -> Option<ReviewBase>`: `None` outside Git; `root` the top level even from a subfolder; `merge_base` from `merge-base HEAD origin/<default>` when that ref exists, else `merge-base HEAD <default>`, `None` when they share no commit. Every Review Git process gets `GIT_OPTIONAL_LOCKS=0`.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T7
**Reuses**: `git::command`, `git.rs:97-118`, `git::tests::repo_with`
**Requirement**: REV-21, REV-26, REV-27, REV-28

**Done when**:

- [x] `git::tests::rev_review_base_outside_git_is_none`, `rev_review_base_without_commits`, `rev_review_base_prefers_origin_default`, `rev_review_base_falls_back_to_the_local_default`, `rev_review_base_unrelated_history_has_no_merge_base` and `rev_review_base_from_a_subfolder_is_the_top_level` pass
- [x] The existing `git::tests::` pass unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_ git::`
- [x] Test count: 32 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: find the review bases of a repository`

---

### T9: Review words

**What**: In `review/diff.rs`: `status(n)` ("Reviewing N changed files" / "Reviewing 1 changed file"), `footer(n)` ("N comments, sent as one message" / "1 comment, …"), `send_label(n, agent)` ("Send N Comments to <agent>" / "Send 1 Comment to <agent>"), `discard_question(n)` ("Discard N comments?" / "Discard 1 comment?"), `tab_label(tab, default)` ("This Turn", "Uncommitted", "Against <default>"), `empty(tab, default)` (REV-29's three sentences), `disabled(tab, base)` ("Not a Git repository", "No commits yet", "No common commit with <default>"), `title(file)` ("<old> → <new>" for a rename) and `range_words(start, end)` ("Line 16" / "Lines 58 to 60").
**Where**: `crates/wai/src/review/diff.rs`
**Depends on**: T8
**Reuses**: `git::ReviewBase`
**Requirement**: REV-12, REV-15, REV-26, REV-27, REV-28, REV-29, REV-44, REV-57, REV-66, REV-73

**Done when**:

- [x] `review::diff::tests::rev_status_words_count_files`, `rev_footer_and_send_words_count_comments`, `rev_discard_question_counts_comments`, `rev_tab_labels_name_the_default_branch`, `rev_empty_words_per_tab`, `rev_disabled_tabs_say_why`, `rev_rename_title_reads_old_arrow_new` and `rev_card_range_words` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 40 `rev_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: add the review pane's words`

---

### T10: Diff, untracked files and counts

**What**: `diff_tab(root, base) -> Result<Listing, String>`: spawns `git -c core.bigFileThreshold=10m -c core.quotePath=false diff --no-color --no-ext-diff --no-textconv -M <base>`, feeds its stdout line by line to `parse`, then adds `untracked(root)` through `added_file` (an unreadable file skipped), the whole listing held to 300 files with `more`; with no commits there is no diff run and every file `untracked` returns is added. `untracked(root)`: `ls-files --others --exclude-standard -z`, with no commits `ls-files --cached --others --exclude-standard -z`. `tab_count(root, base)`: `diff --name-only -z -M <base>` plus the untracked count. Errors carry Git's first non-empty stderr line; `git::run` is unchanged.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T9
**Reuses**: `git::command`, `review::diff::{parse, added_file}`
**Requirement**: REV-15, REV-20, REV-21, REV-27, REV-31, REV-70, REV-71

**Done when**:

- [x] `git::tests::rev_uncommitted_lists_staged_unstaged_and_untracked`, `rev_untracked_skips_ignored_files`, `rev_against_uses_the_merge_base_with_origin_default` (a branch commit shows, a later default-branch commit does not), `rev_no_commits_lists_every_file_as_added`, `rev_tracked_file_over_10_mb_is_binary`, `rev_diff_tab_keeps_300_files_and_counts_the_rest`, `rev_tab_count_matches_the_listing`, `rev_diff_error_is_the_first_stderr_line`, `rev_subfolder_session_lists_repository_relative_paths` and `rev_paths_with_spaces_and_accents` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- rev_`
- [x] Test count: 50 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: read a review tab's diff from git`

---

### T11: One send path for the composer and Review

**What**: Extract the composer's send branch (`chat/input.rs:398-417`: prompt when idle, steer when the agent steers, else queue) into `ChatSession::deliver(message, cx)`; the composer calls it.
**Where**: `crates/wai/src/chat/input.rs`
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `send_message`, `steer`, `queued`
**Requirement**: REV-63

**Done when**:

- [x] `chat::view::tests::rev_deliver_prompts_steers_or_queues` passes (idle: a prompt; in a turn with `--steering`: steered; in a turn without: queued)
- [x] The existing `chat::view::tests::message_sent_during_a_turn_steers_it`, `steer_without_a_turn_sends_a_prompt` and `messages_sent_during_a_turn_queue_until_it_ends` pass unchanged
- [x] Gate check passes: `Run wai`
- [x] Test count: 51 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `refactor: send composer messages through one deliver path`

---

### T12: Comments on the session

**What**: `ChatSession.review_comments`, `set_comments(list, cx)` emitting `ChatEvent::CommentsChanged`, and `can_send_comments()`: false while starting, while an approval or a question waits, in error, or in the terminal.
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T11
**Reuses**: `is_starting`, the session's status (`view.rs:425-440`)
**Requirement**: REV-55, REV-64

**Done when**:

- [x] `chat::view::tests::rev_set_comments_emits_comments_changed` and `rev_send_is_refused_while_the_session_cannot_take_it` (starting, `--ask-permission` card open, `--ask-question` card open, `--crash-after` error, in the terminal; idle allows it) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 53 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: keep review comments on the chat session`

---

### T13: Send the comments

**What**: `send_comments(window, cx) -> bool`: nothing when there are no comments or `!can_send_comments()`; takes the comments at once (a second call finds none) and sends `review::diff::message` through `deliver`; a loaded session's comments are gone once the message is in the transcript or the queue; an unloaded session gets the message as `after_load` and `load_restored`, and a failed load puts the comments back.
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T12
**Reuses**: `deliver`, `prompt_text`/`after_load` (`chat/input.rs:533`, `chat/view.rs:1335`), `load_restored`
**Requirement**: REV-59, REV-62, REV-63, REV-65, REV-68

**Done when**:

- [x] `chat::view::tests::rev_send_comments_prompts_one_message` (the user message reads the formatted text), `rev_comments_leave_once_the_message_is_sent`, `rev_send_during_a_turn_steers_or_queues`, `rev_send_loads_an_unloaded_session_first`, `rev_failed_load_keeps_the_comments` and `rev_second_send_finds_no_comments` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 59 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: send a session's review comments as one message`

---

### T14: The Review pane's shell

**What**: `ReviewPane::new(session, window, cx)`, `set_session`, the header "Review" with a × button (tooltip and name "Close Review, ⌘⌥R") emitting `ReviewEvent::Close`, and "Open a session to review its changes." with no session; `enum ReviewEvent { Close, OpenFile { path, line }, Discard }`.
**Where**: `crates/wai/src/review.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: the editor pane's header, `campo` icon buttons, `aurora` roles
**Requirement**: REV-06, REV-10

**Done when**:

- [x] `review::tests::rev_no_session_reads_open_a_session` and `rev_close_button_emits_close` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 61 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add the review pane`

---

### T15: The ToggleReview action

**What**: `ToggleReview` in `actions!` and `("secondary-alt-r", ToggleReview, workspace)` in `bind_keys`.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T14
**Reuses**: `ToggleBrowser` (`app.rs:37,117`)
**Requirement**: REV-05

**Done when**:

- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `feat: bind cmd-alt-r to toggle review`

---

### T16: Review in the workspace

**What**: `Pane::Review(Entity<ReviewPane>)` and its render arm, `toggle_review`, `review()`; opening takes the first empty pane, else a new pane at the right end while there are fewer than 4, else the last pane that is not focused; at most one; `ReviewEvent::Close` drops it; `save_state` skips it and `restore` never makes one.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T15
**Reuses**: `toggle_browser` (`workspace.rs:3048`), `editor_pane`/`show_browser` placement, `drop_pane`
**Requirement**: REV-05, REV-07, REV-08, REV-11

**Done when**:

- [x] `workspace::tests::rev_cmd_alt_r_toggles_review`, `rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused`, `rev_only_one_review_pane`, `rev_close_button_closes_review` and `rev_review_is_closed_after_relaunch` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 66 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: open and place the review pane in the workspace`

---

### T17: Review follows the focused session

**What**: `focus_history: Vec<WeakEntity<ChatSession>>`, pushed in `focus_pane` for a session pane; `reviewed_session(cx)`: the newest one still open; Review gets it on opening, on every focus change and when its session ends.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T16
**Reuses**: `focus_pane` (`workspace.rs:1757`)
**Requirement**: REV-09, REV-10

**Done when**:

- [x] `workspace::tests::rev_review_follows_the_focused_session` and `rev_review_falls_back_when_its_session_ends` (to the previously focused session, then to "Open a session to review its changes.") pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 68 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let review follow the focused session`

---

### T18: The tabs

**What**: The three tabs with `tab_label` and the count from `tab_count` (This Turn's from `this_turn`), Uncommitted selected when the session is in Git, a click shows that tab's diff, `set_session` keeps the tab unless it is disabled for the new session (then This Turn), disabled tabs carry `disabled`'s tooltip.
**Where**: `crates/wai/src/review.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: `git::{review_base, tab_count}`, `review::diff::{this_turn, tab_label, disabled}`, the segmented tabs of the Sessions panel
**Requirement**: REV-15, REV-16, REV-17, REV-18, REV-26, REV-27, REV-28

**Done when**:

- [x] `review::tests::rev_tabs_show_their_file_counts`, `rev_review_opens_on_uncommitted`, `rev_picking_a_tab_shows_its_diff`, `rev_switching_session_keeps_the_tab_or_falls_back`, `rev_outside_git_selects_this_turn_and_disables_the_rest`, `rev_no_commits_lists_all_files_and_disables_against` and `rev_unrelated_history_disables_against` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 75 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the review tabs with their counts`

---

### T19: Loading, empty, error and one run at a time

**What**: `refresh`: a 300 ms settle, then one Git run on the background executor; a refresh during a run marks one pending run after it; a result for a session no longer shown is dropped; an unchanged result redraws nothing. "Loading changes…" until a tab's first result, `empty` when it lists nothing, "Could not read the changes: <line>" when Git fails.
**Where**: `crates/wai/src/review.rs`
**Depends on**: T18
**Reuses**: `git::diff_tab`, `review::diff::empty`
**Requirement**: REV-29, REV-30, REV-31, REV-35

**Done when**:

- [x] `review::tests::rev_first_load_reads_loading_changes`, `rev_empty_tabs_read_their_words`, `rev_git_failure_reads_its_first_error_line`, `rev_refreshes_coalesce_into_one_run` (five refreshes during a run make two runs) and `rev_stale_result_is_dropped` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 80 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: load review diffs one run at a time`

---

### T20: The diff list

**What**: A gpui `list` of `layout`'s items: the file card header (`title` and "+A −R"), rows with number, sign and text in the chat diff's look (row height, gutter widths, `aurora::ok`/`erro` tints, mono font, `terminal_view::ground` card), long lines wrapped, "Binary file changed", `CHANGED`, "Open file to see all" (emits `ReviewEvent::OpenFile`) and "<N> more files not shown".
**Where**: `crates/wai/src/review.rs`
**Depends on**: T19
**Reuses**: `DiffView::render` (`chat/permission.rs:142-260`), gpui `ListState` as in `sidebar.rs`
**Requirement**: REV-22, REV-23, REV-37, REV-69, REV-70, REV-71, REV-72, REV-73

**Done when**:

- [x] `review::tests::rev_file_header_reads_path_and_counts`, `rev_rows_show_number_sign_and_text`, `rev_long_lines_wrap`, `rev_binary_file_reads_binary_file_changed`, `rev_305_files_show_300_and_more_files_not_shown` and `rev_open_file_to_see_all_emits_open_file` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 86 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draw the review diff`

---

### T21: Refresh and Open File from the workspace

**What**: The reviewed session's `ChatEvent::TurnEnded` refreshes Review; `disk_changed` refreshes it when `touches_under(batch, reviewed folder)`, ignoring a batch only under `.git/` other than `HEAD`, `refs/` and `packed-refs`; `ReviewEvent::OpenFile` calls `open_file(path, Some(line))`. A closed Review leaves nothing that runs Git.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T20
**Reuses**: `disk_changed` (`workspace.rs:1087`), `touches_under` (`workspace.rs:261`), `open_file` (`workspace.rs:4140`), the session subscription (`workspace.rs:1567`)
**Requirement**: REV-32, REV-33, REV-34, REV-74

**Done when**:

- [x] `workspace::tests::rev_turn_end_refreshes_review`, `rev_file_change_shows_within_two_seconds`, `rev_git_internal_changes_do_not_refresh`, `rev_closed_review_runs_no_git` (the pane is released and a file change after closing reaches no pane) and `rev_open_file_to_see_all_opens_the_editor` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 91 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: refresh review on turn ends and file changes`

---

### T22: The gutter "+" and line ranges

**What**: With the pointer on an added or unchanged row with a number, a "+" in its gutter named "Comment on line <n>"; a click opens the box under the line; a drag over the numbers within one file highlights its added and unchanged rows from the first to the last and opens the box under the last; nothing on removed rows or rows with no number.
**Where**: `crates/wai/src/review.rs`
**Depends on**: None - starts once Phase 5 is done
**Reuses**: `aurora::accent` for the "+" and the range tint
**Requirement**: REV-38, REV-39, REV-40, REV-46

**Done when**:

- [x] `review::tests::rev_hover_shows_comment_plus_on_numbered_lines`, `rev_plus_opens_the_box_under_the_line`, `rev_drag_selects_a_range_and_opens_the_box_under_the_last` and `rev_no_gesture_on_removed_or_unnumbered_lines` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 95 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: start review comments from the gutter`

---

### T23: The comment box

**What**: A multi-line `InputState` with the hint "⌘↩ adds it", Cancel and Add Comment; Add Comment disabled and ⌘↩ ignored while the text is blank; adding calls `set_comments` with the new comment and closes the box; Cancel or Escape closes it unsaved; a box holding text blocks another, an empty one gives way to the new one; while a box is open a refresh result waits and applies when it closes.
**Where**: `crates/wai/src/review.rs`
**Depends on**: T22
**Reuses**: the composer's `InputState`, `campo` buttons
**Requirement**: REV-36, REV-41, REV-42, REV-43, REV-45, REV-47, REV-48

**Done when**:

- [x] `review::tests::rev_box_shows_field_hint_and_buttons`, `rev_blank_box_cannot_add`, `rev_add_shows_the_card_under_the_last_line`, `rev_cancel_and_escape_close_without_saving`, `rev_box_with_text_blocks_another`, `rev_empty_box_gives_way_to_a_new_one` and `rev_open_box_holds_the_refresh` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 102 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add review comments from a comment box`

---

### T24: Comment cards

**What**: The card: "You", `range_words`, Edit Comment and Delete Comment buttons (pencil and trash icons, named), the text; Edit opens the box with the text, "⌘↩ saves it", Cancel and Save; Save replaces the text; Delete removes the comment at once; cards follow `layout` in every tab.
**Where**: `crates/wai/src/review.rs`
**Depends on**: T23
**Reuses**: `review::diff::{layout, range_words}`, T23's box
**Requirement**: REV-44, REV-49, REV-50, REV-51, REV-52, REV-53, REV-54

**Done when**:

- [x] `review::tests::rev_card_shows_you_lines_and_buttons`, `rev_edit_opens_the_box_with_the_text`, `rev_saved_edit_shows_the_new_text`, `rev_delete_removes_the_comment` and `rev_comments_show_in_every_tab_with_their_line` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 107 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show, edit and delete review comment cards`

---

### T25: The footer

**What**: While the session has comments: `footer(n)`, Discard (emits `ReviewEvent::Discard`) and Send with `send_label(n, agent name)`, disabled while `!can_send_comments()`, its click calling `send_comments`; no footer without comments.
**Where**: `crates/wai/src/review.rs`
**Depends on**: T24
**Reuses**: `campo` buttons (primary Send), `review::diff::{footer, send_label}`
**Requirement**: REV-57, REV-58, REV-64, REV-68

**Done when**:

- [x] `review::tests::rev_footer_counts_and_names_the_agent`, `rev_no_comments_no_footer`, `rev_send_is_disabled_while_the_session_cannot_take_it` and `rev_double_send_sends_one_message` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 111 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: send or discard review comments from the footer`

---

### T26: Discard and keeping comments

**What**: `ReviewEvent::Discard` asks `confirm` with `discard_question(n)`, Cancel and Discard, and a confirmed Discard calls `set_comments(vec![])`; `ChatEvent::CommentsChanged` runs `save_state`, which writes each session's `review_comments`; `restore` puts them back on the session; ending a session drops its `OpenSession` and its comments.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T25
**Reuses**: `Workspace::confirm` (`workspace.rs:4017`), `save_state`, `restore` (`workspace.rs:1155`)
**Requirement**: REV-55, REV-56, REV-66, REV-67

**Done when**:

- [x] `workspace::tests::rev_discard_asks_with_the_count`, `rev_confirmed_discard_deletes_the_comments`, `rev_comments_survive_close_tab_switch_and_relaunch` and `rev_ending_the_session_drops_its_comments` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 115 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: keep review comments across relaunches`

---

### T27: The Review button

**What**: `tb_button("topbar-review", Lucide::GitCompare, "Show/Hide Review (⌘⌥R)", review open, cx)` between Search and the Inspector button, dispatching `ToggleReview`, gated by `shown("wai.review-toggle")`; the hide list gets `("wai.review-toggle", "Review")`.
**Where**: `crates/wai/src/topbar.rs`
**Depends on**: None - starts once Phase 6 is done
**Reuses**: `tb_button`, `own_items`, the hide list `own` (`topbar.rs:74,327,360`)
**Requirement**: REV-03, REV-04, REV-06, REV-14

**Done when**:

- [x] `topbar::tests::rev_review_button_sits_between_search_and_inspector`, `rev_review_button_is_pressed_while_open`, `rev_close_button_and_pressed_button_close_review` and `rev_hidden_review_button_keeps_the_shortcut` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 119 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add the review button to the toolbar`

---

### T28: The toolbar reads the reviewed session

**What**: With the Review pane focused, the toolbar describes the reviewed session; `status_words` reads `review::diff::status(n)` when the toolbar's session is the reviewed one, Active, neither working nor waiting on the user, and the shown tab lists `n ≥ 1` files; otherwise the session's own words.
**Where**: `crates/wai/src/topbar.rs`
**Depends on**: T27
**Reuses**: `status_words` (`topbar.rs:46`), `ReviewPane::count`
**Requirement**: REV-12, REV-13

**Done when**:

- [x] `topbar::tests::rev_status_reads_reviewing_n_changed_files` (1 and 3 files), `rev_status_keeps_the_sessions_words_while_busy` (working, an approval waiting, in error) and `rev_review_focused_toolbar_describes_the_reviewed_session` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 122 `rev_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the review status in the toolbar`

---

### T29: Design system entries

**What**: The capsule's Review button under Layout; the headings `Review diff`, `Comment box`, `Comment card` and `Review footer` under Components, each with its roles, sizes and states.
**Where**: `docs/design-system.md`
**Depends on**: T28
**Reuses**: the doc's "Round D additions" style
**Requirement**: REV-75

**Done when**:

- [x] `Review button` and the four headings are in the doc
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: add the review pane to the design system`

---

### T30: Capture trigger for the Review screen

**What**: `WAI_SHOT_REVIEW=1` in `screenshot()`: a session titled "Theme import from Zed" whose folder is a throwaway repository with three changed files, Review open on Uncommitted with two saved comments (one on a range), an open box with text and the footer, as in `captures/r04-review-light.png`.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T29
**Reuses**: `screenshot()` (`app.rs:431`), `WAI_SHOT_PALETTE` for the dark theme, `WAI_SHOT_SIZE=1512x982`
**Requirement**: REV-01, REV-02

**Done when**:

- [x] `.specs/features/review-pane/captures/r04-review-light.running.png` and `.specs/features/review-pane/captures/r04-review-dark.running.png` saved at 1512x982 from the screenshot build
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add a capture trigger for the review screen`

---

## Checks

### P1: Open Review beside the session

**C1** - Clicking the Review button opens the Review pane beside the session, as in `captures/r04-review-light.png` (REV-01, AC 1)
Proof: browser captures/r04-review-light.running.png

**C2** - The dark theme draws the Review pane as in `captures/r04-review-dark.png` (REV-02, AC 2)
Proof: browser captures/r04-review-dark.running.png

**C3** - The capsule holds the Review button between Search and the Inspector button, with the git-compare icon and the tooltip "Show/Hide Review (⌘⌥R)" (REV-03, AC 3)
Proof: run wai | topbar::tests::rev_review_button_sits_between_search_and_inspector ... ok

**C4** - The Review button is drawn pressed while Review is open, and not while it is closed (REV-04, AC 4)
Proof: run wai | topbar::tests::rev_review_button_is_pressed_while_open ... ok

**C5** - ⌘⌥R opens a closed Review and closes an open one (REV-05, AC 5)
Proof: run wai | workspace::tests::rev_cmd_alt_r_toggles_review ... ok

**C6** - The pane's × ("Close Review, ⌘⌥R") and the pressed Review button each close Review (REV-06, AC 6)
Proof: run wai | topbar::tests::rev_close_button_and_pressed_button_close_review ... ok

**C7** - Review takes the first empty pane, else a new pane at the right end under 4 panes, else the last pane that is not focused (REV-07, AC 7)
Proof: run wai | workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused ... ok

**C8** - Opening Review twice leaves one Review pane (REV-08, AC 8)
Proof: run wai | workspace::tests::rev_only_one_review_pane ... ok

**C9** - Focusing a pane with another session shows that session's changes in Review (REV-09, AC 9)
Proof: run wai | workspace::tests::rev_review_follows_the_focused_session ... ok

**C10** - With no session shown, Review reads "Open a session to review its changes." (REV-10, AC 10)
Proof: run wai | review::tests::rev_no_session_reads_open_a_session ... ok

**C11** - After a relaunch Review is closed (REV-11, AC 11)
Proof: run wai | workspace::tests::rev_review_is_closed_after_relaunch ... ok

**C12** - With Review on an idle Active session whose tab lists N files, the activity viewer reads "Reviewing N changed files", and "Reviewing 1 changed file" for one (REV-12, AC 12)
Proof: run wai | topbar::tests::rev_status_reads_reviewing_n_changed_files ... ok

**C13** - While the reviewed session works, waits on the user or is in error, the activity viewer shows the session's own words (REV-13, AC 13)
Proof: run wai | topbar::tests::rev_status_keeps_the_sessions_words_while_busy ... ok

**C14** - Hiding "Review" in the hide menu removes the button and ⌘⌥R still toggles Review (REV-14, AC 14)
Proof: run wai | topbar::tests::rev_hidden_review_button_keeps_the_shortcut ... ok

### P1: Three diffs of the session

**C15** - The tabs read "This Turn", "Uncommitted" and "Against <default branch>", each with its file count (REV-15, AC 1)
Proof: run wai | review::tests::rev_tabs_show_their_file_counts ... ok

**C16** - Review opens on Uncommitted for a session in a Git repository (REV-16, AC 2)
Proof: run wai | review::tests::rev_review_opens_on_uncommitted ... ok

**C17** - Picking a tab shows that tab's diff (REV-17, AC 3)
Proof: run wai | review::tests::rev_picking_a_tab_shows_its_diff ... ok

**C18** - A new shown session keeps the selected tab, or gets This Turn when the tab is disabled for it (REV-18, AC 4)
Proof: run wai | review::tests::rev_switching_session_keeps_the_tab_or_falls_back ... ok

**C19** - This Turn shows the newest turn that edited files, the running turn included (REV-19, AC 5)
Proof: run wai | review::diff::tests::rev_this_turn_shows_the_newest_editing_turn ... ok

**C20** - Uncommitted lists staged, unstaged and untracked non-ignored files against `HEAD` (REV-20, AC 6)
Proof: run wai | git::tests::rev_uncommitted_lists_staged_unstaged_and_untracked ... ok

**C21** - Against compares the working tree with the merge base of `HEAD` and `origin/<default>`, untracked files included (REV-21, AC 7)
Proof: run wai | git::tests::rev_against_uses_the_merge_base_with_origin_default ... ok

**C22** - Each file shows its path and "+A −R", then its lines with number, sign and text (REV-22, AC 8)
Proof: run wai | review::tests::rev_file_header_reads_path_and_counts ... ok

**C23** - Added and unchanged lines carry current-file numbers, removed lines old-file numbers (REV-23, AC 9)
Proof: run wai | review::diff::tests::rev_parse_numbers_new_and_old_lines ... ok

**C24** - A This Turn edit whose text is found once in the current file carries current-file numbers (REV-24, AC 10)
Proof: run wai | review::diff::tests::rev_this_turn_numbers_from_the_current_file ... ok

**C25** - A This Turn edit whose text is found 0 or 2+ times carries no numbers and reads "File changed since this edit — open it to compare" (REV-25, AC 11)
Proof: run wai | review::diff::tests::rev_this_turn_unnumbered_when_the_text_moved ... ok

**C26** - Outside Git, This Turn is selected and Uncommitted and Against are disabled with "Not a Git repository" (REV-26, AC 12)
Proof: run wai | review::tests::rev_outside_git_selects_this_turn_and_disables_the_rest ... ok

**C27** - With no commits, Uncommitted lists every non-ignored file as added and Against is disabled with "No commits yet" (REV-27, AC 13)
Proof: run wai | review::tests::rev_no_commits_lists_all_files_and_disables_against ... ok

**C28** - When `HEAD` and the default branch share no commit, Against is disabled with "No common commit with <default branch>" (REV-28, AC 14)
Proof: run wai | review::tests::rev_unrelated_history_disables_against ... ok

**C29** - Empty tabs read "No turn has changed files yet.", "No uncommitted changes." and "No changes against <default branch>." (REV-29, AC 15)
Proof: run wai | review::tests::rev_empty_tabs_read_their_words ... ok

**C30** - Until a tab's first diff arrives, Review reads "Loading changes…" (REV-30, AC 16)
Proof: run wai | review::tests::rev_first_load_reads_loading_changes ... ok

**C31** - A Git failure reads "Could not read the changes: <first line of Git's error>" (REV-31, AC 17)
Proof: run wai | review::tests::rev_git_failure_reads_its_first_error_line ... ok

**C32** - The reviewed session's turn end refreshes the counts and the shown diff (REV-32, AC 18)
Proof: run wai | workspace::tests::rev_turn_end_refreshes_review ... ok

**C33** - A file changed under the session's folder shows in Review within 2 seconds (REV-33, AC 19)
Proof: run wai | workspace::tests::rev_file_change_shows_within_two_seconds ... ok

**C34** - While Review is closed nothing runs Git for it (REV-34, AC 20)
Proof: run wai | workspace::tests::rev_closed_review_runs_no_git ... ok

**C35** - Refreshes during a Git run coalesce into one run after it (REV-35, AC 21)
Proof: run wai | review::tests::rev_refreshes_coalesce_into_one_run ... ok

**C36** - While a comment box is open the diff stays, and the refresh applies when it closes (REV-36, AC 22)
Proof: run wai | review::tests::rev_open_box_holds_the_refresh ... ok

**C37** - A line wider than the pane wraps (REV-37, AC 23)
Proof: run wai | review::tests::rev_long_lines_wrap ... ok

### P1: Comment on lines

**C38** - Hovering a numbered added or unchanged line shows a "+" named "Comment on line <n>" (REV-38, AC 1)
Proof: run wai | review::tests::rev_hover_shows_comment_plus_on_numbered_lines ... ok

**C39** - Clicking that "+" opens the comment box under the line (REV-39, AC 2)
Proof: run wai | review::tests::rev_plus_opens_the_box_under_the_line ... ok

**C40** - Dragging over line numbers in one file highlights the added and unchanged lines from first to last and opens the box under the last (REV-40, AC 3)
Proof: run wai | review::tests::rev_drag_selects_a_range_and_opens_the_box_under_the_last ... ok

**C41** - The box shows a text field, "⌘↩ adds it", "Cancel" and "Add Comment" (REV-41, AC 4)
Proof: run wai | review::tests::rev_box_shows_field_hint_and_buttons ... ok

**C42** - With empty or blank text, "Add Comment" is disabled and ⌘↩ adds nothing (REV-42, AC 5)
Proof: run wai | review::tests::rev_blank_box_cannot_add ... ok

**C43** - "Add Comment" or ⌘↩ closes the box and shows the card under the range's last line (REV-43, AC 6)
Proof: run wai | review::tests::rev_add_shows_the_card_under_the_last_line ... ok

**C44** - The card shows "You", "Line <n>" or "Lines <a> to <b>", Edit Comment, Delete Comment and the text (REV-44, AC 7)
Proof: run wai | review::tests::rev_card_shows_you_lines_and_buttons ... ok

**C45** - "Cancel" or Escape closes the box and saves nothing (REV-45, AC 8)
Proof: run wai | review::tests::rev_cancel_and_escape_close_without_saving ... ok

**C46** - Removed lines and lines with no number offer no comment gesture (REV-46, AC 9)
Proof: run wai | review::tests::rev_no_gesture_on_removed_or_unnumbered_lines ... ok

**C47** - While a box holds text, no other box opens (REV-47, AC 10)
Proof: run wai | review::tests::rev_box_with_text_blocks_another ... ok

**C48** - Starting a comment elsewhere closes an empty box and opens the new one (REV-48, AC 11)
Proof: run wai | review::tests::rev_empty_box_gives_way_to_a_new_one ... ok

**C49** - Edit Comment shows the box with the text, "⌘↩ saves it", "Cancel" and "Save" (REV-49, AC 12)
Proof: run wai | review::tests::rev_edit_opens_the_box_with_the_text ... ok

**C50** - A saved edit shows the new text on the card (REV-50, AC 13)
Proof: run wai | review::tests::rev_saved_edit_shows_the_new_text ... ok

**C51** - Delete Comment removes the comment at once (REV-51, AC 14)
Proof: run wai | review::tests::rev_delete_removes_the_comment ... ok

**C52** - A comment shows in every tab whose diff has its file and line (REV-52, AC 15)
Proof: run wai | review::tests::rev_comments_show_in_every_tab_with_their_line ... ok

**C53** - A comment whose line is not in its file's diff shows after that file's last line, keeping its saved number (REV-53, AC 16)
Proof: run wai | review::diff::tests::rev_layout_puts_a_missing_line_after_the_file ... ok

**C54** - A comment whose file is not in the tab shows under its path in "Not in this diff" after the last file (REV-54, AC 17)
Proof: run wai | review::diff::tests::rev_layout_lists_missing_files_under_not_in_this_diff ... ok

**C55** - Comments remain after closing Review, switching tabs and relaunching wai (REV-55, AC 18)
Proof: run wai | workspace::tests::rev_comments_survive_close_tab_switch_and_relaunch ... ok

**C56** - Ending the session drops its comments (REV-56, AC 19)
Proof: run wai | workspace::tests::rev_ending_the_session_drops_its_comments ... ok

### P1: Send all comments in one message

**C57** - With comments, the footer reads "N comments, sent as one message" (or "1 comment, …"), Discard, and "Send N Comments to <agent>" (or "Send 1 Comment to <agent>") (REV-57, AC 1)
Proof: run wai | review::tests::rev_footer_counts_and_names_the_agent ... ok

**C58** - With no comments there is no footer (REV-58, AC 2)
Proof: run wai | review::tests::rev_no_comments_no_footer ... ok

**C59** - Send gives the session one message with `File:`, `Line:`/`Lines: a-b` and `User comment: "…"` per comment, a blank line between (REV-59, AC 3)
Proof: run wai | chat::view::tests::rev_send_comments_prompts_one_message ... ok

**C60** - The message lists comments by path, then first line (REV-60, AC 4)
Proof: run wai | review::diff::tests::rev_message_sorts_by_path_then_line ... ok

**C61** - The message writes `\`, `"`, CR and LF as `\\`, `\"`, `\r`, `\n` (REV-61, AC 5)
Proof: run wai | review::diff::tests::rev_message_escapes_text ... ok

**C62** - Once the message is in the transcript or the queue, the session's comments are gone (REV-62, AC 6)
Proof: run wai | chat::view::tests::rev_comments_leave_once_the_message_is_sent ... ok

**C63** - Send during a turn steers it when the agent steers, else queues the message (REV-63, AC 7)
Proof: run wai | chat::view::tests::rev_send_during_a_turn_steers_or_queues ... ok

**C64** - Send is disabled while the session starts, waits on an approval or a question, is in error or runs in the terminal (REV-64, AC 8)
Proof: run wai | review::tests::rev_send_is_disabled_while_the_session_cannot_take_it ... ok

**C65** - Send to an unloaded session loads it, then sends the message (REV-65, AC 9)
Proof: run wai | chat::view::tests::rev_send_loads_an_unloaded_session_first ... ok

**C66** - Discard asks "Discard N comments?" (or "Discard 1 comment?") with "Cancel" and "Discard" (REV-66, AC 10)
Proof: run wai | workspace::tests::rev_discard_asks_with_the_count ... ok

**C67** - A confirmed Discard deletes the session's comments (REV-67, AC 11)
Proof: run wai | workspace::tests::rev_confirmed_discard_deletes_the_comments ... ok

**C68** - Two quick clicks on Send send one message (REV-68, AC 12)
Proof: run wai | review::tests::rev_double_send_sends_one_message ... ok

### P2: Large and unusual changes

**C69** - A file diff over 2,000 lines shows the first 2,000 and "Open file to see all" (REV-69, AC 1)
Proof: run wai | review::diff::tests::rev_parse_cuts_a_file_at_2000_lines ... ok

**C70** - A binary file, or one over 10 MB, shows its header and "Binary file changed" (REV-70, AC 2)
Proof: run wai | review::tests::rev_binary_file_reads_binary_file_changed ... ok

**C71** - A tab with 305 files shows 300 and "5 more files not shown" (REV-71, AC 3)
Proof: run wai | review::tests::rev_305_files_show_300_and_more_files_not_shown ... ok

**C72** - A deleted file shows all its lines as removed (REV-72, AC 4)
Proof: run wai | review::diff::tests::rev_parse_deleted_file_is_all_removed ... ok

**C73** - A renamed file's header reads "<old path> → <new path>" (REV-73, AC 5)
Proof: run wai | review::diff::tests::rev_rename_title_reads_old_arrow_new ... ok

**C74** - "Open file to see all" opens the file in the editor pane (REV-74, AC 6)
Proof: run wai | workspace::tests::rev_open_file_to_see_all_opens_the_editor ... ok

### P3: Design system entries

**C75** - `docs/design-system.md` lists the Review button in the capsule and describes the review diff, the comment box, the comment card and the review footer (REV-75, AC 1)
Proof: `grep -q "Review button" docs/design-system.md && grep -q "Review diff" docs/design-system.md && grep -q "Comment box" docs/design-system.md && grep -q "Comment card" docs/design-system.md && grep -q "Review footer" docs/design-system.md`

**C76** - With 4 panes and the editor in the last unfocused one, Review takes the pane before it (REV-76, AC 15)
Proof: run wai | workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused ... ok

**C77** - The Discard question reads "They are deleted and not sent." under its title (REV-77, AC 13)
Proof: run wai | workspace::tests::rev_discard_asks_with_the_count ... ok

**C78** - One file over the 300 reads "1 more file not shown" (REV-78, AC 7)
Proof: run wai | review::diff::tests::rev_layout_says_more_files_not_shown ... ok

**C79** - With Review focused, the sidebar still marks the row of the session it shows (REV-79, AC 16)
Proof: run wai | workspace::tests::rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus ... ok

**C80** - The three tabs are equally wide, end before the close button's column and start under the pane's `Review` title (REV-80, AC 24)
Proof: run wai | review::tests::rev_tabs_are_as_wide_as_the_widest_and_sit_left ... ok

**C81** - In a narrow Review the track ends inside the pane, the tabs stay equal and `Against main` can be clicked (REV-81, AC 25)
Proof: run wai | review::tests::rev_tabs_shrink_into_a_narrow_review ... ok

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** none
**Dispatched:** batch 1 (Phase 1, T1-T6) from f9977a6, 2026-12-19 - returned 22028e5; batch 2 (Phases 2-3, T7-T13) from 22028e5, 2026-12-19 - returned fe8ccca (open: a same-size edit of a tracked file over 10 MB still reads as text, REV-70); batch 3 (Phases 4-5, T14-T21) from fe8ccca, 2026-12-19 - returned 12d8e60 (open: with no free pane Review skips Editor panes when taking the last unfocused one, a refinement of REV-07 to show the user); batch 4 (Phase 6, T22-T26) from 12d8e60, 2026-12-19 - returned 90164c5 (T22 holds most of the pane code, T23-T25 add their tests and fixes; Discard dialog body "They are deleted and not sent." is not in the spec); batch 5 (Phase 7, T27-T30) from 90164c5, 2026-12-19 - returned ee96034 (pictures 3024x1766: macOS clamps the window to 883 pt on this display, as in R-01); Verifier and screens sub-agent (round 1) from ee96034, 2026-12-19 - returned F1-F12 and 8 differing rows per picture, fixed in 6fda157..1b522c3 (REV-76 to REV-78 appended); screens sub-agent (round 2) from 1b522c3, 2026-12-19; user decisions on the round-2 differences, 2026-12-20 - fixed in 0c464d9..58ca565 (REV-79 to REV-81 appended); screens sub-agent (round 2, re-judging the rows that differed against those decisions) from 58ca565, 2026-12-20 - returned matches for both pictures (5d7f4cc); independent judge of the new checks C79-C81 from d75c9ee, 2026-12-20
**Walked:** 2026-12-19 at 3a6e733. wai is a native GPUI window, so no browser reaches it. The states come from the screenshot build via `/tmp/shot-review.sh light|dark` (`WAI_SHOT_REVIEW=1`, 1512x982 window request), and the gestures are driven by the window tests in `Run wai`.

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6 → Phase 7

Phase 1:  T1 → T2 → T3 → T4 → T5 → T6
Phase 2:  T7 → T8 → T9 → T10
Phase 3:  T11 → T12 → T13
Phase 4:  T14 → T15 → T16 → T17
Phase 5:  T18 → T19 → T20 → T21
Phase 6:  T22 → T23 → T24 → T25 → T26
Phase 7:  T27 → T28 → T29 → T30
```

Batches for sub-agents (~7 tasks, whole phases): Phase 1 (6) · Phases 2-3 (7) · Phases 4-5 (8) · Phase 6 (5) · Phase 7 (4).
