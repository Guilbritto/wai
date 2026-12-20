# Review Pane verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at ee96034 (HEAD is ccec8bc; the commits after it only record proofs and captures). `rev_` re-run at HEAD: 122 passed; wai-settings `rev_`: 2 passed.
**Verifier**: independent sub-agent (author != verifier)

## Checks

| Check | Test | Holds |
| --- | --- | --- |
| C1 | picture `captures/r04-review-light.running.png`, judged by the screens sub-agent | n/a |
| C2 | picture `captures/r04-review-dark.running.png`, judged by the screens sub-agent | n/a |
| C3 | `topbar::tests::rev_review_button_sits_between_search_and_inspector` | yes |
| C4 | `topbar::tests::rev_review_button_is_pressed_while_open` | yes |
| C5 | `workspace::tests::rev_cmd_alt_r_toggles_review` | yes |
| C6 | `topbar::tests::rev_close_button_and_pressed_button_close_review` | yes |
| C7 | `workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused` | partly - three cases proved; no Editor-pane case, and code skips Editor panes (F7) |
| C8 | `workspace::tests::rev_only_one_review_pane` | yes |
| C9 | `workspace::tests::rev_review_follows_the_focused_session` | yes |
| C10 | `review::tests::rev_no_session_reads_open_a_session` | yes |
| C11 | `workspace::tests::rev_review_is_closed_after_relaunch` | yes |
| C12 | `topbar::tests::rev_status_reads_reviewing_n_changed_files` | yes |
| C13 | `topbar::tests::rev_status_keeps_the_sessions_words_while_busy` | yes |
| C14 | `topbar::tests::rev_hidden_review_button_keeps_the_shortcut` | yes |
| C15 | `review::tests::rev_tabs_show_their_file_counts` | yes |
| C16 | `review::tests::rev_review_opens_on_uncommitted` | yes |
| C17 | `review::tests::rev_picking_a_tab_shows_its_diff` | yes |
| C18 | `review::tests::rev_switching_session_keeps_the_tab_or_falls_back` | partly - the "kept" half asserts before the new session pass lands (both sessions read "Against main 1") |
| C19 | `review::diff::tests::rev_this_turn_shows_the_newest_editing_turn` | yes |
| C20 | `git::tests::rev_uncommitted_lists_staged_unstaged_and_untracked` | yes |
| C21 | `git::tests::rev_against_uses_the_merge_base_with_origin_default` | yes - but only with the global git config nulled; prefix config untested (F2 is on C22/C23 path) |
| C22 | `review::tests::rev_file_header_reads_path_and_counts` | partly - parse of `a/`,`b/` only; fails with diff.mnemonicPrefix / diff.noprefix (F2) |
| C23 | `review::diff::tests::rev_parse_numbers_new_and_old_lines` | yes |
| C24 | `review::diff::tests::rev_this_turn_numbers_from_the_current_file` | yes |
| C25 | `review::diff::tests::rev_this_turn_unnumbered_when_the_text_moved` | yes |
| C26 | `review::tests::rev_outside_git_selects_this_turn_and_disables_the_rest` | yes |
| C27 | `review::tests::rev_no_commits_lists_all_files_and_disables_against` | partly - lists files and disables Against; does not assert added signs or ignored files |
| C28 | `review::tests::rev_unrelated_history_disables_against` | yes |
| C29 | `review::tests::rev_empty_tabs_read_their_words` | yes |
| C30 | `review::tests::rev_first_load_reads_loading_changes` | yes |
| C31 | `review::tests::rev_git_failure_reads_its_first_error_line` | yes |
| C32 | `workspace::tests::rev_turn_end_refreshes_review` | yes |
| C33 | `workspace::tests::rev_file_change_shows_within_two_seconds` | yes |
| C34 | `workspace::tests::rev_closed_review_runs_no_git` | yes |
| C35 | `review::tests::rev_refreshes_coalesce_into_one_run` | no - proves coalescing only during a running pass; 5 idle refreshes (settling path) unproved |
| C36 | `review::tests::rev_open_box_holds_the_refresh` | yes |
| C37 | `review::tests::rev_long_lines_wrap` | yes |
| C38 | `review::tests::rev_hover_shows_comment_plus_on_numbered_lines` | yes |
| C39 | `review::tests::rev_plus_opens_the_box_under_the_line` | yes |
| C40 | `review::tests::rev_drag_selects_a_range_and_opens_the_box_under_the_last` | yes |
| C41 | `review::tests::rev_box_shows_field_hint_and_buttons` | yes |
| C42 | `review::tests::rev_blank_box_cannot_add` | partly - blank click/disabled proved; the positive ⌘↩ path is never exercised (see F1) |
| C43 | `review::tests::rev_add_shows_the_card_under_the_last_line` | no - adds by clicking review-box-add only; ⌘↩ never adds in any test (F1) |
| C44 | `review::tests::rev_card_shows_you_lines_and_buttons` | yes |
| C45 | `review::tests::rev_cancel_and_escape_close_without_saving` | yes |
| C46 | `review::tests::rev_no_gesture_on_removed_or_unnumbered_lines` | yes |
| C47 | `review::tests::rev_box_with_text_blocks_another` | yes |
| C48 | `review::tests::rev_empty_box_gives_way_to_a_new_one` | yes |
| C49 | `review::tests::rev_edit_opens_the_box_with_the_text` | partly - the box with text/Save is proved; ⌘↩ saves is not (F1) |
| C50 | `review::tests::rev_saved_edit_shows_the_new_text` | yes |
| C51 | `review::tests::rev_delete_removes_the_comment` | yes |
| C52 | `review::tests::rev_comments_show_in_every_tab_with_their_line` | yes |
| C53 | `review::diff::tests::rev_layout_puts_a_missing_line_after_the_file` | yes |
| C54 | `review::diff::tests::rev_layout_lists_missing_files_under_not_in_this_diff` | yes |
| C55 | `workspace::tests::rev_comments_survive_close_tab_switch_and_relaunch` | yes |
| C56 | `workspace::tests::rev_ending_the_session_drops_its_comments` | yes |
| C57 | `review::tests::rev_footer_counts_and_names_the_agent` | yes |
| C58 | `review::tests::rev_no_comments_no_footer` | yes - first assertion is vacuous (label lookup by id), the try_find("review-footer") one holds |
| C59 | `chat::view::tests::rev_send_comments_prompts_one_message` | yes |
| C60 | `review::diff::tests::rev_message_sorts_by_path_then_line` | yes |
| C61 | `review::diff::tests::rev_message_escapes_text` | yes |
| C62 | `chat::view::tests::rev_comments_leave_once_the_message_is_sent` | partly - loaded idle path only; cannot tell "taken at once" from "taken once in transcript/queue" (F5) |
| C63 | `chat::view::tests::rev_send_during_a_turn_steers_or_queues` | yes |
| C64 | `review::tests::rev_send_is_disabled_while_the_session_cannot_take_it` | no - pane test covers only NeedsYou; starting/question/error/terminal are proved only on the model (`chat::view::tests::rev_send_is_refused_while_the_session_cannot_take_it`), not the button (F3) |
| C65 | `chat::view::tests::rev_send_loads_an_unloaded_session_first` | yes |
| C66 | `workspace::tests::rev_discard_asks_with_the_count` | yes - title and buttons; extra body "They are deleted and not sent." is not in the spec (F9) |
| C67 | `workspace::tests::rev_confirmed_discard_deletes_the_comments` | yes |
| C68 | `review::tests::rev_double_send_sends_one_message` | yes |
| C69 | `review::diff::tests::rev_parse_cuts_a_file_at_2000_lines` | yes |
| C70 | `review::tests::rev_binary_file_reads_binary_file_changed` | partly - size-changing edit over 10 MB proved; same-size edit reads as text (F4) |
| C71 | `review::tests::rev_305_files_show_300_and_more_files_not_shown` | yes - 305 proved; "1 more files not shown" has no singular (spec literal, F8) |
| C72 | `review::diff::tests::rev_parse_deleted_file_is_all_removed` | yes |
| C73 | `review::diff::tests::rev_rename_title_reads_old_arrow_new` | yes |
| C74 | `workspace::tests::rev_open_file_to_see_all_opens_the_editor` | yes |
| C75 | grep of `docs/design-system.md` for the five section names (each present once or twice) | yes |
| C76 | `workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused` | yes - fix pass: an editor pane as the last unfocused one is skipped, Review lands in the one before ("SSRD") |
| C77 | `workspace::tests::rev_discard_asks_with_the_count` | yes - fix pass: asserts `confirm-body` reads "They are deleted and not sent." |
| C78 | `review::diff::tests::rev_layout_says_more_files_not_shown` | yes - fix pass: `more = 1` reads "1 more file not shown" |
| C79 | `workspace::tests::rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus` | yes - mutation `Pane::Review(_) => false` in `open_row` turns it red; asserts only the reviewed row is selected, not the other |
| C80 | `review::tests::rev_tabs_are_as_wide_as_the_widest_and_sit_left` | yes - asserts equal widths, `against.right < close.left`, left edge near the title; loose: 24px tolerance would pass a 16px indent, and the regular weight and muted colour of the count go unasserted; fix pass fb2e1ae: the left edge is now within 4px of the pane's `Review` title (a 16px indent turns it red) |
| C81 | `review::tests::rev_tabs_shrink_into_a_narrow_review` | yes - fix pass (F13): the name ends inside its tab and is narrower than its whole width; removing `truncate` turns it red |

