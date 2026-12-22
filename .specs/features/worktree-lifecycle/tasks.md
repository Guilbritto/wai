# Worktree Lifecycle Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/worktree-lifecycle/design.md`
**Status**: Approved
**Approved**: 2026-12-21 - user: "pode seguir"
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 wt_`
**Run settings**: `cargo test -p wai-settings -- wt_`

Every new test in `crates/wai` and `crates/wai-settings` is named `wt_<what it shows>`, so the `Run` lines select the feature's tests and nothing else (no existing test name contains `wt_`). `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); this worktree builds in its own `target/`, removed with `cargo clean` at the end (then `cargo build --workspace --bins` before the ext_host tests).

Fakes: Git runs for real in temporary repositories (`git::tests::repo_with`, `commit_all`); `gh` is `pr::tests::fake_gh`, a shell script answering from a JSON file the test writes and logging each call; scripts are `sh` one-liners (`touch ready`, `exit 3`, `sleep 30`) run with a short timeout passed in; agents are `wai-fake-agent`. Timers counted in seconds, minutes or hours run on gpui's clock, so tests move it with `advance_clock`. Tests that spawn `sh` or the fake agent are `#[cfg(unix)]`, with their helpers.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only, text sizes through `fonts::ui`), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`), R-03's `tasks.md`; no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Project config (`wai-settings` `worktree.rs`, `edit.rs`) | unit | Every key read and written; missing file and table; bad TOML refused; comments kept | `mod tests` in `crates/wai-settings/src/worktree.rs`, `edit.rs` | `Run settings` |
| State file (`wai-settings` `AppState`) | unit | Round trip of approvals and records; an older file loads; empty values not written | `mod tests` in `crates/wai-settings/src/lib.rs` | `Run settings` |
| Processes (`proc.rs`) | unit | Cancel kills the group; the minutes wording | `mod tests` in `crates/wai/src/proc.rs` | `Run wai` |
| Git (`git.rs`) | integration (temporary repositories) | List with prune, counts, remove without force, branch delete, copy with every pattern rule | `mod tests` in `crates/wai/src/git.rs` | `Run wai` |
| `gh` (`pr.rs` `merged`) | integration (fake `gh`) | Arguments and parse; failure | `mod tests` in `crates/wai/src/pr.rs` | `Run wai` |
| Worktree rules (`worktrees.rs`, pure) | unit | All branches, 1:1 to the words, icons, order and selections of the criteria | `mod tests` in `crates/wai/src/worktrees.rs` | `Run wai` |
| Runner and reads (`worktrees.rs`, I/O) | integration (temporary repositories, fake `gh`, `sh`) | Script env, folder, failure, timeout, cancel; page read; removal; cleanup | `mod tests` in `crates/wai/src/worktrees.rs` | `Run wai` |
| Settings page (`settings_view.rs`, `settings_view/worktrees.rs`) | integration (`#[gpui_kit::test]` + settings window) | Nav, page words, rows, menu, disabled tooltips, fields, notes, switch, popup, events | `mod tests` in each file | `Run wai` |
| Terminals (`terminals.rs`) | integration | A tab in a given folder | `mod tests` in `crates/wai/src/terminals.rs` | `Run wai` |
| Workspace (`workspace.rs`) | integration (workspace window, temporary repositories, fake `gh`, fake agent) | Page read timing, actions, delete, saves, approvals, reload, archive, cleanup | `mod tests` in `crates/wai/src/workspace.rs` | `Run wai` |
| Chat (`chat/model.rs`, `chat/view.rs`, `chat/render.rs`) | unit + integration | Prepare item, script ask in `waiting`, answers, drawing | `mod tests` in each file | `Run wai` |
| Sidebar (`sidebar.rs`) | integration | The waiting-setup row | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Start flow (`start.rs`) | integration (workspace window, temporary repositories, fake agent) | Every prepare criterion end to end | `mod tests` in `crates/wai/src/start.rs` | `Run wai` |
| Inspector (`agents_view.rs`) | integration (workspace window) | Section order, rows, relaunch, absence, agent words | `mod tests` in `crates/wai/src/agents_view.rs` | `Run wai` |
| Screenshot trigger (`app.rs`, `screenshot` feature) | none | build gate only; its output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/design-system.md`) | none | build gate only; a `grep` proof | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Settings, state, process, Git and pure rule tasks | `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_` / `cargo test -p wai-settings -- wt_` |
| Full | Tasks with window, agent, script or `gh` tests | `Run wai` line above (and `Run settings` when `wai-settings` changed) |
| Build | End of each phase, the docs and screenshot tasks | `**Build**` line above, plus the quick or full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.

### Phase 1: Settings, state, processes and Git

```
T1 → T2 → T3 → T4 → T5 → T6 → T7 → T8
```

### Phase 2: Worktree rules, runner and reads

```
T9 → T10 → T11 → T12 → T13 → T14 → T15 → T16
```

### Phase 3: The Worktrees page

```
T17 → T18 → T19 → T20 → T21 → T22 → T23 → T24
```

### Phase 4: Preparing a new worktree

```
T25 → T26 → T27 → T28 → T29 → T30
```

### Phase 5: Inspector, archive and cleanup

```
T31 → T32 → T33 → T34
```

### Phase 6: Design system and pictures

```
T35 → T36
```

---

## Task Breakdown

### T1: Read the project's `[worktree]` table

**What**: `wai_settings::worktree` with `WorktreeConfig { copy, setup, on_archive, remove_on_archive, remove_merged_after_days }` (design's Data Models) and `read(root) -> Result<WorktreeConfig, String>`: `<root>/.wai/settings.toml` through `read_config`; a missing file or table gives the default; a file that does not parse gives its error. `lib.rs` declares `pub mod worktree;`.
**Where**: `crates/wai-settings/src/worktree.rs` (new)
**Depends on**: None
**Reuses**: `read_config` (1 MB cap, parse error words)
**Requirement**: WT-23, WT-46

**Done when**:

- [x] `worktree::tests::wt_reads_the_worktree_table` (all five keys), `wt_missing_file_or_table_is_the_default` and `wt_bad_toml_is_an_error` pass
- [x] Gate check passes: `cargo test -p wai-settings -- wt_`
- [x] Test count: 3 `wt_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: read the project's worktree settings`

---

### T2: Write `[worktree]` keys into the project file

**What**: `Change::WorktreeCopy(Vec<String>)`, `WorktreeSetup(Option<String>)`, `WorktreeOnArchive(Option<String>)`, `WorktreeRemoveOnArchive(bool)`, `WorktreeRemoveMerged(Option<u32>)`; an empty list, `None` or `false` removes the key and an empty `[worktree]` table goes; `write_change` creates the folder it is given when missing.
**Where**: `crates/wai-settings/src/edit.rs`
**Depends on**: T1
**Reuses**: `write_change`, `table`, `set`
**Requirement**: WT-24, WT-27, WT-28, WT-30

**Done when**:

- [x] `edit::tests::wt_writes_worktree_keys_keeping_comments` (a commented file keeps its comments and other keys; `copy = [".env", ".env.local"]`, `setup = "pnpm install"`), `wt_empty_value_removes_the_key` (and the empty table), `wt_creates_the_project_file` (no `.wai` folder before) and `wt_refuses_a_file_that_does_not_parse` (the bytes on disk unchanged) pass
- [x] Gate check passes: `cargo test -p wai-settings -- wt_`
- [x] Test count: 7 `wt_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: write worktree settings into the project file`

---

### T3: Approvals and worktree records in the state file

**What**: `AppState.approved_scripts: BTreeMap<PathBuf, BTreeSet<String>>` and `AppState.worktrees: BTreeMap<PathBuf, WorktreeRecord>` with `WorktreeRecord { from, copied, setup }` and `SetupState { Waiting, Running, Done, Failed, Skipped }`, both `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`.
**Where**: `crates/wai-settings/src/lib.rs`
**Depends on**: T2
**Reuses**: the `hidden_sessions` field pattern (`lib.rs:601`)
**Requirement**: WT-40, WT-50

