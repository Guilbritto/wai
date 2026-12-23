# Subagent rows verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at 99be10d
**Verifier**: independent sub-agent (author != verifier)

## Checks

| Check | Test | Holds |
| --- | --- | --- |
| C1 | `sidebar::tests::r15_running_subagents_get_child_rows` | yes |
| C2 | browser `r15-running-light.running.png` | not judged here (screens sub-agent) |
| C3 | `sidebar::tests::r15_child_rows_step_in_with_a_line` | yes (the check cites SR-02, the dark theme, for a 22 px step the spec states nowhere in SR-02) |
| C4 | `sidebar::tests::r15_child_row_is_one_24pt_line` | yes |
| C5 | `sidebar::tests::r15_running_glyph_spins_and_needs_you_shows_the_hand` | no - asserts the aria label "Running"/"Needs you", not the spinner, the hand or the colour role |
| C6 | browser `r15-needs-light.running.png` | not judged here |
| C7 | `chat::model::tests::r15_detail_prefers_tool_then_words_then_kind` | yes |
| C8 | `sidebar::tests::r15_age_counts_from_start_and_refreshes_every_30s` | yes |
| C9 | `sidebar::tests::r15_child_row_tooltips` | yes |
| C10 | `chat::model::tests::r15_rows_leave_when_the_subagent_ends` | yes (asserts `live()`, the model predicate) |
| C11 | `sidebar::tests::r15_rows::r15_agent_exit_removes_the_rows` | partly - pure `on_exited` + `child_rows`; no window; a probe through `handle_agent_exited` also removed rows and `sub_lines` |
| C12 | `r15_rows::r15_rows_follow_announcement_order_active_first` | yes |
| C13 | `r15_rows::r15_no_rows_for_done_snoozed_or_exited` | yes |
| C14 | `r15_rows::r15_section_count_ignores_subagent_rows` | yes |
| C15 | `chat::model::tests::r15_idle_after_60s_without_events` | yes (59.999 / 60 edge) |
| C16 | `r15_rows::r15_two_idle_fold_into_one_row` | yes |
| C17 | browser `r15-folded-light.running.png` | not judged here |
| C18 | `r15_rows::r15_lone_idle_stays_a_row` | yes |
| C19 | `sidebar::tests::r15_fold_click_toggles_and_is_remembered` | yes |
| C20 | `sidebar::tests::r15_fold_row_look` | no - opacity asserted as the constant `IDLE_GLYPH_OPACITY == 0.6`, not on the drawn glyph |
| C21 | browser `r15-folded-dark.running.png` | not judged here |
| C22 | `chat::model::tests::r15_idle_subagent_with_an_event_returns_to_active` | yes (model only) |
| C23 | `sidebar::tests::r15_parent_chip_shows_chevron_and_count` | yes (chevron direction and "before its time" not asserted) |
| C24 | `sidebar::tests::r15_rows_start_hidden_and_chevron_toggles` | yes |
| C25 | `r15_rows::r15_chip_dot_shows_the_most_urgent_child` | yes |
| C26 | `sidebar::tests::r15_needs_you_subagent_adds_no_needs_you_row` | yes |
| C27 | browser `r15-running-dark.running.png` | not judged here |
| C28 | browser `r15-needs-dark.running.png` | not judged here |
| C29 | `sidebar::tests::r15_hidden_rows_are_not_built` | no - asserts "not drawn"; the `SubagentLine` entity and its 30 s tick exist while hidden |
| C30 | `sidebar::tests::r15_click_enter_space_open_the_subagent` | no for the keyboard part - focuses the row through its handle (`focus_row`), never Tab |
| C31 | `sidebar::tests::r15_session_on_screen_only_opens_the_drawer` | yes |
| C32 | `sidebar::tests::r15_context_menu_has_open_and_session` | no - right-click only; SR-26's Shift+F10 is untested and does not work |
| C33 | `sidebar::tests::r15_subtitle_has_no_subagent_extra` | yes (the permission lead is checked in C26's test) |
| C34 | `r15_rows::r15_nested_sessions_draw_before_subagent_rows` | yes (pure `lay_out`) |
| C35 | `r15_rows::r15_nested_stay_visible_and_count_counts_subagents_only` | yes (pure) |
| C36 | `sidebar::tests::r15_started_by_tooltip_stays` | yes |
| C37 | `workspace::tests::r15_a_chunk_does_not_rebuild_the_sidebar` | no - counts `Workspace` notifies, not row rebuilds; rows are rebuilt on every chunk (F1); no `ToolCallUpdate` chunk |
| C38 | `workspace::tests::r15_structure_changes_rebuild_once` | no - counts notifies; the idle step advances the executor clock while the model reads `Instant::now()`, so nothing is idle then (F5) |
| C39 | `chat::view::tests::r15_one_timer_per_running_subagent` | no - counts `sub_timers`; each live subagent also owns a 30 s polling loop (F3) |
| C40 | `sidebar::tests::r15_detail_and_age_are_a_view_of_their_own` | no - asserts the workspace was not notified and the line was; the sidebar still re-runs (F1) |
| C41 | grep proof | yes (presence of three phrases only) |

## Findings

| Finding | Evidence | Fix | Closed |
| --- | --- | --- | --- |
| F1 SR-31/SR-34: a subagent chunk still rebuilds the whole sidebar and no check fails | Probe (reverted): with one shown subagent, 20 `SubagentSaid` chunks each followed by `run_until_parked` took a counter in `Workspace::session_lines` from 6 to 26, with 0 `Workspace` notifies. `SubagentLine` notifying its own entity draws the window, and the uncached `Workspace::render` rebuilds every row. C37/C38/C40 count `cx.observe(workspace)`, which cannot see it. A probe also saw an idle subagent that spoke leave the fold with no workspace notify, which is this rebuild. | Count `session_lines` builds (or cache the sidebar view) and assert 0 per chunk; make the rows a view of their own so a line notify does not re-run `Workspace::render` | 660b4b1 |
| F2 SR-26: Shift+F10 on a subagent row opens no menu | Nothing in `crates/` binds F10. Probe (reverted): Tab to the row (`focused() == true`), `press("shift-f10")`, `menu_names` is `[]`. C32 only right-clicks. | Handle Shift+F10 on the row (open its context menu) and test it by key | 3968b50 |
| F3 SR-33/SR-23: every live subagent runs a 30 s polling loop, shown or not | `SubagentLine::new` spawns `loop { timer(AGE_EVERY) ... notify }`; `sync_sub_lines` creates one per live subagent whether the rows are hidden or folded, so hidden rows are built and poll. C39 counts only `sub_timers`; C29 only that nothing is drawn. | Make the line (and its tick) only while its row is shown, or tick from the render; assert the count of tasks/entities while hidden | 660b4b1 |
| F4 SR-24 keyboard: tests never use Tab | `focus_row` in `r15_click_enter_space_open_the_subagent` calls `window.focus(handle)`. Probe (reverted): Tab does reach the row (15 presses from the start) and Enter then opens drawer "a", so the behaviour holds, but no check would fail if `tab_index`/`tab_stop` were removed. | Drive `press("tab")` until `find(sub_row).focused()`, then Enter and Space | 3968b50 |
| F5 SR-12/SR-32/SR-33: no test ties the 60 s timer to the fold appearing | `r15_structure_changes_rebuild_once` and `r15_idle_transition_sends_one_event` use `advance_clock(60)` (executor clock), but `idle()` reads `Instant::now()`, so after the timer the model is not idle; fold tests (`go_quiet`) back-date `last_event` and notify by hand. A timer that fires early or late relative to `Instant` (never folds, as the armed timer is not re-armed) passes. | Inject the clock into `idle()`/`child_rows` from the executor, then assert the fold row appears after `advance_clock(60)` | 660b4b1 |
| F6 SR-04/SR-16: glyph checks assert labels and a constant | C5 asserts `aria_label` "Running"/"Needs you"; C20 asserts `IDLE_GLYPH_OPACITY == 0.6`, not the drawn glyph's opacity, and no check for spinner vs hand or brasa/ceu roles. | Assert the glyph element kind and colour role, and the opacity on the drawn element | ab73cef |
| F7 Windows: dead helpers under `clippy -D warnings` | Helpers not gated `#[cfg(unix)]` but used only by `#[cfg(unix)]` tests: `sub_row` (`sidebar.rs` tests), `subagent_changes`/`patch`/`advance` (`chat/view.rs` tests), `notifies`/`subagent` (`workspace.rs` tests) become unused on Windows. Not compiled on Windows here. No `#[cfg(test)]` item outside a test module was added. | Gate those helpers with `#[cfg(unix)]` | ab73cef, 14b17a8 |
