# Commit-pr verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at a495e78
**Verifier**: independent sub-agent (author != verifier)

## Checks

| Check | Test | Holds |
| --- | --- | --- |
| C1 | `browser captures/r03-source-control-light.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C2 | `browser captures/r03-source-control-dark.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C3 | `agents_view::tests::cpr_outside_git_shows_proposed_changes` | yes |
| C4 | `agents_view::tests::cpr_branch_line_has_the_ahead_behind_tooltip` | yes |
| C5 | `source_control::rules::tests::cpr_branch_line_reads_detached_at_hash` | yes |
| C6 | `git::tests::cpr_status_lists_staged_unstaged_and_untracked` | yes |
| C7 | `agents_view::tests::cpr_rows_show_icon_name_folder_counts_letter` | yes |
| C8 | `agents_view::tests::cpr_group_headings_show_name_and_count` | yes |
| C9 | `agents_view::tests::cpr_empty_groups_read_their_words` | yes |
| C10 | `agents_view::tests::cpr_changes_row_shows_discard_and_stage_on_hover_and_focus` | yes |
| C11 | `agents_view::tests::cpr_staged_row_shows_unstage_on_hover_and_focus` | yes |
| C12 | `agents_view::tests::cpr_stage_click_moves_the_row` | yes |
| C13 | `agents_view::tests::cpr_unstage_click_moves_the_row` | yes |
| C14 | `agents_view::tests::cpr_stage_all_stages_untracked_too` | yes |
| C15 | `agents_view::tests::cpr_unstage_all_keeps_the_changes` | yes |
| C16 | `agents_view::tests::cpr_discard_on_a_tracked_file_asks_discard_changes` | yes |
| C17 | `agents_view::tests::cpr_discard_on_an_untracked_file_asks_delete` | yes |
| C18 | `agents_view::tests::cpr_discard_all_asks_with_the_count` | yes |
| C19 | `agents_view::tests::cpr_confirmed_discard_reverts_and_deletes_keeping_staged` | yes |
| C20 | `agents_view::tests::cpr_cancelled_discard_changes_nothing` | yes |
| C21 | `agents_view::tests::cpr_clicking_a_row_opens_review_at_the_file` | yes |
| C22 | `source_control::tests::cpr_refresh_triggers_show_the_new_state_within_2s` | yes |
| C23 | `source_control::tests::cpr_refreshes_coalesce_into_one_run` | no - F2: `cpr_refreshes_coalesce_into_one_run` fires 10 refreshes inside the 300 ms settle window, so it proves the debounce, not that requests during a run coalesce into one more run (the `pending` path is never exercised) |
| C24 | `agents_view::tests::cpr_failed_command_shows_its_first_line_until_next_action` | yes |
| C25 | `agents_view::tests::cpr_more_than_300_files_reads_n_more` | yes |
| C26 | `agents_view::tests::cpr_conflicts_group_sits_above_staged_and_staging_resolves` | yes |
| C27 | `agents_view::tests::cpr_message_box_has_placeholder_and_sparkles` | yes |
| C28 | `agents_view::tests::cpr_draft_shows_the_hint_and_stays_out_of_the_transcript` | yes |
| C29 | `agents_view::tests::cpr_draft_replaces_the_text` | yes |
| C30 | `agents_view::tests::cpr_sparkles_disabled_without_staged_files` | yes |
| C31 | `agents_view::tests::cpr_failed_draft_keeps_the_text` | yes |
| C32 | `agents_view::tests::cpr_draft_past_60s_reads_timed_out` | yes |
| C33 | `agents_view::tests::cpr_message_box_grows_to_168px_then_scrolls` | yes |
| C34 | `agents_view::tests::cpr_primary_button_shows_spinner_and_label_while_running` | yes |
| C35 | `source_control::rules::tests::cpr_primary_conflicts_read_resolve_conflicts_first` | yes |
| C36 | `source_control::rules::tests::cpr_primary_staged_with_message_commits` | yes |
| C37 | `source_control::rules::tests::cpr_primary_staged_without_message_asks_for_one` | yes |
| C38 | `source_control::rules::tests::cpr_primary_unstaged_only_stages_all` | yes |
| C39 | `source_control::rules::tests::cpr_primary_behind_pulls` | yes |
| C40 | `source_control::rules::tests::cpr_primary_ahead_with_upstream_pushes` | yes |
| C41 | `source_control::rules::tests::cpr_primary_ahead_without_upstream_publishes` | yes |
| C42 | `source_control::rules::tests::cpr_primary_pushed_branch_creates_pr` | yes |
| C43 | `source_control::rules::tests::cpr_primary_watched_pr_reads_watching` | yes |
| C44 | `source_control::rules::tests::cpr_primary_otherwise_nothing_to_commit` | yes |
| C45 | `agents_view::tests::cpr_commit_click_and_cmd_enter_commit_with_hooks` | yes |
| C46 | `agents_view::tests::cpr_successful_commit_empties_box_and_grows_ahead` | yes |
| C47 | `agents_view::tests::cpr_failed_commit_keeps_the_message` | yes |
| C48 | `browser captures/r03-source-control-menu.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C49 | `source_control::rules::tests::cpr_menu_commit_items_need_staged_files_and_a_message` | yes |
| C50 | `source_control::rules::tests::cpr_menu_pull_needs_behind` | yes |
| C51 | `source_control::rules::tests::cpr_menu_push_needs_ahead` | yes |
| C52 | `agents_view::tests::cpr_commit_and_push_commits_then_publishes` | yes |
| C53 | `source_control::tests::cpr_commit_push_and_create_pr_chain` | yes |
| C54 | `agents_view::tests::cpr_failed_chain_step_stops_the_rest` | yes |
| C55 | `agents_view::tests::cpr_escape_or_outside_click_closes_the_menu` | yes |
| C56 | `agents_view::tests::cpr_push_button_pushes_upstream` | yes |
| C57 | `agents_view::tests::cpr_publish_button_sets_origin_upstream` | yes |
| C58 | `source_control::rules::tests::cpr_no_origin_disables_publish_and_push` | yes |
| C59 | `agents_view::tests::cpr_pull_button_fast_forwards` | yes |
| C60 | `agents_view::tests::cpr_fetch_item_updates_behind` | yes |
| C61 | `git::tests::cpr_behind_changes_only_after_fetch_pull_or_push` | yes |
| C62 | `agents_view::tests::cpr_undo_puts_the_message_back_and_keeps_files_staged` | yes |
| C63 | `source_control::tests::cpr_undo_is_disabled_for_pushed_root_or_merge_heads` | yes |
| C64 | `git::tests::cpr_a_hung_push_times_out_after_120s` | yes |
| C65 | `git::tests::cpr_a_missing_credential_fails_without_a_prompt` | yes |
| C66 | `source_control::tests::cpr_create_pr_pushes_first_then_creates_a_ready_pr` | yes |
| C67 | `source_control::tests::cpr_create_pr_drafts_title_and_body_out_of_the_transcript` | no - F5: asserts title, body and a clean transcript, but not that the agent was asked with the commits since the base; `commits_since -> pr_prompt` wiring is covered only by the pure prompt test |
| C68 | `source_control::tests::cpr_failed_pr_draft_falls_back_to_fill` | no - F6: only the 60 s timeout path falls back to fill; a failed or unparseable agent reply is not tested |
| C69 | `agents_view::tests::cpr_create_pr_reads_creating_pr_while_running` | yes |
| C70 | `source_control::tests::cpr_existing_pr_is_linked` | yes |
| C71 | `source_control::rules::tests::cpr_primary_gh_missing_disables_create_pr` | yes |
| C72 | `source_control::rules::tests::cpr_menu_default_branch_disables_create_pr_chain` | yes |
| C73 | `browser captures/r03-source-control-pr.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C74 | `agents_view::tests::cpr_pull_request_section_shows_number_title_and_branches` | yes |
| C75 | `agents_view::tests::cpr_checks_running_shows_spinner_and_time` | no - F4: the test asserts "40s" and the code prints "40s"/"6m 24s", while the binding capture `r03-source-control-pr.png` draws "0:40"; no Differences row covers it |
| C76 | `pr::tests::cpr_checks_line_lists_failed_then_others` | yes |
| C77 | `pr::tests::cpr_checks_line_all_passed_or_none` | yes |
| C78 | `pr::tests::cpr_checks_line_changes_requested_and_conflict` | yes |
| C79 | `pr::tests::cpr_checks_line_merged_or_closed` | yes |
| C80 | `agents_view::tests::cpr_open_in_browser_opens_the_url` | yes |
| C81 | `pr_watch::tests::cpr_pr_link_survives_relaunch` | yes |
| C82 | `browser captures/r03-pr-dark.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C83 | `pr_watch::tests::cpr_first_read_within_10s_then_every_2_minutes` | yes |
| C84 | `pr::tests::cpr_first_read_wakes_nothing` | yes |
| C85 | `browser captures/r03-pr-light.running.png` | n/a - picture row, judged by the screens sub-agent (screens.md) |
| C86 | `pr_watch::tests::cpr_failed_check_wakes_the_agent_once` | yes |
| C87 | `pr::tests::cpr_reviews_and_comments_by_others_wake_but_not_mine` | yes |
| C88 | `pr::tests::cpr_turning_conflicted_wakes_once` | yes |
| C89 | `pr::tests::cpr_several_findings_make_one_wake` | yes |
| C90 | `chat::render::tests::cpr_wake_message_draws_as_a_collapsed_event_row` | no - F7: asserts the row and the red "2 failed" meta, never the title text "Checks failed on #42, wai woke Claude" |
| C91 | `chat::render::tests::cpr_event_row_expands_to_list_items` | yes |
| C92 | `pr::tests::cpr_wake_message_holds_number_url_items_and_instruction` | yes |
| C93 | `pr_watch::tests::cpr_wake_waits_for_the_turn_to_end` | yes |
| C94 | `pr_watch::tests::cpr_wake_loads_an_unloaded_session` | yes |
| C95 | `pr::tests::cpr_merged_or_closed_stops_and_settles` | yes |
| C96 | `pr_watch::tests::cpr_archive_stops_the_watch` | yes |
| C97 | `pr::tests::cpr_ten_comment_only_wakes_stop_the_watch` | yes |
| C98 | `pr::tests::cpr_failed_check_conflict_or_new_head_resets_the_count` | yes |
| C99 | `pr::tests::cpr_eight_failed_reads_stop_with_the_error` | yes |
| C100 | `agents_view::tests::cpr_stop_watching_stops_at_once` | yes |
| C101 | `agents_view::tests::cpr_start_watching_restarts_with_a_baseline` | yes |
| C102 | `pr_watch::tests::cpr_missed_items_wake_at_the_first_read_after_relaunch` | yes |
| C103 | `pr_watch::tests::cpr_reads_run_one_at_a_time` | no - F1: mutation proof: with the `reading` guard disabled (`if false && ...` in `read_next`) the test still passes; reads chain through `read_done` and are sequential anyway |
| C104 | `sidebar::tests::cpr_row_shows_the_pr_tag_in_place_of_the_agent` | yes |
| C105 | `pr::tests::cpr_row_tag_red_on_failed_conflict_or_changes_requested` | yes |
| C106 | `pr::tests::cpr_row_tag_green_with_merge_icon_when_merged` | yes |
| C107 | `sidebar::tests::cpr_active_row_reads_the_pr_subtitle` | yes |
| C108 | `sidebar::tests::cpr_working_or_needs_you_keep_their_subtitle` | yes |
| C109 | `pr_watch::tests::cpr_merge_marks_done_with_merged_in` | yes |
| C110 | `pr_watch::tests::cpr_close_marks_done_with_closed` | yes |
| C111 | `pr_watch::tests::cpr_merge_during_a_turn_waits_for_it` | no - F3: the pending settle lives in `Watch.settling` (memory); quit between the merge read and the turn end and nothing marks the session Done after relaunch |
| C112 | `sidebar::tests::cpr_snooze_menu_has_until_checks_finish` | yes |
| C113 | `sidebar::tests::cpr_until_checks_needs_a_pr` | yes |
| C114 | `sidebar::tests::cpr_until_checks_needs_a_running_check` | yes |
| C115 | `sidebar::tests::cpr_until_checks_snoozes_with_its_subtitle` | yes |
| C116 | `pr_watch::tests::cpr_until_checks_ends_when_checks_finish` | yes |
| C117 | `pr_watch::tests::cpr_stopping_the_watch_ends_until_checks` | yes |
| C118 | `ext_host::tests::cpr_sessions_list_holds_pr` | yes |
| C119 | `ext_host::tests::cpr_session_pr_event_on_change` | no - F8: asserts the event is queued once per change (`sent`), not that it reaches an extension holding `sessions:read` only and not one without it |
| C120 | `cpr_api_is_1_26_and_documented` | yes |
| C121 | `topbar::tests::cpr_toolbar_shows_title_then_buttons_only` | yes |
| C122 | `grep -q "Source Control section" docs/design-system.md && grep -q "Split primary button" docs/design-system.md` | yes |

## Findings

| Finding | Evidence | Fix | Closed |
| --- | --- | --- | --- |
| F1 (C103) the one-read-at-a-time test is vacuous | Disabling the guard at `pr_watch.rs` `read_next` (`if false && self.pr_watch.reading`) leaves `cpr_reads_run_one_at_a_time` green; reverted. It advances one tick and reads already chain through `read_done -> read_next`. | Delay a read, advance a second tick while it is pending, assert a single `gh` call in flight. | 09473a9 |
| F2 (C23) coalescing test does not reach the `pending` path | All 10 `refresh()` calls land inside SETTLE (300 ms); no refresh arrives while `running`. Also untested: stage while a refresh runs. | Start a run, call refresh several times while `running`, assert `runs == before + 2`. | fc3debe |
| F3 (C111, PR-46) settle lost on relaunch | `Watch.settling` is an in-memory set. After a merge read during a turn the record is Merged and `watching=false`; if wai quits before the turn ends, no code at launch adds it back, so the session never becomes Done "Merged in #N". | At launch, for sessions with `pr.state != Open` and lifecycle not Done, insert them into `settling`; add a relaunch test. | 3b1cae0 |
| F4 (C75, PR-10) time format differs from the binding capture | `pr::duration` prints "40s" / "6m 24s"; `r03-source-control-pr.png` draws "0:40"; the spec has no Differences entry for it. | Format the running time as m:ss in the section (keep "3m 7s" for failed checks if the capture shows it), or add a confirmed Differences row; update the test. | 79a5a78 |
| F5 (C67) PR draft wiring unasserted | `cpr_create_pr_drafts_title_and_body_out_of_the_transcript` checks the result only. | Capture the hidden ask prompt in the fake agent and assert it holds the commit subjects since base. | 3be3a3d |
| F6 (C68) fallback tested for timeout only | `cpr_failed_pr_draft_falls_back_to_fill` advances 61 s; a failing agent or unparseable reply is not run. | Add a case with `agent = "nobody"` (as `cpr_failed_draft_keeps_the_text` does) expecting `--fill`. | 6184595 |
| F7 (C90) wake title text unasserted | `render_wake` builds "{title}, wai woke {agent}", and the test never reads it, so a wrong or missing title passes. | Add the title as a `test_support` label and assert "Checks failed on #42, wai woke fake". | b400efb |
| F8 (C119) permission gating unasserted | Test counts `HostEvent::SessionPr` in `ext_host.sent`; gating is `read = SessionsRead` in `wai-ext/src/host.rs` and is not exercised for this event. | Add a case with two extensions, one without `sessions:read`, and assert only the first gets `event/session_pr`. | bb6c96f |
| F9 (no check) menu ignores conflicts and running actions | `rules.rs` `menu` enables Commit, Commit & Push and Commit, Push & Create PR from `can_commit()` alone: the primary reads "Resolve conflicts first" but the menu still commits; `running`, `creating_pr` and `drafting` are ignored, so two git actions can overlap through the menu. No test. | Gate the items on `!conflicted && running.is_none() && !creating_pr`; add a rules test. | bcc9d2c |
| F10 (C64, SC-64) timeout contract inconsistent | The spec says 120 s for `gh`, but `pr.rs` `CREATE_TIMEOUT` is 60 s, so a PR create hint reads "Timed out after 60s". Only push is tested, with a 300 ms limit plus the constant. | Reconcile spec and code (one value), and test the hint for `gh pr create`. | 79a5a78 |
| F11 (minor) own-example probes | Throwaway probes (reverted): `duration` at 59m59s/1h/2h3m/60s/negative reads right; odd paths ("a b.txt", "café.txt", rename to "new name.txt") parse right in `git::status`. Grammar at N=1 reads "1 checks running" and "1 other checks passed", literal to the spec. | Optional: pluralise; update spec text. | 2e2140b |
| F12 (minor) side effects | `finish()` overwrites `error` when actions overlap; `proc::run` kills only the direct child at the deadline, so ssh or hook grandchildren can linger; T39 restarts the watch (baseline and seen lists reset) when "Until Checks Finish" is picked on an unwatched PR, and the spec is silent; PR-33 counter resets only on a wake carrying a failed check or conflict or a new head, a literal difference from the spec text. | Kill the process group; document T39 and PR-33 in the spec. | afea99d, 2e2140b |

Author-flagged items: the "40s" format (F4), the inline scheduler (F1) and the in-memory settle (F3) are confirmed; T29/T30 sharing a commit is a process matter, not a defect; T39 is F12.
