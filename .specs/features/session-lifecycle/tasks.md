# Session Lifecycle Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/session-lifecycle/design.md`
**Status**: Approved
**Approved**: 2026-12-18 - user: "Aprovo"
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 lifecycle:: inbox_`
**Run ext**: `cargo test -p wai-ext --test host --test manifest`

Every new test in `crates/wai` outside `lifecycle.rs` is named `inbox_<what it shows>`, so `Run wai` selects the feature's tests and nothing else. `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); this worktree builds in its own `target/`, removed with `cargo clean` at the end.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`); no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Pure lifecycle rules (`lifecycle.rs`) | unit (`#[test]`) | All branches; 1:1 to the preset, time-word and restore criteria; every edge (18:00, Monday, midnight, past days) | `#[cfg(test)] mod tests` in `crates/wai/src/lifecycle.rs` | `Run wai` |
| State file (`wai-settings` `OpenSession`) | unit | Round trip of each field; a file without them loads | `mod tests` in `crates/wai-settings/src/lib.rs` | `cargo test -p wai-settings -- open_session_` (T4 gate) |
| Chat model (`chat/model.rs`) | unit (`#[test]`) | Every wake and keep rule the model owns | `mod tests` in `crates/wai/src/chat/model.rs` | `Run wai` |
| UI wiring (ChatSession, Workspace, Sidebar, topbar, inspector) | integration (`#[gpui_kit::test]` + `wai-fake-agent`) | Each criterion: the gesture or agent event, the screen words and the state after; error paths (stale Undo, disabled items, past moments) | `mod tests` in `chat/view.rs`, `workspace.rs`, `sidebar.rs`, `topbar.rs` (new), `agents_view.rs` | `Run wai` |
| Extension protocol (`wai-ext`) | integration (fake extension process) + unit | The new fields serialized; the API version pinned | `crates/wai-ext/tests/host.rs`, `crates/wai-ext/tests/manifest.rs` | `Run ext` |
| Actions and keymap (`app.rs` `actions!`, `keymap`) | none | build gate only; the binding is exercised by T9's ⌘E test | - | build gate only |
| Screenshot triggers (`app.rs`, `screenshot` feature) | none | build gate only; their output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/extensions.md`, `docs/design-system.md`) | none | build gate only; a `grep` proof per criterion | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Pure, settings and model tasks | `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- lifecycle:: inbox_` / `cargo test -p wai-settings -- open_session_` |
| Full | UI wiring and extension protocol tasks | `Run wai` line above / `Run ext` line above |
| Build | End of each phase, config, screenshot and docs tasks | `**Build**` line above, plus the quick or full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.

### Phase 1: The lifecycle and what wakes it

```
T1 → T2 → T3 → T4 → T5 → T6
```

### Phase 2: Workspace gestures and persistence

```
T7 → T8 → T9 → T10 → T11 → T12 → T13
```

### Phase 3: Extension API 1.25

```
T14 → T15 → T16 → T17
```

### Phase 4: Sidebar sections, rows and menu

```
T18 → T19 → T20 → T21 → T22 → T23
```

### Phase 5: Topbar, inspector and the snoozed screen

```
T24 → T25 → T26
```

### Phase 6: Design system and pictures

```
T27 → T28
```

---

## Task Breakdown

### T1: The `Lifecycle` type

**What**: Add `crates/wai/src/lifecycle.rs` (registered with `mod lifecycle;` in `main.rs`) with `enum Lifecycle { Active, Snoozed { until: i64, at: i64 }, Done }` (Unix seconds, `Default` = Active), `fn name(&Lifecycle) -> &'static str` (`active`, `snoozed`, `done`) and `fn restored(l, now: i64) -> Lifecycle` (a snooze whose `until` is at or before `now` is Active).
**Where**: `crates/wai/src/lifecycle.rs`
**Depends on**: None
**Reuses**: nothing; chrono is already a dependency of `crates/wai`
**Requirement**: LIFE-53, LIFE-77

**Done when**:

- [x] `lifecycle::tests::restored_wakes_a_passed_snooze`, `restored_keeps_a_future_snooze_and_done` and `names_are_active_snoozed_done` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- lifecycle::`
- [x] Test count: 3 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: add the session lifecycle type`

---

### T2: Snooze presets and the custom moment

**What**: Add `enum Preset { Hour, Evening, Tomorrow, Monday }`, `fn preset_until(p, now: DateTime<Local>) -> Option<DateTime<Local>>` (Hour: now + 60 min; Evening: 18:00 today, `None` at or after 18:00; Tomorrow: 9:00 the next day; Monday: 9:00 the next Monday, 7 days ahead on a Monday) and `fn custom_ok(at, now) -> bool` (at least 60 s ahead).
**Where**: `crates/wai/src/lifecycle.rs`
**Depends on**: T1
**Reuses**: chrono `Local`, `Weekday`
**Requirement**: LIFE-26, LIFE-27, LIFE-28, LIFE-29, LIFE-30, LIFE-74

**Done when**:

- [x] `lifecycle::tests::hour_is_sixty_minutes_ahead`, `evening_is_six_pm_today`, `evening_is_none_from_six_pm` (17:59 gives 18:00, 18:00 and 23:00 give `None`), `tomorrow_is_nine_am_next_day` (also from 23:30), `monday_is_next_monday_nine_am` (from a Wednesday, a Sunday and a Monday) and `custom_needs_a_minute_ahead` (59 s refused, 60 s accepted) pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- lifecycle::`
- [x] Test count: 9 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: compute the snooze preset times`

---

### T3: Time words

**What**: Add the day words (ahead: `today`, `tomorrow`, a weekday within the next 6 days, else `Mon D`; behind: `Today`, `Yesterday`, a weekday within the last 6 days, else `Mon D`; 24-hour `H:MM`) and `row_until` ("Until tomorrow, 9:00"), `banner` ("Snoozed until tomorrow at 9:00."), `topbar` ("Snoozed until 16:20" today, "Snoozed until tomorrow" otherwise) and `snoozed_on` ("Today, 16:20").
**Where**: `crates/wai/src/lifecycle.rs`
**Depends on**: T2
**Reuses**: chrono `format`
**Requirement**: LIFE-31, LIFE-39, LIFE-41, LIFE-42

**Done when**:

