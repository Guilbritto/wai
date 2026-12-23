# Subagent Rows (R-15) Tasks

**Approved**: 2026-12-23 - user: "Aprovo, com sub-agentes (Recomendado)"

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/subagent-rows/design.md`
**Status**: Draft
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 r15_`

Every new test is named `r15_<what it shows>`, so the `Run` line selects the feature's tests and nothing else. `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); build in this worktree's own `target/`.

Tests go the app's way (L-019): subagent events reach the session through the handler the agent's events call, then the real workspace and sidebar are read. Time never comes from the wall clock (L-029): pure functions take `now`, timers run on the gpui test executor and tests call `advance_clock`. Notifications are counted with `cx.observe` on the workspace (pattern of `ext_panel.rs`). Tests that spawn the fake agent are `#[cfg(unix)]` with `cx.executor().allow_parking()`.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`), R-06's `tasks.md`; no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Subagent model (`chat/model.rs`) | unit | Idle threshold edges, detail order, live set, event resets idle | `mod tests` in `crates/wai/src/chat/model.rs` | `Run wai` |
| Session flags, timers, events (`chat/view.rs`) | integration (window, test executor clock) | One timer per Running subagent, one event per structural change | `mod tests` in `crates/wai/src/chat/view.rs` | `Run wai` |
| Workspace notify (`workspace.rs`) | integration (window, notify counter) | Chunk: zero notifies; structure change: one | `mod tests` in `crates/wai/src/workspace.rs` | `Run wai` |
| Sidebar rows pure (`sidebar.rs` `child_rows`) | unit | Every branch of SR-08 to SR-14, SR-20, SR-28, SR-29 | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Sidebar rows render (`sidebar.rs`) | integration (workspace window) | Look, tooltips, toggles, open, menu, own-entity repaint | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Drawer entry (`chat/agents.rs`) | integration (window) | Drawer opens on the id | `mod tests` in `crates/wai/src/chat/agents.rs` | `Run wai` |
| Screenshot trigger (`app.rs`, `screenshot` feature) | none | build gate only; its output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/design-system.md`) | none | build gate only; a `grep` proof | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Pure model and `child_rows` tasks | `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- r15_` |
| Full | Tasks with window, timer or notify tests | `Run wai` line above |
| Build | End of each phase, docs and screenshot tasks | `**Build**` line above, plus the full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.


### Phase 1: Model and session

```
T1 → T2 → T3
```


### Phase 2: Sidebar rows

```
T4 → T5 → T6 → T7
```


### Phase 3: Open the subagent

```
T8 → T9
```


### Phase 4: Docs and pictures

```
T10 → T11
```


---

## Task Breakdown


### T1: Subagent clock: last event, idle test, detail text

**What**: Subagent clock: last event, idle test, detail text; see the design's component for this layer.
**Where**: `crates/wai/src/chat/model.rs`
**Depends on**: None
**Reuses**: `patch_subagent`, `doing`, `running_tool`
**Requirement**: SR-05, SR-08, SR-12, SR-17

**Done when**:

