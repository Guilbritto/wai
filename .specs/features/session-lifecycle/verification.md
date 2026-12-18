# Session lifecycle verification

**Verdict**: FAIL
**Proofs**: proofs.md at d458568
**Verifier**: independent sub-agent (author != verifier)
**After the fix**: F1-F10 closed in d803caf (see Findings); screens round 2 in screens.md (e756afe, a2c3f32). The rows still `differs` there are the test environment (no extensions in the throwaway HOME, a window 883 pt tall on the only display), approved departures (AD-008, AD-009), the Undo toast over the composer (AD-010) and the menu icons, added after round 2 in 411e3b6 (AD-010).

No code changed between 564c1f1 (proofs header) and d458568. Own examples (throwaway tests, reverted): year-end Tomorrow/Monday presets (Dec 31 to Jan 1 and Jan 4), `day_ahead`/`day_behind` at the 6/7-day edges across the year boundary, banner text at 23:59, and an Error session marked Done then snoozed from the row menu. All passed.

## Checks

| Check | Test | Holds |
|---|---|---|
| C1 | captures/r01-inbox-light.running.png (judged in screens.md) + `inbox_sections_in_order` | picture: screens.md; structure: yes |
| C2 | captures/r01-inbox-dark.running.png (judged in screens.md) + `inbox_sections_in_order` | picture: screens.md; structure: yes |
| C3 | `sidebar::tests::inbox_a_snoozed_session_lists_in_snoozed` | yes |
| C4 | `sidebar::tests::inbox_a_done_session_lists_in_done` | yes |
| C5 | `sidebar::tests::inbox_needs_you_holds_approvals_questions_and_errors` | yes |
| C6 | `sidebar::tests::inbox_working_holds_busy_sessions` | yes |
| C7 | `sidebar::tests::inbox_active_holds_idle_sessions` | yes |
| C8 | `sidebar::tests::inbox_parked_sessions_leave_their_group` | yes |
| C9 | `sidebar::tests::inbox_an_active_session_returns_to_its_group` | yes |
| C10 | `sidebar::tests::inbox_snoozed_sorts_by_wake_time` | yes |
| C11 | `sidebar::tests::inbox_active_and_snoozed_folds_survive_a_relaunch` | yes |
| C12 | `sidebar::tests::inbox_badge_counts_needs_you` | yes |
| C13 | `sidebar::tests::inbox_empty_sections_have_no_heading` | yes |
| C14 | `sidebar::tests::inbox_row_menu_lists_lifecycle_items_first` | weak: F6 at d458568; F6 closed in d803caf, yes since |
| C15 | `sidebar::tests::inbox_mark_as_done_from_the_menu` | yes |
| C16 | `workspace::tests::inbox_cmd_e_marks_the_focused_session_done` | yes |
| C17 | `workspace::tests::inbox_marking_done_shows_the_undo_toast` | yes |
| C18 | `workspace::tests::inbox_undo_restores_the_previous_lifecycle` | yes |
| C19 | `workspace::tests::inbox_a_stale_undo_does_nothing` | yes |
| C20 | `workspace::tests::inbox_the_undo_toast_closes_after_5s` | weak: F3 at d458568; F3 closed in d803caf, yes since |
| C21 | `chat::model::tests::inbox_a_message_makes_done_active` | yes |
| C22 | `chat::view::tests::inbox_a_request_makes_done_active` | yes |
| C23 | `sidebar::tests::inbox_done_is_disabled_while_working_or_waiting` | yes |
| C24 | `sidebar::tests::inbox_done_row_offers_mark_as_active` | yes |
| C25 | `sidebar::tests::inbox_snooze_submenu_lists_the_presets` | yes |
| C26 | `sidebar::tests::inbox_picking_for_one_hour_snoozes_sixty_minutes` | yes |
| C27 | `lifecycle::tests::evening_is_six_pm_today` (the moment) + `sidebar::tests::inbox_each_snooze_preset_sets_its_own_moment` (the menu item) | weak: F4 at d458568; F4 closed in d803caf, yes since |
| C28 | `sidebar::tests::inbox_evening_item_is_disabled_from_six_pm` | weak: F5 at d458568; F5 closed in d803caf, yes since |
| C29 | `lifecycle::tests::tomorrow_is_nine_am_next_day` (the moment) + `sidebar::tests::inbox_each_snooze_preset_sets_its_own_moment` (the menu item) | weak: F4 at d458568; F4 closed in d803caf, yes since |
| C30 | `lifecycle::tests::monday_is_next_monday_nine_am` (the moment) + `sidebar::tests::inbox_each_snooze_preset_sets_its_own_moment` (the menu item) | weak: F4 at d458568; F4 closed in d803caf, yes since |
| C31 | `sidebar::tests::inbox_snoozed_row_reads_until` | yes |
| C32 | `workspace::tests::inbox_a_passed_wake_time_wakes_within_a_minute` | yes |
| C33 | `chat::view::tests::inbox_an_approval_wakes_a_snooze` | yes |
| C34 | `chat::view::tests::inbox_a_question_wakes_a_snooze` | yes |
| C35 | `chat::view::tests::inbox_an_error_wakes_a_snooze` | yes |
| C36 | `chat::model::tests::inbox_a_message_wakes_a_snooze` | yes |
| C37 | `chat::model::tests::inbox_a_turn_end_keeps_the_snooze` | yes |
| C38 | `sidebar::tests::inbox_snooze_is_disabled_while_waiting` | yes |
| C39 | captures/r01-snoozed-light.running.png (judged in screens.md) + `inbox_snoozed_session_shows_the_banner` | picture: screens.md; structure: yes |
| C40 | captures/r01-snoozed-dark.running.png (judged in screens.md) + `inbox_snoozed_session_shows_the_banner` | picture: screens.md; structure: yes |
| C41 | `topbar::tests::inbox_topbar_reads_snoozed_until` | weak: F8 at d458568; F8 closed in d803caf, yes since |
| C42 | `agents_view::tests::inbox_inspector_shows_the_snooze` | yes |
| C43 | `chat::view::tests::inbox_snoozed_composer_placeholder` | yes |
| C44 | `chat::view::tests::inbox_wake_now_closes_the_banner` | yes |
| C45 | `chat::view::tests::inbox_change_replaces_the_wake_time` | yes |
| C46 | `sidebar::tests::inbox_snoozed_row_menu_offers_wake_now` | yes |
| C47 | `workspace::tests::inbox_snoozing_again_replaces_the_time` | yes |
| C48 | `sidebar::tests::inbox_archive_ends_the_session` | weak: F9 at d458568; F9 closed in d803caf, yes since |
| C49 | `sidebar::tests::inbox_close_button_is_named_archive` | weak: F10 at d458568; F10 closed in d803caf, yes since |
| C50 | `workspace::tests::inbox_archiving_a_working_session_asks` | yes |
| C51 | `workspace::tests::inbox_a_resumed_history_session_is_active` | yes |
| C52 | `workspace::tests::inbox_lifecycle_survives_a_relaunch` | yes |
| C53 | `workspace::tests::inbox_a_passed_snooze_relaunches_active` | yes |
| C54 | `workspace::tests::inbox_an_old_state_file_relaunches_active` | yes |
| C55 | `sidebar::tests::inbox_row_status_follows_the_ladder` | no: F2 at d458568; F2 closed in d803caf, yes since |
| C56 | `sidebar::tests::inbox_row_reads_wants_to_edit_file` | yes |
| C57 | `sidebar::tests::inbox_row_reads_wants_approval_title` | yes |
| C58 | `sidebar::tests::inbox_row_reads_asks_question` | yes |
| C59 | `sidebar::tests::inbox_row_leads_with_the_subagent` | yes |
| C60 | `sidebar::tests::inbox_row_reads_agent_exited` | yes |
| C61 | `sidebar::tests::inbox_row_reads_finished_with_files` | yes |
| C62 | `sidebar::tests::inbox_row_reads_finished` | yes |
| C63 | `sidebar::tests::inbox_row_reads_plan_written` | yes |
| C64 | `sidebar::tests::inbox_row_reads_what_the_agent_does` | yes |
| C65 | `sidebar::tests::inbox_row_reads_idle` | yes |
| C66 | `sidebar::tests::inbox_done_row_reads_marked_as_done` | yes |
| C67 | `sidebar::tests::inbox_only_waiting_titles_are_semibold` | yes |
| C68 | `topbar::tests::inbox_topbar_reads_the_row_words` | weak: F7 at d458568; F7 closed in d803caf, yes since |
| C69 | `topbar::tests::inbox_topbar_reads_marked_as_done` | yes |
| C70 | `agents_view::tests::inbox_why_it_needs_you_for_a_question` | no: F1 at d458568; F1 closed in d803caf, yes since |
| C71 | `agents_view::tests::inbox_why_it_needs_you_shows_the_error` | yes |
| C72 | `agents_view::tests::inbox_no_why_section_without_a_wait` | yes |
| C73 | `workspace::tests::inbox_custom_snooze_opens_prefilled` | yes |
| C74 | `workspace::tests::inbox_custom_snooze_disables_a_moment_under_a_minute` | yes |
| C75 | `workspace::tests::inbox_custom_snooze_applies_the_moment` | yes |
| C76 | `workspace::tests::inbox_custom_snooze_cancel_keeps_the_lifecycle` | yes |
| C77 | `session_state_carries_lifecycle` | yes |
| C78 | `workspace::tests::inbox_a_lifecycle_change_reaches_extensions` | yes |
| C79 | `workspace::tests::inbox_sessions_list_carries_lifecycle` | yes |
| C80 | `cargo test -p wai-ext --test manifest api_is_1_25 2>&1 | grep -q "api_is_1_25 ... ok" && grep -q snoozed_until docs/extensions.md && grep -q "1\.25" docs/extensions.md` | yes |
| C81 | `grep -q "Menu submenu" docs/design-system.md && grep -q "Undo toast" docs/design-system.md && grep -q "Date and time dialog" docs/design-system.md && grep -q "Snooze banner" docs/design-system.md` | yes |
| C82 | `sidebar::tests::inbox_row_reads_wants_to_edit_n_files` | added after verification (LIFE-82); not judged by the Verifier |
| C83 | `agents_view::tests::inbox_inspector_lists_only_this_sessions_agents` | added after verification (LIFE-83); not judged by the Verifier |
| C84 | `agents_view::tests::inbox_snoozed_inspector_shows_only_snoozed` | added after verification (LIFE-84); not judged by the Verifier |
| C85 | `sidebar::tests::inbox_row_under_an_open_menu_has_an_outline` | added after verification (LIFE-85); not judged by the Verifier |
| C86 | `sidebar::tests::inbox_row_menu_highlight_is_boreal` | added after verification (LIFE-86); not judged by the Verifier |
| C87 | `sidebar::tests::inbox_row_names_the_agent_by_its_display_name` | added after verification (LIFE-87); not judged by the Verifier |