**Done when**:

- [x] `tests::wt_state_keeps_approvals_and_records` (a JSON round trip) and `tests::wt_state_without_them_loads` (an older file loads; empty maps are not written) pass
- [x] Gate check passes: `cargo test -p wai-settings -- wt_` and `CEF_PATH=$HOME/.local/share/cef cargo build -p wai`
- [x] Test count: 9 `wt_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: keep script approvals and worktree records in the state`

---

### T4: A run the user can stop, and minutes in the timeout

**What**: `proc::run_until(cmd, timeout, stdin, cancel: &AtomicBool)` with `RunError::Cancelled`, killing the group within 50 ms of the flag; `run` calls it with a fresh flag; `timed_out_minutes(Duration) -> String` ("Timed out after 10m"). Existing `RunError` matches gain the new arm.
**Where**: `crates/wai/src/proc.rs`
**Depends on**: T3
**Reuses**: `run`, `kill`
**Requirement**: WT-43, WT-45, WT-55

**Done when**:

- [x] `proc::tests::wt_run_until_stops_on_cancel` (a `sleep 30` child set to cancel at 100 ms ends with `Cancelled` before 1 s) and `wt_timed_out_reads_minutes` (600 s gives "Timed out after 10m") pass
- [x] The existing `proc::tests::` tests pass unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ proc::`
- [x] Test count: 2 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: stop a child process on request`

---

### T5: List worktrees and read where each stands