- [x] `Subagent.last_event` stamped by every patch, text and tool event; `idle(now, after)` and `detail` are pure and take the clock
- [x] `IDLE_AFTER` is 60 s
- [x] Tests pass: `chat::model::tests::r15_detail_prefers_tool_then_words_then_kind`, `chat::model::tests::r15_rows_leave_when_the_subagent_ends`, `chat::model::tests::r15_idle_after_60s_without_events`, `chat::model::tests::r15_idle_subagent_with_an_event_returns_to_active` (4 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `chat::model::tests`
**Gate**: full
**Commit**: `feat: track each subagent's last event and idle state`

---

### T2: Session flags, idle timers and the SubagentsChanged event

**What**: Session flags, idle timers and the SubagentsChanged event; see the design's component for this layer.
**Where**: `crates/wai/src/chat/view.rs`
**Depends on**: T1
**Reuses**: `tick_period`, `SessionEvent`
**Requirement**: SR-15, SR-19, SR-32, SR-33

**Done when**:

- [x] Two per-session flags, both false at start; a timer per Running subagent, dropped when it ends or the agent exits
- [x] `SubagentsChanged` sent on add, remove, rename, state change and idle transition only
- [x] Tests pass: `chat::view::tests::r15_one_timer_per_running_subagent`, `chat::view::tests::r15_idle_transition_sends_one_event`, `chat::view::tests::r15_open_flags_start_hidden` (3 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `chat::view::tests`
**Gate**: full
**Commit**: `feat: send one event when a session's subagent rows change`

---

### T3: Workspace notifies on SubagentsChanged only

**What**: Workspace notifies on SubagentsChanged only; see the design's component for this layer.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T2
**Reuses**: `ItemsChanged` handler, notify counter pattern of `ext_panel.rs`
**Requirement**: SR-31, SR-32

**Done when**:

- [x] `SubagentsChanged` calls `cx.notify`; `ItemsChanged` still does not
- [x] Tests feed events through the handler the app calls (L-019) and count notifications
- [x] Tests pass: `workspace::tests::r15_a_chunk_does_not_rebuild_the_sidebar`, `workspace::tests::r15_structure_changes_rebuild_once` (2 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `workspace::tests`
**Gate**: full
**Commit**: `feat: rebuild the sidebar only when subagent rows change`

---

### T4: Pure child rows: order, fold, counts, no subtitle extra

**What**: Pure child rows: order, fold, counts, no subtitle extra; see the design's component for this layer.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: None
**Reuses**: `live_subagents`, `line_two`, `nest`
**Requirement**: SR-08, SR-09, SR-10, SR-11, SR-13, SR-14, SR-20, SR-27, SR-28, SR-29

**Done when**:

- [x] `child_rows` and the section count take `now`, so tests use a literal clock (L-029)
- [x] `line_two` no longer adds the subagent extra
- [x] Tests pass: `sidebar::tests::r15_rows_follow_announcement_order_active_first`, `sidebar::tests::r15_no_rows_for_done_snoozed_or_exited`, `sidebar::tests::r15_agent_exit_removes_the_rows`, `sidebar::tests::r15_section_count_ignores_subagent_rows`, `sidebar::tests::r15_two_idle_fold_into_one_row`, `sidebar::tests::r15_lone_idle_stays_a_row`, `sidebar::tests::r15_chip_dot_shows_the_most_urgent_child`, `sidebar::tests::r15_subtitle_has_no_subagent_extra`, `sidebar::tests::r15_nested_sessions_draw_before_subagent_rows`, `sidebar::tests::r15_nested_stay_visible_and_count_counts_subagents_only` (10 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `sidebar::tests`
**Gate**: full
**Commit**: `feat: compute a session's subagent rows for the sidebar`

---

### T5: Subagent row: glyph, title, detail, age as its own view

**What**: Subagent row: glyph, title, detail, age as its own view; see the design's component for this layer.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T4
**Reuses**: `Rail`, `nest_lines`, `NEST_STEP`, `state_look`
**Requirement**: SR-01, SR-02, SR-03, SR-04, SR-06, SR-07, SR-30, SR-34

**Done when**:

- [x] Rows draw at 22 px with the R-06 lines, 24 pt, run and signal colour roles, no literal colours
- [x] Age and detail live in a `SubagentLine` entity that repaints without a sidebar rebuild
- [x] Tests pass: `sidebar::tests::r15_running_subagents_get_child_rows`, `sidebar::tests::r15_child_rows_step_in_with_a_line`, `sidebar::tests::r15_child_row_is_one_24pt_line`, `sidebar::tests::r15_running_glyph_spins_and_needs_you_shows_the_hand`, `sidebar::tests::r15_age_counts_from_start_and_refreshes_every_30s`, `sidebar::tests::r15_child_row_tooltips`, `sidebar::tests::r15_started_by_tooltip_stays`, `sidebar::tests::r15_detail_and_age_are_a_view_of_their_own` (8 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `sidebar::tests`
**Gate**: full
**Commit**: `feat: draw running subagents as child rows`

---

### T6: Idle fold row and the parent's chevron chip

**What**: Idle fold row and the parent's chevron chip; see the design's component for this layer.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T5
**Reuses**: `section` folded skip, the session row's right side
**Requirement**: SR-15, SR-16, SR-18, SR-19, SR-20, SR-23

**Done when**:

- [x] Fold row 24 pt at 60% glyph opacity with chevron; chip shows chevron, `+N`, dot; hidden rows build nothing
- [x] Toggles are remembered per session
- [x] Tests pass: `sidebar::tests::r15_fold_click_toggles_and_is_remembered`, `sidebar::tests::r15_fold_row_look`, `sidebar::tests::r15_parent_chip_shows_chevron_and_count`, `sidebar::tests::r15_rows_start_hidden_and_chevron_toggles`, `sidebar::tests::r15_hidden_rows_are_not_built` (5 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `sidebar::tests`
**Gate**: full
**Commit**: `feat: fold idle subagents and add a child chip to the session row`

---

### T7: Needs You shows no extra row for a needing subagent

**What**: Needs You shows no extra row for a needing subagent; see the design's component for this layer.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T6
**Reuses**: `nest` needs rule, `detail` permission lead
**Requirement**: SR-21

**Done when**:

- [x] A NeedsYou subagent adds no Needs You row, the parent's subtitle still leads with the request
- [x] Tests pass: `sidebar::tests::r15_needs_you_subagent_adds_no_needs_you_row` (1 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `sidebar::tests`
**Gate**: full
**Commit**: `fix: keep a needing subagent out of the Needs You section`

---

### T8: Open the drawer on a subagent from outside the chat pane

**What**: Open the drawer on a subagent from outside the chat pane; see the design's component for this layer.
**Where**: `crates/wai/src/chat/agents.rs`
**Depends on**: None
**Reuses**: `open_drawer`, `prune_agents`
**Requirement**: SR-24, SR-25

**Done when**:

- [x] `open_drawer` reachable with a subagent id from the workspace; a session already on screen needs only the drawer
- [x] Tests pass: `chat::agents::tests::r15_open_drawer_on_a_subagent_by_id` (1 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `chat::agents::tests`
**Gate**: full
**Commit**: `feat: open the subagent drawer from the sidebar`

---

### T9: Click, keyboard and context menu on a subagent row

**What**: Click, keyboard and context menu on a subagent row; see the design's component for this layer.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T8
**Reuses**: the session row's menu and open path
**Requirement**: SR-24, SR-25, SR-26

**Done when**:

- [x] Click, Enter and Space open the session and the drawer; menu has Open and a Session submenu, no Mark Unread, Copy ID or Fork
- [x] Tests pass: `sidebar::tests::r15_click_enter_space_open_the_subagent`, `sidebar::tests::r15_session_on_screen_only_opens_the_drawer`, `sidebar::tests::r15_context_menu_has_open_and_session` (3 new)
- [x] Gate passes (the full `Run wai` line), `**Build**` line passes

**Tests**: unit and integration, `sidebar::tests`
**Gate**: full
**Commit**: `feat: open a subagent from its sidebar row`

---

### T10: Design system entry for the subagent row

**What**: Design system entry for the subagent row; see the design's component for this layer.
**Where**: `docs/design-system.md`
**Depends on**: None
**Reuses**: the nested session row entry
**Requirement**: SR-35

**Done when**:

- [x] `### Subagent row`, idle fold row and child chip entries after the nested session row, with palette roles and measures
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: describe the subagent row in the design system`

---

### T11: Capture trigger and the six real pictures

**What**: Capture trigger and the six real pictures; see the design's component for this layer.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T10
**Reuses**: `lifecycle_shot`, `screenshot()`
**Requirement**: SR-01, SR-04, SR-13, SR-16, SR-22

**Done when**:

- [x] `captures/r15-{running,folded,needs}-{light,dark}.running.png` saved at 1512x982 from the screenshot build with the mockup's extensions (L-032), left untracked
- [x] `Build` line passes
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add a capture trigger for subagent rows`

---

## Checks

**C1** - A running subagent gets a child row under its session's row (SR-01, AC 1)
Proof: run wai | sidebar::tests::r15_running_subagents_get_child_rows ... ok

**C2** - The sidebar draws it as in `captures/r15-running-light.png` (SR-01, AC 1)
Proof: browser captures/r15-running-light.running.png

**C3** - Child rows step in 22 px with a line (SR-02, AC 2)
Proof: run wai | sidebar::tests::r15_child_rows_step_in_with_a_line ... ok

**C4** - A child row is one 24 pt line of glyph, title, detail and age, with no agent tag (SR-03, AC 3)
Proof: run wai | sidebar::tests::r15_child_row_is_one_24pt_line ... ok

**C5** - Running shows the spinner in the run role, NeedsYou the hand in the signal role (SR-04, AC 4)
Proof: run wai | sidebar::tests::r15_running_glyph_spins_and_needs_you_shows_the_hand ... ok

**C6** - The needing state is drawn as in `captures/r15-needs-light.png` (SR-04, AC 4)
Proof: browser captures/r15-needs-light.running.png

**C7** - Detail is "<Tool>: <input>", else last words, else kind (SR-05, AC 5)
Proof: run wai | chat::model::tests::r15_detail_prefers_tool_then_words_then_kind ... ok

**C8** - Age counts from the start and refreshes every 30 s (SR-06, AC 6)
Proof: run wai | sidebar::tests::r15_age_counts_from_start_and_refreshes_every_30s ... ok

**C9** - Hover shows the whole line, the glyph shows the state name (SR-07, AC 7)
Proof: run wai | sidebar::tests::r15_child_row_tooltips ... ok

**C10** - A row leaves when its subagent is Done, Stopped, Failed or Ended (SR-08, AC 8)
Proof: run wai | chat::model::tests::r15_rows_leave_when_the_subagent_ends ... ok

**C11** - A row leaves when the agent exits (SR-08, AC 8)
Proof: run wai | sidebar::tests::r15_rows::r15_agent_exit_removes_the_rows ... ok

**C12** - Rows follow announcement order, active first (SR-09, AC 9)
Proof: run wai | sidebar::tests::r15_rows::r15_rows_follow_announcement_order_active_first ... ok

**C13** - A Done or Snoozed session, or one whose agent exited, shows no rows (SR-10, AC 10)
Proof: run wai | sidebar::tests::r15_rows::r15_no_rows_for_done_snoozed_or_exited ... ok

**C14** - The section count excludes subagent rows (SR-11, AC 11)
Proof: run wai | sidebar::tests::r15_rows::r15_section_count_ignores_subagent_rows ... ok

**C15** - A Running subagent with no event for 60 s is idle (SR-12, AC 1)
Proof: run wai | chat::model::tests::r15_idle_after_60s_without_events ... ok

**C16** - Two or more idle subagents fold into one row after the active ones (SR-13, AC 2)
Proof: run wai | sidebar::tests::r15_rows::r15_two_idle_fold_into_one_row ... ok

**C17** - The fold is drawn as in `captures/r15-folded-light.png` (SR-13, AC 2)
Proof: browser captures/r15-folded-light.running.png

**C18** - A lone idle subagent is its own row (SR-14, AC 3)
Proof: run wai | sidebar::tests::r15_rows::r15_lone_idle_stays_a_row ... ok

**C19** - The fold click toggles, is labelled "Show/Hide <N> idle subagents" and is remembered until wai quits (SR-15, AC 4)
Proof: run wai | sidebar::tests::r15_fold_click_toggles_and_is_remembered ... ok

**C20** - The fold row is 24 pt, glyph at 60% opacity, chevron at the right (SR-16, AC 5)
Proof: run wai | sidebar::tests::r15_fold_row_look ... ok

**C21** - The dark fold is drawn as in `captures/r15-folded-dark.png` (SR-16, AC 5)
Proof: browser captures/r15-folded-dark.running.png

**C22** - An idle subagent that gets an event goes back among the active ones (SR-17, AC 6)
Proof: run wai | chat::model::tests::r15_idle_subagent_with_an_event_returns_to_active ... ok

**C23** - The parent row shows chevron before the time and "+N" while hidden (SR-18, AC 1)
Proof: run wai | sidebar::tests::r15_parent_chip_shows_chevron_and_count ... ok

**C24** - Rows start hidden and a chevron click toggles them, remembered per session (SR-19, AC 2)
Proof: run wai | sidebar::tests::r15_rows_start_hidden_and_chevron_toggles ... ok

**C25** - A dot before "+N" shows the most urgent child, none when all idle (SR-20, AC 3)
Proof: run wai | sidebar::tests::r15_rows::r15_chip_dot_shows_the_most_urgent_child ... ok

**C26** - A NeedsYou subagent adds no row to Needs You (SR-21, AC 4)
Proof: run wai | sidebar::tests::r15_needs_you_subagent_adds_no_needs_you_row ... ok

**C27** - The dark theme draws the rows as in `captures/r15-running-dark.png` (SR-22, AC 5)
Proof: browser captures/r15-running-dark.running.png

**C28** - The dark theme draws the needing state as in `captures/r15-needs-dark.png` (SR-22, AC 5)
Proof: browser captures/r15-needs-dark.running.png

**C29** - Hidden rows are not built (SR-23, AC 6)
Proof: run wai | sidebar::tests::r15_hidden_rows_are_not_built ... ok

**C30** - Click, Enter or Space opens the session and the drawer on that subagent (SR-24, AC 1)
Proof: run wai | sidebar::tests::r15_click_enter_space_open_the_subagent ... ok

**C31** - A session already on screen only gets the drawer (SR-25, AC 2)
Proof: run wai | sidebar::tests::r15_session_on_screen_only_opens_the_drawer ... ok

**C32** - The context menu has Open and a Session submenu, no Mark Unread, Copy ID or Fork (SR-26, AC 3)
Proof: run wai | sidebar::tests::r15_context_menu_has_open_and_session ... ok

**C33** - The subtitle has no "N subagents" extra and keeps the permission lead (SR-27, AC 4)
Proof: run wai | sidebar::tests::r15_subtitle_has_no_subagent_extra ... ok

**C34** - Nested R-06 sessions draw first, subagent rows after (SR-28, AC 1)
Proof: run wai | sidebar::tests::r15_rows::r15_nested_sessions_draw_before_subagent_rows ... ok

**C35** - Nested sessions stay visible and "+N" counts subagents only (SR-29, AC 2)
Proof: run wai | sidebar::tests::r15_rows::r15_nested_stay_visible_and_count_counts_subagents_only ... ok

**C36** - The "Started by" tooltip stays on nested sessions (SR-30, AC 3)
Proof: run wai | sidebar::tests::r15_started_by_tooltip_stays ... ok

**C37** - A text or tool chunk does not rebuild the sidebar rows (SR-31, AC 1)
Proof: run wai | workspace::tests::r15_a_chunk_does_not_rebuild_the_sidebar ... ok

**C38** - Add, remove, rename, state change or idle transition rebuilds once (SR-32, AC 2)
Proof: run wai | workspace::tests::r15_structure_changes_rebuild_once ... ok

**C39** - One timer per Running subagent, no polling (SR-33, AC 3)
Proof: run wai | chat::view::tests::r15_one_timer_per_running_subagent ... ok

**C40** - A row's detail and age are a view of their own that observes only that subagent (SR-34, AC 4)
Proof: run wai | sidebar::tests::r15_detail_and_age_are_a_view_of_their_own ... ok

**C41** - `docs/design-system.md` describes the subagent row, idle fold row and child chip (SR-35, AC 1)
Proof: `grep -q "### Subagent row" docs/design-system.md && grep -q "idle fold row" docs/design-system.md && grep -q "child chip" docs/design-system.md`

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** none yet
**Dispatched:** batch 1 (T1-T7) at 90a5fac, returned e4aef74; batch 2 (T8-T11) at e4aef74, returned a221baf; Verifier and screens sub-agent at 99be10d, both returned (FAIL, 7 findings; 6 pictures differ); fix pass at 99be10d, returned 08a27f8; round 2 proofs at 08a27f8 (37 pass, the 6 pictures pending); screens sub-agent round 2 at 08a27f8, returned (4 match; needs-light/dark differ only on the Needs You count, approved in spec Differences), 2026-12-23
**Walked:** 2026-12-23 at the T11 commit. wai is a native GPUI window, so no browser reaches it; the states the captures draw come from the screenshot build, and the gestures (click, Enter, Space, the row menu, fold and unfold) are driven by the window tests in `Run wai` (`r15_`). Build `cargo build -p wai --features screenshot && cargo build -p wai-agent --bin wai-fake-agent` (with `CEF_PATH=$HOME/.local/share/cef` and `DYLD_FALLBACK_LIBRARY_PATH` set to the CEF dir and its `Libraries`). Each picture runs `target/debug/wai <project>` with a throwaway HOME that holds `.config/wai/settings.toml` (`default_agent = "fake"`, `[agents.fake] command = "<wai-fake-agent> --sessions 9 --sessions-cwd <project>"`, `[updates] check = false`, `[theme] mode = "light"|"dark"`), a `state.json` of `{}` (without it the fake agent waits for approval and no history loads), the `wai-rotinas` (built with go) and `wai-familiar` extensions with consent in `extensions.json` (the mockup's two panels, L-032), and `WAI_SHOT=<out.png> WAI_SHOT_SIZE=1512x982 WAI_SHOT_SUBAGENTS=running|folded|needs` (doc comment in `app.rs`). running: "Release notes for 0.34" in Working, open, with "Explore - Grep NEST_STEP" 2:11 and "general-purpose - Chec..." 1:06 joined by the line; "Theme import from Zed" collapsed with the dot and +2; Fix flaky ext_host tests in Needs You; Active, Snoozed, Done as in the capture. folded: "Release notes" shows Explore and a "3 idle" fold row (closed, chevron right); "Theme import" is open with its "2 idle" fold unfolded and "Plan - Wrote the steps" 6:01 and "general-purpose - Chec..." 9:01; "Bump GPUI" collapsed with +1 and a dot; "Fix flaky" with a signal-coloured dot and +3, its subtitle "Explore wants ap...". needs: Needs You holds "Release notes" ("Explore wants approva...", open) with "Notes: fixes section" nested, the hand-glyph row "Explore - Run cargo test?" in the brasa colour 0:43 and "general-purpose - Chec..." 1:06, then "Palette fuzzy ranking" with the error glyph; the permission card is in the transcript. Left as they are: the transcript, composer, inspector and bottom bar are wai's own, so they differ from the mockup (the mockup's Task cards, the inspector's detail lines and its idle subagents, the Why It Needs You block, Week 38%); the native font metrics truncate some titles earlier than the HTML ("Release notes for 0...", "Grep NEST_ST..."); the Familiar extension adds its Egg widget under the sidebar; Needs You counts 3 in `needs` (the capture says 2) because the nested session counts, as r06 decided and `r06_counts_include_nested_rows` pins; in `needs` "Theme import from Zed" has no subagents, so no chip; a permission without diffs reads "Explore wants approval: Run cargo test?" in the row, not "wants to run cargo test".

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4

Phase 1:  T1 ------→ T2 ------→ T3
Phase 2:  T4 ------→ T5 ------→ T6 ------→ T7
Phase 3:  T8 ------→ T9
Phase 4:  T10 -----→ T11
```

Execution is strictly sequential.
