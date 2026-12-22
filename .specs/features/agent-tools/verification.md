# agent-tools verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at 57be091
**Verifier**: independent sub-agent (author != verifier)

## Checks

| Check | Test | Holds |
| --- | --- | --- |
| C1 | `settings_view::tests::r06_ai_page_has_the_tools_card` | yes |
| C2 | `tests::r06_agent_tools_is_off_without_the_key` | yes |
| C3 | `settings_view::tests::r06_switch_is_off_by_default` | yes |
| C4 | `edit::tests::r06_writes_agent_tools` | yes |
| C5 | `settings_view::tests::r06_switch_writes_agent_tools` | yes |
| C6 | `agent_tools::tests::r06_lists_the_eight_tools` | yes |
| C7 | `agent_tools::tests::r06_sessions_get_the_wai_server_when_on` | yes |
| C8 | `agent_tools::tests::r06_no_wai_server_when_off` | yes |
| C9 | `agent_tools::tests::r06_calls_are_refused_when_off` | yes |
| C10 | `agent_tools::tests::r06_switch_off_while_a_child_starts` | yes |
| C11 | `agent_tools::tests::r06_list_sessions_has_every_listed_session` | no - AT-07 names state `idle|working|needs_you|error` and lifecycle `active|snoozed|done`; it asserts only `idle`/`active` (needs_you appears only in C29), so a wrong state or lifecycle mapping passes |
| C12 | `agent_tools::tests::r06_hidden_session_is_neither_listed_nor_reached` | yes |
| C13 | `agent_tools::tests::r06_read_session_pages_the_transcript` | yes |
| C14 | `agent_tools::tests::r06_read_session_loads_an_unloaded_session` | yes |
| C15 | `agent_tools::tests::r06_unknown_session_is_refused` | yes |
| C16 | `agent_tools::tests::r06_open_session_starts_with_the_callers_agent_and_folder` | yes |
| C17 | `agent_tools::tests::r06_two_open_sessions_at_once` | yes |
| C18 | `agent_tools::tests::r06_open_session_takes_the_title` | yes |
| C19 | `agent_tools::tests::r06_open_session_in_a_new_worktree` | yes |
| C20 | `agent_tools::tests::r06_worktree_outside_git_is_refused` | yes |
| C21 | `agent_tools::tests::r06_open_session_keeps_the_screen` | yes |
| C22 | `agent_tools::tests::r06_open_session_takes_no_agent_mode_or_model` | yes |
| C23 | `agent_tools::tests::r06_child_runs_in_the_openers_mode` | yes |
| C24 | `agent_tools::tests::r06_refused_mode_ends_the_child` | yes |
| C25 | `tests::r06_open_session_keeps_its_opener` | yes |
| C26 | `workspace::tests::r06_opener_survives_a_restart` | yes |
| C27 | `agent_tools::tests::r06_fifth_level_is_refused` | yes |
| C28 | `agent_tools::tests::r06_closed_opener_frees_a_level` | yes |
| C29 | `agent_tools::tests::r06_child_requests_reach_the_user` | yes |
| C30 | `agent_tools::tests::r06_prompt_idle_session_sends` | yes |
| C31 | `agent_tools::tests::r06_prompt_busy_session_queues` | no - AT-21 names a working session and one that waits on the user; only the working case is asserted (own example: a needs_you session answers "Queued", so the code holds) |
| C63 | `agent_tools::tests::r06_prompt_waiting_session_queues` | yes - added in the fix pass (7a54b0f) for the C31/C40 finding, judged by the orchestrator: a session waiting on a permission answers "Queued" and its prompt file still holds only "first" |
| C32 | `agent_tools::tests::r06_queued_prompt_stays_when_the_agent_exits` | yes |
| C33 | `agent_tools::tests::r06_prompt_unloaded_session_loads_then_sends` | yes |
| C34 | `agent_tools::tests::r06_session_cannot_target_itself` | yes |
| C35 | `agent_tools::tests::r06_cancel_stops_the_turn` | yes - the turn goes back to Idle after "Cancelled"; weak on a non-working target but the criterion names a working one |
| C36 | `agent_tools::tests::r06_close_archives_like_the_row` | yes |
| C37 | `agent_tools::tests::r06_close_refuses_the_session_on_screen` | yes |
| C38 | `agent_tools::tests::r06_close_refuses_a_working_session` | yes |
| C39 | `agent_tools::tests::r06_settle_self_at_turn_end` | yes |
| C40 | `agent_tools::tests::r06_settle_other_now_or_at_turn_end` | no - AT-29 names idle, working and waiting on the user; the waiting case is not asserted (own example: it answers "Done when its turn ends", holds) |
| C64 | `agent_tools::tests::r06_settle_waiting_session_at_turn_end` | yes - added in the fix pass (7a54b0f) for the C31/C40 finding, judged by the orchestrator: a session waiting on a permission answers "Done when its turn ends" and stays Active |
| C41 | `agent_tools::tests::r06_settle_done_session_changes_nothing` | yes |
| C42 | `agent_tools::tests::r06_link_pr_links_and_tags_the_row` | yes |
| C43 | `pr::tests::r06_pr_ref_reads_a_number_or_url` | no - covers `41`, `#41` and the plain pull URL, not the shapes a user pastes (`/pull/41/files`, other hosts); see finding 1 |
| C44 | `agent_tools::tests::r06_link_pr_refuses_another_repo` | no - the refusal sentence is asserted only for a well-formed other-repo pull URL; an issue URL, another host or `/pull/41/files` get a different message (finding 1) |
| C45 | `pr::tests::r06_repo_name_reads_name_with_owner` | yes |
| C46 | `browser captures/r06-children-light.running.png` (picture, judged by the screens sub-agent) | n/a to a test - binding capture; spec text agrees with what the capture draws (Needs You 3, Working 6, three children and a grandchild, Familiar child again in Needs You) |
| C47 | `sidebar::tests::nesting::r06_children_nest_under_their_opener` | yes |
| C48 | `sidebar::tests::r06_nested_rows_step_in_with_lines` | yes |
| C49 | `sidebar::tests::r06_snoozed_opener_keeps_its_working_child` | yes |
| C50 | `browser captures/r06-children-dark.running.png` (picture, judged by the screens sub-agent) | n/a to a test - binding capture; same as C46 in the dark theme |
| C51 | `sidebar::tests::nesting::r06_siblings_in_open_order` | yes |
| C52 | `sidebar::tests::r06_child_row_keeps_its_parts` | yes |
| C53 | `sidebar::tests::r06_child_row_hover_names_its_opener` | yes |
| C54 | `sidebar::tests::nesting::r06_needing_child_also_shows_in_needs_you` | yes |
| C55 | `sidebar::tests::nesting::r06_needing_family_shows_once` | yes |
| C56 | `sidebar::tests::r06_needs_you_shows_the_child_again` | yes |
| C57 | `sidebar::tests::nesting::r06_counts_include_nested_rows` | yes |
| C58 | `sidebar::tests::r06_section_count_counts_nested_rows` | yes |
| C59 | `sidebar::tests::nesting::r06_orphan_moves_up_keeping_its_children` | yes |
| C60 | `sidebar::tests::nesting::r06_child_of_unlisted_opener_is_a_root` | yes |
| C61 | `grep` of `docs/design-system.md` (C61 proof) | yes - greps the heading, the rail formula and the colour role; the entry reads as complete |
| C62 | `tests::r06_project_cannot_turn_tools_on` | yes |

