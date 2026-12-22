# Worktree lifecycle verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at c2f6147 (HEAD 7238e5b)
**Verifier**: independent sub-agent (author != verifier)

Method: static review of the diff `6a4db15..HEAD -- crates docs` against spec WT-01..WT-62, plus one probe (`git status --porcelain` in a scratch repo, F5). No test was re-run; no probe test was left in the tree.

## Checks

| Check | Test | Holds |
|---|---|---|
| C1 | `settings_view::tests::wt_nav_has_this_project_group` | yes |
| C2 | `captures/r02-worktrees-light.running.png` | yes (picture proof, screens sub-agent) |
| C3 | `settings_view::worktrees::tests::wt_page_shows_header_intro_cards_and_note` | yes |
| C4 | `captures/r02-worktrees-dark.running.png` | yes (picture proof, screens sub-agent) |
| C5 | `settings_view::worktrees::tests::wt_rows_list_main_first_with_count` | yes |
| C6 | `settings_view::worktrees::tests::wt_main_row_shows_branch_tag_and_home_path` | yes |
| C7 | `worktrees::tests::wt_status_line_follows_the_ladder` | yes |
| C8 | `worktrees::tests::wt_merged_age_words` | yes |
| C9 | `settings_view::worktrees::tests::wt_rows_show_their_status_line` | no - expected words come from `status_line()` itself (tautological); icon and colour are never asserted; no merged row on the page (F7) |
| C10 | `settings_view::worktrees::tests::wt_merged_row_has_a_delete_button` | no - asserts only presence; not the red colour, not the position before the actions button, and it hides the F1 gap (button shows on a used or dirty merged row) |
| C11 | `settings_view::worktrees::tests::wt_row_menu_lists_the_actions` | no - does not assert Go to Its Session in the list, the separator, or the order of the last items (F7) |
| C12 | `settings_view::worktrees::tests::wt_show_in_finder_reveals_the_folder` | no - proves the event only; `cx.reveal_path` is `cfg(not(test))`, so the folder passed to the OS is never checked (F7) |
| C13 | `workspace::tests::wt_open_in_terminal_opens_a_tab_in_the_worktree` | yes |
| C14 | `workspace::tests::wt_go_to_its_session_shows_the_session` | yes |
| C15 | `settings_view::worktrees::tests::wt_go_to_its_session_disabled_when_unused` | yes |
| C16 | `git::tests::wt_worktree_list_prunes_and_puts_main_first` | yes |
| C17 | `workspace::tests::wt_page_lists_within_two_seconds` | yes |
| C18 | `worktrees::tests::wt_read_page_without_gh_has_no_merged_line` | yes |
| C19 | `settings_view::worktrees::tests::wt_page_outside_git_says_so` | yes |
| C20 | `workspace::tests::wt_delete_asks_with_the_dialog_words` | yes |
| C21 | `workspace::tests::wt_delete_removes_the_worktree_and_row` | yes |
| C22 | `git::tests::wt_remove_refuses_uncommitted_files` | yes |
| C23 | `worktrees::tests::wt_remove_deletes_the_branch_only_when_merged` | no - decides merged by branch name only; no test of a reused branch name or commits made after the merge (F2) |
| C24 | `workspace::tests::wt_delete_cancel_changes_nothing` | yes |
| C25 | `settings_view::worktrees::tests::wt_delete_disabled_with_uncommitted_files` | no - counts only top-level files; an untracked folder of 3 files reads "1 file" (F5) |
| C26 | `settings_view::worktrees::tests::wt_delete_disabled_on_the_main_checkout` | yes |
| C27 | `settings_view::worktrees::tests::wt_delete_disabled_while_a_session_uses_it` | no - covers the menu item only; the merged row's red Delete button ignores `delete_block` and removes the folder under a live session (F1) |
| C28 | `workspace::tests::wt_refused_delete_shows_a_toast` | yes |
| C29 | `settings_view::worktrees::tests::wt_fields_show_the_config` | yes |
| C30 | `wai-settings edit::tests::wt_writes_worktree_keys_keeping_comments` | yes |
| C31 | `workspace::tests::wt_enter_writes_the_project_file` | no - writes `<workspace project>/.wai/settings.toml`; creation and archive read the main checkout's file, so a project that is a subfolder or a linked worktree edits a file nothing reads (F6) |
| C32 | `worktrees::tests::wt_script_note_words` | yes |
| C33 | `settings_view::worktrees::tests::wt_script_fields_show_their_note` | no - label text only; icon and tone not asserted (F7) |
| C34 | `workspace::tests::wt_saving_a_script_approves_it` | yes |
| C35 | `workspace::tests::wt_switch_writes_remove_on_archive` | yes |
| C36 | `worktrees::tests::wt_cleanup_labels` | yes |
| C37 | `workspace::tests::wt_popup_writes_remove_merged_after_days` | yes |
| C38 | `workspace::tests::wt_disk_change_shows_within_two_seconds` | yes |
| C39 | `wai-settings edit::tests::wt_refuses_a_file_that_does_not_parse` | yes |
| C40 | `workspace::tests::wt_bad_project_file_shows_a_toast` | no - toast check is only "notifications non-empty"; the error text is not asserted (F7) |
| C41 | `captures/r02-setup-light.running.png` | yes (picture proof, screens sub-agent) |
| C42 | `start::tests::wt_prepare_group_replaces_the_creating_steps` | no - asserts one Prepare group and no Creating/Created tool; "<done> of <total> done" and "Preparing worktree <name>" are only in chat::render::tests::wt_prepare_group_draws_head_steps_and_meta, not on the real send path (F7) |
| C43 | `captures/r02-setup-dark.running.png` | yes (picture proof, screens sub-agent) |
| C44 | `start::tests::wt_add_step_shows_the_command_and_duration` | yes |
| C45 | `worktrees::tests::wt_step_duration_words` | yes |
| C46 | `git::tests::wt_copy_copies_matches_without_overwriting` | yes |
| C47 | `worktrees::tests::wt_copied_title_words` | yes |
| C48 | `git::tests::wt_copy_folder_pattern_copies_its_files` | yes |
| C49 | `git::tests::wt_copy_skips_absolute_and_parent_patterns` | yes |
| C50 | `start::tests::wt_approved_setup_runs_at_once` | no - proves the script ran and the step is Done; "no card" is never asserted (card_shown not checked) |
| C51 | `start::tests::wt_unapproved_setup_shows_the_card` | no - card words, code block and buttons are asserted only in chat::render::tests::wt_setup_card_draws_its_words_and_buttons; here only the Run Once button id and step state |
| C52 | `sidebar::tests::wt_waiting_setup_row_is_in_needs_you` | yes |
| C53 | `start::tests::wt_run_once_records_no_approval` | yes |
| C54 | `start::tests::wt_always_run_records_and_skips_the_card_next_time` | yes |
| C55 | `start::tests::wt_always_runs_a_waiting_card_of_the_same_command` | yes |
| C56 | `start::tests::wt_dont_run_skips_and_asks_again` | yes |
| C57 | `worktrees::tests::wt_script_runs_in_the_worktree_with_its_env` | yes |
| C58 | `start::tests::wt_setup_step_spins_then_shows_its_duration` | yes |
| C59 | `worktrees::tests::wt_failure_text_keeps_the_last_40_lines` | no - tests `failure_text` with given output; the timeout path of `run_script` passes empty output, so the timeout keeps no lines (F3) |
| C60 | `start::tests::wt_failed_setup_shows_its_output_and_the_agent_starts` | yes |
| C61 | `proc::tests::wt_timed_out_reads_minutes` | no - checks the helper's wording for 600 s only; `SCRIPT_TIMEOUT` and the caller are not checked, and `wt_script_timeout_fails` uses 200 ms and asserts only a prefix (F4) |
| C62 | `start::tests::wt_agent_starts_after_the_setup` | yes |
| C63 | `agents_view::tests::wt_agent_row_starts_after_setup` | yes |
| C64 | `start::tests::wt_stop_during_setup_returns_to_the_draft` | yes |
| C65 | `proc::tests::wt_run_until_stops_on_cancel` | yes |
| C66 | `start::tests::wt_no_config_gives_only_the_add_step` | yes |
| C67 | `agents_view::tests::wt_worktree_section_between_agents_and_source_control` | yes |
| C68 | `worktrees::tests::wt_inspector_path_relative_or_home` | yes |
| C69 | `worktrees::tests::wt_inspector_rows_follow_the_record` | yes |
| C70 | `agents_view::tests::wt_worktree_section_survives_a_relaunch` | yes |
| C71 | `wai-settings tests::wt_state_keeps_approvals_and_records` | yes |
| C72 | `agents_view::tests::wt_no_worktree_section_for_the_main_checkout` | yes |
| C73 | `workspace::tests::wt_archive_runs_the_script_then_removes` | no - branch matched by name for "merged" (F2); otherwise asserts the outcome |
| C74 | `workspace::tests::wt_archive_waits_for_the_last_session` | yes |
| C75 | `workspace::tests::wt_clear_runs_no_script` | yes |
| C76 | `workspace::tests::wt_unapproved_archive_script_asks` | yes |
| C77 | `workspace::tests::wt_archive_leaves_at_once_and_runs_in_the_background` | yes |
| C78 | `workspace::tests::wt_failed_archive_script_shows_a_toast_and_keeps` | yes |
| C79 | `workspace::tests::wt_archive_keeps_a_dirty_or_outside_worktree` | yes |
| C80 | `worktrees::tests::wt_cleanup_selection_follows_the_rules` | no - "PR merged" is matched by branch name; a reused name with new commits is selected (F2) |
| C81 | `workspace::tests::wt_cleanup_runs_at_launch_and_every_hour` | yes |
| C82 | `pr::tests::wt_merged_reads_one_gh_list` | yes |
| C83 | `worktrees::tests::wt_cleanup_without_gh_removes_nothing` | yes |
| C84 | `workspace::tests::wt_cleanup_toast_names_the_removed` | yes |
| C85 | `workspace::tests::wt_cleanup_never_removes_nothing` | yes |
| C86 | `grep proof on docs/design-system.md (4 headings, 4 matches found)` | yes |
| C87 | `start::tests::wt_stop_while_the_card_waits_returns_to_the_draft` | yes |
| C88 | `start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared` | yes |
| C89 | `settings_view::worktrees::tests::wt_merged_used_row_has_a_disabled_delete` | yes |
| C90 | `settings_view::worktrees::tests::wt_merged_dirty_row_has_no_delete` | yes |
| C91 | `workspace::tests::wt_delete_blocked_opens_no_dialog` | no - only the uncommitted case (WT-19) is driven; a worktree used by an open session (WT-21) is never sent to Delete |
| C92 | `worktrees::tests::wt_pr_counts_only_without_a_newer_commit` | yes |
| C93 | `worktrees::tests::wt_reused_branch_name_is_not_merged` | yes |
| C94 | `worktrees::tests::wt_cleanup_keeps_a_reused_branch_name` | yes |
| C95 | `git::tests::wt_uncommitted_and_ahead_counts` | yes |
| C96 | `workspace::tests::wt_page_edit_in_a_subfolder_lands_in_the_main_checkout` | yes |
| C97 | `workspace::tests::wt_archive_with_a_bad_project_file_shows_a_toast` | yes |
| C98 | `start::tests::wt_inspector_shows_the_worktree_while_it_is_prepared` | no - asserts the clock icon name and "0:00" but not the grey colour the claim names |

