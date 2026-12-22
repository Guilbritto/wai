# worktree-lifecycle proofs

**HEAD**: 45e9647
**Tree**: clean
**Shell**: /bin/sh
**Result**: 96 pass, 4 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `run wai / settings_view::tests::wt_nav_has_this_project_group ... ok` | pass |
| C2 | `browser captures/r02-worktrees-light.running.png` | **diverges** (screens.md) |
| C3 | `run wai / settings_view::worktrees::tests::wt_page_shows_header_intro_cards_and_note ... ok` | pass |
| C4 | `browser captures/r02-worktrees-dark.running.png` | **diverges** (screens.md) |
| C5 | `run wai / settings_view::worktrees::tests::wt_rows_list_main_first_with_count ... ok` | pass |
| C6 | `run wai / settings_view::worktrees::tests::wt_main_row_shows_branch_tag_and_home_path ... ok` | pass |
| C7 | `run wai / worktrees::tests::wt_status_line_follows_the_ladder ... ok` | pass |
| C8 | `run wai / worktrees::tests::wt_merged_age_words ... ok` | pass |
| C9 | `run wai / settings_view::worktrees::tests::wt_rows_show_their_status_line ... ok` | pass |
| C10 | `run wai / settings_view::worktrees::tests::wt_merged_row_has_a_delete_button ... ok` | pass |
| C11 | `run wai / settings_view::worktrees::tests::wt_row_menu_lists_the_actions ... ok` | pass |
| C12 | `run wai / workspace::tests::wt_show_in_finder_reveals_the_worktree_folder ... ok` | pass |
| C13 | `run wai / workspace::tests::wt_open_in_terminal_opens_a_tab_in_the_worktree ... ok` | pass |
| C14 | `run wai / workspace::tests::wt_go_to_its_session_shows_the_session ... ok` | pass |
| C15 | `run wai / settings_view::worktrees::tests::wt_go_to_its_session_disabled_when_unused ... ok` | pass |
| C16 | `run wai / git::tests::wt_worktree_list_prunes_and_puts_main_first ... ok` | pass |
| C17 | `run wai / workspace::tests::wt_page_lists_within_two_seconds ... ok` | pass |
| C18 | `run wai / worktrees::tests::wt_read_page_without_gh_has_no_merged_line ... ok` | pass |
| C19 | `run wai / settings_view::worktrees::tests::wt_page_outside_git_says_so ... ok` | pass |
| C20 | `run wai / workspace::tests::wt_delete_asks_with_the_dialog_words ... ok` | pass |
| C21 | `run wai / workspace::tests::wt_delete_removes_the_worktree_and_row ... ok` | pass |
| C22 | `run wai / git::tests::wt_remove_refuses_uncommitted_files ... ok` | pass |
| C23 | `run wai / worktrees::tests::wt_remove_deletes_the_branch_only_when_merged ... ok` | pass |
| C24 | `run wai / workspace::tests::wt_delete_cancel_changes_nothing ... ok` | pass |
| C25 | `run wai / settings_view::worktrees::tests::wt_delete_disabled_with_uncommitted_files ... ok` | pass |
| C26 | `run wai / settings_view::worktrees::tests::wt_delete_disabled_on_the_main_checkout ... ok` | pass |
| C27 | `run wai / settings_view::worktrees::tests::wt_delete_disabled_while_a_session_uses_it ... ok` | pass |
| C28 | `run wai / workspace::tests::wt_refused_delete_shows_a_toast ... ok` | pass |
| C89 | `run wai / settings_view::worktrees::tests::wt_merged_used_row_has_a_disabled_delete ... ok` | pass |
| C90 | `run wai / settings_view::worktrees::tests::wt_merged_dirty_row_has_no_delete ... ok` | pass |
| C91 | `run wai / workspace::tests::wt_delete_blocked_opens_no_dialog ... ok` | pass |
| C95 | `run wai / git::tests::wt_uncommitted_and_ahead_counts ... ok` | pass |
| C29 | `run wai / settings_view::worktrees::tests::wt_fields_show_the_config ... ok` | pass |
| C30 | `run settings / edit::tests::wt_writes_worktree_keys_keeping_comments ... ok` | pass |
| C31 | `run wai / workspace::tests::wt_enter_writes_the_project_file ... ok` | pass |
| C96 | `run wai / workspace::tests::wt_page_edit_in_a_subfolder_lands_in_the_main_checkout ... ok` | pass |
| C97 | `run wai / workspace::tests::wt_archive_with_a_bad_project_file_shows_a_toast ... ok` | pass |
| C98 | `run wai / start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared ... ok` | pass |
| C32 | `run wai / worktrees::tests::wt_script_note_words ... ok` | pass |
| C33 | `run wai / settings_view::worktrees::tests::wt_script_fields_show_their_note ... ok` | pass |
| C34 | `run wai / workspace::tests::wt_saving_a_script_approves_it ... ok` | pass |
| C35 | `run wai / workspace::tests::wt_switch_writes_remove_on_archive ... ok` | pass |
| C36 | `run wai / worktrees::tests::wt_cleanup_labels ... ok` | pass |
| C37 | `run wai / workspace::tests::wt_popup_writes_remove_merged_after_days ... ok` | pass |
| C38 | `run wai / workspace::tests::wt_disk_change_shows_within_two_seconds ... ok` | pass |
| C39 | `run settings / edit::tests::wt_refuses_a_file_that_does_not_parse ... ok` | pass |
| C40 | `run wai / workspace::tests::wt_bad_project_file_shows_a_toast ... ok` | pass |
| C41 | `browser captures/r02-setup-light.running.png` | **diverges** (screens.md) |
| C42 | `run wai / start::tests::wt_prepare_group_replaces_the_creating_steps ... ok` | pass |
| C43 | `browser captures/r02-setup-dark.running.png` | **diverges** (screens.md) |
| C44 | `run wai / start::tests::wt_add_step_shows_the_command_and_duration ... ok` | pass |
| C45 | `run wai / worktrees::tests::wt_step_duration_words ... ok` | pass |
| C46 | `run wai / git::tests::wt_copy_copies_matches_without_overwriting ... ok` | pass |
| C47 | `run wai / worktrees::tests::wt_copied_title_words ... ok` | pass |
| C48 | `run wai / git::tests::wt_copy_folder_pattern_copies_its_files ... ok` | pass |
| C49 | `run wai / git::tests::wt_copy_skips_absolute_and_parent_patterns ... ok` | pass |
| C50 | `run wai / start::tests::wt_approved_setup_runs_at_once ... ok` | pass |
| C51 | `run wai / start::tests::wt_unapproved_setup_shows_the_card ... ok` | pass |
| C52 | `run wai / sidebar::tests::wt_waiting_setup_row_is_in_needs_you ... ok` | pass |
| C53 | `run wai / start::tests::wt_run_once_records_no_approval ... ok` | pass |
| C54 | `run wai / start::tests::wt_always_run_records_and_skips_the_card_next_time ... ok` | pass |
| C55 | `run wai / start::tests::wt_always_runs_a_waiting_card_of_the_same_command ... ok` | pass |
| C56 | `run wai / start::tests::wt_dont_run_skips_and_asks_again ... ok` | pass |
| C57 | `run wai / worktrees::tests::wt_script_runs_in_the_worktree_with_its_env ... ok` | pass |
| C58 | `run wai / start::tests::wt_setup_step_spins_then_shows_its_duration ... ok` | pass |
| C59 | `run wai / worktrees::tests::wt_script_timeout_fails ... ok` | pass |
| C60 | `run wai / start::tests::wt_failed_setup_shows_its_output_and_the_agent_starts ... ok` | pass |
| C61 | `run wai / worktrees::tests::wt_script_timeout_is_ten_minutes ... ok` | pass |
| C62 | `run wai / start::tests::wt_agent_starts_after_the_setup ... ok` | pass |
| C63 | `run wai / agents_view::tests::wt_agent_row_starts_after_setup ... ok` | pass |
| C64 | `run wai / start::tests::wt_stop_during_setup_returns_to_the_draft ... ok` | pass |
| C65 | `run wai / proc::tests::wt_run_until_stops_on_cancel ... ok` | pass |
| C87 | `run wai / start::tests::wt_stop_while_the_card_waits_returns_to_the_draft ... ok` | pass |
| C88 | `run wai / start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared ... ok` | pass |
| C66 | `run wai / start::tests::wt_no_config_gives_only_the_add_step ... ok` | pass |
| C67 | `run wai / agents_view::tests::wt_worktree_section_between_agents_and_source_control ... ok` | pass |
| C68 | `run wai / worktrees::tests::wt_inspector_path_relative_or_home ... ok` | pass |
| C69 | `run wai / worktrees::tests::wt_inspector_rows_follow_the_record ... ok` | pass |
| C70 | `run wai / agents_view::tests::wt_worktree_section_survives_a_relaunch ... ok` | pass |
| C71 | `run settings / tests::wt_state_keeps_approvals_and_records ... ok` | pass |
| C72 | `run wai / agents_view::tests::wt_no_worktree_section_for_the_main_checkout ... ok` | pass |
| C73 | `run wai / workspace::tests::wt_archive_runs_the_script_then_removes ... ok` | pass |
| C74 | `run wai / workspace::tests::wt_archive_waits_for_the_last_session ... ok` | pass |
| C75 | `run wai / workspace::tests::wt_clear_runs_no_script ... ok` | pass |
| C76 | `run wai / workspace::tests::wt_unapproved_archive_script_asks ... ok` | pass |
| C77 | `run wai / workspace::tests::wt_archive_leaves_at_once_and_runs_in_the_background ... ok` | pass |
| C78 | `run wai / workspace::tests::wt_failed_archive_script_shows_a_toast_and_keeps ... ok` | pass |
| C79 | `run wai / workspace::tests::wt_archive_keeps_a_dirty_or_outside_worktree ... ok` | pass |
| C80 | `run wai / worktrees::tests::wt_cleanup_selection_follows_the_rules ... ok` | pass |
| C81 | `run wai / workspace::tests::wt_cleanup_runs_at_launch_and_every_hour ... ok` | pass |
| C82 | `run wai / pr::tests::wt_merged_reads_one_gh_list ... ok` | pass |
| C83 | `run wai / worktrees::tests::wt_cleanup_without_gh_removes_nothing ... ok` | pass |
| C84 | `run wai / workspace::tests::wt_cleanup_toast_names_the_removed ... ok` | pass |
| C85 | `run wai / workspace::tests::wt_cleanup_never_removes_nothing ... ok` | pass |
| C92 | `run wai / worktrees::tests::wt_pr_counts_only_without_a_newer_commit ... ok` | pass |
| C93 | `run wai / worktrees::tests::wt_reused_branch_name_is_not_merged ... ok` | pass |
| C94 | `run wai / worktrees::tests::wt_cleanup_keeps_a_reused_branch_name ... ok` | pass |
| C86 | `grep -q "Settings row with status line" docs/design-system.md && grep -q "Script approval card" docs/design-sy` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test worktrees::tests::wt_script_timeout_fails ... ok
test worktrees::tests::wt_read_page_without_gh_has_no_merged_line ... ok
test worktrees::tests::wt_reused_branch_name_is_not_merged ... ok

test result: ok. 119 passed; 0 failed; 0 ignored; 0 measured; 1450 filtered out; finished in 26.27s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.21s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/worktree-lifecycle/crates/wai)
warning: linker stderr: ld: __eh_frame section too large (max 16MB) to encode dwarf unwind offsets in compact unwind table, performance of exception handling might be affected
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `wai` (bin "wai" test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.92s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`Run settings` - exit 0

```
test edit::tests::wt_creates_the_project_file ... ok
test tests::wt_state_keeps_approvals_and_records ... ok
test edit::tests::wt_writes_worktree_keys_keeping_comments ... ok
test edit::tests::wt_empty_value_removes_the_key ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 109 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.25s
     Running unittests src/lib.rs (target/debug/deps/wai_settings-a8208f3ec9f33911)
   Doc-tests wai_settings
```

`grep -q "Settings row with status line" docs/design-system.md && grep -q "Script approval card" docs/design-sy` - exit 0

```
(no output)
```
