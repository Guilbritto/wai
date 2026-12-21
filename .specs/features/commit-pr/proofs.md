# commit-pr proofs

**HEAD**: a495e78
**Tree**: clean
**Shell**: /bin/sh
**Result**: 118 pass, 6 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `browser captures/r03-source-control-light.running.png` | **not judged** (screens.md) |
| C2 | `browser captures/r03-source-control-dark.running.png` | **not judged** (screens.md) |
| C3 | `run wai / agents_view::tests::cpr_outside_git_shows_proposed_changes ... ok` | pass |
| C4 | `run wai / agents_view::tests::cpr_branch_line_has_the_ahead_behind_tooltip ... ok` | pass |
| C5 | `run wai / source_control::rules::tests::cpr_branch_line_reads_detached_at_hash ... ok` | pass |
| C6 | `run wai / git::tests::cpr_status_lists_staged_unstaged_and_untracked ... ok` | pass |
| C7 | `run wai / agents_view::tests::cpr_rows_show_icon_name_folder_counts_letter ... ok` | pass |
| C8 | `run wai / agents_view::tests::cpr_group_headings_show_name_and_count ... ok` | pass |
| C9 | `run wai / agents_view::tests::cpr_empty_groups_read_their_words ... ok` | pass |
| C10 | `run wai / agents_view::tests::cpr_changes_row_shows_discard_and_stage_on_hover_and_focus ... ok` | pass |
| C11 | `run wai / agents_view::tests::cpr_staged_row_shows_unstage_on_hover_and_focus ... ok` | pass |
| C12 | `run wai / agents_view::tests::cpr_stage_click_moves_the_row ... ok` | pass |
| C13 | `run wai / agents_view::tests::cpr_unstage_click_moves_the_row ... ok` | pass |
| C14 | `run wai / agents_view::tests::cpr_stage_all_stages_untracked_too ... ok` | pass |
| C15 | `run wai / agents_view::tests::cpr_unstage_all_keeps_the_changes ... ok` | pass |
| C16 | `run wai / agents_view::tests::cpr_discard_on_a_tracked_file_asks_discard_changes ... ok` | pass |
| C17 | `run wai / agents_view::tests::cpr_discard_on_an_untracked_file_asks_delete ... ok` | pass |
| C18 | `run wai / agents_view::tests::cpr_discard_all_asks_with_the_count ... ok` | pass |
| C19 | `run wai / agents_view::tests::cpr_confirmed_discard_reverts_and_deletes_keeping_staged ... ok` | pass |
| C20 | `run wai / agents_view::tests::cpr_cancelled_discard_changes_nothing ... ok` | pass |
| C21 | `run wai / agents_view::tests::cpr_clicking_a_row_opens_review_at_the_file ... ok` | pass |
| C22 | `run wai / source_control::tests::cpr_refresh_triggers_show_the_new_state_within_2s ... ok` | pass |
| C23 | `run wai / source_control::tests::cpr_refreshes_coalesce_into_one_run ... ok` | pass |
| C24 | `run wai / agents_view::tests::cpr_failed_command_shows_its_first_line_until_next_action ... ok` | pass |
| C25 | `run wai / agents_view::tests::cpr_more_than_300_files_reads_n_more ... ok` | pass |
| C26 | `run wai / agents_view::tests::cpr_conflicts_group_sits_above_staged_and_staging_resolves ... ok` | pass |
| C27 | `run wai / agents_view::tests::cpr_message_box_has_placeholder_and_sparkles ... ok` | pass |
| C28 | `run wai / agents_view::tests::cpr_draft_shows_the_hint_and_stays_out_of_the_transcript ... ok` | pass |
| C29 | `run wai / agents_view::tests::cpr_draft_replaces_the_text ... ok` | pass |
| C30 | `run wai / agents_view::tests::cpr_sparkles_disabled_without_staged_files ... ok` | pass |
| C31 | `run wai / agents_view::tests::cpr_failed_draft_keeps_the_text ... ok` | pass |
| C32 | `run wai / agents_view::tests::cpr_draft_past_60s_reads_timed_out ... ok` | pass |
| C33 | `run wai / agents_view::tests::cpr_message_box_grows_to_168px_then_scrolls ... ok` | pass |
| C34 | `run wai / agents_view::tests::cpr_primary_button_shows_spinner_and_label_while_running ... ok` | pass |
| C35 | `run wai / source_control::rules::tests::cpr_primary_conflicts_read_resolve_conflicts_first ... ok` | pass |
| C36 | `run wai / source_control::rules::tests::cpr_primary_staged_with_message_commits ... ok` | pass |
| C37 | `run wai / source_control::rules::tests::cpr_primary_staged_without_message_asks_for_one ... ok` | pass |
| C38 | `run wai / source_control::rules::tests::cpr_primary_unstaged_only_stages_all ... ok` | pass |
| C39 | `run wai / source_control::rules::tests::cpr_primary_behind_pulls ... ok` | pass |
| C40 | `run wai / source_control::rules::tests::cpr_primary_ahead_with_upstream_pushes ... ok` | pass |
| C41 | `run wai / source_control::rules::tests::cpr_primary_ahead_without_upstream_publishes ... ok` | pass |
| C42 | `run wai / source_control::rules::tests::cpr_primary_pushed_branch_creates_pr ... ok` | pass |
| C43 | `run wai / source_control::rules::tests::cpr_primary_watched_pr_reads_watching ... ok` | pass |
| C44 | `run wai / source_control::rules::tests::cpr_primary_otherwise_nothing_to_commit ... ok` | pass |
| C45 | `run wai / agents_view::tests::cpr_commit_click_and_cmd_enter_commit_with_hooks ... ok` | pass |
| C46 | `run wai / agents_view::tests::cpr_successful_commit_empties_box_and_grows_ahead ... ok` | pass |
| C47 | `run wai / agents_view::tests::cpr_failed_commit_keeps_the_message ... ok` | pass |
| C48 | `browser captures/r03-source-control-menu.running.png` | **not judged** (screens.md) |
| C49 | `run wai / source_control::rules::tests::cpr_menu_commit_items_need_staged_files_and_a_message ... ok` | pass |
| C50 | `run wai / source_control::rules::tests::cpr_menu_pull_needs_behind ... ok` | pass |
| C51 | `run wai / source_control::rules::tests::cpr_menu_push_needs_ahead ... ok` | pass |
| C52 | `run wai / agents_view::tests::cpr_commit_and_push_commits_then_publishes ... ok` | pass |
| C53 | `run wai / source_control::tests::cpr_commit_push_and_create_pr_chain ... ok` | pass |
| C54 | `run wai / agents_view::tests::cpr_failed_chain_step_stops_the_rest ... ok` | pass |
| C55 | `run wai / agents_view::tests::cpr_escape_or_outside_click_closes_the_menu ... ok` | pass |
| C56 | `run wai / agents_view::tests::cpr_push_button_pushes_upstream ... ok` | pass |
| C57 | `run wai / agents_view::tests::cpr_publish_button_sets_origin_upstream ... ok` | pass |
| C58 | `run wai / source_control::rules::tests::cpr_no_origin_disables_publish_and_push ... ok` | pass |
| C59 | `run wai / agents_view::tests::cpr_pull_button_fast_forwards ... ok` | pass |
| C60 | `run wai / agents_view::tests::cpr_fetch_item_updates_behind ... ok` | pass |
| C61 | `run wai / git::tests::cpr_behind_changes_only_after_fetch_pull_or_push ... ok` | pass |
| C62 | `run wai / agents_view::tests::cpr_undo_puts_the_message_back_and_keeps_files_staged ... ok` | pass |
| C63 | `run wai / source_control::tests::cpr_undo_is_disabled_for_pushed_root_or_merge_heads ... ok` | pass |
| C64 | `run wai / git::tests::cpr_a_hung_push_times_out_after_120s ... ok` | pass |
| C65 | `run wai / git::tests::cpr_a_missing_credential_fails_without_a_prompt ... ok` | pass |
| C66 | `run wai / source_control::tests::cpr_create_pr_pushes_first_then_creates_a_ready_pr ... ok` | pass |
| C67 | `run wai / source_control::tests::cpr_create_pr_drafts_title_and_body_out_of_the_transcript ... ok` | pass |
| C68 | `run wai / source_control::tests::cpr_failed_pr_draft_falls_back_to_fill ... ok` | pass |
| C69 | `run wai / agents_view::tests::cpr_create_pr_reads_creating_pr_while_running ... ok` | pass |
| C70 | `run wai / source_control::tests::cpr_existing_pr_is_linked ... ok` | pass |
| C71 | `run wai / source_control::rules::tests::cpr_primary_gh_missing_disables_create_pr ... ok` | pass |
| C72 | `run wai / source_control::rules::tests::cpr_menu_default_branch_disables_create_pr_chain ... ok` | pass |
| C73 | `browser captures/r03-source-control-pr.running.png` | **not judged** (screens.md) |
| C74 | `run wai / agents_view::tests::cpr_pull_request_section_shows_number_title_and_branches ... ok` | pass |
| C75 | `run wai / agents_view::tests::cpr_checks_running_shows_spinner_and_time ... ok` | pass |
| C76 | `run wai / pr::tests::cpr_checks_line_lists_failed_then_others ... ok` | pass |
| C77 | `run wai / pr::tests::cpr_checks_line_all_passed_or_none ... ok` | pass |
| C78 | `run wai / pr::tests::cpr_checks_line_changes_requested_and_conflict ... ok` | pass |
| C79 | `run wai / pr::tests::cpr_checks_line_merged_or_closed ... ok` | pass |
| C80 | `run wai / agents_view::tests::cpr_open_in_browser_opens_the_url ... ok` | pass |
| C81 | `run wai / pr_watch::tests::cpr_pr_link_survives_relaunch ... ok` | pass |
| C82 | `browser captures/r03-pr-dark.running.png` | **not judged** (screens.md) |
| C83 | `run wai / pr_watch::tests::cpr_first_read_within_10s_then_every_2_minutes ... ok` | pass |
| C84 | `run wai / pr::tests::cpr_first_read_wakes_nothing ... ok` | pass |
| C85 | `browser captures/r03-pr-light.running.png` | **not judged** (screens.md) |
| C86 | `run wai / pr_watch::tests::cpr_failed_check_wakes_the_agent_once ... ok` | pass |
| C87 | `run wai / pr::tests::cpr_reviews_and_comments_by_others_wake_but_not_mine ... ok` | pass |
| C88 | `run wai / pr::tests::cpr_turning_conflicted_wakes_once ... ok` | pass |
| C89 | `run wai / pr::tests::cpr_several_findings_make_one_wake ... ok` | pass |
| C90 | `run wai / chat::render::tests::cpr_wake_message_draws_as_a_collapsed_event_row ... ok` | pass |
| C91 | `run wai / chat::render::tests::cpr_event_row_expands_to_list_items ... ok` | pass |
| C92 | `run wai / pr::tests::cpr_wake_message_holds_number_url_items_and_instruction ... ok` | pass |
| C93 | `run wai / pr_watch::tests::cpr_wake_waits_for_the_turn_to_end ... ok` | pass |
| C94 | `run wai / pr_watch::tests::cpr_wake_loads_an_unloaded_session ... ok` | pass |
| C95 | `run wai / pr::tests::cpr_merged_or_closed_stops_and_settles ... ok` | pass |
| C96 | `run wai / pr_watch::tests::cpr_archive_stops_the_watch ... ok` | pass |
| C97 | `run wai / pr::tests::cpr_ten_comment_only_wakes_stop_the_watch ... ok` | pass |
| C98 | `run wai / pr::tests::cpr_failed_check_conflict_or_new_head_resets_the_count ... ok` | pass |
| C99 | `run wai / pr::tests::cpr_eight_failed_reads_stop_with_the_error ... ok` | pass |
| C100 | `run wai / agents_view::tests::cpr_stop_watching_stops_at_once ... ok` | pass |
| C101 | `run wai / agents_view::tests::cpr_start_watching_restarts_with_a_baseline ... ok` | pass |
| C102 | `run wai / pr_watch::tests::cpr_missed_items_wake_at_the_first_read_after_relaunch ... ok` | pass |
| C103 | `run wai / pr_watch::tests::cpr_reads_run_one_at_a_time ... ok` | pass |
| C104 | `run wai / sidebar::tests::cpr_row_shows_the_pr_tag_in_place_of_the_agent ... ok` | pass |
| C105 | `run wai / pr::tests::cpr_row_tag_red_on_failed_conflict_or_changes_requested ... ok` | pass |
| C106 | `run wai / pr::tests::cpr_row_tag_green_with_merge_icon_when_merged ... ok` | pass |
| C107 | `run wai / sidebar::tests::cpr_active_row_reads_the_pr_subtitle ... ok` | pass |
| C108 | `run wai / sidebar::tests::cpr_working_or_needs_you_keep_their_subtitle ... ok` | pass |
| C109 | `run wai / pr_watch::tests::cpr_merge_marks_done_with_merged_in ... ok` | pass |
| C110 | `run wai / pr_watch::tests::cpr_close_marks_done_with_closed ... ok` | pass |
| C111 | `run wai / pr_watch::tests::cpr_merge_during_a_turn_waits_for_it ... ok` | pass |
| C112 | `run wai / sidebar::tests::cpr_snooze_menu_has_until_checks_finish ... ok` | pass |
| C113 | `run wai / sidebar::tests::cpr_until_checks_needs_a_pr ... ok` | pass |
| C114 | `run wai / sidebar::tests::cpr_until_checks_needs_a_running_check ... ok` | pass |
| C115 | `run wai / sidebar::tests::cpr_until_checks_snoozes_with_its_subtitle ... ok` | pass |
| C116 | `run wai / pr_watch::tests::cpr_until_checks_ends_when_checks_finish ... ok` | pass |
| C117 | `run wai / pr_watch::tests::cpr_stopping_the_watch_ends_until_checks ... ok` | pass |
| C118 | `run wai / ext_host::tests::cpr_sessions_list_holds_pr ... ok` | pass |
| C119 | `run wai / ext_host::tests::cpr_session_pr_event_on_change ... ok` | pass |
| C120 | `run ext / cpr_api_is_1_26_and_documented ... ok` | pass |
| C121 | `run wai / topbar::tests::cpr_toolbar_shows_title_then_buttons_only ... ok` | pass |
| C122 | `grep -q "Source Control section" docs/design-system.md && grep -q "Split primary button" docs/design-system.md` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test topbar::tests::cpr_toolbar_shows_title_then_buttons_only ... ok
test source_control::tests::cpr_refresh_triggers_show_the_new_state_within_2s ... ok
test source_control::tests::cpr_undo_is_disabled_for_pushed_root_or_merge_heads ... ok

test result: ok. 200 passed; 0 failed; 0 ignored; 0 measured; 1243 filtered out; finished in 101.60s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.49s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/commit-pr/crates/wai)
warning: linker stderr: ld: __eh_frame section too large (max 16MB) to encode dwarf unwind offsets in compact unwind table, performance of exception handling might be affected
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `wai` (bin "wai" test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.35s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`Run ext` - exit 0

```
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.37s
     Running unittests src/lib.rs (target/debug/deps/wai_ext-88561b094ec0f1db)
     Running unittests src/bin/wai-fake-ext.rs (target/debug/deps/wai_fake_ext-51682891203a05b9)
     Running unittests src/bin/wai-index-check.rs (target/debug/deps/wai_index_check-4584e7e8e456510f)
     Running tests/host.rs (target/debug/deps/host-177a1ece7ccfac9f)
     Running tests/install.rs (target/debug/deps/install-311eb046652b490b)
     Running tests/manifest.rs (target/debug/deps/manifest-94ba1b2533b13c21)
   Doc-tests wai_ext
```

`grep -q "Source Control section" docs/design-system.md && grep -q "Split primary button" docs/design-system.md` - exit 0

```
(no output)
```
