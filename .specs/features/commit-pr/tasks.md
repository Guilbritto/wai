# Commit and Pull Request Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/commit-pr/design.md`
**Status**: Approved
**Approved**: 2026-12-20 - user: "não estarei na frente do PC então itere até o final de todas as tasks"
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 cpr_`
**Run ext**: `cargo test -p wai-ext -- cpr_`

Every new test in `crates/wai`, `crates/wai-settings` and `crates/wai-ext` is named `cpr_<what it shows>`, so the `Run` lines select the feature's tests and nothing else (no existing test name contains `cpr_`). `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); this worktree builds in its own `target/`, removed with `cargo clean` at the end.

Fakes: Git runs for real in temporary repositories (`git::tests::repo_with`, `commit_all`, plus a bare repository as `origin`); `gh` is a shell script from `claude_plugins::tests::fake` that answers from a JSON file the test rewrites and appends each call's arguments to a log (T18 adds it as `pr::tests::fake_gh`); agents are `wai-fake-agent` (`--reply`, `--chunk-delay-ms`, `--ask-permission`). Timers that the criteria count in seconds or minutes run on gpui's clock, so tests move it with `advance_clock`.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only; extensions ship apart), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`), R-04's `tasks.md`; no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Child processes (`proc.rs`) | unit | stdin, captured output, the deadline kill, the "Timed out after Ns" words | `mod tests` in `crates/wai/src/proc.rs` | `Run wai` |
| State file (`wai-settings` `OpenSession.pr`, `AppState.hidden_sessions`) | unit | Round trip; an older file loads; empty values not written | `mod tests` in `crates/wai-settings/src/lib.rs` | `cargo test -p wai-settings -- cpr_` (T2 gate) |
| Pure Source Control rules (`source_control/rules.rs`) | unit | All branches, 1:1 to the status, group, button, menu, dialog and prompt criteria | `mod tests` in `crates/wai/src/source_control/rules.rs` | `Run wai` |
| Pure PR rules (`pr.rs`) | unit | The `gh` parse, checks line, every watch step (baseline, wakes, resets, limits, settle), wake message and its parse, row tag and subtitle | `mod tests` in `crates/wai/src/pr.rs` | `Run wai` |
| Git (`git.rs`) | integration (temporary repositories, bare remote) | Each command; subfolders, detached head, conflicts, untracked files, hooks, missing identity, missing credential, the timeout | `mod tests` in `crates/wai/src/git.rs` | `Run wai` |
| `gh` calls (`pr.rs` `create`, `read`, `me`) | integration (fake `gh`) | Arguments, `--fill` fallback, an existing PR, the two reads combined | `mod tests` in `crates/wai/src/pr.rs` | `Run wai` |
| Hidden asks (`hidden_ask.rs`, `Workspace::route`) | integration (`#[gpui_kit::test]` + `wai-fake-agent`) | Reply, no transcript, no extension event, refused permission, deadline, History filter | `mod tests` in `crates/wai/src/hidden_ask.rs` | `Run wai` |
| Source Control entity (`source_control.rs`) | integration (`#[gpui_kit::test]`, temporary repository, fake `gh`, fake agent) | Creation, refresh triggers, coalescing, PR creation chains | `mod tests` in `crates/wai/src/source_control.rs` | `Run wai` |
| Inspector (`agents_view.rs`) | integration (`#[gpui_kit::test]` + workspace window) | Each criterion: the gesture, the words on screen and the repository after | `mod tests` in `crates/wai/src/agents_view.rs` | `Run wai` |
| Review (`review.rs`) | integration | `show(tab, file)` | `mod tests` in `crates/wai/src/review.rs` | `Run wai` |
| PR watch (`pr_watch.rs`) | integration (fake `gh`, fake agent, `advance_clock`) | Timing, one read at a time, wakes, held wakes, loading, settle, relaunch, archive, until-checks | `mod tests` in `crates/wai/src/pr_watch.rs` | `Run wai` |
| Transcript (`chat/render.rs`) | integration | The event row, collapsed and expanded | `mod tests` in `crates/wai/src/chat/render.rs` | `Run wai` |
| Sidebar (`sidebar.rs`) | integration | Tag, tone, subtitle, snooze item | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Extensions (`ext_host.rs`, `wai-ext`) | integration | `pr` in `sessions/list`, `event/session_pr`, API 1.26 and its docs | `mod tests` in `crates/wai/src/ext_host.rs`; `crates/wai-ext/tests/manifest.rs` | `Run wai`, `Run ext` |
| Toolbar (`topbar.rs`) | integration | The toolbar without the activity viewer | `mod tests` in `crates/wai/src/topbar.rs` | `Run wai` |
| Screenshot trigger (`app.rs`, `screenshot` feature) | none | build gate only; its output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/design-system.md`) | none | build gate only; a `grep` proof | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Process, settings, pure rules and Git tasks | `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_` / `cargo test -p wai-settings -- cpr_` |
| Full | Tasks with window, agent or `gh` tests | `Run wai` line above (and `Run ext` for T40) |
| Build | End of each phase, the screenshot and docs tasks | `**Build**` line above, plus the quick or full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.

### Phase 1: Processes, state and Git

```
T1 → T2 → T3 → T4 → T5 → T6 → T7
```

### Phase 2: Source Control rules

```
T8 → T9 → T10 → T11 → T12
```

### Phase 3: Pull request rules

```
T13 → T14 → T15 → T16 → T17
```

### Phase 4: `gh`, hidden asks and Review

```
T18 → T19 → T20
```

### Phase 5: The Source Control section

```
T21 → T22 → T23 → T24 → T25 → T26 → T27 → T28
```

### Phase 6: Creating the pull request

```
T29 → T30 → T31 → T32
```

### Phase 7: The watch

```
T33 → T34 → T35 → T36
```

### Phase 8: Sidebar and extensions

```
T37 → T38 → T39 → T40
```

### Phase 9: Toolbar, design system and pictures

```
T41 → T42 → T43
```

---

## Task Breakdown

### T1: Child processes with a deadline and stdin

**What**: `proc::run(cmd: Command, timeout: Duration, stdin: Option<&[u8]>) -> Result<Output, RunError>` with `RunError::{Spawn(String), TimedOut}` and `proc::timed_out(timeout) -> String` ("Timed out after 120s"); the body moves from `claude_plugins::run`, which becomes a call to it and keeps its own messages.
**Where**: `crates/wai/src/proc.rs` (new)
**Depends on**: None
**Reuses**: `claude_plugins::run` (`claude_plugins.rs:83`)
**Requirement**: SC-64

**Done when**:

- [x] `proc::tests::cpr_run_feeds_stdin_and_captures_output`, `cpr_run_kills_a_child_past_its_deadline` (a `sleep 30` child stopped at 200 ms) and `cpr_timed_out_reads_the_seconds` (120 s gives "Timed out after 120s", 60 s gives "Timed out after 60s") pass
- [x] The existing `claude_plugins::tests::` and `marketplace::github::` tests pass unchanged
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_ claude_plugins marketplace::github`
- [x] Test count: 3 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `refactor: run child processes with a deadline and stdin`

---

### T2: The pull request and hidden ids in the state file

**What**: `PullRequest`, `PrState`, `Check { name, status: CheckStatus, started, finished, link }`, `PrReview` as in the design's Data Models; `OpenSession.pr: Option<PullRequest>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`; `AppState.hidden_sessions: Vec<String>` with `#[serde(default, skip_serializing_if = "Vec::is_empty")]`. Every `OpenSession { .. }` literal in `crates/wai` (`areas.rs`, `workspace.rs`) gets `pr: None` so the workspace builds.
**Where**: `crates/wai-settings/src/lib.rs`
**Depends on**: T1
**Reuses**: the `review_comments` field pattern (`lib.rs:685-718`)
**Requirement**: PR-16, PR-37

**Done when**:

- [x] `tests::cpr_open_session_keeps_its_pr` (a PR with checks, a review, a held wake and its baseline survives a JSON round trip) and `tests::cpr_state_without_pr_or_hidden_sessions_loads` (an older file loads with none; `None` and an empty list are not written) pass
- [x] Gate check passes: `cargo test -p wai-settings -- cpr_` and `CEF_PATH=$HOME/.local/share/cef cargo build -p wai`
- [x] Test count: 2 `cpr_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: save the session's pull request in the state file`

---

### T3: Parse Git's status

**What**: `source_control.rs` declares `pub(crate) mod rules;`. `rules::parse_status(porcelain, unstaged_numstat, staged_numstat, untracked_lines) -> Status` reads `git status --porcelain=v2 --branch -z` (branch or detached oid, upstream, ahead, behind, ordinary, renamed, unmerged and untracked entries) and the two `--numstat -z` outputs into `Status { branch, head, upstream, ahead, behind, files: Vec<File { path, staged, unstaged, conflicted, staged_lines, unstaged_lines }> }`; letters M, A, D, R, U, C.
**Where**: `crates/wai/src/source_control/rules.rs` (new)
**Depends on**: T2
**Reuses**: `review::diff` quoted-path handling (`review/diff.rs`)
**Requirement**: SC-04, SC-05, SC-06, SC-07, SC-26

**Done when**:

- [x] `source_control::rules::tests::cpr_parse_reads_branch_upstream_ahead_and_behind`, `cpr_parse_reads_a_detached_head`, `cpr_parse_reads_each_status_letter`, `cpr_parse_puts_a_file_with_both_changes_in_both_groups`, `cpr_parse_counts_lines_per_group` and `cpr_parse_keeps_paths_with_spaces_and_accents` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 9 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: parse git status for source control`

---

### T4: Read a repository's status

**What**: `git::status(root) -> Result<Status, String>` runs `git --no-optional-locks status --porcelain=v2 --branch -z -uall` from the repository root, `git diff --numstat -z` and `--cached`, counts untracked files' lines, reads ahead without an upstream with `rev-list --count HEAD --not --remotes`, and sets `Status.undoable` (`HEAD` unpushed, has a parent, is not a merge) and `Status.has_origin`.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T3
**Reuses**: `git::command`, `first_error_line`, `repo_root`, `tests::repo_with`, `commit_all` (`git.rs:39, 619, 773`)
**Requirement**: SC-04, SC-05, SC-06, SC-07, SC-26, SC-63

**Done when**:

- [x] `git::tests::cpr_status_lists_staged_unstaged_and_untracked` (a file with both changes is in both, an ignored file in neither), `cpr_status_from_a_subfolder_lists_the_whole_repository`, `cpr_status_counts_ahead_without_an_upstream`, `cpr_status_reads_a_detached_head`, `cpr_status_lists_conflicted_files`, `cpr_status_leaves_the_index_untouched` (the index's modified time does not change) and `cpr_status_says_whether_head_can_be_undone` (pushed, root and merge heads say no) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 16 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: read a repository's status for source control`