- [x] `lifecycle::tests::day_words_ahead` (today, tomorrow, Friday, `Dec 24`), `day_words_behind` (Today, Yesterday, a weekday, `Dec 2`), `row_until_reads_until_day_time`, `banner_reads_snoozed_until_day_at_time`, `topbar_reads_time_today_or_day` and `snoozed_on_reads_day_and_time` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- lifecycle::`
- [x] Test count: 15 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: word snooze times the way the inbox shows them`

---

### T4: Lifecycle fields in the state file

**What**: Add `done: bool` (skipped when false), `snoozed_until: Option<i64>` and `snoozed_at: Option<i64>` (skipped when `None`) to `OpenSession`, all `#[serde(default)]`.
**Where**: `crates/wai-settings/src/lib.rs`
**Depends on**: T3
**Reuses**: the `name` field's serde attributes on `OpenSession` (`lib.rs:685`)
**Requirement**: LIFE-52, LIFE-54

**Done when**:

- [x] `tests::open_session_keeps_lifecycle_fields` (a snoozed and a done entry round-trip) and `tests::open_session_without_lifecycle_fields_loads` (an older entry loads with `done: false` and no snooze, and an Active entry writes none of the three keys) pass
- [x] Gate check passes: `cargo test -p wai-settings -- open_session_`
- [x] Test count: 2 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: keep a session's lifecycle in the state file`

---

### T5: The lifecycle on `ChatModel`

**What**: Add `lifecycle: Lifecycle`, `lifecycle_rev: u32` and `plan_written: bool` to `ChatModel`; `set_lifecycle(l)` stores it and bumps the rev; `push_user` and `push_steered` set Active; `on_turn_ended` sets `plan_written` when the reason is end of turn and `current_mode` is `plan` (cleared when a turn starts), and never changes the lifecycle.
**Where**: `crates/wai/src/chat/model.rs`
**Depends on**: T4
**Reuses**: `push_user` (`model.rs:402`), `push_steered` (`:413`), `on_turn_ended` (`:940`)
**Requirement**: LIFE-21, LIFE-36, LIFE-37, LIFE-63

**Done when**:

- [x] `chat::model::tests::inbox_a_message_makes_done_active` and `inbox_a_message_wakes_a_snooze` (each through `push_user` and `push_steered`), `inbox_a_turn_end_keeps_the_snooze`, `inbox_a_plan_mode_turn_writes_a_plan` and `inbox_set_lifecycle_bumps_the_rev` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- inbox_`
- [x] Test count: 5 tests pass (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: hold the lifecycle on the chat model`

---

### T6: Wake on what needs the user

**What**: In `ChatSession::update_model`, a state change into `NeedsYou` or `Error` sets Active; a changed `lifecycle_rev` emits the new `ChatEvent::LifecycleChanged`; add `ChatSession::set_lifecycle(l, cx)`. Loading a session (`load` sets `Working`) never wakes it.
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T5
**Reuses**: the state diff in `update_model` (`view.rs:1038`), `ChatEvent` (`:48`)
**Requirement**: LIFE-22, LIFE-33, LIFE-34, LIFE-35

**Done when**:

- [x] `chat::view::tests::inbox_an_approval_wakes_a_snooze` (`--ask-permission`), `inbox_a_question_wakes_a_snooze` (`--ask-question`), `inbox_an_error_wakes_a_snooze` (`--crash-after`), `inbox_a_request_makes_done_active` (approval, question, error on a Done session), `inbox_opening_keeps_the_snooze` and `inbox_a_lifecycle_change_is_emitted` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 11 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: wake a session when it needs the user`

---

### T7: Save and restore the lifecycle

**What**: `save_state` writes each open session's lifecycle into the `OpenSession` fields; `restore` reads them back through `lifecycle::restored`; `ChatEvent::LifecycleChanged` saves the state.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: None - starts once Phase 1 is done
**Reuses**: `restore` (`workspace.rs:1094`), `save_state` (`:1274`), the relaunch pattern of `names_and_groups_survive_a_relaunch` (`sidebar.rs:3300`)
**Requirement**: LIFE-51, LIFE-52, LIFE-53, LIFE-54

**Done when**:

- [x] `workspace::tests::inbox_lifecycle_survives_a_relaunch` (a snoozed one keeps `until` and `at`, a done one stays done), `inbox_a_passed_snooze_relaunches_active`, `inbox_an_old_state_file_relaunches_active` and `inbox_a_resumed_history_session_is_active` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 15 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: restore each session's lifecycle on relaunch`

---

### T8: The `ToggleDone` action and ⌘E

**What**: Declare `ToggleDone` in the `actions!` list and bind `secondary-e` to it in the Workspace context.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T7
**Reuses**: the `actions!` list (`app.rs:14`) and the keymap (`:85`)
**Requirement**: LIFE-16

**Done when**:

- [x] `**Build**` line passes; T9's ⌘E test exercises the binding

**Tests**: none
**Gate**: build
**Commit**: `feat: bind cmd-e to toggle a session's done mark`

---

### T9: Mark as Done and Mark as Active

**What**: `Workspace::mark_done(session, window, cx)` sets Done; the `ToggleDone` handler acts on the focused pane's session: Done becomes Active, an idle or errored Active or Snoozed session becomes Done, and a working session or one waiting on an approval or a question is left as it is.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T8
**Reuses**: the focused-pane lookup other pane actions use, `ChatSession::set_lifecycle`
**Requirement**: LIFE-16, LIFE-23, LIFE-24

**Done when**:

- [x] `workspace::tests::inbox_cmd_e_marks_the_focused_session_done` (two panes: only the focused one changes), `inbox_cmd_e_is_ignored_while_working_or_waiting` and `inbox_cmd_e_makes_a_done_session_active` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 18 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: mark a session as done and active again`

---

### T10: The Undo toast

**What**: Marking a session done shows `campo::toast::done` "Marked as done: <title>" with "A new message makes it active again." and an Undo button below (`Below`, then `.autohide(true)`); Undo restores the lifecycle saved with the toast only while the session's `lifecycle_rev` is the one the toast saw.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T9
**Reuses**: `campo::toast` helpers and `Below` (`campo.rs:270-311`)
**Requirement**: LIFE-17, LIFE-18, LIFE-19, LIFE-20

**Done when**:

- [x] `workspace::tests::inbox_marking_done_shows_the_undo_toast`, `inbox_undo_restores_the_previous_lifecycle` (a snooze comes back with its same `until`), `inbox_a_stale_undo_does_nothing` and `inbox_the_undo_toast_closes_after_5s` (clock advanced 5 s) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 22 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: undo marking a session as done`