## Findings

| Finding | Evidence | Fix | Closed |
|---|---|---|---|
| F1 (major, WT-21/WT-15/WT-07). The merged row's red Delete button ignores `delete_block`. | `crates/wai/src/settings_view/worktrees.rs` `worktree_row`: `row.merged.is_some().then(...)`; `workspace.rs` `ask_delete_worktree` never calls `delete_block`. Scenario: an open session sits in a worktree whose PR merged; click Delete, confirm: the folder goes from under the live session, though the menu item says "Archive its session first". A merged row with uncommitted files shows the "uncommitted" line, not "Merged in...", yet still shows Delete. | Show the button only when `delete_block` is none (and the status line is the merged one); check `delete_block` in `ask_delete_worktree`. Add tests for a merged+used and a merged+dirty row. | 25758cc |
| F2 (major, WT-17/WT-57/WT-58, "no unmerged branch is ever deleted"). Merged is matched by branch name only. | `worktrees.rs` `branch_goes`/`cleanup_selection`/`read_page` match `headRefName`. Scenario: `wai/dock-dark` merged and its branch was deleted; the user creates the same name again and commits; `gh` still lists the old PR, so the row reads "Merged in #N" and cleanup or archive removes the worktree and force-drops the new unmerged branch. `wt_cleanup_selection_follows_the_rules` removes a branch 2 commits ahead purely by name. | Compare `headRefOid` (spec change to the JSON fields) with the branch tip, or require `ahead == 0` after the merge date; add a reused-name test. | 6684a71 |
| F3 (medium, WT-43). A timed-out script loses its output. | `worktrees.rs` `run_script` maps `RunError::TimedOut` to `failure_text(Timeout, "")`; spec asks for the last 40 lines. `wt_script_timeout_fails` asserts only `starts_with("Timed out after ")`. | Pass the captured output to `failure_text` on timeout; assert the lines in the test. | e95223a |
| F4 (medium, C61/WT-43). C61's proof is weak. | `proc::tests::wt_timed_out_reads_minutes` checks the helper only; `SCRIPT_TIMEOUT` = 600 s and its use are unchecked; the timeout test uses 200 ms. | Assert `SCRIPT_TIMEOUT` and the full "Timed out after 10m" text through `run_script`/step. | cc2b12b |
| F5 (medium, WT-06/WT-19/WT-21 counts). `git::uncommitted` counts porcelain lines; an untracked folder is one line. | `git.rs:456` `status --porcelain`. Probe: an untracked folder with 3 files gives 1 line, so the row reads "1 uncommitted file" and the tooltip "Commit or discard its 1 file first". `wt_uncommitted_and_ahead_counts` uses top-level files only. | Use `status --porcelain -uall`; add a folder case. | dc4b03a |
| F6 (low-medium, WT-24/WT-29). The page reads and writes `<workspace project>/.wai/settings.toml`; creation and archive read the main checkout's file. | `workspace.rs` `save_worktree_setting`, `clean_merged`, `reload_worktree_config` use `self.project`; start and archive use the main checkout. Scenario: project is a repo subfolder or a linked worktree: the page edits a file nothing reads. | Resolve the main checkout root for the page and cleanup, or state the limit in the spec; add a non-root test. | 5803e8f |
| F7 (low). Loose assertions: C9, C10, C11, C12, C33, C40, C42, C50, C51 (see Checks). Also `archive_session` returns silently when the project file does not parse (no toast). | See the `Holds` column. | Tighten each to its criterion's outcome. | a661505 (screens: c4536e5 agent row clock, 58fba48 screenshot fixture) |
| F8 (low, C91/WT-21). The blocked-delete test drives only the uncommitted case; a worktree used by an open session is never sent to Delete. | Independent review of C89-C98 at c1e1ff4. | Mark `a` used and ask to delete it too; the test now fails when `delete_block` ignores `used` (mutation run). | fa95ef5 |
| F9 (low, C98). The inspector test asserts the clock and "0:00" but not its grey tone. | Independent review of C89-C98 at c1e1ff4. | The clock's description names its tone (`Clock grey`), as the PR badge's id does; the test asserts it. | fa95ef5 |