---

### T5: Stage, unstage and discard

**What**: `git::stage(root, paths)` (`git add -A --`), `unstage(root, paths)` (`git restore --staged --`, `git rm --cached --` before the first commit), `discard(root, tracked, untracked)` (`git restore --worktree --`, then `git clean -f --`).
**Where**: `crates/wai/src/git.rs`
**Depends on**: T4
**Reuses**: `git::command`, `first_error_line`
**Requirement**: SC-12, SC-13, SC-14, SC-15, SC-19, SC-26

**Done when**:

- [x] `git::tests::cpr_stage_moves_a_file_to_staged`, `cpr_unstage_keeps_the_changes`, `cpr_unstage_before_the_first_commit`, `cpr_stage_all_includes_untracked`, `cpr_discard_reverts_unstaged_and_deletes_untracked_keeping_staged` and `cpr_staging_a_conflicted_file_resolves_it` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 22 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: stage, unstage and discard files with git`

---

### T6: Commit and undo

**What**: `git::commit(root, message)` runs `git commit -F -` through `proc::run` with the message on stdin, hooks on; `git::undo_last(root) -> Result<String, String>` reads `git log -1 --format=%B`, then `git reset --soft HEAD~1`, and returns the message.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T5
**Reuses**: `proc::run` (T1), `first_error_line`
**Requirement**: SC-24, SC-45, SC-46, SC-47, SC-62

**Done when**:

- [x] `git::tests::cpr_commit_runs_hooks_and_takes_the_message`, `cpr_a_failing_hook_returns_its_first_line`, `cpr_commit_without_identity_fails_with_gits_error` and `cpr_undo_last_keeps_changes_staged_and_returns_the_message` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 26 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: commit and undo the last commit with git`

---

### T7: Push, publish, pull and fetch