## Findings

| Finding | Evidence | Fix | Closed |
| --- | --- | --- | --- |
| F1 (C42, C43, C49, REV-42/43/49): ⌘↩ adding or saving a comment is untested | Mutation: replaced `this.submit(cx)` with `{}` in the `InputEvent::PressEnter { secondary: true, .. }` handler of `show_box` (review.rs:747). All 122 `rev_` tests stayed green. Add/Save tests click `review-box-add`; `rev_blank_box_cannot_add` presses ⌘↩ only on blank text | Add a test that types text, presses `cmd-enter`, and asserts the box is closed and the card shows (and the same for an edit saving) |  417c03b; `review::tests::rev_add_shows_the_card_under_the_last_line` and `rev_edit_opens_the_box_with_the_text` press ⌘↩ (C43, C49) |
| F2 (C21-C23, REV-20/21): git user config breaks the paths | `git -c diff.mnemonicPrefix=true diff ... HEAD` prints `diff --git c/src/a.rs w/src/a.rs`; `diff.noprefix=true` prints `src/a.rs src/a.rs`. `diff_listing` passes no prefix options and `side_path` strips only `a/`/`b/`, so paths read `w/src/a.rs` or lose their first segment; comments and "Open file" then point at wrong files. Tests null the global config (`GIT_CONFIG_GLOBAL=/dev/null`), so it is never exercised | Pass `--src-prefix=a/ --dst-prefix=b/` (or `--no-prefix` and parse) in `diff_listing`, and add a test with `diff.mnemonicPrefix` set in the repo config |  6fda157; `git::tests::rev_diff_paths_ignore_the_prefix_config` (C21–C23) |
| F3 (C64, REV-64): the proof covers 1 of 5 states at the pane | `review::tests::rev_send_is_disabled_while_the_session_cannot_take_it` checks only `TurnState::NeedsYou`. Starting, question, error and terminal are checked only on `can_send_comments`, not the Send button | Loop the pane test over all five states and assert the button is disabled in each |  417c03b; `review::tests::rev_send_is_disabled_while_the_session_cannot_take_it` loops starting, approval or question, error, terminal (C64) |
| F4 (C70, REV-70): same-size edit of a tracked file over 10 MB reads as text | In a temp repo: an 11 MB single-line file, one byte changed with the same size, `git -c core.bigFileThreshold=10m diff HEAD` prints a text hunk (`@@ -1 +1 @@`), not "Binary files differ". The test only changes the size | Check the size in `diff_listing` (stat the worktree file) as well as git's answer, or document the limit; add a same-size case |  6fda157; `git::tests::rev_tracked_file_over_10_mb_is_binary` adds the same-size edit (C70) |
| F5 (C62, REV-62): comments are taken before the message reaches the transcript or queue | `send_comments` takes them at once; for an unloaded session they are out of state and persistence during the load and put back only on failure. A crash mid-load loses them. The C62 test covers only the loaded idle path | Take them when the message is appended or queued (or amend the spec), and test the unloaded path |  31f7c34; Send disabled while loading, comments leave only once the load sends them: `chat::view::tests::rev_send_loads_an_unloaded_session_first`, `rev_failed_load_keeps_the_comments` (C62, C65) |
| F6 (REV-36): a stale held result can overwrite a newer one | `pick()` closes an empty box but never calls `release()`, so a `held` Found from before survives; a later `close_box`/`submit`/delete applies it over newer data. Untested | Clear `held` in `pick()` (and when the session changes), with a test: hold A, pick a tab, close another box, assert B stays |  fa49bbc; `review::tests::rev_picking_a_tab_drops_the_held_refresh` (C36) |
| F7 (C7, REV-07): code differs from the spec | `open_review` with no free pane skips Editor panes when taking the "last unfocused" pane and can fall back to `len-1`; the spec says only the last pane that is not the focused one. No Editor-pane test | Amend REV-07 to say Editor panes are skipped, and add the Editor case to the test |  417c03b + 1b522c3; REV-76 appended, `workspace::tests::rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused` adds the editor case (C76) |
| F8 (C71, REV-71): "1 more files not shown" | `layout` formats `{} more files not shown` with no singular; 301 files reads ungrammatically. Matches the literal spec | Add the singular to the spec and code ("1 more file not shown") |  f3df090 + 1b522c3; REV-78 appended, `review::diff::tests::rev_layout_says_more_files_not_shown` (C78) |
| F9 (C66, REV-66): extra Discard body | The dialog adds "They are deleted and not sent.", not in the spec; the test asserts only title and buttons | Add the body to REV-66 or remove it |  417c03b + 1b522c3; REV-77 appended, `workspace::tests::rev_discard_asks_with_the_count` reads the body (C77) |
| F13 (C81, REV-81): the narrow test does not force a narrow pane | Mutation: removed `.min_w_0()` from the grid track, the tab and the name div in `fn tabs`; `rev_tabs_shrink_into_a_narrow_review` and C80 stayed green. 3 sessions in the test do not make the tabs overflow, so the shrink and the ellipsis are untested | Make the pane narrower than the three tabs (set the pane width or use long names) and assert `against.right <= pane.right`; assert the name div is truncated | fb2e1ae; the `min_w_0` calls were redundant (the name's `truncate` alone lets the tabs shrink) and are gone; `review::tests::rev_tabs_shrink_into_a_narrow_review` now asserts the `Against main` name ends inside its tab and is more than 8px narrower than once Review widens (removing `truncate` turns it red) (C81) |
| F10 (C35, REV-35): only half of coalescing is proved | `rev_refreshes_coalesce_into_one_run` fires 5 refreshes during a run (2 runs). 5 refreshes while idle (the `settling` path) are not asserted to give 1 run | Add the idle case |  417c03b; `review::tests::rev_refreshes_coalesce_into_one_run` adds 5 idle refreshes -> 1 run (C35) |
| F11 (C18): the "kept" half does not wait | In `rev_switching_session_keeps_the_tab_or_falls_back` both sessions read "Against main 1", so `see` returns before the new session's pass arrives | Give the sessions different counts so the wait is real |  417c03b; `review::tests::rev_switching_session_keeps_the_tab_or_falls_back` waits for "Against main 2" (C18) |
| F12 (REV-40): a drag released off an eligible row opens nothing | Mouse-up is handled only on eligible rows; releasing over a removed row, a header or outside the pane never calls `drop_at`, so no box opens and the drag is dropped on the next move. Untested | Handle mouse-up at the pane level and test the release off a row |  7cfba48; `review::tests::rev_drag_released_off_the_numbers_still_opens_the_box` (C40) |