---

### T11: Snooze, wake and the wake loop

**What**: `Workspace::snooze(session, until, cx)` sets `Snoozed { until, at: now }` (replacing any snooze); `Workspace::wake(session, cx)` sets Active; a loop spawned once in `Workspace::new` checks every 30 s, by the wall clock, and wakes each session whose `until` has passed.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T10
**Reuses**: the `background_executor().timer` loop pattern (`workspace.rs:1471`)
**Requirement**: LIFE-32, LIFE-47

**Done when**:

- [x] `workspace::tests::inbox_a_passed_wake_time_wakes_within_a_minute` (an `until` already behind the wall clock, as after a sleep, is Active once the clock advances 30 s; a future one stays) and `inbox_snoozing_again_replaces_the_time` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 24 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: snooze sessions and wake them on time`

---

### T12: Archive words

**What**: `close_session` asks "This session is still working" / "Archiving it stops its turn. Archive it anyway?" with the button "Archive"; existing tests that assert the End session words move to the new ones.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T11
**Reuses**: `close_session` (`workspace.rs:3805`, words at `:3816-3818`), `confirm`
**Requirement**: LIFE-50

**Done when**:

- [x] `workspace::tests::inbox_archiving_a_working_session_asks` passes; `open_row_close_asks_while_its_session_works` passes with the new words
- [x] Gate check passes: `Run wai`
- [x] Test count: 25 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: call ending a session from the sidebar Archive`

---

### T13: The Custom… snooze dialog

**What**: `Workspace::custom_snooze(session, window, cx)` opens a dialog with one `DatePicker` (date and time, `time_precision`) prefilled with tomorrow 9:00, and Cancel and Snooze; Snooze is disabled while `lifecycle::custom_ok` is false; Snooze applies `snooze` and closes; Cancel or Escape closes and changes nothing.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T12
**Reuses**: `DatePickerState::new`, `time_precision`, `set_date_time`, `date_time` (gpui-component `time/date_picker.rs:269,313,329`), the dialog pattern of `confirm`
**Requirement**: LIFE-73, LIFE-74, LIFE-75, LIFE-76

**Done when**:

- [x] `workspace::tests::inbox_custom_snooze_opens_prefilled`, `inbox_custom_snooze_disables_a_moment_under_a_minute`, `inbox_custom_snooze_applies_the_moment` and `inbox_custom_snooze_cancel_keeps_the_lifecycle` (Cancel and Escape) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 29 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: snooze a session until a moment the user picks`

---

### T14: `lifecycle` and `snoozed_until` in `event/session_state`

**What**: `HostEvent::SessionState` carries `lifecycle: String` and `snoozed_until: Option<i64>` (left out of the JSON when `None`).
**Where**: `crates/wai-ext/src/host.rs`
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `HostEvent::SessionState` (`host.rs:187`, JSON at `:256`)
**Requirement**: LIFE-77

**Done when**:

- [x] `tests/host.rs`: `session_state_carries_lifecycle` (a snoozed and an active event as the fake extension receives them) passes; the existing `SessionState` uses compile with the new fields
- [x] Gate check passes: `cargo test -p wai-ext --test host`
- [x] Test count: existing host tests + 1 pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: send each session's lifecycle to extensions`

---

### T15: Extension API 1.25

**What**: Set `API` to `"1.25"`; the version pins in `tests/manifest.rs` and `tests/host.rs` move with it.
**Where**: `crates/wai-ext/src/manifest.rs`
**Depends on**: T14
**Reuses**: the 1.24 bump (`manifest.rs:180`, `tests/manifest.rs:546-550,794`, `tests/host.rs:145`)
**Requirement**: LIFE-80

**Done when**:

- [x] `api_is_1_24` renamed `api_is_1_25` and passes; `api_versions` accepts 1.25 and calls 1.26 newer
- [x] Gate check passes: `cargo test -p wai-ext --test host --test manifest`
- [x] Test count: same count as before (one renamed)

**Tests**: unit
**Gate**: full
**Commit**: `feat: raise the extension API to 1.25`

---

### T16: Lifecycle in the workspace's extension events and `sessions/list`

**What**: Fill `lifecycle` and `snoozed_until` where the workspace builds `SessionState` and `sessions/list` entries, and broadcast `event/session_state` on `ChatEvent::LifecycleChanged`.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T15
**Reuses**: the `StateChanged` broadcast (`workspace.rs:1570`), `ListSessions` (`:2229`), `lifecycle::name`
**Requirement**: LIFE-78, LIFE-79

**Done when**:

- [x] `workspace::tests::inbox_a_lifecycle_change_reaches_extensions` and `inbox_sessions_list_carries_lifecycle` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 31 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: tell extensions when a session's lifecycle changes`

---

### T17: Document API 1.25

**What**: Describe `lifecycle` and `snoozed_until` in `event/session_state` and `sessions/list`, and note API 1.25.
**Where**: `docs/extensions.md`
**Depends on**: T16
**Reuses**: the doc's 1.24 entries (`extensions.md:217,236`)
**Requirement**: LIFE-80

**Done when**:

- [x] `grep -q snoozed_until docs/extensions.md` and `grep -q 1.25 docs/extensions.md` succeed
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: document the lifecycle fields of extension API 1.25`

---

### T18: Sections by lifecycle and status

**What**: A pure `place(session) -> Bucket` (Snoozed, Done first, then Needs You for NeedsYou or Error, Working, Active); `render_sessions` lists Needs You, Working, Active, Snoozed, Done, Drafts, then Work Areas and Groups; Snoozed sorted by `until`; a grouped Snoozed or Done session leaves its group until Active; a session in a work area stays in its area; no heading for an empty section; fold keys `active`, `snoozed`, `done`.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: `render_sessions` buckets (`sidebar.rs:783`), `section` (`:925`)
**Requirement**: LIFE-01, LIFE-03, LIFE-04, LIFE-05, LIFE-06, LIFE-07, LIFE-08, LIFE-09, LIFE-10, LIFE-11, LIFE-13

**Done when**:

- [x] `sidebar::tests::inbox_sections_in_order`, `inbox_a_snoozed_session_lists_in_snoozed` (also while working), `inbox_a_done_session_lists_in_done`, `inbox_needs_you_holds_approvals_questions_and_errors`, `inbox_working_holds_busy_sessions`, `inbox_active_holds_idle_sessions`, `inbox_parked_sessions_leave_their_group`, `inbox_an_active_session_returns_to_its_group`, `inbox_snoozed_sorts_by_wake_time`, `inbox_active_and_snoozed_folds_survive_a_relaunch`, `inbox_empty_sections_have_no_heading` and `inbox_work_area_sessions_stay_in_their_area` pass; existing tests that put errors in Done move to Needs You
- [x] Gate check passes: `Run wai`
- [x] Test count: 43 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: sort the sidebar into the inbox sections`

