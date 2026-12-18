# session-lifecycle proofs

**HEAD**: 9ae113c
**Tree**: clean
**Shell**: /bin/sh
**Result**: 85 pass, 4 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `browser captures/r01-inbox-light.running.png` | **diverges** (screens.md) |
| C2 | `browser captures/r01-inbox-dark.running.png` | **diverges** (screens.md) |
| C3 | `run wai / sidebar::tests::inbox_a_snoozed_session_lists_in_snoozed ... ok` | pass |
| C4 | `run wai / sidebar::tests::inbox_a_done_session_lists_in_done ... ok` | pass |
| C5 | `run wai / sidebar::tests::inbox_needs_you_holds_approvals_questions_and_errors ... ok` | pass |
| C6 | `run wai / sidebar::tests::inbox_working_holds_busy_sessions ... ok` | pass |
| C7 | `run wai / sidebar::tests::inbox_active_holds_idle_sessions ... ok` | pass |
| C8 | `run wai / sidebar::tests::inbox_parked_sessions_leave_their_group ... ok` | pass |
| C9 | `run wai / sidebar::tests::inbox_an_active_session_returns_to_its_group ... ok` | pass |
| C10 | `run wai / sidebar::tests::inbox_snoozed_sorts_by_wake_time ... ok` | pass |
| C11 | `run wai / sidebar::tests::inbox_active_and_snoozed_folds_survive_a_relaunch ... ok` | pass |
| C12 | `run wai / sidebar::tests::inbox_badge_counts_needs_you ... ok` | pass |
| C13 | `run wai / sidebar::tests::inbox_empty_sections_have_no_heading ... ok` | pass |
| C14 | `run wai / sidebar::tests::inbox_row_menu_lists_lifecycle_items_first ... ok` | pass |
| C15 | `run wai / sidebar::tests::inbox_mark_as_done_from_the_menu ... ok` | pass |
| C16 | `run wai / workspace::tests::inbox_cmd_e_marks_the_focused_session_done ... ok` | pass |
| C17 | `run wai / workspace::tests::inbox_marking_done_shows_the_undo_toast ... ok` | pass |
| C18 | `run wai / workspace::tests::inbox_undo_restores_the_previous_lifecycle ... ok` | pass |
| C19 | `run wai / workspace::tests::inbox_a_stale_undo_does_nothing ... ok` | pass |
| C20 | `run wai / workspace::tests::inbox_the_undo_toast_closes_after_5s ... ok` | pass |
| C21 | `run wai / chat::model::tests::inbox_a_message_makes_done_active ... ok` | pass |
| C22 | `run wai / chat::view::tests::inbox_a_request_makes_done_active ... ok` | pass |
| C23 | `run wai / sidebar::tests::inbox_done_is_disabled_while_working_or_waiting ... ok` | pass |
| C24 | `run wai / sidebar::tests::inbox_done_row_offers_mark_as_active ... ok` | pass |
| C25 | `run wai / sidebar::tests::inbox_snooze_submenu_lists_the_presets ... ok` | pass |
| C26 | `run wai / sidebar::tests::inbox_picking_for_one_hour_snoozes_sixty_minutes ... ok` | pass |
| C27 | `run wai / lifecycle::tests::evening_is_six_pm_today ... ok` | pass |
| C28 | `run wai / sidebar::tests::inbox_evening_item_is_disabled_from_six_pm ... ok` | pass |
| C29 | `run wai / lifecycle::tests::tomorrow_is_nine_am_next_day ... ok` | pass |
| C30 | `run wai / lifecycle::tests::monday_is_next_monday_nine_am ... ok` | pass |
| C31 | `run wai / sidebar::tests::inbox_snoozed_row_reads_until ... ok` | pass |
| C32 | `run wai / workspace::tests::inbox_a_passed_wake_time_wakes_within_a_minute ... ok` | pass |
| C33 | `run wai / chat::view::tests::inbox_an_approval_wakes_a_snooze ... ok` | pass |
| C34 | `run wai / chat::view::tests::inbox_a_question_wakes_a_snooze ... ok` | pass |
| C35 | `run wai / chat::view::tests::inbox_an_error_wakes_a_snooze ... ok` | pass |
| C36 | `run wai / chat::model::tests::inbox_a_message_wakes_a_snooze ... ok` | pass |
| C37 | `run wai / chat::model::tests::inbox_a_turn_end_keeps_the_snooze ... ok` | pass |
| C38 | `run wai / sidebar::tests::inbox_snooze_is_disabled_while_waiting ... ok` | pass |
| C39 | `browser captures/r01-snoozed-light.running.png` | **diverges** (screens.md) |
| C40 | `browser captures/r01-snoozed-dark.running.png` | **diverges** (screens.md) |
| C41 | `run wai / topbar::tests::inbox_topbar_reads_snoozed_until ... ok` | pass |
| C42 | `run wai / agents_view::tests::inbox_inspector_shows_the_snooze ... ok` | pass |
| C43 | `run wai / chat::view::tests::inbox_snoozed_composer_placeholder ... ok` | pass |
| C44 | `run wai / chat::view::tests::inbox_wake_now_closes_the_banner ... ok` | pass |
| C45 | `run wai / chat::view::tests::inbox_change_replaces_the_wake_time ... ok` | pass |
| C46 | `run wai / sidebar::tests::inbox_snoozed_row_menu_offers_wake_now ... ok` | pass |
| C47 | `run wai / workspace::tests::inbox_snoozing_again_replaces_the_time ... ok` | pass |
| C48 | `run wai / sidebar::tests::inbox_archive_ends_the_session ... ok` | pass |
| C49 | `run wai / sidebar::tests::inbox_close_button_is_named_archive ... ok` | pass |
| C50 | `run wai / workspace::tests::inbox_archiving_a_working_session_asks ... ok` | pass |
| C51 | `run wai / workspace::tests::inbox_a_resumed_history_session_is_active ... ok` | pass |
| C52 | `run wai / workspace::tests::inbox_lifecycle_survives_a_relaunch ... ok` | pass |
| C53 | `run wai / workspace::tests::inbox_a_passed_snooze_relaunches_active ... ok` | pass |
| C54 | `run wai / workspace::tests::inbox_an_old_state_file_relaunches_active ... ok` | pass |
| C55 | `run wai / sidebar::tests::inbox_row_status_follows_the_ladder ... ok` | pass |
| C56 | `run wai / sidebar::tests::inbox_row_reads_wants_to_edit_file ... ok` | pass |
| C57 | `run wai / sidebar::tests::inbox_row_reads_wants_approval_title ... ok` | pass |
| C58 | `run wai / sidebar::tests::inbox_row_reads_asks_question ... ok` | pass |
| C59 | `run wai / sidebar::tests::inbox_row_leads_with_the_subagent ... ok` | pass |
| C60 | `run wai / sidebar::tests::inbox_row_reads_agent_exited ... ok` | pass |
| C61 | `run wai / sidebar::tests::inbox_row_reads_finished_with_files ... ok` | pass |
| C62 | `run wai / sidebar::tests::inbox_row_reads_finished ... ok` | pass |
| C63 | `run wai / sidebar::tests::inbox_row_reads_plan_written ... ok` | pass |
| C64 | `run wai / sidebar::tests::inbox_row_reads_what_the_agent_does ... ok` | pass |
| C65 | `run wai / sidebar::tests::inbox_row_reads_idle ... ok` | pass |
| C66 | `run wai / sidebar::tests::inbox_done_row_reads_marked_as_done ... ok` | pass |
| C67 | `run wai / sidebar::tests::inbox_only_waiting_titles_are_semibold ... ok` | pass |
| C68 | `run wai / topbar::tests::inbox_topbar_reads_the_row_words ... ok` | pass |
| C69 | `run wai / topbar::tests::inbox_topbar_reads_marked_as_done ... ok` | pass |
| C82 | `run wai / sidebar::tests::inbox_row_reads_wants_to_edit_n_files ... ok` | pass |
| C85 | `run wai / sidebar::tests::inbox_row_under_an_open_menu_has_an_outline ... ok` | pass |
| C86 | `run wai / sidebar::tests::inbox_row_menu_highlight_is_boreal ... ok` | pass |
| C87 | `run wai / sidebar::tests::inbox_row_names_the_agent_by_its_display_name ... ok` | pass |
| C70 | `run wai / agents_view::tests::inbox_why_it_needs_you_for_a_question ... ok` | pass |
| C71 | `run wai / agents_view::tests::inbox_why_it_needs_you_shows_the_error ... ok` | pass |
| C72 | `run wai / agents_view::tests::inbox_no_why_section_without_a_wait ... ok` | pass |
| C83 | `run wai / agents_view::tests::inbox_inspector_lists_only_this_sessions_agents ... ok` | pass |
| C84 | `run wai / agents_view::tests::inbox_snoozed_inspector_shows_only_snoozed ... ok` | pass |
| C73 | `run wai / workspace::tests::inbox_custom_snooze_opens_prefilled ... ok` | pass |
| C74 | `run wai / workspace::tests::inbox_custom_snooze_disables_a_moment_under_a_minute ... ok` | pass |
| C75 | `run wai / workspace::tests::inbox_custom_snooze_applies_the_moment ... ok` | pass |
| C76 | `run wai / workspace::tests::inbox_custom_snooze_cancel_keeps_the_lifecycle ... ok` | pass |
| C77 | `run ext / session_state_carries_lifecycle ... ok` | pass |
| C78 | `run wai / workspace::tests::inbox_a_lifecycle_change_reaches_extensions ... ok` | pass |
| C79 | `run wai / workspace::tests::inbox_sessions_list_carries_lifecycle ... ok` | pass |
| C80 | `cargo test -p wai-ext --test manifest api_is_1_25 2>&1 / grep -q "api_is_1_25 ... ok" && grep -q snoozed_until` | pass |
| C81 | `grep -q "Menu submenu" docs/design-system.md && grep -q "Undo toast" docs/design-system.md && grep -q "Date an` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test workspace::tests::inbox_lifecycle_survives_a_relaunch ... ok
test workspace::tests::inbox_custom_snooze_disables_a_moment_under_a_minute ... ok
test workspace::tests::inbox_marking_done_shows_the_undo_toast ... ok
test workspace::tests::inbox_snoozing_again_replaces_the_time ... ok
test workspace::tests::inbox_sessions_list_carries_lifecycle ... ok
test workspace::tests::inbox_undo_restores_the_previous_lifecycle ... ok
test workspace::tests::inbox_undo_toast_is_wide_with_the_inspector_open ... ok
test workspace::tests::inbox_the_undo_toast_closes_after_5s ... ok

test result: ok. 106 passed; 0 failed; 0 ignored; 0 measured; 1020 filtered out; finished in 7.06s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.62s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/session-lifecycle/crates/wai)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.66s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`Run ext` - exit 0

```
test panel_icon_and_location ... ok
test requirement_probes_parse_and_are_checked ... ok
test first_party_manifests_validate ... ok
test sync_files_refuse_parent_and_absolute_paths ... ok
test unknown_fields_and_permissions_rejected ... ok
test sync_files_need_api_1_23 ... ok
test required_plugins_are_checked ... ok
test first_party_extensions_have_their_docs ... ok
test api_versions ... ok

test result: ok. 39 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.31s
     Running tests/host.rs (target/debug/deps/host-177a1ece7ccfac9f)
     Running tests/manifest.rs (target/debug/deps/manifest-94ba1b2533b13c21)
```

`cargo test -p wai-ext --test manifest api_is_1_25 2>&1 / grep -q "api_is_1_25 ... ok" && grep -q snoozed_until` - exit 0

```
(no output)
```

`grep -q "Menu submenu" docs/design-system.md && grep -q "Undo toast" docs/design-system.md && grep -q "Date an` - exit 0

```
(no output)
```
