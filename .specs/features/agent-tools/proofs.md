# agent-tools proofs

**HEAD**: 088e4bc
**Tree**: clean
**Shell**: /bin/sh
**Result**: 64 pass, 2 fail

| Check | Proof | Result |
| --- | --- | --- |
| C1 | `run wai / settings_view::tests::r06_ai_page_has_the_tools_card ... ok` | pass |
| C2 | `run settings / tests::r06_agent_tools_is_off_without_the_key ... ok` | pass |
| C3 | `run wai / settings_view::tests::r06_switch_is_off_by_default ... ok` | pass |
| C4 | `run settings / edit::tests::r06_writes_agent_tools ... ok` | pass |
| C5 | `run wai / settings_view::tests::r06_switch_writes_agent_tools ... ok` | pass |
| C6 | `run wai / agent_tools::tests::r06_lists_the_eight_tools ... ok` | pass |
| C7 | `run wai / agent_tools::tests::r06_sessions_get_the_wai_server_when_on ... ok` | pass |
| C8 | `run wai / agent_tools::tests::r06_no_wai_server_when_off ... ok` | pass |
| C9 | `run wai / agent_tools::tests::r06_calls_are_refused_when_off ... ok` | pass |
| C10 | `run wai / agent_tools::tests::r06_switch_off_while_a_child_starts ... ok` | pass |
| C62 | `run settings / tests::r06_project_cannot_turn_tools_on ... ok` | pass |
| C11 | `run wai / agent_tools::tests::r06_list_sessions_has_every_listed_session ... ok` | pass |
| C12 | `run wai / agent_tools::tests::r06_hidden_session_is_neither_listed_nor_reached ... ok` | pass |
| C13 | `run wai / agent_tools::tests::r06_read_session_pages_the_transcript ... ok` | pass |
| C14 | `run wai / agent_tools::tests::r06_read_session_loads_an_unloaded_session ... ok` | pass |
| C15 | `run wai / agent_tools::tests::r06_unknown_session_is_refused ... ok` | pass |
| C16 | `run wai / agent_tools::tests::r06_open_session_starts_with_the_callers_agent_and_folder ... ok` | pass |
| C17 | `run wai / agent_tools::tests::r06_two_open_sessions_at_once ... ok` | pass |
| C18 | `run wai / agent_tools::tests::r06_open_session_takes_the_title ... ok` | pass |
| C19 | `run wai / agent_tools::tests::r06_open_session_in_a_new_worktree ... ok` | pass |
| C20 | `run wai / agent_tools::tests::r06_worktree_outside_git_is_refused ... ok` | pass |
| C21 | `run wai / agent_tools::tests::r06_open_session_keeps_the_screen ... ok` | pass |
| C22 | `run wai / agent_tools::tests::r06_open_session_takes_no_agent_mode_or_model ... ok` | pass |
| C23 | `run wai / agent_tools::tests::r06_child_runs_in_the_openers_mode ... ok` | pass |
| C24 | `run wai / agent_tools::tests::r06_refused_mode_ends_the_child ... ok` | pass |
| C25 | `run settings / tests::r06_open_session_keeps_its_opener ... ok` | pass |
| C26 | `run wai / workspace::tests::r06_opener_survives_a_restart ... ok` | pass |
| C27 | `run wai / agent_tools::tests::r06_fifth_level_is_refused ... ok` | pass |
| C28 | `run wai / agent_tools::tests::r06_closed_opener_frees_a_level ... ok` | pass |
| C29 | `run wai / agent_tools::tests::r06_child_requests_reach_the_user ... ok` | pass |
| C30 | `run wai / agent_tools::tests::r06_prompt_idle_session_sends ... ok` | pass |
| C31 | `run wai / agent_tools::tests::r06_prompt_busy_session_queues ... ok` | pass |
| C63 | `run wai / agent_tools::tests::r06_prompt_waiting_session_queues ... ok` | pass |
| C32 | `run wai / agent_tools::tests::r06_queued_prompt_stays_when_the_agent_exits ... ok` | pass |
| C33 | `run wai / agent_tools::tests::r06_prompt_unloaded_session_loads_then_sends ... ok` | pass |
| C34 | `run wai / agent_tools::tests::r06_session_cannot_target_itself ... ok` | pass |
| C35 | `run wai / agent_tools::tests::r06_cancel_stops_the_turn ... ok` | pass |
| C36 | `run wai / agent_tools::tests::r06_close_archives_like_the_row ... ok` | pass |
| C37 | `run wai / agent_tools::tests::r06_close_refuses_the_session_on_screen ... ok` | pass |
| C38 | `run wai / agent_tools::tests::r06_close_refuses_a_working_session ... ok` | pass |
| C39 | `run wai / agent_tools::tests::r06_settle_self_at_turn_end ... ok` | pass |
| C40 | `run wai / agent_tools::tests::r06_settle_other_now_or_at_turn_end ... ok` | pass |
| C64 | `run wai / agent_tools::tests::r06_settle_waiting_session_at_turn_end ... ok` | pass |
| C41 | `run wai / agent_tools::tests::r06_settle_done_session_changes_nothing ... ok` | pass |
| C42 | `run wai / agent_tools::tests::r06_link_pr_links_and_tags_the_row ... ok` | pass |
| C43 | `run wai / pr::tests::r06_pr_ref_reads_a_number_or_url ... ok` | pass |
| C44 | `run wai / agent_tools::tests::r06_link_pr_refuses_another_repo ... ok` | pass |
| C45 | `run wai / pr::tests::r06_repo_name_reads_name_with_owner ... ok` | pass |
| C46 | `browser captures/r06-children-light.running.png` | **diverges** (screens.md) |
| C47 | `run wai / sidebar::tests::nesting::r06_children_nest_under_their_opener ... ok` | pass |
| C48 | `run wai / sidebar::tests::r06_nested_rows_step_in_with_lines ... ok` | pass |
| C49 | `run wai / sidebar::tests::r06_snoozed_opener_keeps_its_working_child ... ok` | pass |
| C50 | `browser captures/r06-children-dark.running.png` | **diverges** (screens.md) |
| C51 | `run wai / sidebar::tests::nesting::r06_siblings_in_open_order ... ok` | pass |
| C52 | `run wai / sidebar::tests::r06_child_row_keeps_its_parts ... ok` | pass |
| C53 | `run wai / sidebar::tests::r06_child_row_hover_names_its_opener ... ok` | pass |
| C54 | `run wai / sidebar::tests::nesting::r06_needing_child_also_shows_in_needs_you ... ok` | pass |
| C55 | `run wai / sidebar::tests::nesting::r06_needing_family_shows_once ... ok` | pass |
| C56 | `run wai / sidebar::tests::r06_needs_you_shows_the_child_again ... ok` | pass |
| C57 | `run wai / sidebar::tests::nesting::r06_counts_include_nested_rows ... ok` | pass |
| C58 | `run wai / sidebar::tests::r06_section_count_counts_nested_rows ... ok` | pass |
| C59 | `run wai / sidebar::tests::nesting::r06_orphan_moves_up_keeping_its_children ... ok` | pass |
| C60 | `run wai / sidebar::tests::nesting::r06_child_of_unlisted_opener_is_a_root ... ok` | pass |
| C61 | `grep -q "### Nested session row" docs/design-system.md && grep -q "(level - 1) \* 22 + 16" docs/design-system.` | pass |
| Build | `cargo fmt --all --check` | pass |
| Build | `CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings` | pass |