---

### T19: One status per row and its words

**What**: `Detail` gains `Edit { who, file }`, `Approval { who, title }`, `Question { who, text }`, `Finished(usize)`, `PlanWritten`, `MarkedDone` and `Until(String)`; `detail()` follows the ladder approval > question > error > working > plan written > finished > idle, with Done and Snoozed first; `fn words(&Detail) -> String` gives each row's text.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T18
**Reuses**: `Detail` (`sidebar.rs:119`), `detail` (`:130`), `changed_files` (`chat/edits.rs:360`), `lifecycle::row_until`
**Requirement**: LIFE-31, LIFE-55, LIFE-56, LIFE-57, LIFE-58, LIFE-59, LIFE-60, LIFE-61, LIFE-62, LIFE-63, LIFE-64, LIFE-65, LIFE-66

**Done when**:

- [x] `sidebar::tests::inbox_row_status_follows_the_ladder`, `inbox_row_reads_wants_to_edit_file`, `inbox_row_reads_wants_approval_title`, `inbox_row_reads_asks_question`, `inbox_row_leads_with_the_subagent` (`--subagent`), `inbox_row_reads_agent_exited`, `inbox_row_reads_finished_with_files` (2 files and 1 file), `inbox_row_reads_finished`, `inbox_row_reads_plan_written`, `inbox_row_reads_what_the_agent_does`, `inbox_row_reads_idle`, `inbox_done_row_reads_marked_as_done` and `inbox_snoozed_row_reads_until` pass; `detail_says_what_the_session_does` and `rows_say_what_sessions_do` updated to the new words
- [x] Gate check passes: `Run wai`
- [x] Test count: 56 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: give each session row one status in plain words`

---

### T20: Row glyphs and title weight

**What**: `status_glyph` draws the clock for Snoozed, the outlined check for Done, the plan glyph for Plan written and the filled check for Finished; a row's title is semibold only while it waits on an approval or a question.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T19
**Reuses**: `status_glyph` (`sidebar.rs:2253`), the bold rule in `open_row` (`:1751`), `Lucide::CircleCheck`
**Requirement**: LIFE-31, LIFE-55, LIFE-66, LIFE-67

**Done when**:

- [x] `sidebar::tests::inbox_each_status_has_its_glyph` (the glyph per `Detail`) and `inbox_only_waiting_titles_are_semibold` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 58 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draw each row's status glyph and weight`

---

### T21: The rail badge counts Needs You

**What**: The Sessions badge counts the shown open sessions that are Active and wait on an approval, a question or are in error.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T20
**Reuses**: `render_rail` badge (`sidebar.rs:385`), `place`
**Requirement**: LIFE-12

**Done when**:

- [x] `sidebar::tests::inbox_badge_counts_needs_you` (an approval and an error count 2; an idle, a done and a hidden one add nothing) passes; `rail_badge_counts_needs_you` still passes
- [x] Gate check passes: `Run wai`
- [x] Test count: 59 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: count errors in the sessions badge`

---

### T22: Row menu with the lifecycle items

**What**: `session_menu` takes `window` and `&mut Context<PopupMenu>` and lists Snooze ▸, Wake Now (Snoozed only), Mark as Done ⌘E or Mark as Active ⌘E (Done), Archive, a separator, Open to the Side, Rename…, then today's items; Mark as Done is disabled while working or waiting on an approval or a question; Snooze is disabled while waiting; Archive calls `close_session`; the row's × is named "Archive".
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T21
**Reuses**: `session_menu` (`sidebar.rs:1962`), `item` (`:2473`), `PopupMenuItem::action(Box::new(ToggleDone))` for the ⌘E label, the × chip (`:1867`)
**Requirement**: LIFE-14, LIFE-15, LIFE-23, LIFE-24, LIFE-38, LIFE-46, LIFE-48, LIFE-49

**Done when**:

- [x] `sidebar::tests::inbox_row_menu_lists_lifecycle_items_first`, `inbox_mark_as_done_from_the_menu` (the row moves to Done reading "Marked as done"), `inbox_done_is_disabled_while_working_or_waiting` (menu item disabled and ⌘E ignored), `inbox_done_row_offers_mark_as_active` (menu label with ⌘E; picking it and ⌘E make it Active), `inbox_snooze_is_disabled_while_waiting`, `inbox_snoozed_row_menu_offers_wake_now`, `inbox_archive_ends_the_session` (the session lists in History) and `inbox_close_button_is_named_archive` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 67 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add snooze, done and archive to the session menu`

---

### T23: The Snooze submenu

**What**: Snooze ▸ opens For 1 Hour, Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00, a separator and Custom…, built by a `snooze_menu(menu, session, now, …)` the banner reuses; Until This Evening is disabled when `preset_until` is `None`; each preset calls `Workspace::snooze`, Custom… calls `custom_snooze`.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T22
**Reuses**: `PopupMenu::submenu` (gpui-component `menu/popup_menu.rs:703`), `lifecycle::preset_until`
**Requirement**: LIFE-25, LIFE-26, LIFE-28

**Done when**:

- [x] `sidebar::tests::inbox_snooze_submenu_lists_the_presets`, `inbox_picking_for_one_hour_snoozes_sixty_minutes` and `inbox_evening_is_disabled_from_six_pm` (menu built at 18:00 and at 17:59) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 70 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: snooze a session from its row menu`

---

### T24: Topbar status words

**What**: The activity viewer's status reads `words(detail)` for an Active session, `lifecycle::topbar` for a Snoozed one and "Marked as done" for a Done one; add a `#[cfg(test)] mod tests` to `topbar.rs`.
**Where**: `crates/wai/src/topbar.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: the status block (`topbar.rs:119-149`), `sidebar::words`
**Requirement**: LIFE-41, LIFE-68, LIFE-69

**Done when**:

- [x] `topbar::tests::inbox_topbar_reads_snoozed_until` (a wake 3 days ahead reads "Snoozed until <weekday>"), `inbox_topbar_reads_the_row_words` and `inbox_topbar_reads_marked_as_done` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 73 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show the session's status words in the activity viewer`

