# review-pane proofs

**HEAD**: 58ca565
**Tree**: clean
**Shell**: /bin/sh
**Result**: 81 pass, 2 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `browser captures/r04-review-light.running.png` | **diverges** (screens.md) |
| C2 | `browser captures/r04-review-dark.running.png` | **diverges** (screens.md) |
| C3 | `run wai / topbar::tests::rev_review_button_sits_between_search_and_inspector ... ok` | pass |
| C4 | `run wai / topbar::tests::rev_review_button_is_pressed_while_open ... ok` | pass |
| C5 | `run wai / workspace::tests::rev_cmd_alt_r_toggles_review ... ok` | pass |
| C6 | `run wai / topbar::tests::rev_close_button_and_pressed_button_close_review ... ok` | pass |
| C7 | `run wai / workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused ... ok` | pass |
| C8 | `run wai / workspace::tests::rev_only_one_review_pane ... ok` | pass |
| C9 | `run wai / workspace::tests::rev_review_follows_the_focused_session ... ok` | pass |
| C10 | `run wai / review::tests::rev_no_session_reads_open_a_session ... ok` | pass |
| C11 | `run wai / workspace::tests::rev_review_is_closed_after_relaunch ... ok` | pass |
| C12 | `run wai / topbar::tests::rev_status_reads_reviewing_n_changed_files ... ok` | pass |
| C13 | `run wai / topbar::tests::rev_status_keeps_the_sessions_words_while_busy ... ok` | pass |
| C14 | `run wai / topbar::tests::rev_hidden_review_button_keeps_the_shortcut ... ok` | pass |
| C15 | `run wai / review::tests::rev_tabs_show_their_file_counts ... ok` | pass |
| C16 | `run wai / review::tests::rev_review_opens_on_uncommitted ... ok` | pass |
| C17 | `run wai / review::tests::rev_picking_a_tab_shows_its_diff ... ok` | pass |
| C18 | `run wai / review::tests::rev_switching_session_keeps_the_tab_or_falls_back ... ok` | pass |
| C19 | `run wai / review::diff::tests::rev_this_turn_shows_the_newest_editing_turn ... ok` | pass |
| C20 | `run wai / git::tests::rev_uncommitted_lists_staged_unstaged_and_untracked ... ok` | pass |
| C21 | `run wai / git::tests::rev_against_uses_the_merge_base_with_origin_default ... ok` | pass |
| C22 | `run wai / review::tests::rev_file_header_reads_path_and_counts ... ok` | pass |
| C23 | `run wai / review::diff::tests::rev_parse_numbers_new_and_old_lines ... ok` | pass |
| C24 | `run wai / review::diff::tests::rev_this_turn_numbers_from_the_current_file ... ok` | pass |
| C25 | `run wai / review::diff::tests::rev_this_turn_unnumbered_when_the_text_moved ... ok` | pass |
| C26 | `run wai / review::tests::rev_outside_git_selects_this_turn_and_disables_the_rest ... ok` | pass |
| C27 | `run wai / review::tests::rev_no_commits_lists_all_files_and_disables_against ... ok` | pass |
| C28 | `run wai / review::tests::rev_unrelated_history_disables_against ... ok` | pass |
| C29 | `run wai / review::tests::rev_empty_tabs_read_their_words ... ok` | pass |
| C30 | `run wai / review::tests::rev_first_load_reads_loading_changes ... ok` | pass |
| C31 | `run wai / review::tests::rev_git_failure_reads_its_first_error_line ... ok` | pass |
| C32 | `run wai / workspace::tests::rev_turn_end_refreshes_review ... ok` | pass |
| C33 | `run wai / workspace::tests::rev_file_change_shows_within_two_seconds ... ok` | pass |
| C34 | `run wai / workspace::tests::rev_closed_review_runs_no_git ... ok` | pass |
| C35 | `run wai / review::tests::rev_refreshes_coalesce_into_one_run ... ok` | pass |
| C36 | `run wai / review::tests::rev_open_box_holds_the_refresh ... ok` | pass |
| C37 | `run wai / review::tests::rev_long_lines_wrap ... ok` | pass |
| C38 | `run wai / review::tests::rev_hover_shows_comment_plus_on_numbered_lines ... ok` | pass |
| C39 | `run wai / review::tests::rev_plus_opens_the_box_under_the_line ... ok` | pass |
| C40 | `run wai / review::tests::rev_drag_selects_a_range_and_opens_the_box_under_the_last ... ok` | pass |
| C41 | `run wai / review::tests::rev_box_shows_field_hint_and_buttons ... ok` | pass |
| C42 | `run wai / review::tests::rev_blank_box_cannot_add ... ok` | pass |
| C43 | `run wai / review::tests::rev_add_shows_the_card_under_the_last_line ... ok` | pass |
| C44 | `run wai / review::tests::rev_card_shows_you_lines_and_buttons ... ok` | pass |
| C45 | `run wai / review::tests::rev_cancel_and_escape_close_without_saving ... ok` | pass |
| C46 | `run wai / review::tests::rev_no_gesture_on_removed_or_unnumbered_lines ... ok` | pass |
| C47 | `run wai / review::tests::rev_box_with_text_blocks_another ... ok` | pass |
| C48 | `run wai / review::tests::rev_empty_box_gives_way_to_a_new_one ... ok` | pass |
| C49 | `run wai / review::tests::rev_edit_opens_the_box_with_the_text ... ok` | pass |
| C50 | `run wai / review::tests::rev_saved_edit_shows_the_new_text ... ok` | pass |
| C51 | `run wai / review::tests::rev_delete_removes_the_comment ... ok` | pass |
| C52 | `run wai / review::tests::rev_comments_show_in_every_tab_with_their_line ... ok` | pass |
| C53 | `run wai / review::diff::tests::rev_layout_puts_a_missing_line_after_the_file ... ok` | pass |
| C54 | `run wai / review::diff::tests::rev_layout_lists_missing_files_under_not_in_this_diff ... ok` | pass |
| C55 | `run wai / workspace::tests::rev_comments_survive_close_tab_switch_and_relaunch ... ok` | pass |
| C56 | `run wai / workspace::tests::rev_ending_the_session_drops_its_comments ... ok` | pass |
| C57 | `run wai / review::tests::rev_footer_counts_and_names_the_agent ... ok` | pass |
| C58 | `run wai / review::tests::rev_no_comments_no_footer ... ok` | pass |
| C59 | `run wai / chat::view::tests::rev_send_comments_prompts_one_message ... ok` | pass |
| C60 | `run wai / review::diff::tests::rev_message_sorts_by_path_then_line ... ok` | pass |
| C61 | `run wai / review::diff::tests::rev_message_escapes_text ... ok` | pass |
| C62 | `run wai / chat::view::tests::rev_comments_leave_once_the_message_is_sent ... ok` | pass |
| C63 | `run wai / chat::view::tests::rev_send_during_a_turn_steers_or_queues ... ok` | pass |
| C64 | `run wai / review::tests::rev_send_is_disabled_while_the_session_cannot_take_it ... ok` | pass |
| C65 | `run wai / chat::view::tests::rev_send_loads_an_unloaded_session_first ... ok` | pass |
| C66 | `run wai / workspace::tests::rev_discard_asks_with_the_count ... ok` | pass |
| C67 | `run wai / workspace::tests::rev_confirmed_discard_deletes_the_comments ... ok` | pass |
| C68 | `run wai / review::tests::rev_double_send_sends_one_message ... ok` | pass |
| C69 | `run wai / review::diff::tests::rev_parse_cuts_a_file_at_2000_lines ... ok` | pass |
| C70 | `run wai / review::tests::rev_binary_file_reads_binary_file_changed ... ok` | pass |
| C71 | `run wai / review::tests::rev_305_files_show_300_and_more_files_not_shown ... ok` | pass |
| C72 | `run wai / review::diff::tests::rev_parse_deleted_file_is_all_removed ... ok` | pass |
| C73 | `run wai / review::diff::tests::rev_rename_title_reads_old_arrow_new ... ok` | pass |
| C74 | `run wai / workspace::tests::rev_open_file_to_see_all_opens_the_editor ... ok` | pass |
| C75 | `grep -q "Review button" docs/design-system.md && grep -q "Review diff" docs/design-system.md && grep -q "Comme` | pass |
| C76 | `run wai / workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused ... ok` | pass |
| C77 | `run wai / workspace::tests::rev_discard_asks_with_the_count ... ok` | pass |
| C78 | `run wai / review::diff::tests::rev_layout_says_more_files_not_shown ... ok` | pass |
| C79 | `run wai / workspace::tests::rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus ... ok` | pass |
| C80 | `run wai / review::tests::rev_tabs_are_as_wide_as_the_widest_and_sit_left ... ok` | pass |
| C81 | `run wai / review::tests::rev_tabs_shrink_into_a_narrow_review ... ok` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test workspace::tests::rev_open_file_to_see_all_opens_the_editor ... ok
test workspace::tests::rev_review_follows_the_focused_session ... ok
test workspace::tests::rev_file_change_shows_within_two_seconds ... ok
test workspace::tests::rev_review_is_closed_after_relaunch ... ok
test workspace::tests::rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus ... ok
test workspace::tests::rev_turn_end_refreshes_review ... ok
test workspace::tests::rev_git_internal_changes_do_not_refresh ... ok
test workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused ... ok

test result: ok. 128 passed; 0 failed; 0 ignored; 0 measured; 1126 filtered out; finished in 18.85s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.40s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/review-pane/crates/wai)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.35s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`grep -q "Review button" docs/design-system.md && grep -q "Review diff" docs/design-system.md && grep -q "Comme` - exit 0

```
(no output)
```