Notes: "weak" means the test would still pass if the claim were partly false; "no" means the claim is false or untestable as written. Check-to-test names for non-special rows follow the Test Coverage Matrix in tasks.md.

## Findings

| Finding | Evidence | Fix | Closed |
|---|---|---|---|
| F1 (C70) `why_text` prints the raw agent id ("claude waits for your answer."); spec and capture say "Claude". Test uses the fake agent whose id equals its label, so it cannot fail. | crates/wai/src/agents_view.rs:408; test at :995 | Use `wai_settings::agent_label(&s.agent)`; assert with a built-in id. | d803caf - C70 `agents_view::tests::inbox_why_it_needs_you_for_a_question` (agent `claude`, label "Claude") |
| F2 (C55) Approval and question both get the hand glyph; the capture draws different glyphs. `inbox_each_status_has_its_glyph` checks only the name. | crates/wai/src/sidebar.rs:2444; test :4455 | Pick glyph by Detail (question vs approval) and assert per kind. | d803caf - C55 `sidebar::tests::inbox_each_status_has_its_glyph` (approval, question and error glyphs differ) |
| F3 (C20) Toast test accepts closing anywhere between 4 s and 6 s; the criterion is 5 s. | crates/wai/src/workspace.rs:11302 | Assert present at ~4.9 s, gone at ~5.1 s, or set autohide explicitly. | d803caf - C20 `workspace::tests::inbox_the_undo_toast_closes_after_5s` (present at 4.9 s, gone at 5.7 s: gpui-component adds a 400 ms enter and 200 ms exit) |
| F4 (C27, C29, C30) Menu label to Preset binding is untested except Hour and Evening; swapping Tomorrow and Monday labels passes. | crates/wai/src/sidebar.rs `snooze_presets` | UI test picking Until Tomorrow and Until Monday, asserting `until`. | d803caf - C27, C29, C30 `sidebar::tests::inbox_each_snooze_preset_sets_its_own_moment` (fixed clock, every preset) |
| F5 (C28) Test checks the pure `snooze_presets` flag, not that the menu item is disabled. | crates/wai/src/sidebar.rs:4768 | Open the menu at a faked 18:00 and assert the item is disabled. | d803caf - C28 `sidebar::tests::inbox_evening_item_is_disabled_from_six_pm` (18:00 click leaves it Active, 17:59 snoozes) |
| F6 (C14) Menu test checks only relative order; no adjacency, separator, or shortcut shown on Mark as Done. | crates/wai/src/sidebar.rs:4584 | Assert the exact leading list and the shortcut on the item. | d803caf - C14 `sidebar::tests::inbox_row_menu_lists_lifecycle_items_first` (exact order; shortcut through `bindings_for_action(ToggleDone)`) |
| F7 (C68) Topbar test covers 3 of 9 ladder words and does not compare to the row. | crates/wai/src/topbar.rs:488 | Cover every state or compare to the row label per state. | d803caf - C68 `topbar::tests::inbox_topbar_reads_the_row_words` (every status word compared with the row) |
| F8 (C41) `soon` case compares to `lifecycle::topbar` itself (tautological, can cross midnight). | crates/wai/src/topbar.rs:469 | Assert literal "Snoozed until H:MM" at a fixed clock. | d803caf - C41 `topbar::tests::inbox_topbar_reads_snoozed_until` (literal "Snoozed until 15:30", "tomorrow", "Saturday") |
| F9 (C48) History may already list the session before archiving, so "lists in History" is weakly proven. | crates/wai/src/sidebar.rs:4698 | Assert History lacks the session before and has it after, by id. | d803caf - C48 `sidebar::tests::inbox_archive_ends_the_session` (History by id, before and after) |
| F10 (C49) Only the accessible label is asserted, not the tooltip. | crates/wai/src/sidebar.rs:4710 | Assert the tooltip text too. | d803caf - C49 `sidebar::tests::inbox_close_button_is_named_archive` (tooltip "Archive") |