---

### T25: Why It Needs You and Snoozed in the inspector

**What**: The inspector shows "Why It Needs You" while the open session waits on an approval or a question (the row's words as a sentence, then "<agent> waits for your answer.") or is in error (the error text), and "Snoozed" with the facts "Snoozed" (`lifecycle::snoozed_on`) and "Early for" ("Approvals, questions, errors") while snoozed.
**Where**: `crates/wai/src/agents_view.rs`
**Depends on**: T24
**Reuses**: `section` and `fact` (`agents_view.rs:367,384`)
**Requirement**: LIFE-42, LIFE-70, LIFE-71, LIFE-72

**Done when**:

- [x] `agents_view::tests::inbox_why_it_needs_you_for_a_question`, `inbox_why_it_needs_you_shows_the_error`, `inbox_no_why_section_without_a_wait` and `inbox_inspector_shows_the_snooze` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 77 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: say in the inspector why a session needs you`

---

### T26: The snoozed screen

**What**: While Snoozed, the chat shows the banner "Snoozed until <day> at <H:MM>." / "Wakes early on an approval, a question or an error." with Change… (the Snooze options, from `snooze_menu`) and Wake Now, and the composer placeholder reads "A new message wakes this session".
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T25
**Reuses**: the composer placeholder (`view.rs:296`), `lifecycle::banner`, `sidebar::snooze_menu`, the banner style in `docs/design-system.md` (wrapping, semibold lead-in)
**Requirement**: LIFE-39, LIFE-43, LIFE-44, LIFE-45

**Done when**:

- [x] `chat::view::tests::inbox_snoozed_session_shows_the_banner`, `inbox_snoozed_composer_placeholder`, `inbox_wake_now_closes_the_banner` and `inbox_change_replaces_the_wake_time` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 81 `inbox_` tests pass (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: show a snoozed session's banner and placeholder`

---

### T27: Design system entries

**What**: Describe the menu submenu, the Undo toast, the date and time dialog and the snooze banner, each under its own heading, and the new capture trigger.
**Where**: `docs/design-system.md`
**Depends on**: None - starts once Phase 5 is done
**Reuses**: the doc's "Round D additions" style
**Requirement**: LIFE-81

**Done when**:

- [x] The four headings `Menu submenu`, `Undo toast`, `Date and time dialog`, `Snooze banner` are in the doc
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: add the inbox pieces to the design system`

---

### T28: Capture triggers for the inbox screens

**What**: `WAI_SHOT_LIFECYCLE=inbox|snoozed` in `screenshot()`: `inbox` fills the sidebar with sessions in every section, opens a row's menu with the Snooze submenu and shows Why It Needs You in the inspector; `snoozed` opens a snoozed session with its banner and the Undo toast of another session marked done. The demo confirm (`kind == "confirm"`) takes the Archive words.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T27
**Reuses**: `screenshot()` (`app.rs:431`), `WAI_SHOT_PALETTE` for the dark theme, `WAI_SHOT_SIZE=1512x982`
**Requirement**: LIFE-01, LIFE-02, LIFE-39, LIFE-40

**Done when**:

- [x] `.specs/features/session-lifecycle/captures/r01-inbox-light.running.png`, `r01-inbox-dark.running.png`, `r01-snoozed-light.running.png` and `r01-snoozed-dark.running.png` saved at 1512x982 from `WAI_SHOT=<png> cargo run -p wai --features screenshot -- <dir>`
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add capture triggers for the inbox screens`

---

## Checks

### P1: Sections by lifecycle and status

**C1** - The Sessions panel lists Needs You, Working, Active, Snoozed, Done, Drafts, then Work Areas and Groups, as in `captures/r01-inbox-light.png` (LIFE-01, AC 1)
Proof: browser captures/r01-inbox-light.running.png

**C2** - The dark theme draws the sections and rows as in `captures/r01-inbox-dark.png` (LIFE-02, AC 2)
Proof: browser captures/r01-inbox-dark.running.png

**C3** - A Snoozed session outside a work area lists in Snoozed, also while its agent works (LIFE-03, AC 3)
Proof: run wai | sidebar::tests::inbox_a_snoozed_session_lists_in_snoozed ... ok

**C4** - A Done session outside a work area lists in Done (LIFE-04, AC 4)
Proof: run wai | sidebar::tests::inbox_a_done_session_lists_in_done ... ok

**C5** - An Active session waiting on an approval, a question or in error lists in Needs You (LIFE-05, AC 5)
Proof: run wai | sidebar::tests::inbox_needs_you_holds_approvals_questions_and_errors ... ok

**C6** - An Active working session with nothing waiting lists in Working (LIFE-06, AC 6)
Proof: run wai | sidebar::tests::inbox_working_holds_busy_sessions ... ok

**C7** - An Active session neither working nor waiting lists in Active (LIFE-07, AC 7)
Proof: run wai | sidebar::tests::inbox_active_holds_idle_sessions ... ok

**C8** - A grouped Snoozed or Done session lists in Snoozed or Done, not in its group (LIFE-08, AC 8)
Proof: run wai | sidebar::tests::inbox_parked_sessions_leave_their_group ... ok

**C9** - A grouped session made Active lists inside its group again (LIFE-09, AC 9)
Proof: run wai | sidebar::tests::inbox_an_active_session_returns_to_its_group ... ok

**C10** - Snoozed is ordered by wake time, soonest first (LIFE-10, AC 10)
Proof: run wai | sidebar::tests::inbox_snoozed_sorts_by_wake_time ... ok

**C11** - Active and Snoozed folded before a relaunch are still folded after it (LIFE-11, AC 11)
Proof: run wai | sidebar::tests::inbox_active_and_snoozed_folds_survive_a_relaunch ... ok

**C12** - The rail badge counts the shown Active sessions waiting on an approval, a question or in error, and no others (LIFE-12, AC 12)
Proof: run wai | sidebar::tests::inbox_badge_counts_needs_you ... ok

**C13** - A section with no sessions has no heading (LIFE-13, AC 13)
Proof: run wai | sidebar::tests::inbox_empty_sections_have_no_heading ... ok

### P1: Mark as Done

**C14** - A started session's row menu reads Snooze, Mark as Done ⌘E, Archive, a separator, Open to the Side, Rename…, then Fork, Continue in terminal and the group items (LIFE-14, AC 1)
Proof: run wai | sidebar::tests::inbox_row_menu_lists_lifecycle_items_first ... ok

**C15** - Mark as Done from the menu moves the row to Done reading "Marked as done" (LIFE-15, AC 2)
Proof: run wai | sidebar::tests::inbox_mark_as_done_from_the_menu ... ok

**C16** - ⌘E marks the focused pane's session done and leaves the other pane's session as it was (LIFE-16, AC 3)
Proof: run wai | workspace::tests::inbox_cmd_e_marks_the_focused_session_done ... ok

**C17** - Marking done shows "Marked as done: <title>", "A new message makes it active again." and Undo (LIFE-17, AC 4)
Proof: run wai | workspace::tests::inbox_marking_done_shows_the_undo_toast ... ok

**C18** - Undo returns the session to its previous lifecycle, a snooze with its same wake time (LIFE-18, AC 5)
Proof: run wai | workspace::tests::inbox_undo_restores_the_previous_lifecycle ... ok

**C19** - Undo after the lifecycle changed again leaves the session as it is (LIFE-19, AC 6)
Proof: run wai | workspace::tests::inbox_a_stale_undo_does_nothing ... ok

**C20** - The Undo toast closes 5 s after it appears (LIFE-20, AC 7)
Proof: run wai | workspace::tests::inbox_the_undo_toast_closes_after_5s ... ok

**C21** - A message from the user or an extension makes a Done session Active (LIFE-21, AC 8)
Proof: run wai | chat::model::tests::inbox_a_message_makes_done_active ... ok

**C22** - An approval, a question or an error makes a Done session Active (LIFE-22, AC 9)
Proof: run wai | chat::view::tests::inbox_a_request_makes_done_active ... ok

**C23** - While working or waiting on an approval or a question, Mark as Done is disabled in the menu and ⌘E changes nothing (LIFE-23, AC 10)
Proof: run wai | sidebar::tests::inbox_done_is_disabled_while_working_or_waiting ... ok

**C24** - A Done row's menu shows Mark as Active ⌘E in place of Mark as Done, and picking it or ⌘E makes it Active (LIFE-24, AC 11)
Proof: run wai | sidebar::tests::inbox_done_row_offers_mark_as_active ... ok

### P1: Snooze

**C25** - Snooze's submenu reads For 1 Hour, Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00, a separator, Custom…, and no Until Checks Finish (LIFE-25, AC 1)
Proof: run wai | sidebar::tests::inbox_snooze_submenu_lists_the_presets ... ok

**C26** - For 1 Hour snoozes the session until 60 minutes after the pick (LIFE-26, AC 2)
Proof: run wai | sidebar::tests::inbox_picking_for_one_hour_snoozes_sixty_minutes ... ok

**C27** - Until This Evening is 18:00 local time that day (LIFE-27, AC 3)
Proof: run wai | lifecycle::tests::evening_is_six_pm_today ... ok

**C28** - At 18:00 or later Until This Evening is disabled, and enabled at 17:59 (LIFE-28, AC 4)
Proof: run wai | sidebar::tests::inbox_evening_item_is_disabled_from_six_pm ... ok

**C29** - Until Tomorrow is 9:00 local time the next day (LIFE-29, AC 5)
Proof: run wai | lifecycle::tests::tomorrow_is_nine_am_next_day ... ok

**C30** - Until Monday is 9:00 the next Monday, 7 days ahead on a Monday (LIFE-30, AC 6)
Proof: run wai | lifecycle::tests::monday_is_next_monday_nine_am ... ok

**C31** - A Snoozed row reads "Until <day>, <H:MM>" (LIFE-31, AC 7)
Proof: run wai | sidebar::tests::inbox_snoozed_row_reads_until ... ok

**C32** - A wake time already behind the wall clock, as after a sleep, makes the session Active within 60 s (LIFE-32, AC 8)
Proof: run wai | workspace::tests::inbox_a_passed_wake_time_wakes_within_a_minute ... ok

**C33** - A snoozed session asking for an approval becomes Active at once (LIFE-33, AC 9)
Proof: run wai | chat::view::tests::inbox_an_approval_wakes_a_snooze ... ok

**C34** - A snoozed session asking a question becomes Active at once (LIFE-34, AC 10)
Proof: run wai | chat::view::tests::inbox_a_question_wakes_a_snooze ... ok

**C35** - A snoozed session entering error becomes Active at once (LIFE-35, AC 11)
Proof: run wai | chat::view::tests::inbox_an_error_wakes_a_snooze ... ok

**C36** - A message from the user or an extension wakes a snoozed session at once (LIFE-36, AC 12)
Proof: run wai | chat::model::tests::inbox_a_message_wakes_a_snooze ... ok

**C37** - A snoozed session's turn ending keeps it Snoozed (LIFE-37, AC 13)
Proof: run wai | chat::model::tests::inbox_a_turn_end_keeps_the_snooze ... ok

**C38** - While waiting on an approval or a question, Snooze is disabled in the menu (LIFE-38, AC 14)
Proof: run wai | sidebar::tests::inbox_snooze_is_disabled_while_waiting ... ok

**C39** - An open Snoozed session shows the banner, Change… and Wake Now as in `captures/r01-snoozed-light.png` (LIFE-39, AC 15)
Proof: browser captures/r01-snoozed-light.running.png

**C40** - The dark theme draws the Snoozed screen as in `captures/r01-snoozed-dark.png` (LIFE-40, AC 16)
Proof: browser captures/r01-snoozed-dark.running.png

**C41** - The activity viewer of a Snoozed session reads "Snoozed until <H:MM>" today and "Snoozed until <day>" otherwise (LIFE-41, AC 17)
Proof: run wai | topbar::tests::inbox_topbar_reads_snoozed_until ... ok

**C42** - The inspector of a Snoozed session shows Snoozed "<day>, <H:MM>" and Early for "Approvals, questions, errors" (LIFE-42, AC 18)
Proof: run wai | agents_view::tests::inbox_inspector_shows_the_snooze ... ok

**C43** - A Snoozed session's composer placeholder reads "A new message wakes this session" (LIFE-43, AC 19)
Proof: run wai | chat::view::tests::inbox_snoozed_composer_placeholder ... ok

**C44** - Wake Now on the banner makes the session Active and the banner goes (LIFE-44, AC 20)
Proof: run wai | chat::view::tests::inbox_wake_now_closes_the_banner ... ok

**C45** - Change… shows the Snooze options and a pick replaces the wake time (LIFE-45, AC 21)
Proof: run wai | chat::view::tests::inbox_change_replaces_the_wake_time ... ok

**C46** - A Snoozed row's menu shows Wake Now right after Snooze, and it makes the session Active (LIFE-46, AC 22)
Proof: run wai | sidebar::tests::inbox_snoozed_row_menu_offers_wake_now ... ok

**C47** - Snoozing a Snoozed session replaces its wake time and its snooze moment (LIFE-47, AC 23)
Proof: run wai | workspace::tests::inbox_snoozing_again_replaces_the_time ... ok

### P1: Archive and persistence

**C48** - Archive in the menu ends the session and it lists in History (LIFE-48, AC 1)
Proof: run wai | sidebar::tests::inbox_archive_ends_the_session ... ok

**C49** - The row's × is named "Archive" in its tooltip and accessible name (LIFE-49, AC 2)
Proof: run wai | sidebar::tests::inbox_close_button_is_named_archive ... ok

**C50** - Archiving a working session asks "This session is still working" / "Archiving it stops its turn. Archive it anyway?" with "Archive" (LIFE-50, AC 3)
Proof: run wai | workspace::tests::inbox_archiving_a_working_session_asks ... ok

**C51** - A session resumed from History opens Active (LIFE-51, AC 4)
Proof: run wai | workspace::tests::inbox_a_resumed_history_session_is_active ... ok

**C52** - A relaunch keeps each session's lifecycle, wake time and snooze moment (LIFE-52, AC 5)
Proof: run wai | workspace::tests::inbox_lifecycle_survives_a_relaunch ... ok

**C53** - A restored session whose wake time passed is Active (LIFE-53, AC 6)
Proof: run wai | workspace::tests::inbox_a_passed_snooze_relaunches_active ... ok

**C54** - A state file without lifecycle fields restores the session Active (LIFE-54, AC 7)
Proof: run wai | workspace::tests::inbox_an_old_state_file_relaunches_active ... ok

### P2: One status per row and its words

**C55** - A row shows one status, the highest of approval, question, error, working, plan written, finished, idle (LIFE-55, AC 1)
Proof: run wai | sidebar::tests::inbox_row_status_follows_the_ladder ... ok

**C56** - An approval with a diff reads "Wants to edit <file name>" (LIFE-56, AC 2)
Proof: run wai | sidebar::tests::inbox_row_reads_wants_to_edit_file ... ok

**C57** - An approval with no diff reads "Wants approval: <title>" (LIFE-57, AC 3)
Proof: run wai | sidebar::tests::inbox_row_reads_wants_approval_title ... ok

**C58** - A question reads "Asks: <question>" (LIFE-58, AC 4)
Proof: run wai | sidebar::tests::inbox_row_reads_asks_question ... ok

**C59** - A subagent's approval or question leads with its name: "<name> wants to edit …", "<name> wants approval: …", "<name> asks: …" (LIFE-59, AC 5)
Proof: run wai | sidebar::tests::inbox_row_leads_with_the_subagent ... ok

**C60** - A session in error reads "Agent exited, restart to continue" (LIFE-60, AC 6)
Proof: run wai | sidebar::tests::inbox_row_reads_agent_exited ... ok

**C61** - An ended turn with changed files reads "Finished, 2 files changed", and "Finished, 1 file changed" for one (LIFE-61, AC 7)
Proof: run wai | sidebar::tests::inbox_row_reads_finished_with_files ... ok

**C62** - An ended turn with no changed file reads "Finished" (LIFE-62, AC 8)
Proof: run wai | sidebar::tests::inbox_row_reads_finished ... ok

**C63** - A turn ended in plan mode reads "Plan written" (LIFE-63, AC 9)
Proof: run wai | sidebar::tests::inbox_row_reads_plan_written ... ok

**C64** - A working session reads what the agent does (LIFE-64, AC 10)
Proof: run wai | sidebar::tests::inbox_row_reads_what_the_agent_does ... ok

**C65** - An Active idle session with none of the above reads "Idle" (LIFE-65, AC 11)
Proof: run wai | sidebar::tests::inbox_row_reads_idle ... ok

**C66** - A Done row reads "Marked as done" (LIFE-66, AC 12)
Proof: run wai | sidebar::tests::inbox_done_row_reads_marked_as_done ... ok

**C67** - Only a row waiting on an approval or a question has a semibold title (LIFE-67, AC 13)
Proof: run wai | sidebar::tests::inbox_only_waiting_titles_are_semibold ... ok

**C68** - The activity viewer of an Active session shows its row's words (LIFE-68, AC 14)
Proof: run wai | topbar::tests::inbox_topbar_reads_the_row_words ... ok

**C69** - The activity viewer of a Done session reads "Marked as done" (LIFE-69, AC 15)
Proof: run wai | topbar::tests::inbox_topbar_reads_marked_as_done ... ok

**C82** - An approval whose request carries diffs for 2 files reads "Wants to edit 2 files" (LIFE-82, AC 16)
Proof: run wai | sidebar::tests::inbox_row_reads_wants_to_edit_n_files ... ok

**C85** - While a row's context menu is open, that row carries a `boreal` outline (LIFE-85, AC 17)
Proof: run wai | sidebar::tests::inbox_row_under_an_open_menu_has_an_outline ... ok

**C86** - The highlighted item of a row's menu and of its Snooze submenu is filled `boreal` with `on_boreal` text (LIFE-86, AC 18)
Proof: run wai | sidebar::tests::inbox_row_menu_highlight_is_boreal ... ok

**C87** - A row names its agent by its display name ("Claude"), not its id (LIFE-87, AC 19)
Proof: run wai | sidebar::tests::inbox_row_names_the_agent_by_its_display_name ... ok

### P2: Why It Needs You

**C70** - A session waiting on a question shows "Why It Needs You" with the row's words as a sentence and "<agent> waits for your answer." (LIFE-70, AC 1)
Proof: run wai | agents_view::tests::inbox_why_it_needs_you_for_a_question ... ok

**C71** - A session in error shows "Why It Needs You" with its error text (LIFE-71, AC 2)
Proof: run wai | agents_view::tests::inbox_why_it_needs_you_shows_the_error ... ok

**C72** - A session waiting on nothing has no "Why It Needs You" section (LIFE-72, AC 3)
Proof: run wai | agents_view::tests::inbox_no_why_section_without_a_wait ... ok

**C83** - With a session that is not Snoozed open, the inspector's Agents section lists only that session's agent and subagents, and there is no Context section (LIFE-83, AC 4)
Proof: run wai | agents_view::tests::inbox_inspector_lists_only_this_sessions_agents ... ok

**C84** - With a Snoozed session open, the inspector shows the Snoozed section and nothing else (LIFE-84, AC 5)
Proof: run wai | agents_view::tests::inbox_snoozed_inspector_shows_only_snoozed ... ok

### P2: Custom snooze

**C73** - Custom… opens a dialog with a date and time prefilled with tomorrow 9:00, Cancel and Snooze (LIFE-73, AC 1)
Proof: run wai | workspace::tests::inbox_custom_snooze_opens_prefilled ... ok

**C74** - A moment less than 1 minute ahead disables Snooze in the dialog (LIFE-74, AC 2)
Proof: run wai | workspace::tests::inbox_custom_snooze_disables_a_moment_under_a_minute ... ok

**C75** - Snooze in the dialog snoozes until the chosen moment and closes it (LIFE-75, AC 3)
Proof: run wai | workspace::tests::inbox_custom_snooze_applies_the_moment ... ok

**C76** - Cancel or Escape closes the dialog and the lifecycle stays (LIFE-76, AC 4)
Proof: run wai | workspace::tests::inbox_custom_snooze_cancel_keeps_the_lifecycle ... ok

### P3: Lifecycle for extensions

**C77** - `event/session_state` carries `lifecycle` and, while snoozed, `snoozed_until` (LIFE-77, AC 1)
Proof: run ext | session_state_carries_lifecycle ... ok

**C78** - A lifecycle change sends `event/session_state` for that session (LIFE-78, AC 2)
Proof: run wai | workspace::tests::inbox_a_lifecycle_change_reaches_extensions ... ok

**C79** - Each `sessions/list` entry carries `lifecycle` and `snoozed_until` (LIFE-79, AC 3)
Proof: run wai | workspace::tests::inbox_sessions_list_carries_lifecycle ... ok

**C80** - The extension API is 1.25 and `docs/extensions.md` describes both fields (LIFE-80, AC 4)
Proof: `cargo test -p wai-ext --test manifest api_is_1_25 2>&1 | grep -q "api_is_1_25 ... ok" && grep -q snoozed_until docs/extensions.md && grep -q "1\.25" docs/extensions.md`

### P3: Design system entries

**C81** - `docs/design-system.md` describes the menu submenu, the Undo toast, the date and time dialog and the snooze banner (LIFE-81, AC 1)
Proof: `grep -q "Menu submenu" docs/design-system.md && grep -q "Undo toast" docs/design-system.md && grep -q "Date and time dialog" docs/design-system.md && grep -q "Snooze banner" docs/design-system.md`

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** none
**Dispatched:** batch 1 (Phase 1, T1-T6) from 31400c5 - returned fde1a18; batch 2 (Phase 2, T7-T13) from fde1a18 - returned 616afdd; batch 3 (Phase 3, T14-T17) from 616afdd - returned df479e5; batch 4 (Phase 4, T18-T23) from df479e5 - returned 5d592ea (full wai suite then fixed in 58de9cd); batch 5 (Phases 5-6, T24-T28) from 58de9cd, 2026-12-18 - returned 6aeb0bc (pictures retaken at 1512x982 in b0c58da); Verifier and screens sub-agent (round 1) from d458568, 2026-12-18 - returned verification.md (FAIL, F1-F10) and screens.md (4 pictures differ); fix pass 1 from 8235e3a - returned d803caf, 3e86955; screen review with the user (AD-009, LIFE-83 to LIFE-87) then fix pass 2 from 06d0f68, 2026-12-18 - returned c10f270, d6f739c, a64583e, 411437e, 7c7f16b; screens sub-agent round 2 from 698474f, 2026-12-18 - returned e756afe, a2c3f32 (10 and 7 rows differ: environment, AD-009, the Undo toast over the composer and the menu icons); round 2 decisions with the user (AD-010) - 411e3b6, 38cfae9
**Walked:** 2026-12-18, at b0c58da. wai is a native GPUI window, so no browser reaches it; each state a capture draws comes from the screenshot build, and the gestures (⌘E, the row menu, the Snooze submenu, Undo, Archive, the Custom… dialog) are driven by the window tests in `Run wai`. No click-through of the live app was done.
- How to reach each state: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo build -p wai --features screenshot`, then `bash /tmp/shot.sh <inbox|snoozed> <light|dark>`. The script makes a throwaway `HOME` with a `settings.toml` (`default_agent = "fake"`, `[theme] mode = "<light|dark>"`, `[updates] check = false`, the fake agent with `--sessions 10`), a throwaway `WAI_STATE_PATH` that pre-approves that agent, and runs `target/debug/wai` with `WAI_SHOT=captures/r01-<kind>-<mode>.running.png WAI_SHOT_SIZE=1512x982 WAI_SHOT_LIFECYCLE=<kind>`. The window opens on the display tall enough for 1512x982 (the external monitor, 1x), so the picture is 1512x982 px.
- P1 Sections (r01-inbox): Needs You 3 (question, two permissions), Working 1, Active 2, Snoozed 2 ("Until tomorrow, 9:00", "Until Monday, 9:00"), Done 2 ("Marked as done"); the rail badge reads 3; the open session's question card; the inspector shows Why It Needs You.
- P1 Snooze menu (r01-inbox): an Active row's menu open with Snooze, Mark as Done ⌘E, Archive, Open to the Side, Rename…, then today's items; the Snooze submenu lists For 1 Hour, Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00, Custom….
- P1 Snoozed session (r01-snoozed): a snoozed session open with its banner and placeholder, and the Undo toast of another session marked done.

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6

Phase 1:  T1 → T2 → T3 → T4 → T5 → T6
Phase 2:  T7 → T8 → T9 → T10 → T11 → T12 → T13
Phase 3:  T14 → T15 → T16 → T17
Phase 4:  T18 → T19 → T20 → T21 → T22 → T23
Phase 5:  T24 → T25 → T26
Phase 6:  T27 → T28
```

Batches for sub-agents (~7 tasks, whole phases): Phase 1 (6) · Phase 2 (7) · Phase 3 (4) · Phase 4 (6) · Phases 5-6 (5).