## Output

`Run wai` - exit 0

```
test sidebar::tests::r06_snoozed_opener_keeps_its_working_child ... ok
test sidebar::tests::r06_section_count_counts_nested_rows ... ok
test workspace::tests::r06_opener_survives_a_restart ... ok

test result: ok. 67 passed; 0 failed; 0 ignored; 0 measured; 1569 filtered out; finished in 9.29s

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s
   Compiling wai v0.6.2 (/Users/guilherme.brito/Project/Guilherme/wai/.claude/worktrees/agent-tools/crates/wai)
warning: linker stderr: ld: __eh_frame section too large (max 16MB) to encode dwarf unwind offsets in compact unwind table, performance of exception handling might be affected
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `wai` (bin "wai" test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.50s
     Running unittests src/main.rs (target/debug/deps/wai-df4d78ed9da2bb58)
```

`Run settings` - exit 0

```
test tests::r06_open_session_keeps_its_opener ... ok
test tests::r06_agent_tools_is_off_without_the_key ... ok
test edit::tests::r06_writes_agent_tools ... ok
test tests::r06_project_cannot_turn_tools_on ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 118 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/deps/wai_settings-a8208f3ec9f33911)
   Doc-tests wai_settings
```

`grep -q "### Nested session row" docs/design-system.md && grep -q "(level - 1) \* 22 + 16" docs/design-system.` - exit 0

```
(no output)
```
