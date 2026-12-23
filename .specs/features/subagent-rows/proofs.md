# subagent-rows proofs

**HEAD**: 99be10d
**Tree**: clean
**Shell**: /bin/sh
**Result**: 37 pass, 6 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `run wai / sidebar::tests::r15_running_subagents_get_child_rows ... ok` | pass |
| C2 | `browser captures/r15-running-light.running.png` | **not judged** (screens.md) |
| C3 | `run wai / sidebar::tests::r15_child_rows_step_in_with_a_line ... ok` | pass |
| C4 | `run wai / sidebar::tests::r15_child_row_is_one_24pt_line ... ok` | pass |
| C5 | `run wai / sidebar::tests::r15_running_glyph_spins_and_needs_you_shows_the_hand ... ok` | pass |
| C6 | `browser captures/r15-needs-light.running.png` | **not judged** (screens.md) |
| C7 | `run wai / chat::model::tests::r15_detail_prefers_tool_then_words_then_kind ... ok` | pass |
| C8 | `run wai / sidebar::tests::r15_age_counts_from_start_and_refreshes_every_30s ... ok` | pass |
| C9 | `run wai / sidebar::tests::r15_child_row_tooltips ... ok` | pass |
| C10 | `run wai / chat::model::tests::r15_rows_leave_when_the_subagent_ends ... ok` | pass |
| C11 | `run wai / sidebar::tests::r15_rows::r15_agent_exit_removes_the_rows ... ok` | pass |
| C12 | `run wai / sidebar::tests::r15_rows::r15_rows_follow_announcement_order_active_first ... ok` | pass |
| C13 | `run wai / sidebar::tests::r15_rows::r15_no_rows_for_done_snoozed_or_exited ... ok` | pass |
| C14 | `run wai / sidebar::tests::r15_rows::r15_section_count_ignores_subagent_rows ... ok` | pass |
| C15 | `run wai / chat::model::tests::r15_idle_after_60s_without_events ... ok` | pass |
| C16 | `run wai / sidebar::tests::r15_rows::r15_two_idle_fold_into_one_row ... ok` | pass |
| C17 | `browser captures/r15-folded-light.running.png` | **not judged** (screens.md) |
| C18 | `run wai / sidebar::tests::r15_rows::r15_lone_idle_stays_a_row ... ok` | pass |
| C19 | `run wai / sidebar::tests::r15_fold_click_toggles_and_is_remembered ... ok` | pass |
| C20 | `run wai / sidebar::tests::r15_fold_row_look ... ok` | pass |
| C21 | `browser captures/r15-folded-dark.running.png` | **not judged** (screens.md) |
| C22 | `run wai / chat::model::tests::r15_idle_subagent_with_an_event_returns_to_active ... ok` | pass |
| C23 | `run wai / sidebar::tests::r15_parent_chip_shows_chevron_and_count ... ok` | pass |
| C24 | `run wai / sidebar::tests::r15_rows_start_hidden_and_chevron_toggles ... ok` | pass |
| C25 | `run wai / sidebar::tests::r15_rows::r15_chip_dot_shows_the_most_urgent_child ... ok` | pass |
| C26 | `run wai / sidebar::tests::r15_needs_you_subagent_adds_no_needs_you_row ... ok` | pass |
| C27 | `browser captures/r15-running-dark.running.png` | **not judged** (screens.md) |
| C28 | `browser captures/r15-needs-dark.running.png` | **not judged** (screens.md) |
| C29 | `run wai / sidebar::tests::r15_hidden_rows_are_not_built ... ok` | pass |
| C30 | `run wai / sidebar::tests::r15_click_enter_space_open_the_subagent ... ok` | pass |
| C31 | `run wai / sidebar::tests::r15_session_on_screen_only_opens_the_drawer ... ok` | pass |
| C32 | `run wai / sidebar::tests::r15_context_menu_has_open_and_session ... ok` | pass |
| C33 | `run wai / sidebar::tests::r15_subtitle_has_no_subagent_extra ... ok` | pass |
| C34 | `run wai / sidebar::tests::r15_rows::r15_nested_sessions_draw_before_subagent_rows ... ok` | pass |
| C35 | `run wai / sidebar::tests::r15_rows::r15_nested_stay_visible_and_count_counts_subagents_only ... ok` | pass |
| C36 | `run wai / sidebar::tests::r15_started_by_tooltip_stays ... ok` | pass |
| C37 | `run wai / workspace::tests::r15_a_chunk_does_not_rebuild_the_sidebar ... ok` | pass |
| C38 | `run wai / workspace::tests::r15_structure_changes_rebuild_once ... ok` | pass |
| C39 | `run wai / chat::view::tests::r15_one_timer_per_running_subagent ... ok` | pass |
| C40 | `run wai / sidebar::tests::r15_detail_and_age_are_a_view_of_their_own ... ok` | pass |
| C41 | `grep -q "### Subagent row" docs/design-system.md && grep -q "idle fold row" docs/design-system.md && grep -q "` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test sidebar::tests::r15_session_on_screen_only_opens_the_drawer ... ok
test workspace::tests::r15_a_chunk_does_not_rebuild_the_sidebar ... ok
test workspace::tests::r15_structure_changes_rebuild_once ... ok

test result: ok. 38 passed; 0 failed; 0 ignored; 0 measured; 1636 filtered out; finished in 5.70s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.22s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/subagent-rows/crates/wai)
warning: linker stderr: ld: __eh_frame section too large (max 16MB) to encode dwarf unwind offsets in compact unwind table, performance of exception handling might be affected
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `wai` (bin "wai" test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.36s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`grep -q "### Subagent row" docs/design-system.md && grep -q "idle fold row" docs/design-system.md && grep -q "` - exit 0

```
(no output)
```