## Findings

| Finding | Evidence | Fix | Closed |
| --- | --- | --- | --- |
| `link_pr` answers the wrong sentence for a URL that is not a pull request of the repository | AT-32: "a URL that is not a pull request of the session's GitHub repository" must give "That is not a pull request of <owner>/<repo>."; `pr.rs` `parse_ref` returns `None` for an issues URL, another host or a real pull URL with a tail (`.../pull/41/files`), and `link_for_agent` answers "The pull request is not a number or a pull request URL." Own example run at HEAD: all three gave that sentence (C43/C44 only try a well-formed other-repo URL) | when the text is a URL, refuse with "That is not a pull request of <repo>." (read `repo_name` first), or accept `/pull/<n>/...` tails; add the three URLs to C44/C43 | 7a54b0f - a URL that is no pull request of any repository now gets the AT-32 sentence, a `/pull/<n>/...` tail reads as that pull request; C44 tries the three URLs, C43 the tails |
| C11 does not hold the state and lifecycle values | `list_sessions_has_every_listed_session` asserts `idle`/`active` only; AT-07 fixes four states and three lifecycles | assert `working`, `needs_you`, `error`, `snoozed` and `done` entries | 7a54b0f - C11 now asserts working, needs_you, error, snoozed and done |
| C31 and C40 skip the waits-on-the-user case | AT-21 and AT-29 name it; tests use a working target only (own example `--ask-permission` child: prompt "Queued", settle "Done when its turn ends", both correct) | add the needs_you target to both tests | 7a54b0f - C63 (prompt to a waiting session: "Queued", text held) and C64 (settle a waiting session: "Done when its turn ends", still Active) |