**What**: `git::NETWORK_TIMEOUT = 120 s`; `push(root, timeout)`, `publish(root, timeout)` (`push --set-upstream origin HEAD`), `pull(root, timeout)` (`--ff-only`), `fetch(root, timeout)` (the upstream's remote, else `origin`), each through `proc::run`; a timeout returns `proc::timed_out(timeout)`.
**Where**: `crates/wai/src/git.rs`
**Depends on**: T6
**Reuses**: `proc::run`, `git::command` (`GIT_TERMINAL_PROMPT=0`, null stdin)
**Requirement**: SC-56, SC-57, SC-59, SC-60, SC-61, SC-64, SC-65

**Done when**:

- [x] `git::tests::cpr_push_sends_the_branch_to_its_upstream`, `cpr_publish_sets_origin_as_upstream`, `cpr_pull_fast_forwards_only` (a diverged branch fails and makes no merge commit), `cpr_fetch_updates_behind`, `cpr_behind_changes_only_after_fetch_pull_or_push`, `cpr_a_hung_push_times_out_after_120s` (`NETWORK_TIMEOUT` is 120 s; a push to a remote whose transport sleeps, given 300 ms, is stopped and its error is `proc::timed_out(NETWORK_TIMEOUT)`'s "Timed out after 120s" for the real deadline) and `cpr_a_missing_credential_fails_without_a_prompt` (an `https` remote needing a password fails with Git's error and no stdin read) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`, then the `**Build**` line (end of Phase 1)
- [x] Test count: 33 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: build
**Commit**: `feat: push, publish, pull and fetch with a deadline`

---

### T8: Groups and the branch line

**What**: `rules::groups(&Status) -> Groups` (Conflicts, Staged, Changes in that order; each row's name, folder, `+N −N` and letter; counts; "Nothing staged", "No changes"; the first 300 rows then "<N> more files"); `rules::branch_line(&Status)` (branch, ahead, behind, or "Detached at <7-character hash>").
**Where**: `crates/wai/src/source_control/rules.rs`
**Depends on**: None - starts once Phase 1 is done
**Reuses**: `Status` (T3)
**Requirement**: SC-04, SC-05, SC-06, SC-07, SC-08, SC-09, SC-25, SC-26

**Done when**:

- [x] `source_control::rules::tests::cpr_groups_put_conflicts_above_staged`, `cpr_groups_count_and_name_each_group`, `cpr_empty_groups_read_nothing_staged_and_no_changes`, `cpr_groups_cap_at_300_with_n_more_files`, `cpr_rows_show_name_folder_counts_and_letter`, `cpr_branch_line_reads_branch_ahead_behind` and `cpr_branch_line_reads_detached_at_hash` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 40 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: group source control files`

---

### T9: The primary button

**What**: `rules::primary(&Facts) -> Primary { label, hint, enabled, action }`, first match wins: running action (spinner, its label), "Creating PR…", conflicts, staged with message, staged without, unstaged only (Stage All), behind (Pull N), ahead with upstream (Push N), ahead without upstream (Publish Branch N, or disabled without `origin`), pushed non-default branch without a PR (Create PR, or disabled without `gh`), watched PR, otherwise "Nothing to commit". Hints and labels are the spec's words.
**Where**: `crates/wai/src/source_control/rules.rs`
**Depends on**: T8
**Reuses**: `Status`, `PullRequest` (T2)
**Requirement**: SC-34, SC-35, SC-36, SC-37, SC-38, SC-39, SC-40, SC-41, SC-42, SC-43, SC-44, SC-58, PR-04, PR-06

**Done when**:

- [x] `source_control::rules::tests::cpr_primary_running_action_disables_with_its_label`, `cpr_primary_conflicts_read_resolve_conflicts_first`, `cpr_primary_staged_with_message_commits`, `cpr_primary_staged_without_message_asks_for_one`, `cpr_primary_unstaged_only_stages_all`, `cpr_primary_behind_pulls`, `cpr_primary_ahead_with_upstream_pushes`, `cpr_primary_ahead_without_upstream_publishes`, `cpr_primary_pushed_branch_creates_pr`, `cpr_primary_gh_missing_disables_create_pr`, `cpr_primary_creating_pr_reads_creating_pr`, `cpr_primary_watched_pr_reads_watching` and `cpr_primary_otherwise_nothing_to_commit` pass, each asserting label, hint and enabled
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 53 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: choose the source control primary action`

---

### T10: The actions menu

**What**: `rules::menu(&Facts) -> Vec<MenuGroup>`: Commit, Commit & Push, "Commit, Push & Create PR" / Push, Pull, Fetch / Undo Last Commit, grouped as `captures/r03-source-control-menu.png`; disabled states and notes ("Nothing to pull", "Nothing to push", "Nothing to undo", "Add a remote named origin to publish").
**Where**: `crates/wai/src/source_control/rules.rs`
**Depends on**: T9
**Reuses**: `Facts` (T9)
**Requirement**: SC-48, SC-49, SC-50, SC-51, SC-58, SC-63, PR-07

**Done when**:

- [x] `source_control::rules::tests::cpr_menu_lists_items_in_the_captures_groups`, `cpr_menu_commit_items_need_staged_files_and_a_message`, `cpr_menu_pull_needs_behind`, `cpr_menu_push_needs_ahead`, `cpr_no_origin_disables_publish_and_push` (the primary button and the menu's Push), `cpr_menu_undo_needs_an_unpushed_plain_commit` and `cpr_menu_default_branch_disables_create_pr_chain` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 60 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: build the source control actions menu`

---

### T11: Discard dialogs

**What**: `rules::discard_dialog(&[File]) -> Dialog { title, body, confirm }` with Orca's copy for one tracked file, one untracked file and "Discard all" with the file count.
**Where**: `crates/wai/src/source_control/rules.rs`
**Depends on**: T10
**Reuses**: `File` (T3)
**Requirement**: SC-16, SC-17, SC-18

**Done when**:

- [x] `source_control::rules::tests::cpr_discard_dialog_for_a_tracked_file`, `cpr_discard_dialog_for_an_untracked_file` and `cpr_discard_all_dialog_counts_files` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 63 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: word the discard confirmations`

---

### T12: Draft prompts

**What**: `rules::draft_prompt(branch, name_status, patch) -> String` (first line `wai draft:`, the spec's prompt, branch, file list, patch cut at 200,000 characters, file list only over 10 MB); `rules::pr_prompt(base, log) -> String` (the commits since the base; reply as a title line, a blank line and the body); `rules::pr_text(reply) -> Option<(String, String)>`.
**Where**: `crates/wai/src/source_control/rules.rs`
**Depends on**: T11
**Reuses**: none
**Requirement**: SC-28, PR-02

**Done when**:

- [x] `source_control::rules::tests::cpr_draft_prompt_holds_branch_files_and_patch`, `cpr_draft_prompt_cuts_the_patch_at_200000_characters`, `cpr_draft_prompt_over_10_mb_lists_files_only`, `cpr_pr_prompt_lists_commits_since_base` and `cpr_pr_text_reads_title_and_body` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`, then the `**Build**` line (end of Phase 2)
- [x] Test count: 68 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: build
**Commit**: `feat: write the commit and pull request draft prompts`

---

### T13: Reading `gh` and the checks line

**What**: `pr::parse_view(view_json, review_comments_json) -> Read` (state, head, base, head sha, checks with status and times, review decision with the requester, conflict, reviews and comments with ids, authors, files and lines); `pr::checks_line(&PullRequest, now) -> ChecksLine` ("<N> checks running" with the time since the first started, the failed list then "<N> other checks passed" or "running", "<N> checks passed", "No checks", "Changes requested by <login>", "Conflicts with <base>", "Merged", "Closed").
**Where**: `crates/wai/src/pr.rs` (new)
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `PullRequest` (T2), `serde_json`
**Requirement**: PR-09, PR-10, PR-11, PR-12, PR-13, PR-14

**Done when**:

- [x] `pr::tests::cpr_parse_view_reads_state_checks_review_and_conflict`, `cpr_checks_line_running_counts_and_times`, `cpr_checks_line_lists_failed_then_others`, `cpr_checks_line_all_passed_or_none`, `cpr_checks_line_changes_requested_and_conflict` and `cpr_checks_line_merged_or_closed` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 74 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: read a pull request from gh`

---

### T14: The watch step: baseline and wakes

**What**: `pr::step(record, read, me) -> Step { record, wake, settle, stop }`: the first read only records; a check failed on the head and not in `seen_failed`, a review requesting changes or with text or a comment not in `seen_items` and not by `me`, and conflict turning on each go into one `Wake`.
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T13
**Reuses**: `Read` (T13)
**Requirement**: PR-19, PR-21, PR-22, PR-23, PR-24, PR-37

**Done when**:

- [x] `pr::tests::cpr_first_read_wakes_nothing`, `cpr_new_failed_check_on_head_wakes`, `cpr_same_failed_check_wakes_once`, `cpr_failed_again_on_a_new_head_wakes_again`, `cpr_reviews_and_comments_by_others_wake_but_not_mine`, `cpr_turning_conflicted_wakes_once`, `cpr_several_findings_make_one_wake` and `cpr_saved_baseline_wakes_for_items_after_it` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 82 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: decide when a pull request wakes the agent`

---

### T15: The watch step: stops and settling

**What**: `step` stops and settles on merged or closed; counts comment-only wakes and stops at 10 ("Stopped after 10 wakes from comments alone"); resets the count on a failed check, a conflict or a new head; counts failed reads and stops at 8 with the error's first line; ends an until-checks snooze when no check runs, the PR settles or the watch stops; `pr::restart(record)` takes a new baseline.
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T14
**Reuses**: `Step` (T14)
**Requirement**: PR-30, PR-32, PR-33, PR-34, PR-36, PR-44, PR-45, PR-51, PR-52

**Done when**:

- [x] `pr::tests::cpr_merged_or_closed_stops_and_settles`, `cpr_ten_comment_only_wakes_stop_the_watch`, `cpr_failed_check_conflict_or_new_head_resets_the_count`, `cpr_eight_failed_reads_stop_with_the_error`, `cpr_no_running_check_ends_until_checks`, `cpr_stop_ends_until_checks` and `cpr_start_watching_takes_a_new_baseline` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 89 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: stop and settle a pull request watch`

---

### T16: The wake message and its event row

**What**: `pr::wake_message(&Wake, &PullRequest) -> String` (first line `wai: <event words>`, the PR's number and URL, the items with comments cut at 500 characters and "…", at most 10 then "Read the rest with `gh pr view <N> --comments`", the instruction); `pr::parse_wake(text) -> Option<WakeRow { title, meta, items }>`, title "Checks failed on #N", "Conflict on #N" or "New review on #N" (first that applies).
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T15
**Reuses**: `Wake` (T14)
**Requirement**: PR-25, PR-26, PR-27

**Done when**:

- [x] `pr::tests::cpr_wake_message_holds_number_url_items_and_instruction`, `cpr_wake_message_cuts_comments_at_500_and_10_items`, `cpr_wake_message_parses_back_into_the_event_row`, `cpr_event_row_title_picks_checks_then_conflict_then_review` and `cpr_ordinary_text_is_not_an_event_row` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 94 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: write the pull request wake message`

---

### T17: The row's tag and subtitle

**What**: `pr::row(&PullRequest) -> RowPr { tag: "#N", tone: Red | Green | Grey, merged_icon, subtitle }` with the spec's subtitle order, "Merged in #N", "Closed #N" and "Until checks finish on #N".
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T16
**Reuses**: `PullRequest` (T2)
**Requirement**: PR-39, PR-40, PR-41, PR-42, PR-44, PR-45, PR-50

**Done when**:

- [x] `pr::tests::cpr_row_tag_reads_hash_number`, `cpr_row_tag_red_on_failed_conflict_or_changes_requested`, `cpr_row_tag_green_with_merge_icon_when_merged`, `cpr_row_subtitle_picks_the_first_that_applies`, `cpr_row_subtitle_merged_and_closed` and `cpr_row_subtitle_until_checks_finish` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`, then the `**Build**` line (end of Phase 3)
- [x] Test count: 100 `cpr_` tests pass (no silent deletions)

**Tests**: unit
**Gate**: build
**Commit**: `feat: describe a pull request on the session row`

---

### T18: The `gh` calls

**What**: `pr::create(gh, root, base, text: Option<(title, body)>) -> Result<Link, String>` (`gh pr create --base <base> --title <t> --body-file -`, ready, 60 s; `--fill` without text; "already exists" links that PR through `gh pr view --json`); `pr::read(gh, root, number)` (`gh pr view --json …` and `gh api repos/{owner}/{repo}/pulls/<n>/comments`, 120 s); `pr::me(gh, root)`. `pr::tests::fake_gh(dir)` writes the fake script and its answer file.
**Where**: `crates/wai/src/pr.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: `proc::run`, `claude_plugins::tests::fake` (`claude_plugins.rs:157`)
**Requirement**: PR-01, PR-03, PR-05, SC-65

**Done when**:

- [x] `pr::tests::cpr_create_passes_base_title_and_body_ready`, `cpr_create_without_text_uses_fill`, `cpr_create_links_an_existing_pr`, `cpr_read_combines_view_and_review_comments` and `cpr_gh_runs_without_a_prompt` (`GH_PROMPT_DISABLED=1`, null stdin) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- cpr_`
- [x] Test count: 105 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: quick
**Commit**: `feat: create and read pull requests with gh`

---

### T19: Hidden asks

**What**: `Workspace::ask_hidden(agent, cwd, prompt, timeout) -> Task<Result<String, String>>` in `hidden_ask.rs`: `new_session`, record the id in `Workspace.hidden` and `AppState.hidden_sessions` (last 200), `prompt`, collect `AgentText` until `TurnEnded`, `close_session`; refuse permissions and questions; at the deadline (gpui timer) `cancel`, `close_session` and fail with `proc::timed_out(timeout)`. `route` handles hidden ids first and returns before any broadcast; History drops ids in `hidden_sessions`.
**Where**: `crates/wai/src/hidden_ask.rs` (new)
**Depends on**: T18
**Reuses**: `AgentRegistry::handle` (`agents.rs:138`), `AgentHandle::new_session`, `prompt`, `close_session`, `cancel` (`actor.rs:118-211`), `Workspace::route` (`workspace.rs:1459`)
**Requirement**: SC-28, SC-32, PR-02

**Done when**:

- [x] `hidden_ask::tests::cpr_hidden_ask_returns_the_agents_reply`, `cpr_hidden_ask_never_reaches_a_transcript_or_extensions`, `cpr_hidden_ask_refuses_permissions`, `cpr_hidden_ask_past_its_deadline_times_out` and `cpr_hidden_sessions_stay_out_of_history` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 110 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: ask an agent a question outside the transcript`

---

### T20: Review at a file

**What**: `ReviewPane::show(tab, file)` picks the tab and scrolls the file's card to the top; `Workspace::open_review_at(file)` opens Review on Uncommitted at that file.
**Where**: `crates/wai/src/review.rs`
**Depends on**: T19
**Reuses**: `ReviewPane::pick` (`review.rs:1027`), `Workspace::open_review` (`workspace.rs:3179`)
**Requirement**: SC-21

**Done when**:

- [x] `review::tests::cpr_show_picks_the_tab_and_puts_the_file_on_top` passes
- [x] The existing `review::tests::rev_` tests pass unchanged
- [x] Gate check passes: `Run wai`, then the `**Build**` line (end of Phase 4)
- [x] Test count: 111 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: build
**Commit**: `feat: open review at a file`

---

### T21: The Source Control entity and its refreshes

**What**: `SourceControl` entity (root, status, running, error, drafting, message, pending, settling) created by `ChatSession` when its folder is in a repository; `refresh` coalesces like Review's; refreshes on inspector open, turn end, action end, and files under the repository changing, `.git/index` included through `touches_source_control`.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: `ReviewPane::refresh` coalescing (`review.rs:952-994`), `disk_changed` (`workspace.rs:1119`), the turn-end hook (`workspace.rs:1643-1648`)
**Requirement**: SC-03, SC-22, SC-23

**Done when**:

- [x] `source_control::tests::cpr_session_in_a_repository_gets_source_control`, `cpr_refreshes_coalesce_into_one_run` and `cpr_refresh_triggers_show_the_new_state_within_2s` (inspector open, turn end, an action, a file written and `git add` from outside) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 114 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: track a session's repository status`

---

### T22: The section in the inspector

**What**: `source_control_section` in `agents_view.rs`, after Agents and Why It Needs You, in place of `changes_section` when the session has a `SourceControl`: the branch line with its tooltip, the groups and rows from `rules::groups`, file icons, muted folders, counts, letters; a snoozed session still shows only Snoozed.
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: T21
**Reuses**: `section()` (`agents_view.rs:381`), `render_agents` (`:298`), `icon_theme`
**Requirement**: SC-01, SC-03, SC-04, SC-07, SC-08, SC-09, SC-25

**Done when**:

- [x] `agents_view::tests::cpr_source_control_sits_under_agents_and_why`, `cpr_outside_git_shows_proposed_changes`, `cpr_branch_line_has_the_ahead_behind_tooltip`, `cpr_rows_show_icon_name_folder_counts_letter`, `cpr_group_headings_show_name_and_count`, `cpr_empty_groups_read_their_words` and `cpr_more_than_300_files_reads_n_more` pass
- [x] The existing `agents_view::tests::` pass unchanged
- [x] Gate check passes: `Run wai`
- [x] Test count: 121 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show source control in the inspector`

---

### T23: Stage and unstage from the rows

**What**: Hover and focus actions on rows (Changes: Discard "Discard changes…", Stage "Stage"; Staged: Unstage "Unstage"); "Stage all" and "Unstage all" in the headings; clicking a row calls `open_review_at`; staging a conflicted file resolves it.
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: T22
**Reuses**: `git::stage`, `unstage` (T5), `open_review_at` (T20)
**Requirement**: SC-10, SC-11, SC-12, SC-13, SC-14, SC-15, SC-21, SC-26

**Done when**:

- [x] `agents_view::tests::cpr_changes_row_shows_discard_and_stage_on_hover_and_focus`, `cpr_staged_row_shows_unstage_on_hover_and_focus`, `cpr_stage_click_moves_the_row`, `cpr_unstage_click_moves_the_row`, `cpr_stage_all_stages_untracked_too`, `cpr_unstage_all_keeps_the_changes`, `cpr_clicking_a_row_opens_review_at_the_file` and `cpr_conflicts_group_sits_above_staged_and_staging_resolves` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 129 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: stage and unstage files from the inspector`

---

### T24: Discard

**What**: Discard on a row and "Discard all…" ask through `Workspace::confirm` with `rules::discard_dialog`'s words (its `body` becomes `String`); a confirmed discard calls `git::discard`; Cancel leaves the files.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T23
**Reuses**: `Workspace::confirm` (`workspace.rs:4181`), `git::discard` (T5), `rules::discard_dialog` (T11)
**Requirement**: SC-16, SC-17, SC-18, SC-19, SC-20

**Done when**:

- [x] `agents_view::tests::cpr_discard_on_a_tracked_file_asks_discard_changes`, `cpr_discard_on_an_untracked_file_asks_delete`, `cpr_discard_all_asks_with_the_count`, `cpr_confirmed_discard_reverts_and_deletes_keeping_staged` and `cpr_cancelled_discard_changes_nothing` pass
- [x] The existing `confirm` callers' tests pass unchanged
- [x] Gate check passes: `Run wai`
- [x] Test count: 134 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: discard changes from the inspector`

---

### T25: The message box and the draft

**What**: The message box (`TextareaState::auto_grow`, placeholder "Message", up to 168 px then scroll) with the sparkles button ("Draft with <agent>", disabled "Stage changes to draft a message"); a draft reads the staged diff, asks through `ask_hidden` with `rules::draft_prompt` and 60 s, shows "<agent> is drafting from the staged diff…", replaces the text, or shows "Failed to draft the commit message" / "Drafting timed out after 60s" keeping the text.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T24
**Reuses**: `TextareaState::auto_grow` (`review.rs:744`), `ask_hidden` (T19), `rules::draft_prompt` (T12)
**Requirement**: SC-27, SC-28, SC-29, SC-30, SC-31, SC-32, SC-33

**Done when**:

- [x] `agents_view::tests::cpr_message_box_has_placeholder_and_sparkles`, `cpr_sparkles_disabled_without_staged_files`, `cpr_draft_shows_the_hint_and_stays_out_of_the_transcript`, `cpr_draft_replaces_the_text`, `cpr_failed_draft_keeps_the_text`, `cpr_draft_past_60s_reads_timed_out` and `cpr_message_box_grows_to_168px_then_scrolls` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 141 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draft the commit message with the session's agent`

---

### T26: The primary button and Commit

**What**: The split primary button (`DropdownButton`) draws `rules::primary`, a spinner while running; Commit and ⌘↩ in the box commit through `git::commit`; success empties the box and refreshes; any Git or `gh` failure puts its first line in the red hint until the next action.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T25
**Reuses**: `gpui_kit::component::button::DropdownButton`, `sidebar::Spinning` (`sidebar.rs:2613`), `git::commit` (T6)
**Requirement**: SC-24, SC-34, SC-45, SC-46, SC-47

**Done when**:

- [x] `agents_view::tests::cpr_primary_button_shows_spinner_and_label_while_running`, `cpr_commit_click_and_cmd_enter_commit_with_hooks`, `cpr_successful_commit_empties_box_and_grows_ahead`, `cpr_failed_commit_keeps_the_message` and `cpr_failed_command_shows_its_first_line_until_next_action` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 146 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: commit from the inspector`

---

### T27: The menu and its chains

**What**: The chevron ("More commit and remote actions") opens `rules::menu` as a popup; Commit & Push and "Commit, Push & Create PR" run as chains that stop at the first failed step; Escape or a click outside closes the menu.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T26
**Reuses**: `gpui_kit::component::menu`, `rules::menu` (T10)
**Requirement**: SC-48, SC-52, SC-54, SC-55

**Done when**:

- [x] `agents_view::tests::cpr_chevron_opens_the_menu`, `cpr_commit_and_push_commits_then_publishes`, `cpr_failed_chain_step_stops_the_rest` and `cpr_escape_or_outside_click_closes_the_menu` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 150 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add the commit and remote actions menu`

---

### T28: Push, pull, fetch and undo from the section

**What**: The primary button and the menu run `git::push`, `publish`, `pull`, `fetch` with `NETWORK_TIMEOUT`, and Undo Last Commit runs `git::undo_last` and puts the message in the box.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T27
**Reuses**: `git` network commands (T7), `undo_last` (T6)
**Requirement**: SC-56, SC-57, SC-59, SC-60, SC-62, SC-63, SC-64

**Done when**:

- [x] `agents_view::tests::cpr_push_button_pushes_upstream`, `cpr_publish_button_sets_origin_upstream`, `cpr_pull_button_fast_forwards`, `cpr_fetch_item_updates_behind`, `cpr_undo_puts_the_message_back_and_keeps_files_staged` and `source_control::tests::cpr_undo_is_disabled_for_pushed_root_or_merge_heads` pass
- [x] Gate check passes: `Run wai`, then the `**Build**` line (end of Phase 5)
- [x] Test count: 156 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: build
**Commit**: `feat: push, pull, fetch and undo from the inspector`

---

### T29: The pull request on the session

**What**: `ChatSession.pr: Option<PullRequest>` and `ChatEvent::PrChanged`; `pr_watch.rs` holds `impl Workspace { fn set_pr(..) }`, which saves state; `save_state` writes `OpenSession.pr` and `restore` puts it back; `Workspace.gh: Option<PathBuf>` (from `find_program("gh")`, set by tests).
**Where**: `crates/wai/src/pr_watch.rs` (new)
**Depends on**: None - starts once Phase 5 is done
**Reuses**: the `review_comments` save and restore path (`workspace.rs:1355-1379, 1161-1210`)
**Requirement**: PR-16

**Done when**:

- [x] `pr_watch::tests::cpr_pr_link_survives_relaunch` passes
- [x] Gate check passes: `Run wai`
- [x] Test count: 157 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: keep the session's pull request across relaunches`

---

### T30: Create PR

**What**: Create PR (button and chain) pushes or publishes when ↑ is above 0, asks `ask_hidden` with `rules::pr_prompt` (60 s), calls `pr::create` with the text or `--fill`, links an existing PR, sets `ChatSession.pr` watching; the button reads "Creating PR…" meanwhile.
**Where**: `crates/wai/src/source_control.rs`
**Depends on**: T29
**Reuses**: `pr::create` (T18), `ask_hidden` (T19), `set_pr` (T29)
**Requirement**: PR-01, PR-02, PR-03, PR-04, PR-05, SC-53

**Done when**:

- [x] `source_control::tests::cpr_create_pr_pushes_first_then_creates_a_ready_pr`, `cpr_create_pr_drafts_title_and_body_out_of_the_transcript`, `cpr_failed_pr_draft_falls_back_to_fill`, `cpr_existing_pr_is_linked`, `cpr_commit_push_and_create_pr_chain` and `agents_view::tests::cpr_create_pr_reads_creating_pr_while_running` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 163 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: create the pull request from the inspector`

---

### T31: The Pull Request section

**What**: `pull_request_section` under Source Control: number and title, "<head> into <base>", `pr::checks_line` with a spinner and the running time, Open in Browser (`cx.open_url`).
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: T30
**Reuses**: `section()`, `pr::checks_line` (T13), `sidebar::Spinning`
**Requirement**: PR-08, PR-09, PR-10, PR-15

**Done when**:

- [x] `agents_view::tests::cpr_pull_request_section_under_source_control`, `cpr_pull_request_section_shows_number_title_and_branches`, `cpr_checks_running_shows_spinner_and_time` and `cpr_open_in_browser_opens_the_url` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 167 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the pull request in the inspector`

---

### T32: The Watching section

**What**: `watching_section` under Pull Request while watched or stopped: Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive", the stop reason when stopped, Stop Watching / Start Watching (`pr::restart`), Open in Browser.
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: T31
**Reuses**: `section()`, `pr::restart` (T15)
**Requirement**: PR-20, PR-32, PR-34, PR-35, PR-36

**Done when**:

- [x] `agents_view::tests::cpr_watching_section_lists_checks_wakes_stops`, `cpr_stop_watching_stops_at_once`, `cpr_start_watching_restarts_with_a_baseline` and `cpr_stopped_watch_shows_why` pass
- [x] Gate check passes: `Run wai`, then the `**Build**` line (end of Phase 6)
- [x] Test count: 171 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: build
**Commit**: `feat: show the pull request watch in the inspector`

---

### T33: The watch loop

**What**: A 10 s loop on gpui's clock queues each watched PR whose read is due (10 s after a link or a launch, then every 2 minutes), runs one `pr::read` at a time, applies `pr::step` and saves; archiving a session drops its watch.
**Where**: `crates/wai/src/pr_watch.rs`
**Depends on**: None - starts once Phase 6 is done
**Reuses**: the `WAKE_EVERY` loop (`workspace.rs:67, 637`), `pr::read`, `pr::me` (T18), `pr::step` (T14)
**Requirement**: PR-18, PR-31, PR-38

**Done when**:

- [x] `pr_watch::tests::cpr_first_read_within_10s_then_every_2_minutes`, `cpr_reads_run_one_at_a_time`, `cpr_watch_resumes_after_relaunch` and `cpr_archive_stops_the_watch` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 175 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: read watched pull requests every two minutes`

---

### T34: Waking the agent

**What**: A step's wake becomes `pr::wake_message`, held on the record while the session works or needs the user, sent through `deliver` when the turn ends (loading an unloaded session first); archiving drops a held wake.
**Where**: `crates/wai/src/pr_watch.rs`
**Depends on**: T33
**Reuses**: `ChatSession::deliver`, `after_load`, `load_restored` (`chat/input.rs:409, 539`, `chat/view.rs:1335`), the turn-end hook
**Requirement**: PR-21, PR-24, PR-28, PR-29, PR-31, PR-37

**Done when**:

- [x] `pr_watch::tests::cpr_failed_check_wakes_the_agent_once`, `cpr_wake_waits_for_the_turn_to_end`, `cpr_wake_loads_an_unloaded_session`, `cpr_archived_session_with_a_held_wake_sends_nothing`, `cpr_wake_returns_snoozed_or_done_to_active` and `cpr_missed_items_wake_at_the_first_read_after_relaunch` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 181 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: wake the agent on pull request changes`

---

### T35: The event row in the transcript

**What**: A `User` item that parses with `pr::parse_wake` draws as a collapsed event row (title, red meta "<K> failed" / "<K> new"), expanding like a tool row to list the failed checks with durations, "<N> other checks passed" and each comment's author and first line.
**Where**: `crates/wai/src/chat/render.rs`
**Depends on**: T34
**Reuses**: `render_tool` expansion (`chat/render.rs:561`), `pr::parse_wake` (T16)
**Requirement**: PR-25, PR-26

**Done when**:

- [x] `chat::render::tests::cpr_wake_message_draws_as_a_collapsed_event_row` and `cpr_event_row_expands_to_list_items` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 183 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draw pull request wakes as event rows`

---

### T36: Settling on merge or close

**What**: A step's settle marks the session Done (now, or when its turn ends) so its row reads "Merged in #N" or "Closed #N".
**Where**: `crates/wai/src/pr_watch.rs`
**Depends on**: T35
**Reuses**: `Workspace::mark_done` (`workspace.rs:3038`)
**Requirement**: PR-30, PR-44, PR-45, PR-46

**Done when**:

- [x] `pr_watch::tests::cpr_merge_marks_done_with_merged_in`, `cpr_close_marks_done_with_closed` and `cpr_merge_during_a_turn_waits_for_it` pass
- [x] Gate check passes: `Run wai`, then the `**Build**` line (end of Phase 7)
- [x] Test count: 186 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: build
**Commit**: `feat: move a session to done when its pull request settles`

---

### T37: The tag on the row

**What**: `meta()` takes `Option<RowPr>` and draws the pull-request icon and "#N" in place of the agent's name, red, green with the merge icon, or grey.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: None - starts once Phase 7 is done
**Reuses**: `meta` (`sidebar.rs:2685`), `open_row` (`:1903, :1995`), `pr::row` (T17)
**Requirement**: PR-39, PR-40, PR-41

**Done when**:

- [x] `sidebar::tests::cpr_row_shows_the_pr_tag_in_place_of_the_agent` and `cpr_row_tag_takes_its_tone` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 188 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the pull request tag on session rows`

---

### T38: The subtitle on the row

**What**: `detail()` uses `pr::row(..).subtitle` for Active and Done sessions with a PR; Working and Needs You keep R-01's words (AD-007).
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T37
**Reuses**: `detail` (`sidebar.rs:137`)
**Requirement**: PR-42, PR-43, PR-44, PR-45

**Done when**:

- [x] `sidebar::tests::cpr_active_row_reads_the_pr_subtitle`, `cpr_working_or_needs_you_keep_their_subtitle` and `cpr_done_row_reads_merged_or_closed` pass
- [x] The existing `sidebar::tests::` pass unchanged
- [x] Gate check passes: `Run wai`
- [x] Test count: 191 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: say where the pull request stands on the session row`

---

### T39: Until Checks Finish

**What**: `snooze_menu` adds "Until Checks Finish" after the presets (disabled "Needs a pull request" or "No checks running"); picking it sets `Snoozed { until: i64::MAX }` and `until_checks`; the watch ends it through `pr::step`'s rules.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T38
**Reuses**: `snooze_menu`, `timed_item` (`sidebar.rs:2831-2848`), `Workspace::snooze` (`workspace.rs:2916`), `wake_due` (`:3013`)
**Requirement**: PR-47, PR-48, PR-49, PR-50, PR-51, PR-52

**Done when**:

- [x] `sidebar::tests::cpr_snooze_menu_has_until_checks_finish`, `cpr_until_checks_needs_a_pr`, `cpr_until_checks_needs_a_running_check`, `cpr_until_checks_snoozes_with_its_subtitle`, `pr_watch::tests::cpr_until_checks_ends_when_checks_finish` and `cpr_stopping_the_watch_ends_until_checks` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 197 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: snooze a session until its checks finish`

---

### T40: Extensions read the pull request

**What**: `HostEvent::SessionPr { agent, session, pr }` → `event/session_pr` for `sessions:read`, sent on `ChatEvent::PrChanged`; `listed_sessions` adds `pr`; `API = "1.26"`; `docs/extensions.md` documents both and the version; the `api_is_1_25` test becomes `cpr_api_is_1_26_and_documented` (it also reads `docs/extensions.md`), and `tests/host.rs:145` reads 1.26.
**Where**: `crates/wai/src/ext_host.rs`
**Depends on**: T39
**Reuses**: `session_state_event` (`workspace.rs:476`), `listed_sessions` (`workspace.rs:2346`), `HostEvent::SessionState` (`wai-ext/src/host.rs:187`)
**Requirement**: PR-53, PR-54, PR-55

**Done when**:

- [x] `ext_host::tests::cpr_sessions_list_holds_pr` and `cpr_session_pr_event_on_change` pass, and `Run ext` passes `cpr_api_is_1_26_and_documented`
- [x] Gate check passes: `Run wai` and `Run ext`, then the `**Build**` line (end of Phase 8)
- [x] Test count: 199 `cpr_` tests pass in `wai`, 1 in `wai-ext` (no silent deletions; `api_is_1_25` is renamed, not dropped)

**Tests**: integration
**Gate**: build
**Commit**: `feat: give extensions the session's pull request`

---

### T41: Toolbar without the activity viewer

**What**: Remove `status_words`, the project chip, the rule, the status capsule (`topbar-status`, `topbar-usage`, `session-usage`, `session-cost`), the `wai.status` hide entry, and the helpers left without callers (`lifecycle::topbar`, `review::diff::status`). Their tests go with them, AD-013 superseding R-04's REV-12 and REV-13: `topbar.rs:505-713` viewer tests, `top_bar_timer_clears_the_usage`, `top_bar_project_moves_the_window`, `header_shows_the_conversation_cost`, `rev_status_reads_reviewing_n_changed_files`, `rev_status_keeps_the_sessions_words_while_busy`; `top_bar_fits_narrow_window` and `top_bar_fits_four_extension_items` are rewritten for the toolbar without it.
**Where**: `crates/wai/src/topbar.rs`
**Depends on**: None - starts once Phase 8 is done
**Reuses**: `render_top_bar`
**Requirement**: SC-66

**Done when**:

- [x] `topbar::tests::cpr_toolbar_shows_title_then_buttons_only` passes
- [x] The rewritten `top_bar_fits_narrow_window` and `top_bar_fits_four_extension_items` pass; every removed test is named in the commit body
- [x] Gate check passes: `Run wai`
- [x] Test count: 200 `cpr_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: remove the activity viewer from the toolbar`

---

### T42: Design system entries

**What**: Under Components: `Source Control section`, `Split primary button`, `Pull request tag`, `Pull Request section`, `Watching section`, `Event row`, each with roles, sizes and states; the Activity capsule and the status capsule leave Layout and Components.
**Where**: `docs/design-system.md`
**Depends on**: T41
**Reuses**: the doc's "Round D additions" style
**Requirement**: SC-67

**Done when**:

- [x] The six headings are in the doc, and neither "Activity capsule" nor `topbar-status` is
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: add source control and pull requests to the design system`

---

### T43: Capture trigger for the R-03 screens

**What**: `WAI_SHOT_SOURCE_CONTROL=<state>` in `screenshot()`, each with a throwaway repository, set `PullRequest`s (no `gh`), the capture's sessions in the sidebar, the mockup's bottom-bar extensions and `WAI_SHOT_SIZE=1512x982` (L-032): `staged` (Staged and Changes, empty message, Commit disabled), `menu` (a drafted message, the menu open), `pr` (Stage All, the Pull Request section with checks running, `#42` and `#41` rows, Snoozed and Done rows), `failed` (failed checks, Watching, the event row "Checks failed on #42, wai woke Claude"); `WAI_SHOT_PALETTE` gives the dark theme.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T42
**Reuses**: `screenshot()` (`app.rs:416-447`), `review_shot` (`app.rs:1331`)
**Requirement**: SC-01, SC-02, SC-48, PR-08, PR-17, PR-20

**Done when**:

- [x] `.specs/features/commit-pr/captures/r03-source-control-light.running.png`, `.specs/features/commit-pr/captures/r03-source-control-dark.running.png`, `.specs/features/commit-pr/captures/r03-source-control-menu.running.png`, `.specs/features/commit-pr/captures/r03-source-control-pr.running.png`, `.specs/features/commit-pr/captures/r03-pr-light.running.png` and `.specs/features/commit-pr/captures/r03-pr-dark.running.png` saved at 1512x982 from the screenshot build
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add capture triggers for the source control screens`

---

## Checks

### P1: Source Control section

**C1** - Opening the inspector on a session in a Git repository draws Source Control under Agents and Why It Needs You, in place of Proposed changes, as in `captures/r03-source-control-light.png` (SC-01, AC 1)
Proof: browser captures/r03-source-control-light.running.png

**C2** - The dark theme draws the Source Control section as in `captures/r03-source-control-dark.png` (SC-02, AC 2)
Proof: browser captures/r03-source-control-dark.running.png

**C3** - A session outside Git shows Proposed changes and no Source Control (SC-03, AC 3)
Proof: run wai | agents_view::tests::cpr_outside_git_shows_proposed_changes ... ok

**C4** - The first line shows the branch, ↑ ahead and ↓ behind, with the tooltip "Commits ahead and behind origin" (SC-04, AC 4)
Proof: run wai | agents_view::tests::cpr_branch_line_has_the_ahead_behind_tooltip ... ok

**C5** - A detached `HEAD` reads "Detached at <7-character hash>" (SC-05, AC 5)
Proof: run wai | source_control::rules::tests::cpr_branch_line_reads_detached_at_hash ... ok

**C6** - Staged lists staged files, Changes lists unstaged and untracked files but not ignored ones, and a file with both is in both (SC-06, AC 6)
Proof: run wai | git::tests::cpr_status_lists_staged_unstaged_and_untracked ... ok

**C7** - Each row shows a file icon, the name, its repository-relative folder in muted text, the group's `+N −N` and the letter (SC-07, AC 7)
Proof: run wai | agents_view::tests::cpr_rows_show_icon_name_folder_counts_letter ... ok

**C8** - Each group heading shows its name and file count (SC-08, AC 8)
Proof: run wai | agents_view::tests::cpr_group_headings_show_name_and_count ... ok

**C9** - An empty Staged reads "Nothing staged" and an empty Changes reads "No changes" (SC-09, AC 9)
Proof: run wai | agents_view::tests::cpr_empty_groups_read_their_words ... ok

**C10** - Hovering or focusing a Changes row shows Discard ("Discard changes…") and Stage ("Stage") (SC-10, AC 10)
Proof: run wai | agents_view::tests::cpr_changes_row_shows_discard_and_stage_on_hover_and_focus ... ok

**C11** - Hovering or focusing a Staged row shows Unstage ("Unstage") (SC-11, AC 11)
Proof: run wai | agents_view::tests::cpr_staged_row_shows_unstage_on_hover_and_focus ... ok

**C12** - Clicking Stage stages the file and its row moves to Staged (SC-12, AC 12)
Proof: run wai | agents_view::tests::cpr_stage_click_moves_the_row ... ok

**C13** - Clicking Unstage unstages the file keeping its changes and its row moves to Changes (SC-13, AC 13)
Proof: run wai | agents_view::tests::cpr_unstage_click_moves_the_row ... ok

**C14** - "Stage all" stages every file in Changes, untracked files included (SC-14, AC 14)
Proof: run wai | agents_view::tests::cpr_stage_all_stages_untracked_too ... ok

**C15** - "Unstage all" unstages every staged file keeping its changes (SC-15, AC 15)
Proof: run wai | agents_view::tests::cpr_unstage_all_keeps_the_changes ... ok

**C16** - Discard on a tracked file asks `Discard changes to "<name>"?`, "This will revert the unstaged changes to this file. This cannot be undone.", Cancel and Discard (SC-16, AC 16)
Proof: run wai | agents_view::tests::cpr_discard_on_a_tracked_file_asks_discard_changes ... ok

**C17** - Discard on an untracked file asks `Delete "<name>"?`, "This will permanently delete this file. This cannot be undone.", Cancel and Delete (SC-17, AC 17)
Proof: run wai | agents_view::tests::cpr_discard_on_an_untracked_file_asks_delete ... ok

**C18** - "Discard all…" asks "Discard all unstaged changes?" with the file count in its body, Cancel and Discard All (SC-18, AC 18)
Proof: run wai | agents_view::tests::cpr_discard_all_asks_with_the_count ... ok

**C19** - A confirmed discard reverts the named files' unstaged changes and deletes the untracked ones, keeping staged changes (SC-19, AC 19)
Proof: run wai | agents_view::tests::cpr_confirmed_discard_reverts_and_deletes_keeping_staged ... ok

**C20** - A cancelled discard changes no file (SC-20, AC 20)
Proof: run wai | agents_view::tests::cpr_cancelled_discard_changes_nothing ... ok

**C21** - Clicking a row opens Review on Uncommitted with that file at the top (SC-21, AC 21)
Proof: run wai | agents_view::tests::cpr_clicking_a_row_opens_review_at_the_file ... ok

**C22** - Opening the inspector, a turn ending, an action finishing and a file changing under the repository each show the new state within 2 s (SC-22, AC 22)
Proof: run wai | source_control::tests::cpr_refresh_triggers_show_the_new_state_within_2s ... ok

**C23** - Refresh requests during a Git run coalesce into one more run (SC-23, AC 23)
Proof: run wai | source_control::tests::cpr_refreshes_coalesce_into_one_run ... ok

**C24** - A failed Git or `gh` command shows its first error line in red until the next action (SC-24, AC 24)
Proof: run wai | agents_view::tests::cpr_failed_command_shows_its_first_line_until_next_action ... ok

**C25** - A group with 301 files lists 300 and "1 more files" (SC-25, AC 25)
Proof: run wai | agents_view::tests::cpr_more_than_300_files_reads_n_more ... ok

**C26** - Conflicted files sit in "Conflicts" above Staged with the letter C, and staging one marks it resolved (SC-26, AC 26)
Proof: run wai | agents_view::tests::cpr_conflicts_group_sits_above_staged_and_staging_resolves ... ok

### P1: Commit with a drafted message

**C27** - The message box shows "Message" and a sparkles button "Draft with <agent>" (SC-27, AC 1)
Proof: run wai | agents_view::tests::cpr_message_box_has_placeholder_and_sparkles ... ok

**C28** - The sparkles button drafts from the branch and the staged diff with "<agent> is drafting from the staged diff…" showing, and nothing reaches the transcript (SC-28, AC 2)
Proof: run wai | agents_view::tests::cpr_draft_shows_the_hint_and_stays_out_of_the_transcript ... ok

**C29** - The arriving draft replaces the box's text (SC-29, AC 3)
Proof: run wai | agents_view::tests::cpr_draft_replaces_the_text ... ok

**C30** - With nothing staged the sparkles button is disabled with "Stage changes to draft a message" (SC-30, AC 4)
Proof: run wai | agents_view::tests::cpr_sparkles_disabled_without_staged_files ... ok

**C31** - A failed draft reads "Failed to draft the commit message" in red and keeps the box's text (SC-31, AC 5)
Proof: run wai | agents_view::tests::cpr_failed_draft_keeps_the_text ... ok

**C32** - A draft past 60 s stops and reads "Drafting timed out after 60s" in red (SC-32, AC 6)
Proof: run wai | agents_view::tests::cpr_draft_past_60s_reads_timed_out ... ok

**C33** - The message box grows to 168 px, then scrolls (SC-33, AC 7)
Proof: run wai | agents_view::tests::cpr_message_box_grows_to_168px_then_scrolls ... ok

**C34** - While an action runs the primary button is disabled with a spinner and that action's label (SC-34, AC 8)
Proof: run wai | agents_view::tests::cpr_primary_button_shows_spinner_and_label_while_running ... ok

**C35** - With conflicts the primary button reads Commit, disabled, hint "Resolve conflicts first" (SC-35, AC 9)
Proof: run wai | source_control::rules::tests::cpr_primary_conflicts_read_resolve_conflicts_first ... ok

**C36** - Staged files and a message give Commit, enabled, hint "Commit the staged files" (SC-36, AC 10)
Proof: run wai | source_control::rules::tests::cpr_primary_staged_with_message_commits ... ok

**C37** - Staged files and no message give Commit, disabled, hint "Write or draft a message first" (SC-37, AC 11)
Proof: run wai | source_control::rules::tests::cpr_primary_staged_without_message_asks_for_one ... ok

**C38** - Nothing staged with changes gives Stage All, hint "Stage every change" (SC-38, AC 12)
Proof: run wai | source_control::rules::tests::cpr_primary_unstaged_only_stages_all ... ok

**C39** - A clean tree with ↓ 3 gives "Pull 3", hint "Pull from origin" (SC-39, AC 13)
Proof: run wai | source_control::rules::tests::cpr_primary_behind_pulls ... ok

**C40** - A clean tree, ↓ 0, ↑ 2 and an upstream give "Push 2", hint "Push to origin" (SC-40, AC 14)
Proof: run wai | source_control::rules::tests::cpr_primary_ahead_with_upstream_pushes ... ok

**C41** - A clean tree, ↑ 2 and no upstream give "Publish Branch 2", hint "Push and set origin as upstream" (SC-41, AC 15)
Proof: run wai | source_control::rules::tests::cpr_primary_ahead_without_upstream_publishes ... ok

**C42** - A clean, synced, non-default branch with an upstream and no PR gives Create PR, hint "Open a pull request into main with gh" (SC-42, AC 16)
Proof: run wai | source_control::rules::tests::cpr_primary_pushed_branch_creates_pr ... ok

**C43** - A clean tree with a watched PR #42 gives Commit, disabled, hint "Nothing to commit. wai is watching #42" (SC-43, AC 17)
Proof: run wai | source_control::rules::tests::cpr_primary_watched_pr_reads_watching ... ok

**C44** - Otherwise the button reads Commit, disabled, hint "Nothing to commit" (SC-44, AC 18)
Proof: run wai | source_control::rules::tests::cpr_primary_otherwise_nothing_to_commit ... ok

**C45** - Clicking Commit, and ⌘↩ in the box, commit the staged files with the message, running the hooks (SC-45, AC 19)
Proof: run wai | agents_view::tests::cpr_commit_click_and_cmd_enter_commit_with_hooks ... ok

**C46** - A successful commit empties the box, empties Staged of the committed files and grows ↑ by one (SC-46, AC 20)
Proof: run wai | agents_view::tests::cpr_successful_commit_empties_box_and_grows_ahead ... ok

**C47** - A failed commit keeps the message in the box (SC-47, AC 21)
Proof: run wai | agents_view::tests::cpr_failed_commit_keeps_the_message ... ok

**C48** - The chevron opens Commit, Commit & Push, "Commit, Push & Create PR", Push, Pull, Fetch and Undo Last Commit in the groups of `captures/r03-source-control-menu.png` (SC-48, AC 22)
Proof: browser captures/r03-source-control-menu.running.png

**C49** - With nothing staged or no message, the three Commit items are disabled (SC-49, AC 23)
Proof: run wai | source_control::rules::tests::cpr_menu_commit_items_need_staged_files_and_a_message ... ok

**C50** - With ↓ 0 Pull is disabled with "Nothing to pull" (SC-50, AC 24)
Proof: run wai | source_control::rules::tests::cpr_menu_pull_needs_behind ... ok

**C51** - With ↑ 0 Push is disabled with "Nothing to push" (SC-51, AC 25)
Proof: run wai | source_control::rules::tests::cpr_menu_push_needs_ahead ... ok

**C52** - Commit & Push commits, then pushes or publishes (SC-52, AC 26)
Proof: run wai | agents_view::tests::cpr_commit_and_push_commits_then_publishes ... ok

**C53** - "Commit, Push & Create PR" commits, publishes, then creates the PR (SC-53, AC 27)
Proof: run wai | source_control::tests::cpr_commit_push_and_create_pr_chain ... ok

**C54** - A failed chain step runs none of the steps after it (SC-54, AC 28)
Proof: run wai | agents_view::tests::cpr_failed_chain_step_stops_the_rest ... ok

**C55** - Escape or a click outside closes the open menu (SC-55, AC 29)
Proof: run wai | agents_view::tests::cpr_escape_or_outside_click_closes_the_menu ... ok

### P1: Push, pull, fetch and undo

**C56** - "Push <N>" pushes the branch to its upstream (SC-56, AC 1)
Proof: run wai | agents_view::tests::cpr_push_button_pushes_upstream ... ok

**C57** - "Publish Branch <N>" pushes `HEAD` to `origin` and sets the upstream (SC-57, AC 2)
Proof: run wai | agents_view::tests::cpr_publish_button_sets_origin_upstream ... ok

**C58** - With no upstream and no `origin`, Publish Branch and Push are disabled with "Add a remote named origin to publish" (SC-58, AC 3)
Proof: run wai | source_control::rules::tests::cpr_no_origin_disables_publish_and_push ... ok

**C59** - "Pull <N>" pulls fast-forward only (SC-59, AC 4)
Proof: run wai | agents_view::tests::cpr_pull_button_fast_forwards ... ok

**C60** - Fetch fetches the upstream's remote and updates ↓ (SC-60, AC 5)
Proof: run wai | agents_view::tests::cpr_fetch_item_updates_behind ... ok

**C61** - ↓ changes only after a Fetch, Pull or Push (SC-61, AC 6)
Proof: run wai | git::tests::cpr_behind_changes_only_after_fetch_pull_or_push ... ok

**C62** - Undo Last Commit undoes `HEAD`, keeps its files staged and puts its message in the box (SC-62, AC 7)
Proof: run wai | agents_view::tests::cpr_undo_puts_the_message_back_and_keeps_files_staged ... ok

**C63** - With `HEAD` pushed, without a parent or a merge, Undo Last Commit is disabled with "Nothing to undo" (SC-63, AC 8)
Proof: run wai | source_control::tests::cpr_undo_is_disabled_for_pushed_root_or_merge_heads ... ok

**C64** - A push, pull, fetch or `gh` call is stopped at 120 s and the hint reads "Timed out after 120s" (SC-64, AC 9)
Proof: run wai | git::tests::cpr_a_hung_push_times_out_after_120s ... ok

**C65** - Git and `gh` run without a terminal prompt, so a missing credential fails with Git's error (SC-65, AC 10)
Proof: run wai | git::tests::cpr_a_missing_credential_fails_without_a_prompt ... ok

### P1: Create the pull request

**C66** - Create PR pushes first when ↑ is above 0, then creates a ready PR into the base with `gh` (PR-01, AC 1)
Proof: run wai | source_control::tests::cpr_create_pr_pushes_first_then_creates_a_ready_pr ... ok

**C67** - The PR's title and body come from the session's agent, from the commits since the base, outside the transcript (PR-02, AC 2)
Proof: run wai | source_control::tests::cpr_create_pr_drafts_title_and_body_out_of_the_transcript ... ok

**C68** - A failed or timed-out title draft creates the PR with `gh pr create --fill` (PR-03, AC 3)
Proof: run wai | source_control::tests::cpr_failed_pr_draft_falls_back_to_fill ... ok

**C69** - While the PR is created the button reads "Creating PR…", disabled (PR-04, AC 4)
Proof: run wai | agents_view::tests::cpr_create_pr_reads_creating_pr_while_running ... ok

**C70** - A branch that already has a PR links it to the session (PR-05, AC 5)
Proof: run wai | source_control::tests::cpr_existing_pr_is_linked ... ok

**C71** - Without `gh`, Create PR is disabled with "Install gh to create a pull request" (PR-06, AC 6)
Proof: run wai | source_control::rules::tests::cpr_primary_gh_missing_disables_create_pr ... ok

**C72** - On the default branch "Commit, Push & Create PR" is disabled (PR-07, AC 7)
Proof: run wai | source_control::rules::tests::cpr_menu_default_branch_disables_create_pr_chain ... ok

**C73** - A created or linked PR shows the Pull Request section under Source Control, as in `captures/r03-source-control-pr.png` (PR-08, AC 8)
Proof: browser captures/r03-source-control-pr.running.png

**C74** - The Pull Request section shows "#42", the title, then "fix/updater-502 into main" (PR-09, AC 9)
Proof: run wai | agents_view::tests::cpr_pull_request_section_shows_number_title_and_branches ... ok

**C75** - Running checks with none failed show "7 checks running", a spinner and the time since the first started (PR-10, AC 10)
Proof: run wai | agents_view::tests::cpr_checks_running_shows_spinner_and_time ... ok

**C76** - Failed checks are listed with name and duration, then "<N> other checks passed" or "<N> other checks running" (PR-11, AC 11)
Proof: run wai | pr::tests::cpr_checks_line_lists_failed_then_others ... ok

**C77** - Every check passed reads "<N> checks passed"; no checks reads "No checks" (PR-12, AC 12)
Proof: run wai | pr::tests::cpr_checks_line_all_passed_or_none ... ok

**C78** - Requested changes read "Changes requested by <login>"; a conflict reads "Conflicts with <base>" (PR-13, AC 13)
Proof: run wai | pr::tests::cpr_checks_line_changes_requested_and_conflict ... ok

**C79** - A merged or closed PR reads "Merged" or "Closed" in place of its checks (PR-14, AC 14)
Proof: run wai | pr::tests::cpr_checks_line_merged_or_closed ... ok

**C80** - Open in Browser opens the PR's URL (PR-15, AC 15)
Proof: run wai | agents_view::tests::cpr_open_in_browser_opens_the_url ... ok

**C81** - After a relaunch the session keeps its PR (PR-16, AC 16)
Proof: run wai | pr_watch::tests::cpr_pr_link_survives_relaunch ... ok

**C82** - The dark theme draws the Pull Request section as in `captures/r03-pr-dark.png` (PR-17, AC 17)
Proof: browser captures/r03-pr-dark.running.png

### P1: Watch the pull request

**C83** - A watched PR is read within 10 s of the link, then every 2 minutes (PR-18, AC 1)
Proof: run wai | pr_watch::tests::cpr_first_read_within_10s_then_every_2_minutes ... ok

**C84** - The first read after a watch starts wakes nothing (PR-19, AC 2)
Proof: run wai | pr::tests::cpr_first_read_wakes_nothing ... ok

**C85** - A watched PR shows the Watching section with Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive", Stop Watching and Open in Browser, as in `captures/r03-pr-light.png` (PR-20, AC 3)
Proof: browser captures/r03-pr-light.running.png

**C86** - A check newly failed on the head commit wakes the agent once with it (PR-21, AC 4)
Proof: run wai | pr_watch::tests::cpr_failed_check_wakes_the_agent_once ... ok

**C87** - A new review requesting changes or with text, or a new comment, by anyone but the signed-in account wakes the agent; the account's own do not (PR-22, AC 5)
Proof: run wai | pr::tests::cpr_reviews_and_comments_by_others_wake_but_not_mine ... ok

**C88** - The PR turning conflicted wakes the agent asking it to bring the base in and resolve it (PR-23, AC 6)
Proof: run wai | pr::tests::cpr_turning_conflicted_wakes_once ... ok

**C89** - Several findings in one read make one wake holding all of them (PR-24, AC 7)
Proof: run wai | pr::tests::cpr_several_findings_make_one_wake ... ok

**C90** - A wake shows in the transcript as the collapsed row "Checks failed on #42, wai woke Claude" with "2 failed" in red (PR-25, AC 8)
Proof: run wai | chat::render::tests::cpr_wake_message_draws_as_a_collapsed_event_row ... ok

**C91** - Expanding the event row lists each failed check with its duration, "<N> other checks passed" and each comment's author and first line (PR-26, AC 9)
Proof: run wai | chat::render::tests::cpr_event_row_expands_to_list_items ... ok

**C92** - The wake message holds the PR's number and URL, each item, and the instruction to fix only what this branch caused, answer when no change is needed, and not commit or push (PR-27, AC 10)
Proof: run wai | pr::tests::cpr_wake_message_holds_number_url_items_and_instruction ... ok

**C93** - While the agent works or the session needs the user, a wake waits and is sent when the turn ends (PR-28, AC 11)
Proof: run wai | pr_watch::tests::cpr_wake_waits_for_the_turn_to_end ... ok

**C94** - An unloaded session is loaded, then the wake is sent (PR-29, AC 12)
Proof: run wai | pr_watch::tests::cpr_wake_loads_an_unloaded_session ... ok

**C95** - A merged or closed PR stops its watch (PR-30, AC 13)
Proof: run wai | pr::tests::cpr_merged_or_closed_stops_and_settles ... ok

**C96** - Archiving the session stops its watch (PR-31, AC 14)
Proof: run wai | pr_watch::tests::cpr_archive_stops_the_watch ... ok

**C97** - 10 comment-only wakes in a row stop the watch with "Stopped after 10 wakes from comments alone" (PR-32, AC 15)
Proof: run wai | pr::tests::cpr_ten_comment_only_wakes_stop_the_watch ... ok

**C98** - A failed check, a conflict or a new head commit returns the comment-only count to 0 (PR-33, AC 16)
Proof: run wai | pr::tests::cpr_failed_check_conflict_or_new_head_resets_the_count ... ok

**C99** - 8 failed reads in a row stop the watch, showing the last error's first line (PR-34, AC 17)
Proof: run wai | pr::tests::cpr_eight_failed_reads_stop_with_the_error ... ok

**C100** - Stop Watching stops the watch at once and becomes Start Watching (PR-35, AC 18)
Proof: run wai | agents_view::tests::cpr_stop_watching_stops_at_once ... ok

**C101** - Start Watching starts the watch again with a new baseline (PR-36, AC 19)
Proof: run wai | agents_view::tests::cpr_start_watching_restarts_with_a_baseline ... ok

**C102** - After a relaunch each watch resumes with its baseline, and items that arrived while wai was closed wake the agent at the first read (PR-37, AC 20)
Proof: run wai | pr_watch::tests::cpr_missed_items_wake_at_the_first_read_after_relaunch ... ok

**C103** - `gh` reads run one at a time across all watches (PR-38, AC 21)
Proof: run wai | pr_watch::tests::cpr_reads_run_one_at_a_time ... ok

### P1: The PR on the session row

**C104** - A session with a PR shows the pull-request icon and "#42" in place of the agent's name (PR-39, AC 1)
Proof: run wai | sidebar::tests::cpr_row_shows_the_pr_tag_in_place_of_the_agent ... ok

**C105** - The tag is red while checks failed, the PR conflicts or changes are requested (PR-40, AC 2)
Proof: run wai | pr::tests::cpr_row_tag_red_on_failed_conflict_or_changes_requested ... ok

**C106** - A merged PR's tag is green with the merge icon (PR-41, AC 3)
Proof: run wai | pr::tests::cpr_row_tag_green_with_merge_icon_when_merged ... ok

**C107** - An Active session with an open PR reads the first of "Conflict on #N", "Checks failed on #N", "Changes requested on #N", "Checks running on #N", "Waiting on review" (PR-42, AC 4)
Proof: run wai | sidebar::tests::cpr_active_row_reads_the_pr_subtitle ... ok

**C108** - While the session works or needs the user its subtitle stays R-01's (PR-43, AC 5)
Proof: run wai | sidebar::tests::cpr_working_or_needs_you_keep_their_subtitle ... ok

**C109** - A merged PR marks the session Done reading "Merged in #N" (PR-44, AC 6)
Proof: run wai | pr_watch::tests::cpr_merge_marks_done_with_merged_in ... ok

**C110** - A PR closed without a merge marks the session Done reading "Closed #N" (PR-45, AC 7)
Proof: run wai | pr_watch::tests::cpr_close_marks_done_with_closed ... ok

**C111** - A PR merged while the agent works marks the session Done when the turn ends (PR-46, AC 8)
Proof: run wai | pr_watch::tests::cpr_merge_during_a_turn_waits_for_it ... ok

### P2: Snooze until checks finish

**C112** - The Snooze submenu holds "Until Checks Finish" after the time presets (PR-47, AC 1)
Proof: run wai | sidebar::tests::cpr_snooze_menu_has_until_checks_finish ... ok

**C113** - Without a PR the item is disabled with "Needs a pull request" (PR-48, AC 2)
Proof: run wai | sidebar::tests::cpr_until_checks_needs_a_pr ... ok

**C114** - With no check running the item is disabled with "No checks running" (PR-49, AC 3)
Proof: run wai | sidebar::tests::cpr_until_checks_needs_a_running_check ... ok

**C115** - Picking it moves the session to Snoozed reading "Until checks finish on #N" (PR-50, AC 4)
Proof: run wai | sidebar::tests::cpr_until_checks_snoozes_with_its_subtitle ... ok

**C116** - A read with no check running, or a merged or closed PR, ends the snooze as a timed snooze ends (PR-51, AC 5)
Proof: run wai | pr_watch::tests::cpr_until_checks_ends_when_checks_finish ... ok

**C117** - The watch stopping ends a snooze until checks finish (PR-52, AC 6)
Proof: run wai | pr_watch::tests::cpr_stopping_the_watch_ends_until_checks ... ok

### P2: Extensions read the PR

**C118** - `sessions/list` holds `pr` with `number`, `url`, `title`, `state`, `checks`, `review`, `conflict` and `watching` (PR-53, AC 1)
Proof: run wai | ext_host::tests::cpr_sessions_list_holds_pr ... ok

**C119** - A change to a session's `pr` sends `event/session_pr` with `agent`, `session` and `pr` to extensions holding `sessions.read` only (PR-54, AC 2)
Proof: run wai | ext_host::tests::cpr_session_pr_event_on_change ... ok

**C120** - The extension API is 1.26 and `docs/extensions.md` documents the field, the event and the version (PR-55, AC 3)
Proof: run ext | cpr_api_is_1_26_and_documented ... ok

### P2: Toolbar without the activity viewer

**C121** - The toolbar shows the session title on the left and its buttons on the right, with no project, branch or status words between (SC-66, AC 1)
Proof: run wai | topbar::tests::cpr_toolbar_shows_title_then_buttons_only ... ok

### P3: Design system entries

**C122** - `docs/design-system.md` describes the Source Control section, the split primary button, the PR tag, the Pull Request and Watching sections and the event row, and no longer the activity viewer (SC-67, AC 1)
Proof: `grep -q "Source Control section" docs/design-system.md && grep -q "Split primary button" docs/design-system.md && grep -q "Pull request tag" docs/design-system.md && grep -q "Pull Request section" docs/design-system.md && grep -q "Watching section" docs/design-system.md && grep -q "Event row" docs/design-system.md && ! grep -q "Activity capsule" docs/design-system.md && ! grep -q "topbar-status" docs/design-system.md`

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** none. Execute runs as 6 sequential sub-agent batches (P1 · P2 · P3+P4 · P5 · P6+P7 · P8+P9); the user, away from the PC, asked to iterate to the end of all tasks (2026-12-20).
**Dispatched:** batch 1 (Phase 1, T1-T7) from d87291a, 2026-12-20 - returned 946c637 (save_state writes `pr: None` and no hidden ids until T19/T29; unused Git functions carry `#[allow(dead_code)]` until Phase 5 wires them); batch 2 (Phase 2, T8-T12) from 946c637, 2026-12-20 - returned 48f15c5 (menu notes the spec leaves open: "Add a remote named origin to publish" on both push chains, "On the default branch" on the PR chain; 10 MB is 10 MiB); batch 3 (Phases 3-4, T13-T20) from 48f15c5, 2026-12-20 - returned 291466b (PR-33 count resets on a failed check or conflict that wakes, or a new head; cancelled and skipped checks count as passed; Workspace field is `hidden_asks`, `Workspace.hidden` already holds extension-hidden sessions); batch 4 (Phase 5, T21-T28) from 291466b, 2026-12-20 - returned a611899 (`gh_installed` is false and the PR chain stops after push until Phase 6; T26 changed T25's `cpr_draft_replaces_the_text` hint assertion from empty to "Commit the staged files", the primary hint SC-36 gives after a draft; sparkles busy spin not drawn); batch 5 (Phases 6-7, T29-T36) from a611899, 2026-12-20 - returned 906e9ee (T29 and T30 share commit 19c2fa3; checks time reads "40s" where the capture shows "0:40"; `cpr_reads_run_one_at_a_time` is a weak proof; a pending settle is in memory only); batch 6 (Phases 8-9, T37-T43) from 906e9ee, 2026-12-20 - returned 4b3a5f8 (three of six pictures taken, the rest retaken by the orchestrator; Until Checks Finish on an unwatched PR restarts the watch; `inbox_snooze_submenu_lists_the_presets` now expects the new item; T41 also removed `lifecycle::topbar`, `review::diff::status` and their tests `topbar_reads_time_today_or_day`, `rev_status_words_count_files`); Verifier (validate.md) and screens sub-agent (verify-screens.md) over a495e78, 2026-12-20 - both returned (Verifier FAIL, findings F1-F12; screens: all 6 pictures diverge); fix pass 79a5a78..ab88499 closes F1-F12; screens sub-agent round 2 (verify-screens.md, the `differs` rows only) over ab88499, 2026-12-20; round 2 left 6 pictures diverging, the user fixed the file rows (b8c81bc) and accepted the rest (AD-017), 2026-12-21; check_proofs 124/124 at c6d9628 and validate_verification exit 0; lessons L-047..L-057
**Walked:** 2026-12-20 at 4b3a5f8. wai is a native GPUI window, so no browser reaches it; the states come from the screenshot build, and the gestures (stage, unstage, discard, draft, commit, push, create PR, watch, wake, snooze until checks finish) are driven by the window tests in `Run wai`. Build: `cargo build --release -p wai --features screenshot && cargo build --release -p wai-agent --bin wai-fake-agent` (the debug build never reached the capture under load). Each picture: `PROFILE=release /tmp/shot-cpr.sh <state> <light|dark> <capture>` (temp HOME and state, a throwaway Git repository, the fake agent with 16 sessions, `WAI_SHOT_SOURCE_CONTROL=<state>`, 1512x982 requested; macOS clamps the window to 3024x1766 px). States: `staged light` -> r03-source-control-light (Staged and Changes, empty message, Commit disabled); `staged dark` -> r03-source-control-dark; `menu light` -> r03-source-control-menu (drafted message, the primary menu open); `pr light` -> r03-source-control-pr (Stage All, Pull Request with 7 checks running, #42/#41/#44/#40 rows, Snoozed and Done); `failed light|dark` -> r03-pr-light / r03-pr-dark (outside a repository, failed checks, Watching, the event row "Checks failed on #42, wai woke Claude"). The bottom-bar extension items are absent, as R-04 accepted.

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6 → Phase 7 → Phase 8 → Phase 9

Phase 1:  T1 → T2 → T3 → T4 → T5 → T6 → T7
Phase 2:  T8 → T9 → T10 → T11 → T12
Phase 3:  T13 → T14 → T15 → T16 → T17
Phase 4:  T18 → T19 → T20
Phase 5:  T21 → T22 → T23 → T24 → T25 → T26 → T27 → T28
Phase 6:  T29 → T30 → T31 → T32
Phase 7:  T33 → T34 → T35 → T36
Phase 8:  T37 → T38 → T39 → T40
Phase 9:  T41 → T42 → T43
```

Batches for sub-agents (~7 tasks, whole phases): Phase 1 (7) · Phase 2 (5) · Phases 3-4 (8) · Phase 5 (8) · Phases 6-7 (8) · Phases 8-9 (7).