**What**: `git::worktree_list(root)` (runs `worktree prune`, then `worktree list --porcelain`; `WorktreeEntry { path, branch, main }`, main first, then Git's order; a detached entry has no branch), `uncommitted(path) -> usize` (lines of `status --porcelain`, untracked included), `ahead(root, default, branch) -> usize`, `contains(root, default, branch) -> bool`.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T4
**Reuses**: `command`, `run`, `ok`, `tests::repo_with`, `commit_all`
**Requirement**: WT-04, WT-06, WT-12

**Done when**:

- [x] `git::tests::wt_worktree_list_prunes_and_puts_main_first` (a worktree whose folder was deleted by hand is gone; main, then two linked worktrees in order) and `wt_uncommitted_and_ahead_counts` (4 uncommitted with an untracked file; 2 ahead; 0 ahead and `contains` once merged) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 4 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: list a repository's worktrees with their status`

---

### T6: Remove a worktree and delete a branch

**What**: `git::remove_worktree(root, path)` (`worktree remove <path>`, never `--force`; the error is Git's first line) and `git::delete_branch(root, branch)` (`branch -D`).
**Where**: `crates/wai/src/git.rs`
**Depends on**: T5
**Reuses**: `run`, `first_error_line`
**Requirement**: WT-16, WT-22, WT-57

**Done when**:

- [x] `git::tests::wt_remove_refuses_uncommitted_files` (a worktree with an edited file stays, the error is Git's first line; a clean one with ignored files goes) and `wt_delete_branch_refused_when_checked_out` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 6 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: remove a worktree without force`

---

### T7: Copy untracked and ignored files into a new worktree

**What**: `git::copy_untracked(main, worktree, patterns) -> Vec<String>`: skips absolute patterns and patterns holding `..`; lists the main checkout's untracked and ignored files matching the rest (`ls-files --others -z` with and without `--ignored --exclude-standard`, pathspecs); copies each to the same path, creating folders, never overwriting; returns the copied relative paths, sorted.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T6
**Reuses**: `command`
**Requirement**: WT-34, WT-35

**Done when**:

- [x] `git::tests::wt_copy_copies_matches_without_overwriting` (`.env` ignored and `.env.local` untracked copied; a tracked file never; an existing `.env` in the worktree kept), `wt_copy_skips_absolute_and_parent_patterns` (`/etc/hosts`, `../x` and `a/../../b` copy nothing) and `wt_copy_folder_pattern_copies_its_files` (`config/` copies the files under it) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 9 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: copy a checkout's untracked files into a worktree`

---

### T8: Read merged pull requests with one `gh` call

**What**: `pr::merged(gh, root) -> Result<Vec<MergedPr { number, head, merged_at }>, String>` running `gh pr list --state merged --json number,headRefName,mergedAt --limit 200`; `merged_at` in Unix seconds.
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T7
**Reuses**: `gh_run`, `GH_TIMEOUT`, `tests::fake_gh`
**Requirement**: WT-13, WT-59

**Done when**:

- [x] `pr::tests::wt_merged_reads_one_gh_list` (the logged arguments are exactly that command, once; two PRs parsed) and `wt_merged_fails_when_gh_fails` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 11 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: read a repository's merged pull requests`

---

### T9: Row status, delete rules and the branch rule

**What**: `worktrees.rs` (new; `main.rs` declares `mod worktrees;`) with `RowFacts`; `status_line(row, default, now) -> StatusLine { icon, tone, text }` (WT-06 ladder: uncommitted, merged, ahead, none; a detached row has no merged line), `merged_age(merged_at, now)` ("today", "1 day ago", "<N> days ago"), `delete_block(row) -> Option<String>` (main, then uncommitted, then in use), `delete_title(name)`, `DELETE_BODY`, `branch_goes(contains, pr_merged)`.
**Where**: `crates/wai/src/worktrees.rs` (new)
**Depends on**: None - starts once Phase 1 is done
**Reuses**: `pr::MergedPr`
**Requirement**: WT-06, WT-07, WT-15, WT-17, WT-19, WT-20, WT-21

**Done when**:

- [x] `worktrees::tests::wt_status_line_follows_the_ladder` (each rung, the first that applies; "1 uncommitted file", "4 uncommitted files", "1 commit ahead of main", "No commits ahead of main"; icons and tones), `wt_merged_age_words`, `wt_delete_block_tooltips` ("Git does not allow removing the main worktree.", "Commit or discard its 4 files first", "Commit or discard its 1 file first", "Archive its session first", none), `wt_delete_dialog_words` and `wt_branch_goes_only_when_merged` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 16 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: decide a worktree row's status and delete rules`

---

### T10: Words of the settings fields

**What**: `copy_field(&[String])` (joined by ", "), `parse_copy(&str)` (split on commas, trimmed, empties dropped), `script_note(command, approved) -> Option<Note { icon, tone, text }>` ("Approved by you", "Not approved yet. wai asks before the first run", "Not set"), `CLEANUP_OPTIONS` and `cleanup_label(Option<u32>)` (Never, Right Away, After 1 Day, After 7 Days, After 30 Days, "After <N> Days").
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T9
**Reuses**: None
**Requirement**: WT-23, WT-25, WT-28

**Done when**:

- [x] `worktrees::tests::wt_copy_field_joins_and_parses`, `wt_script_note_words` and `wt_cleanup_labels` (the five options and their values; 14 gives "After 14 Days") pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 19 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: word the worktree settings fields`

---

### T11: Words of the prepare group

**What**: `add_title(name)` ("git worktree add .worktrees/<name> -b wai/<name>"), `step_duration(Duration)` ("0.4s" under 10 s, else `pr::duration`), `copied_title(&[String])` ("Copied `a`, `b` and `c`", "and <N> more", "Copied no files"), `prepare_head(name, steps) -> (String, String)` ("Preparing worktree <name>", "<done> of <total> done"), `failure_text(Failure, output)` ("Exited with code <N>" or "Timed out after 10m", then the last 40 lines; no output gives the first line alone).
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T10
**Reuses**: `pr::duration`, `proc::timed_out_minutes`
**Requirement**: WT-31, WT-33, WT-34, WT-43

**Done when**:

- [x] `worktrees::tests::wt_step_duration_words` (0.4 s, 9.95 s, 45 s, 123 s), `wt_copied_title_words` (0, 1, 2, 3, 5 names), `wt_prepare_head_counts_done` and `wt_failure_text_keeps_the_last_40_lines` (60 lines keep 21 to 60; none keeps the first line only) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 23 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: word the steps of a worktree's preparation`

---

### T12: Rows of the inspector's Worktree section

**What**: `inspector_rows(head, record, home) -> Option<Vec<(&'static str, String)>>`: `None` for a main checkout or no head; Branch and Path always; Path relative to the main checkout when inside it, else `~`-shortened; From, Copied ("<N> file(s)") and Setup only from a record, Copied only when `copied` is set, Setup only when `setup` is set ("Waiting for you", "Running", "Done", "Failed", "Skipped").
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T11
**Reuses**: `git::Head`, `wai_settings::WorktreeRecord`
**Requirement**: WT-47, WT-48, WT-49, WT-51

**Done when**:

- [x] `worktrees::tests::wt_inspector_path_relative_or_home`, `wt_inspector_rows_follow_the_record` (no record: Branch and Path; a record without copy or setup: no Copied or Setup; each SetupState word) and `wt_inspector_none_for_main_or_non_git` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 26 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: decide the inspector's worktree rows`

---

### T13: Which worktrees the cleanup removes

**What**: `cleanup_selection(rows, root, days, now) -> Vec<PathBuf>`: rows inside `<root>/.worktrees/`, clean, unused, whose branch's PR merged at least `days` days before `now`; `None` days selects nothing.
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T12
**Reuses**: `RowFacts`
**Requirement**: WT-58, WT-61

**Done when**:

- [x] `worktrees::tests::wt_cleanup_selection_follows_the_rules` (merged 2 days ago with 1 day: in; with 7 days: out; dirty, used, outside `.worktrees/`, main, unmerged: out; 0 days: merged today in) and `wt_cleanup_never_selects_nothing` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 28 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: select merged worktrees for cleanup`

---

### T14: Run a repository script

**What**: `run_script(command, folder, root, shell, env, timeout, cancel) -> ScriptOutcome { Done(Duration), Failed(String), Cancelled }`: `<shell> -c <command>` (`cmd /C` on Windows; the `shell` setting, else `$SHELL`, else `/bin/sh`), cwd the worktree, the shell environment plus `WAI_ROOT_PATH` and `WAI_WORKTREE_PATH`; `Failed` carries `failure_text`; callers pass `SCRIPT_TIMEOUT` (10 minutes).
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T13
**Reuses**: `proc::run_until`, `failure_text`
**Requirement**: WT-42, WT-43, WT-45, WT-55

**Done when**:

- [x] `worktrees::tests::wt_script_runs_in_the_worktree_with_its_env` (`pwd`, `$WAI_ROOT_PATH` and `$WAI_WORKTREE_PATH` written to a file match), `wt_script_failure_reports_code_and_tail` (`exit 3` after output), `wt_script_timeout_fails` (a 200 ms timeout on `sleep 30`) and `wt_script_cancel_kills_it` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 32 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: run a repository script in a worktree`

---

### T15: Read the Worktrees page

**What**: `read_page(project, gh) -> Page { NotGit | Listed { name, default, rows } }`: `git::repo` for the root and default branch, `worktree_list` (with prune), per row `uncommitted`, `ahead`, and the merged PR matched by branch from one `pr::merged` call (none when `gh` is `None` or fails).
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T14
**Reuses**: `git::repo`, `worktree_list`, `uncommitted`, `ahead`, `pr::merged`
**Requirement**: WT-04, WT-12, WT-13, WT-14

**Done when**:

- [x] `worktrees::tests::wt_read_page_lists_rows_with_their_facts` (main and three linked worktrees; uncommitted, ahead and merged facts), `wt_read_page_without_gh_has_no_merged_line` (no `gh`, and a failing `gh`) and `wt_read_page_outside_git_is_not_git` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 35 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: read a project's worktrees for the settings page`

---

### T16: Remove a worktree and its merged branch; clean up merged ones

**What**: `remove(root, row, default) -> Result<(), String>` (`remove_worktree`, then `delete_branch` only when `branch_goes(contains, merged)`; a branch Git refuses stays); `cleanup_merged(project, gh, days, used, now) -> Vec<String>` (one `pr::merged` call; nothing when it fails; `cleanup_selection`; `remove` each; the removed names).
**Where**: `crates/wai/src/worktrees.rs`
**Depends on**: T15
**Reuses**: `git::remove_worktree`, `delete_branch`, `contains`, `branch_goes`, `cleanup_selection`
**Requirement**: WT-16, WT-17, WT-57, WT-58, WT-59

**Done when**:

- [x] `worktrees::tests::wt_remove_deletes_the_branch_only_when_merged` (merged into main: folder and branch gone; unmerged: folder gone, branch kept; PR merged by squash: branch gone), `wt_cleanup_removes_merged_clean_unused` and `wt_cleanup_without_gh_removes_nothing` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 38 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: remove worktrees and their merged branches`

---

### T17: "This Project" in the Settings nav

**What**: `Section::Worktrees` (title "Worktrees", key `worktrees`, the git branch glyph tile), the `NAV` group `("This Project", &[Section::Worktrees])` after "wai" and before the agent groups; `settings_view.rs` declares `mod worktrees;` and `page` hands the section to `worktrees::page`; `SettingsData.worktrees: WorktreesPage` and `SettingsEvent::{ShowWorktrees, Worktree(WorktreeAction)}` as in the design; selecting the section emits `ShowWorktrees`. `nav_groups_match_the_spec` gains the group.
**Where**: `crates/wai/src/settings_view.rs`
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `Section`, `NAV`, `page` (`settings_view.rs:41, 195, 1875`)
**Requirement**: WT-01, WT-12

**Done when**:

- [x] `settings_view::tests::wt_nav_has_this_project_group` (group order "wai", "This Project", then the agent groups; "Worktrees" with the git branch icon) and `wt_opening_worktrees_asks_for_the_list` pass
- [x] `settings_view::tests::nav_groups_match_the_spec` passes with the new group
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ settings_view::`
- [x] Test count: 40 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add This Project to the settings nav`

---

### T18: The Worktrees page and its rows

**What**: `worktrees::page`: header "Worktrees", the intro with the project name, the Worktrees card (heading with the row count; main row: branch, "Main checkout" tag, `~` path; linked rows: folder name and `status_line` with its icon and tone; a red "Delete" button on merged rows), the three settings cards' frames, the footer note; `NotGit` shows the header and "This project is not a Git repository."; no rows while the read runs.
**Where**: `crates/wai/src/settings_view/worktrees.rs` (new)
**Depends on**: T17
**Reuses**: `card`, `titled`, `setting`, `named`, `status_line`, `aurora` roles, `fonts::ui`
**Requirement**: WT-02, WT-04, WT-05, WT-06, WT-07, WT-14

**Done when**:

- [x] `settings_view::worktrees::tests::wt_page_shows_header_intro_cards_and_note`, `wt_rows_list_main_first_with_count`, `wt_main_row_shows_branch_tag_and_home_path`, `wt_rows_show_their_status_line`, `wt_merged_row_has_a_delete_button` and `wt_page_outside_git_says_so` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 46 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: list worktrees on the settings page`

---

### T19: The row menu and its disabled items

**What**: Each row's actions button ("Actions for <name>") opens Show in Finder, Open in Terminal, Go to Its Session (disabled when unused), a separator, Delete Worktree… (disabled with `delete_block`'s tooltip); the items and the row's "Delete" emit `WorktreeAction::{Reveal, Terminal, GoToSession, Delete}(path)`.
**Where**: `crates/wai/src/settings_view/worktrees.rs`
**Depends on**: T18
**Reuses**: `delete_block`, the popup menu of `campo`
**Requirement**: WT-08, WT-09, WT-11, WT-19, WT-20, WT-21

**Done when**:

- [x] `settings_view::worktrees::tests::wt_row_menu_lists_the_actions`, `wt_show_in_finder_reveals_the_folder` (the event carries the row's path), `wt_go_to_its_session_disabled_when_unused`, `wt_delete_disabled_with_uncommitted_files`, `wt_delete_disabled_on_the_main_checkout` and `wt_delete_disabled_while_a_session_uses_it` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 52 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add the worktree row menu`

---

### T20: The settings cards' fields, notes, switch and popup

**What**: "Copy files" (`copy_field`), "Setup script" and "Archive script" inputs with their `script_note`; "Remove the worktree" switch; Clean Up popup with `CLEANUP_OPTIONS`; Enter or blur emits `WorktreeAction::Save(Change)`; the switch and popup emit at once.
**Where**: `crates/wai/src/settings_view/worktrees.rs`
**Depends on**: T19
**Reuses**: `field`, the inputs' `PressEnter | Blur` commit (`settings_view.rs:850`), `parse_copy`, `script_note`, `cleanup_label`
**Requirement**: WT-23, WT-25, WT-27, WT-28

**Done when**:

- [x] `settings_view::worktrees::tests::wt_fields_show_the_config`, `wt_script_fields_show_their_note`, `wt_switch_and_popup_show_the_config` (14 shows "After 14 Days") and `wt_fields_emit_their_change` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_`
- [x] Test count: 56 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: edit the project's worktree settings on the page`

---

### T21: Open a terminal tab in a given folder

**What**: `open_terminal_in(cwd, window, cx)`; `open_terminal` calls it with the project folder.
**Where**: `crates/wai/src/terminals.rs`
**Depends on**: T20
**Reuses**: `open_terminal` (`terminals.rs:213`)
**Requirement**: WT-10

**Done when**:

- [x] `terminals::tests::wt_open_terminal_in_a_folder` passes and the existing `terminals::tests::` pass unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ terminals::`
- [x] Test count: 57 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: open a terminal tab in a chosen folder`

---

### T22: Reading the page and its actions in the workspace

**What**: `ShowWorktrees` runs `read_page` on a background thread and sets `SettingsData.worktrees`; `used` from the open sessions' `head.root`; `Reveal` calls `cx.reveal_path`; `Terminal` calls `open_terminal_in`; `GoToSession` closes Settings and shows the most recently active open session in that worktree.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T21
**Reuses**: `open_settings` event handling (`workspace.rs:4765`), `read_page`, `open_terminal_in`
**Requirement**: WT-10, WT-11, WT-12

**Done when**:

- [x] `workspace::tests::wt_page_lists_within_two_seconds`, `wt_open_in_terminal_opens_a_tab_in_the_worktree` and `wt_go_to_its_session_shows_the_session` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 60 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: read worktrees and run their actions from settings`

---

### T23: Delete a worktree from the page

**What**: `Delete(path)` opens `confirm(delete_title, DELETE_BODY, "Delete", …)`; confirming runs `worktrees::remove` off the UI thread, drops the record, reads the page again; a refusal shows `toast::fail("Could not delete <name>")` with Git's first line.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T22
**Reuses**: `confirm` (`workspace.rs:4323`), `worktrees::remove`, `campo::toast::fail`
**Requirement**: WT-15, WT-16, WT-18, WT-22

**Done when**:

- [x] `workspace::tests::wt_delete_asks_with_the_dialog_words`, `wt_delete_removes_the_worktree_and_row`, `wt_delete_cancel_changes_nothing` and `wt_refused_delete_shows_a_toast` (a file made untracked after the read) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 64 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: delete a worktree from settings`

---

### T24: Save the project's settings, approve on save, reload on change

**What**: Workspace fields `approved_scripts` and `worktree_records`, loaded from and saved to the state; `script_approved(main, command)`, `approve_script(main, command)`, `record_worktree(root, record)`, `drop_record(root)`. `Save(change)` writes through `write_change(<project>/.wai, …)`; a saved Setup or Archive command is approved for the project's main checkout; a write error shows a toast and the page shows the file's value; `disk_changed` on `<project>/.wai/settings.toml` re-reads `[worktree]` into the page; a file that does not parse shows a toast.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T23
**Reuses**: `write_change`, `worktree::read`, `disk_changed`/`sync_settings_view` (`workspace.rs:1147`), `save_state`
**Requirement**: WT-24, WT-26, WT-27, WT-28, WT-29, WT-30

**Done when**:

- [x] `workspace::tests::wt_enter_writes_the_project_file`, `wt_saving_a_script_approves_it`, `wt_switch_writes_remove_on_archive`, `wt_popup_writes_remove_merged_after_days`, `wt_disk_change_shows_within_two_seconds` and `wt_bad_project_file_shows_a_toast` (the bytes on disk unchanged) pass
- [x] Gate check passes: `Run wai` and `Run settings`
- [x] Test count: 70 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: save worktree settings and approve typed scripts`

---

### T25: The prepare item and the script question in the model

**What**: `ChatItem::Prepare(Prepare { name, steps })` with `PrepStep { title, code, state, meta, output }`; `ChatItem::ScriptAsk(ScriptAsk { kind, agent, command, block })`; `ChatModel::ask_script` puts it in `waiting` and sets `NeedsYou`; `answer_script` removes it, closes it into an answered line and restores the state.
**Where**: `crates/wai/src/chat/model.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: `waiting`, `TurnState::NeedsYou`, `push`
**Requirement**: WT-31, WT-37, WT-38

**Done when**:

- [x] `chat::model::tests::wt_script_ask_needs_you_until_answered` and `wt_prepare_steps_update_in_place` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ chat::model::`
- [x] Test count: 72 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: model a worktree's preparation and script question`

---

### T26: The session's prepare and question API

**What**: `ChatSession::prepare(name) -> usize`, `prepare_step`, `set_prepare_step`, `ask_script(ask, oneshot::Sender<ScriptChoice>)`, `answer_script(choice)` (sends and closes the card), `preparing: bool`; a stop drops the sender.
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T25
**Reuses**: `update_model`, `sync_rows`, `StopStart`
**Requirement**: WT-39, WT-40, WT-41, WT-44, WT-45

**Done when**:

- [x] `chat::view::tests::wt_answer_script_sends_the_choice` and `wt_stop_drops_the_question` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ chat::view::`
- [x] Test count: 74 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let a session ask before running a script`

---

### T27: Draw the prepare group and the setup card

**What**: The group: git branch icon, `prepare_head` title and count, steps in a box, each with its status icon (spinner, check, failed, the hand for waiting), its title (code style for commands and copied names), its meta on the right, the failure output under a failed step. The card in the waiting drawer: terminal tile, title, body with the agent's name, a code block headed ".wai/settings.toml" holding the `[worktree]` `copy` and `setup` lines, "Don't Run", the hint "Asks again if the command changes", "Always Run This Command", "Run Once" primary.
**Where**: `crates/wai/src/chat/render.rs`
**Depends on**: T26
**Reuses**: `render_group`, `step_line`, `status_icon`, `permission::frame`, `closed`, `aurora` roles, `fonts::chat`
**Requirement**: WT-31, WT-33, WT-37, WT-43

**Done when**:

- [x] `chat::render::tests::wt_prepare_group_draws_head_steps_and_meta`, `wt_setup_card_draws_its_words_and_buttons` and `wt_failed_step_shows_its_output` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ chat::render::`
- [x] Test count: 77 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draw the worktree preparation and setup card`

---

### T28: "Waiting to run setup" on the row

**What**: `Detail::Setup` when the model's `waiting` holds a setup `ScriptAsk`, reading "Waiting to run setup"; the row sits in Needs You.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T27
**Reuses**: `detail` (`sidebar.rs:149`)
**Requirement**: WT-38

**Done when**:

- [x] `sidebar::tests::wt_waiting_setup_row_is_in_needs_you` passes and `inbox_row_status_follows_the_ladder` passes unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- wt_ sidebar::`
- [x] Test count: 78 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show a session waiting to run setup in Needs You`

---

### T29: Prepare a new worktree before the agent starts

**What**: In `send_draft`, a worktree job opens `prepare(name)` with the `add_title` step in place of "Creating worktree"; on success it shows `step_duration`; reads `worktree::read(head.folder)`; a copy step when `copy` is set (`copy_untracked` off the UI thread, `copied_title`); a setup step when `setup` is set and approved: Running, `run_script` off the UI thread with a cancel flag, Done with its duration or Failed with `failure_text`; records the worktree; then "Starting <agent>" and `new_session` as today. `new_worktree_send_creates_it_from_the_fetched_base` and `escape_after_the_worktree_keeps_it_for_the_retry` read the add step in place of "Created worktree".
**Where**: `crates/wai/src/start.rs`
**Depends on**: T28
**Reuses**: `send_draft` (`start.rs:124-340`), `git::copy_untracked`, `worktrees::run_script`, `record_worktree`
**Requirement**: WT-31, WT-33, WT-34, WT-36, WT-42, WT-43, WT-44, WT-46

**Done when**:

- [x] `start::tests::wt_prepare_group_replaces_the_creating_steps`, `wt_add_step_shows_the_command_and_duration`, `wt_copy_step_copies_and_names_the_files`, `wt_approved_setup_runs_at_once`, `wt_setup_step_spins_then_shows_its_duration`, `wt_failed_setup_shows_its_output_and_the_agent_starts`, `wt_agent_starts_after_the_setup` (the fake agent's first message arrives after `ready` exists) and `wt_no_config_gives_only_the_add_step` pass
- [x] The existing `start::tests::` pass, the two named above reading the add step
- [x] Gate check passes: `Run wai`
- [x] Test count: 86 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: prepare a new worktree before its agent starts`

---

### T30: Ask before an unapproved setup; stop during setup

**What**: An unapproved `setup` marks its step "Waiting for you", records Setup Waiting, calls `ask_script` and awaits the answer: Run Once runs without approving; Always approves for the main checkout and runs, and answers any other waiting card of the same command and repository as Always; Don't Run marks the step "Skipped", records Skipped and starts the agent. `StopStart` sets the cancel flag; the task ends, records Skipped and `revert_draft` gives the draft back, leaving the worktree.
**Where**: `crates/wai/src/start.rs`
**Depends on**: T29
**Reuses**: `script_approved`, `approve_script`, `ask_script`, `revert_draft`
**Requirement**: WT-37, WT-39, WT-40, WT-41, WT-45

**Done when**:

- [x] `start::tests::wt_unapproved_setup_shows_the_card`, `wt_run_once_records_no_approval`, `wt_always_run_records_and_skips_the_card_next_time` (and another repository with the same command asks; a changed command asks), `wt_always_runs_a_waiting_card_of_the_same_command`, `wt_dont_run_skips_and_asks_again` and `wt_stop_during_setup_returns_to_the_draft` (while the card waits, and while `sleep 30` runs: the process is gone, the worktree folder stays) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 92 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: ask before running a repository's setup script`

---

### T31: The inspector's Worktree section

**What**: `worktree_section` between Agents and Source Control from `s.head` and the workspace's record via `inspector_rows`, `fact` rows; none for a main checkout or a folder outside Git; the agent row reads "Starts after setup" while `s.preparing`.
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: `section`, `fact`, `agent_rows`, `render_agents` (`agents_view.rs:316`)
**Requirement**: WT-44, WT-47, WT-48, WT-49, WT-50, WT-51

**Done when**:

- [x] `agents_view::tests::wt_worktree_section_between_agents_and_source_control`, `wt_worktree_section_survives_a_relaunch` (the state written, a new workspace loads it, same From, Copied and Setup), `wt_no_worktree_section_for_the_main_checkout` (and a folder outside Git) and `wt_agent_row_starts_after_setup` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 96 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the session's worktree in the inspector`

---

### T32: Archive a session's worktree

**What**: `archive_session(session)` used by `close_session` (both paths) and `sessions/close`: takes the session's `head`, calls `end_session`, then, when the head is a linked worktree no other open session's `head.root` is, reads the main checkout's `[worktree]`: an approved `on_archive` runs in the background through `run_script` (10 minutes); a failure shows `toast::warn("Archive script failed in <name>")` with the code or timeout and keeps the worktree; then `remove_on_archive` removes it with `worktrees::remove` only inside `.worktrees/` and clean, dropping the record. `clear_session` keeps calling `end_session`.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T31
**Reuses**: `close_session` (`workspace.rs:4379`), `hidden` `sessions/close` (`workspace.rs:2716`), `end_session`, `run_script`, `worktrees::remove`
**Requirement**: WT-52, WT-53, WT-55, WT-56, WT-57

**Done when**:

- [x] `workspace::tests::wt_archive_runs_the_script_then_removes`, `wt_archive_waits_for_the_last_session`, `wt_clear_runs_no_script`, `wt_archive_leaves_at_once_and_runs_in_the_background` (the row is gone before the script's `sleep` ends), `wt_failed_archive_script_shows_a_toast_and_keeps` and `wt_archive_keeps_a_dirty_or_outside_worktree` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 102 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: run the archive script and remove the worktree`

---

### T33: Ask before an unapproved archive script

**What**: An unapproved `on_archive` opens a dialog "Run this project's archive script?" with "The repository asks wai to run this when a session's worktree is archived.", the command in a code block, "Don't Run", "Always Run This Command" and "Run Once"; the answers act as on the setup card, and Don't Run still applies `remove_on_archive`.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T32
**Reuses**: `campo::alert`, `alert_actions`, `approve_script`
**Requirement**: WT-54

**Done when**:

- [x] `workspace::tests::wt_unapproved_archive_script_asks` (the words; Run Once runs and records nothing; Always records; Don't Run runs nothing) passes
- [x] Gate check passes: `Run wai`
- [x] Test count: 103 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: ask before running a repository's archive script`

---

### T34: Clean up merged worktrees at launch and hourly

**What**: A task spawned with the workspace: at launch and every hour, reads the project's `[worktree]`; with `remove_merged_after_days` set, runs `cleanup_merged` off the UI thread with the open sessions' roots as `used`; drops the removed records; shows `toast::warn("Removed merged worktrees")` listing the names when any.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T33
**Reuses**: `cleanup_merged`, `advance_clock` in tests, `pr::tests::fake_gh`
**Requirement**: WT-58, WT-60, WT-61

**Done when**:

- [x] `workspace::tests::wt_cleanup_runs_at_launch_and_every_hour` (a PR merged after launch is removed after one hour of clock), `wt_cleanup_toast_names_the_removed` and `wt_cleanup_never_removes_nothing` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 107 `wt_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: clean up merged worktrees at launch and hourly`

---

### T35: Design system entries

**What**: `docs/design-system.md` sections "Settings row with status line", "Script approval card", "Preparing worktree step group" and "Inspector Worktree section", each with its parts, palette roles, sizes and where it is used.
**Where**: `docs/design-system.md`
**Depends on**: None - starts once Phase 5 is done
**Reuses**: the R-03 entries' layout
**Requirement**: WT-62

**Done when**:

- [x] The C86 `grep` proof passes
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: add worktree parts to the design system`

---

### T36: Capture triggers for the R-02 screens

**What**: `WAI_SHOT_WORKTREES=<state>` in `screenshot()`, each with a throwaway repository, `WAI_SHOT_SIZE=1512x982` and the mockup's sessions (L-032): `page` (Settings › Worktrees with the main checkout, `theme-import` with 4 uncommitted files and its menu open, `dock-dark` 2 commits ahead, `release-0-34` merged in #40 3 days ago through a fake `gh`, the cards set as in the capture); `setup` (a session "Dark mode for the dock" preparing `dock-dark`: add done in 0.4s, `.env` and `.env.local` copied, the setup card waiting, the inspector open). Light or dark follows the settings' `[theme] mode`.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T35
**Reuses**: `screenshot()` (`app.rs:416-447`), `source_control_shot`
**Requirement**: WT-02, WT-03, WT-31, WT-32, WT-37

**Done when**:

- [x] `.specs/features/worktree-lifecycle/captures/r02-worktrees-light.running.png`, `r02-worktrees-dark.running.png`, `r02-setup-light.running.png` and `r02-setup-dark.running.png` saved at 1512x982 from the screenshot build (left untracked)
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add capture triggers for the worktree screens`

---

## Checks

### P1: Worktrees page

**C1** - Settings' nav shows "This Project" after "wai" and before the agent groups, holding "Worktrees" with the git branch icon (WT-01, AC 1)
Proof: run wai | settings_view::tests::wt_nav_has_this_project_group ... ok

**C2** - The Worktrees page draws as in `captures/r02-worktrees-light.png` (WT-02, AC 2)
Proof: browser captures/r02-worktrees-light.running.png

**C3** - The page shows the header, the intro with the project name, the four cards and the footer note (WT-02, AC 2)
Proof: run wai | settings_view::worktrees::tests::wt_page_shows_header_intro_cards_and_note ... ok

**C4** - The dark theme draws the page as in `captures/r02-worktrees-dark.png` (WT-03, AC 3)
Proof: browser captures/r02-worktrees-dark.running.png

**C5** - The card lists the main checkout first, then the linked worktrees in Git's order, with the count beside its heading (WT-04, AC 4)
Proof: run wai | settings_view::worktrees::tests::wt_rows_list_main_first_with_count ... ok

**C6** - The main row shows its branch, "Main checkout" and its `~` path (WT-05, AC 5)
Proof: run wai | settings_view::worktrees::tests::wt_main_row_shows_branch_tag_and_home_path ... ok

**C7** - A linked row's status line is the first rung that applies, with its icon and tone (WT-06, AC 6)
Proof: run wai | worktrees::tests::wt_status_line_follows_the_ladder ... ok

**C8** - The merged age reads "today", "1 day ago" or "<N> days ago" (WT-06, AC 6)
Proof: run wai | worktrees::tests::wt_merged_age_words ... ok

**C9** - Rows draw their status line's words, icon and colour (WT-06, AC 6)
Proof: run wai | settings_view::worktrees::tests::wt_rows_show_their_status_line ... ok

**C10** - A merged row shows a red "Delete" before its actions button (WT-07, AC 7)
Proof: run wai | settings_view::worktrees::tests::wt_merged_row_has_a_delete_button ... ok

**C11** - "Actions for <name>" opens Show in Finder, Open in Terminal, Go to Its Session, a separator and Delete Worktree… (WT-08, AC 8)
Proof: run wai | settings_view::worktrees::tests::wt_row_menu_lists_the_actions ... ok

**C12** - Show in Finder reveals the worktree's folder (WT-09, AC 9)
Proof: run wai | workspace::tests::wt_show_in_finder_reveals_the_worktree_folder ... ok

**C13** - Open in Terminal opens a terminal tab in the worktree's folder (WT-10, AC 10)
Proof: run wai | workspace::tests::wt_open_in_terminal_opens_a_tab_in_the_worktree ... ok

**C14** - Go to Its Session closes Settings and shows the most recently active session in the worktree (WT-11, AC 11)
Proof: run wai | workspace::tests::wt_go_to_its_session_shows_the_session ... ok

**C15** - Go to Its Session is disabled when no open session uses the worktree (WT-11, AC 11)
Proof: run wai | settings_view::worktrees::tests::wt_go_to_its_session_disabled_when_unused ... ok

**C16** - The read prunes missing worktrees before listing (WT-12, AC 12)
Proof: run wai | git::tests::wt_worktree_list_prunes_and_puts_main_first ... ok

**C17** - Opening the page reads off the UI thread and lists within 2 s (WT-12, AC 12)
Proof: run wai | workspace::tests::wt_page_lists_within_two_seconds ... ok

**C18** - Without `gh`, or with `gh` failing, rows show no "Merged in…" line (WT-13, AC 13)
Proof: run wai | worktrees::tests::wt_read_page_without_gh_has_no_merged_line ... ok

**C19** - A project outside Git shows only the header and "This project is not a Git repository." (WT-14, AC 14)
Proof: run wai | settings_view::worktrees::tests::wt_page_outside_git_says_so ... ok

### P1: Delete a worktree

**C20** - Delete asks "Delete <name>?" with its body, Cancel and Delete (WT-15, AC 1)
Proof: run wai | workspace::tests::wt_delete_asks_with_the_dialog_words ... ok

**C21** - Confirming removes the worktree and its row (WT-16, AC 2)
Proof: run wai | workspace::tests::wt_delete_removes_the_worktree_and_row ... ok

**C22** - Removal never forces: a worktree with an edited file stays (WT-16, AC 2)
Proof: run wai | git::tests::wt_remove_refuses_uncommitted_files ... ok

**C23** - The branch goes only when the default branch contains it or its PR merged (WT-17, AC 3)
Proof: run wai | worktrees::tests::wt_remove_deletes_the_branch_only_when_merged ... ok

**C24** - Cancel changes nothing (WT-18, AC 4)
Proof: run wai | workspace::tests::wt_delete_cancel_changes_nothing ... ok

**C25** - Delete Worktree… is disabled with "Commit or discard its <N> file(s) first" (WT-19, AC 5)
Proof: run wai | settings_view::worktrees::tests::wt_delete_disabled_with_uncommitted_files ... ok

**C26** - The main checkout's Delete Worktree… is disabled with Git's words (WT-20, AC 6)
Proof: run wai | settings_view::worktrees::tests::wt_delete_disabled_on_the_main_checkout ... ok

**C27** - A worktree an open session uses has Delete Worktree… disabled with "Archive its session first" (WT-21, AC 7)
Proof: run wai | settings_view::worktrees::tests::wt_delete_disabled_while_a_session_uses_it ... ok

**C28** - A refused removal shows "Could not delete <name>" with Git's first line and keeps the row (WT-22, AC 8)
Proof: run wai | workspace::tests::wt_refused_delete_shows_a_toast ... ok

**C89** - A merged row whose worktree an open session uses shows a disabled Delete with "Archive its session first", and clicking it does nothing (WT-07, WT-21)
Proof: run wai | settings_view::worktrees::tests::wt_merged_used_row_has_a_disabled_delete ... ok

**C90** - A merged row with uncommitted files reads "uncommitted" and has no Delete button (WT-07, WT-19)
Proof: run wai | settings_view::worktrees::tests::wt_merged_dirty_row_has_no_delete ... ok

**C91** - A blocked worktree opens no delete dialog (WT-19, WT-21)
Proof: run wai | workspace::tests::wt_delete_blocked_opens_no_dialog ... ok

**C95** - An untracked folder of 3 files counts 3 uncommitted files (WT-06, WT-19, WT-21)
Proof: run wai | git::tests::wt_uncommitted_and_ahead_counts ... ok

### P1: The project's worktree settings

**C29** - The fields show `copy` joined by ", ", `setup` and `on_archive` (WT-23, AC 1)
Proof: run wai | settings_view::worktrees::tests::wt_fields_show_the_config ... ok

**C30** - A write keeps the file's comments and other keys, and an empty value removes the key (WT-24, AC 2)
Proof: run settings | edit::tests::wt_writes_worktree_keys_keeping_comments ... ok

**C31** - Enter or leaving a field writes `[worktree]` of `<project>/.wai/settings.toml` (WT-24, AC 2)
Proof: run wai | workspace::tests::wt_enter_writes_the_project_file ... ok

**C96** - With the project a repository subfolder, the page edits the main checkout's `.wai/settings.toml`, the file a new worktree reads (WT-24, WT-29)
Proof: run wai | workspace::tests::wt_page_edit_in_a_subfolder_lands_in_the_main_checkout ... ok

**C97** - Archiving with a project file that does not parse shows a toast with the error (WT-30)
Proof: run wai | workspace::tests::wt_archive_with_a_bad_project_file_shows_a_toast ... ok

**C98** - While the worktree is prepared the inspector's agent row draws a grey clock and `0:00` (WT-44, screens)
Proof: run wai | start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared ... ok

**C32** - The script notes read "Approved by you", "Not approved yet. wai asks before the first run" or "Not set" (WT-25, AC 3)
Proof: run wai | worktrees::tests::wt_script_note_words ... ok

**C33** - Each script field draws its note with its icon and colour (WT-25, AC 3)
Proof: run wai | settings_view::worktrees::tests::wt_script_fields_show_their_note ... ok

**C34** - Saving a command approves it for the project (WT-26, AC 4)
Proof: run wai | workspace::tests::wt_saving_a_script_approves_it ... ok

**C35** - The switch shows and writes `remove_on_archive` (WT-27, AC 5)
Proof: run wai | workspace::tests::wt_switch_writes_remove_on_archive ... ok

**C36** - The popup's five options map to absent, 0, 1, 7 and 30; another number reads "After <N> Days" (WT-28, AC 6)
Proof: run wai | worktrees::tests::wt_cleanup_labels ... ok

**C37** - Picking a popup option writes `remove_merged_after_days` (WT-28, AC 6)
Proof: run wai | workspace::tests::wt_popup_writes_remove_merged_after_days ... ok

**C38** - A change on disk shows on the page within 2 s (WT-29, AC 7)
Proof: run wai | workspace::tests::wt_disk_change_shows_within_two_seconds ... ok

**C39** - A file that does not parse is never rewritten (WT-30, AC 8)
Proof: run settings | edit::tests::wt_refuses_a_file_that_does_not_parse ... ok

**C40** - A bad or unwritable file shows a toast with the error (WT-30, AC 8)
Proof: run wai | workspace::tests::wt_bad_project_file_shows_a_toast ... ok

### P1: Prepare a new worktree

**C41** - The prepare group and setup card draw as in `captures/r02-setup-light.png` (WT-31, AC 1)
Proof: browser captures/r02-setup-light.running.png

**C42** - A new worktree shows "Preparing worktree <name>" with "<done> of <total> done", and no "Creating worktree" or "Created worktree…" (WT-31, AC 1)
Proof: run wai | start::tests::wt_prepare_group_replaces_the_creating_steps ... ok

**C43** - The dark theme draws the group and card as in `captures/r02-setup-dark.png` (WT-32, AC 2)
Proof: browser captures/r02-setup-dark.running.png

**C44** - The first step reads the `git worktree add` command and its duration (WT-33, AC 3)
Proof: run wai | start::tests::wt_add_step_shows_the_command_and_duration ... ok

**C45** - Durations read "0.4s" under 10 s, else "45s" or "2m 3s" (WT-33, AC 3)
Proof: run wai | worktrees::tests::wt_step_duration_words ... ok

**C46** - Matching untracked and ignored files are copied, never overwriting (WT-34, AC 4)
Proof: run wai | git::tests::wt_copy_copies_matches_without_overwriting ... ok

**C47** - The copy step reads "Copied a, b and c", "and <N> more" or "Copied no files" (WT-34, AC 4)
Proof: run wai | worktrees::tests::wt_copied_title_words ... ok

**C48** - A folder pattern copies the files under it (WT-34, AC 4)
Proof: run wai | git::tests::wt_copy_folder_pattern_copies_its_files ... ok

**C49** - Absolute and `..` patterns are skipped (WT-35, AC 5)
Proof: run wai | git::tests::wt_copy_skips_absolute_and_parent_patterns ... ok

**C50** - An approved setup runs at once, with no card (WT-36, AC 6)
Proof: run wai | start::tests::wt_approved_setup_runs_at_once ... ok

**C51** - An unapproved setup shows "Waiting for you" and the card with its words, code block and buttons (WT-37, AC 7)
Proof: run wai | start::tests::wt_unapproved_setup_shows_the_card ... ok

**C52** - While the card waits, the row is in Needs You with "Waiting to run setup" (WT-38, AC 8)
Proof: run wai | sidebar::tests::wt_waiting_setup_row_is_in_needs_you ... ok

**C53** - Run Once runs the command and records no approval (WT-39, AC 9)
Proof: run wai | start::tests::wt_run_once_records_no_approval ... ok

**C54** - Always records the approval and the next worktree runs without asking; another repository or a changed command asks (WT-40, AC 10)
Proof: run wai | start::tests::wt_always_run_records_and_skips_the_card_next_time ... ok

**C55** - Always on one card runs another waiting card of the same command and repository (WT-40, AC 10)
Proof: run wai | start::tests::wt_always_runs_a_waiting_card_of_the_same_command ... ok

**C56** - Don't Run reads "Skipped", the agent starts, and the next worktree asks again (WT-41, AC 11)
Proof: run wai | start::tests::wt_dont_run_skips_and_asks_again ... ok

**C57** - The script runs in the worktree through the shell with `WAI_ROOT_PATH` and `WAI_WORKTREE_PATH` (WT-42, AC 12)
Proof: run wai | worktrees::tests::wt_script_runs_in_the_worktree_with_its_env ... ok

**C58** - The setup step spins while it runs and shows its duration on exit 0 (WT-42, AC 12)
Proof: run wai | start::tests::wt_setup_step_spins_then_shows_its_duration ... ok

**C59** - A failure keeps "Exited with code <N>" or the timeout and the last 40 lines (WT-43, AC 13)
Proof: run wai | worktrees::tests::wt_script_timeout_fails ... ok

**C60** - A failed setup shows as failed with its output, and the agent starts (WT-43, AC 13)
Proof: run wai | start::tests::wt_failed_setup_shows_its_output_and_the_agent_starts ... ok

**C61** - A script past its deadline fails, and 10 minutes read "Timed out after 10m" (WT-43, AC 13)
Proof: run wai | worktrees::tests::wt_script_timeout_is_ten_minutes ... ok

**C62** - The agent starts and its first message goes only after the setup ends (WT-44, AC 14)
Proof: run wai | start::tests::wt_agent_starts_after_the_setup ... ok

**C63** - Until then the inspector's agent row reads "Starts after setup" (WT-44, AC 14)
Proof: run wai | agents_view::tests::wt_agent_row_starts_after_setup ... ok

**C64** - A stop while the card waits or the script runs ends it and returns to the draft, the worktree kept (WT-45, AC 15)
Proof: run wai | start::tests::wt_stop_during_setup_returns_to_the_draft ... ok

**C65** - A cancelled run kills the script (WT-45, AC 15)
Proof: run wai | proc::tests::wt_run_until_stops_on_cancel ... ok

**C87** - A stop while the setup card waits returns to the draft and keeps the worktree (WT-45, AC 15)
Proof: run wai | start::tests::wt_stop_while_the_card_waits_returns_to_the_draft ... ok

**C88** - While the worktree is prepared the inspector shows its Worktree section, and its agent row reads "Starts after setup" until the setup ends (WT-44, WT-47, WT-49, AC 14)
Proof: run wai | start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared ... ok

**C66** - With neither `copy` nor `setup`, the group holds only the add step (WT-46, AC 16)
Proof: run wai | start::tests::wt_no_config_gives_only_the_add_step ... ok

### P1: Worktree section in the inspector

**C67** - The Worktree section sits between Agents and Source Control with Branch, From, Path, Copied and Setup (WT-47, AC 1)
Proof: run wai | agents_view::tests::wt_worktree_section_between_agents_and_source_control ... ok

**C68** - Path is relative to the main checkout inside it, else `~`-shortened (WT-48, AC 2)
Proof: run wai | worktrees::tests::wt_inspector_path_relative_or_home ... ok

**C69** - From, Copied and Setup show only from wai's record, each only when its setting was set (WT-49, AC 3)
Proof: run wai | worktrees::tests::wt_inspector_rows_follow_the_record ... ok

**C70** - After a relaunch the section shows the same From, Copied and Setup (WT-50, AC 4)
Proof: run wai | agents_view::tests::wt_worktree_section_survives_a_relaunch ... ok

**C71** - Records and approvals survive the state file's round trip (WT-50, AC 4)
Proof: run settings | tests::wt_state_keeps_approvals_and_records ... ok

**C72** - The main checkout and a folder outside Git get no Worktree section (WT-51, AC 5)
Proof: run wai | agents_view::tests::wt_no_worktree_section_for_the_main_checkout ... ok

### P1: Archive a worktree's session

**C73** - Archiving the last session in a worktree runs `on_archive`, then removes the worktree when `remove_on_archive` is true (WT-52, AC 1)
Proof: run wai | workspace::tests::wt_archive_runs_the_script_then_removes ... ok

**C74** - Archiving one of two sessions in a worktree runs nothing (WT-52, AC 1)
Proof: run wai | workspace::tests::wt_archive_waits_for_the_last_session ... ok

**C75** - `/clear` runs no archive script and removes no worktree (WT-53, AC 2)
Proof: run wai | workspace::tests::wt_clear_runs_no_script ... ok

**C76** - An unapproved archive script asks with its words and the three buttons, with the setup card's effects (WT-54, AC 3)
Proof: run wai | workspace::tests::wt_unapproved_archive_script_asks ... ok

**C77** - The session leaves at once and the script runs in the background in the worktree with its variables (WT-55, AC 4)
Proof: run wai | workspace::tests::wt_archive_leaves_at_once_and_runs_in_the_background ... ok

**C78** - A failed archive script shows "Archive script failed in <name>" with the code and keeps the worktree (WT-56, AC 5)
Proof: run wai | workspace::tests::wt_failed_archive_script_shows_a_toast_and_keeps ... ok

**C79** - A dirty worktree, or one outside `.worktrees/`, stays with no prompt (WT-57, AC 6)
Proof: run wai | workspace::tests::wt_archive_keeps_a_dirty_or_outside_worktree ... ok

### P2: Clean up merged worktrees

**C80** - The cleanup selects clean, unused worktrees under `.worktrees/` whose PR merged at least N days ago (WT-58, AC 1)
Proof: run wai | worktrees::tests::wt_cleanup_selection_follows_the_rules ... ok

**C81** - The cleanup runs at launch and every hour (WT-58, AC 1)
Proof: run wai | workspace::tests::wt_cleanup_runs_at_launch_and_every_hour ... ok

**C82** - Merged PRs come from one `gh pr list --state merged --json number,headRefName,mergedAt --limit 200` (WT-59, AC 2)
Proof: run wai | pr::tests::wt_merged_reads_one_gh_list ... ok

**C83** - Without `gh`, or with `gh` failing, nothing is removed (WT-59, AC 2)
Proof: run wai | worktrees::tests::wt_cleanup_without_gh_removes_nothing ... ok

**C84** - A run that removes worktrees shows "Removed merged worktrees" with their names (WT-60, AC 3)
Proof: run wai | workspace::tests::wt_cleanup_toast_names_the_removed ... ok

**C85** - With Clean Up Never, nothing is removed (WT-61, AC 4)
Proof: run wai | workspace::tests::wt_cleanup_never_removes_nothing ... ok

**C92** - A merged pull request counts for a branch only when its tip is not newer than the merge (WT-06, WT-17, WT-58)
Proof: run wai | worktrees::tests::wt_pr_counts_only_without_a_newer_commit ... ok

**C93** - A reused branch name with a commit after the merge shows no "Merged in…" line and keeps its branch on removal (WT-06, WT-17)
Proof: run wai | worktrees::tests::wt_reused_branch_name_is_not_merged ... ok

**C94** - The cleanup keeps a worktree whose branch name was reused after the merge (WT-58)
Proof: run wai | worktrees::tests::wt_cleanup_keeps_a_reused_branch_name ... ok

### P3: Design system entries

**C86** - `docs/design-system.md` describes the settings row with a status line, the script approval card, the Preparing worktree step group and the inspector's Worktree section (WT-62, AC 1)
Proof: `grep -q "Settings row with status line" docs/design-system.md && grep -q "Script approval card" docs/design-system.md && grep -q "Preparing worktree step group" docs/design-system.md && grep -q "Inspector Worktree section" docs/design-system.md`

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** (orchestrator) `#[allow(dead_code)]` marked `ponytail:` on helpers without a caller yet; each goes when its caller lands, and none remain after T34. `save_state` fills the new `AppState` fields from `..AppState::default()` until T24 keeps them. T30 added `wt_stop_while_the_card_waits_returns_to_the_draft` (C87), so every later running `wt_` count in `wai` is one higher than its task states. After batch 5 the pictures showed the inspector empty while a worktree was prepared: the inspector now reads a starting draft's chat, `prepare_worktree` sets its head and records Setup Running before the script runs, and `wt_inspector_shows_the_worktree_while_it_is_prepared` (C88) holds it; the Worktrees page took the capture's circle icons, its script notes under the label, and its row menu's icons in one column under the button's right edge; "Waiting to run setup" is orange like the other Needs You rows. The pictures are 3024x1766 px: the window opens at `WAI_SHOT_SIZE=1512x982` and macOS clamps its height to the screen's 883 pt (R-03's were the same); the width, and so the layout across, is the capture's. After the fix pass (F6) the page, the cleanup and archive read the main checkout's `.wai/settings.toml`; a project folder that is itself a linked worktree still has its new worktrees read that worktree's own copy of the file (start uses the repository's top level), a limit left as it is.
**Dispatched:** batch 1 (Phase 1, T1-T8) from 2c88475, returned 1d0a9b8; batch 2 (Phase 2, T9-T16) from 1d0a9b8, returned 50a4e3f; batch 3 (Phase 3, T17-T24) from 50a4e3f, returned fbc2d4f; batch 4 (Phase 4, T25-T30) from fbc2d4f, returned 831cf07; batch 5 (Phases 5-6, T31-T36) from 831cf07, 2026-12-21, returned d400db5; Verifier and screens sub-agent (round 1) at c2f6147, 2026-12-22, returned (verification.md F1-F7, screens.md round 1); fix pass (F1-F7 and the screens rows) from 7238e5b, 2026-12-22, returned 889eccd; screens sub-agent round 2 (the differing rows) at 889eccd, 2026-12-22, returned (setup pictures match; three page rows taken to the user, who approved them as departures); independent reviewer of the fix pass checks C89-C98 at c1e1ff4, 2026-12-22, returned (C91 and C98 loose, F8-F9).
**Walked:** 2026-12-22 at 8b259a7. Build `cargo build --release -p wai --features screenshot && cargo build --release -p wai-agent --bin wai-fake-agent`, then `/tmp/shot-wt.sh <page|setup> <light|dark> <name>`: it makes a throwaway HOME with the repository at `~/Project/wai` (the `[worktree]` settings of the captures), a fake `gh` that reports `wai/lazy-restore` merged in #40 3 days ago, and the fake agent with 12 sessions, and opens wai with `WAI_SHOT_WORKTREES=<state>`. `page`: Settings › Worktrees showed the main checkout, `ext-host-flake` 2 commits ahead, `lazy-restore` merged with its Delete, `theme-import` with 4 uncommitted files and its menu open, the copy field, the setup script approved, the archive script not approved, the remove switch on and Clean Up After 7 Days. `setup`: a session "Dark mode for the dock" preparing `dock-dark` showed the step group (add and copy done, the script waiting), the setup card with its three buttons, the sidebar row "Waiting to run setup" under Needs You, and the inspector with Agents ("Starts after setup"), Worktree (Branch, From, Path, Copied, Setup "Waiting for you") and Source Control. The gestures past those states (Run Once, Always Run, Don't Run, stop, archive, menu items, cleanup) ran in the window tests of `## Checks`.

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6

Phase 1:  T1 → T2 → T3 → T4 → T5 → T6 → T7 → T8
Phase 2:  T9 → T10 → T11 → T12 → T13 → T14 → T15 → T16
Phase 3:  T17 → T18 → T19 → T20 → T21 → T22 → T23 → T24
Phase 4:  T25 → T26 → T27 → T28 → T29 → T30
Phase 5:  T31 → T32 → T33 → T34
Phase 6:  T35 → T36
```

Batches for sub-agents (~7 tasks, whole phases): Phase 1 (8) · Phase 2 (8) · Phase 3 (8) · Phase 4 (6) · Phases 5-6 (6).
