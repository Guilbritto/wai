# wai Tools for Agents (R-06) Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/agent-tools/design.md`
**Status**: Approved
**Approved**: 2026-12-22 - user: "Aprovo, faça todas as tarefas em sequencia até terminar sem pausar até tudo estiver feito"
**Build**: `cargo fmt --all --check; CEF_PATH=$HOME/.local/share/cef cargo clippy --workspace --all-targets -- -D warnings`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- --test-threads=4 r06_`
**Run settings**: `cargo test -p wai-settings -- r06_`

Every new test is named `r06_<what it shows>`, so the `Run` lines select the feature's tests and nothing else (no existing test name contains `r06_`). `CEF_PATH` keeps cargo from downloading Chromium again into `target/` (`CLAUDE.md`); this worktree builds in its own `target/`, removed with `cargo clean` at the end (then `cargo build --workspace --bins` before the ext_host tests).

Tool calls in tests go the app's way (L-019): the workspace's real `serve_agent_tools`, then `agent_tools::call` from a background thread with the session's `browser_token`, the test waiting on the answer (`agent_tools::tests::tool(workspace, token, name, args, cx)`). Fakes: agents are `wai-fake-agent` (`--echo-mcp` for the MCP list, `--prompt-file` for what a session got, `--chunk-delay-ms` to keep a turn working, `--ask-permission` for a request, `--models --config-mode` for modes); `gh` is `pr::tests::fake_gh`; Git runs for real in temporary repositories (`git::tests::repo_with`). Tests that spawn the fake agent, `gh` or `sh` are `#[cfg(unix)]` with their helpers, and `cx.executor().allow_parking()`.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `CLAUDE.md` (UI follows `docs/design-system.md`, palette roles only, text sizes through `fonts::ui`), `mise.toml` (`check`: fmt + clippy `-D warnings`; `test`: build `wai-fake-agent`, then `cargo test --workspace -- --test-threads=4`), `.github/workflows/ci.yml`, `docs/NOTES-gpui.md` §17 (window tests with `gpui_kit::test::TestWindowExt`), R-02's `tasks.md`; no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Settings and state (`wai-settings` `lib.rs`, `edit.rs`) | unit | Default, round trip, absent key not written, comments kept | `mod tests` in `crates/wai-settings/src/lib.rs`, `edit.rs` | `Run settings` |
| MCP protocol (`agent_tools.rs`, pure) | unit | Every method the relay answers; the eight schemas; no agent, mode or model argument | `mod tests` in `crates/wai/src/agent_tools.rs` | `Run wai` |
| Loopback server and relay (`agent_tools.rs`, I/O) | integration (real sockets, in-process stdio) | Round trip, wai not running, oversized line, EOF | `mod tests` in `crates/wai/src/agent_tools.rs` | `Run wai` |
| Tool dispatch (`agent_tools.rs` `impl Workspace`) | integration (workspace window, fake agent, real calls) | Every criterion of the five tool stories, every refusal sentence, every listed edge case | `mod tests` in `crates/wai/src/agent_tools.rs` | `Run wai` |
| `gh` (`pr.rs`) | integration (fake `gh`) | Arguments and parse; failure | `mod tests` in `crates/wai/src/pr.rs` | `Run wai` |
| Workspace save and restore (`workspace.rs`) | integration (workspace window, relaunch) | The opener across a restart | `mod tests` in `crates/wai/src/workspace.rs` | `Run wai` |
| Sidebar nesting (`sidebar.rs` `nest`, pure) | unit | All branches, 1:1 to AT-33 to AT-41 | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Sidebar rows (`sidebar.rs` render) | integration (workspace window) | Indent, lines, parts, tooltip, Needs You row, counts | `mod tests` in `crates/wai/src/sidebar.rs` | `Run wai` |
| Settings page (`settings_view.rs`) | integration (settings window) | Card order and words, default, write | `mod tests` in `crates/wai/src/settings_view.rs` | `Run wai` |
| Test agent (`wai-fake-agent.rs`) | none | build gate only; used by the tests that need it | - | build gate only |
| Screenshot trigger (`app.rs`, `screenshot` feature) | none | build gate only; its output is the `.running.png` pictures | - | build gate only |
| Docs (`docs/design-system.md`) | none | build gate only; a `grep` proof | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Settings and pure protocol tasks | `cargo test -p wai-settings -- r06_` / `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- r06_` |
| Full | Tasks with sockets, window, agent or `gh` tests | `Run wai` line above (and `Run settings` when `wai-settings` changed) |
| Build | End of each phase, the fake agent, docs and screenshot tasks | `**Build**` line above, plus the quick or full gate of every layer the phase touched |

---

## Execution Plan

Phases are ordered and run sequentially - each phase completes before the next begins, and tasks within a phase execute in order.

### Phase 1: Settings and the server

```
T1 → T2 → T3 → T4 → T5
```

### Phase 2: Sessions reach wai

```
T6 → T7 → T8 → T9 → T10
```

### Phase 3: Settle and pull requests

```
T11 → T12 → T13
```

### Phase 4: Opening sessions

```
T14 → T15 → T16 → T17 → T18
```

### Phase 5: Screens

```
T19 → T20 → T21
```

### Phase 6: Docs and pictures

```
T22 → T23
```

---

## Task Breakdown

### T1: The switch and the opener in settings and state

**What**: `Settings.agent_tools: bool` (`#[serde(default)]`, top-level `agent_tools` key) and `OpenSession.opened_by: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
**Where**: `crates/wai-settings/src/lib.rs`
**Depends on**: None
**Reuses**: the `pr` field pattern of `OpenSession` (`lib.rs:714`)
**Requirement**: AT-02, AT-17

**Done when**:

- [x] `tests::r06_agent_tools_is_off_without_the_key` (a settings file without the key reads `false`; `agent_tools = true` reads `true`) and `tests::r06_open_session_keeps_its_opener` (a JSON round trip keeps `opened_by`; `None` is not written; an older entry loads) pass
- [x] Gate check passes: `cargo test -p wai-settings -- r06_` and `CEF_PATH=$HOME/.local/share/cef cargo build -p wai`
- [x] Test count: 2 `r06_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: add the agent tools switch and a session's opener`

---

### T2: Write the switch to the settings file

**What**: `Change::AgentTools(bool)` writes the top-level `agent_tools = true` or `false`.
**Where**: `crates/wai-settings/src/edit.rs`
**Depends on**: T1
**Reuses**: `Change::OpenLinks` (`edit.rs:218`), `set`
**Requirement**: AT-03

**Done when**:

- [x] `edit::tests::r06_writes_agent_tools` (a commented file keeps its comments and keys; on writes `agent_tools = true`, off writes `agent_tools = false`) passes
- [x] Gate check passes: `cargo test -p wai-settings -- r06_`
- [x] Test count: 3 `r06_` tests pass in `wai-settings` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: write the agent tools switch`

---

### T3: The MCP answers and the eight tool schemas

**What**: New `crates/wai/src/agent_tools.rs` (declared in `main.rs`) with `TOOLS` (name, description, input schema of `list_sessions`, `read_session`, `open_session`, `prompt_session`, `cancel_session`, `close_session`, `settle_session`, `link_pr`, as the design lists them; `open_session`'s description says the call waits for any setup approval) and the pure `answer(line) -> Step`: `initialize` echoes `protocolVersion` with server name `wai`, `notifications/*` gets no reply, `ping`, `tools/list`, `tools/call` → `Step::Call { id, name, args }`, others → JSON-RPC error -32601.
**Where**: `crates/wai/src/agent_tools.rs` (new)
**Depends on**: T2
**Reuses**: `extensions/wai-familiar/mcp.go:87-117` answers
**Requirement**: AT-04, AT-16

**Done when**:

- [x] `agent_tools::tests::r06_initialize_echoes_the_version`, `r06_lists_the_eight_tools` (exactly the eight names, in that order), `r06_open_session_takes_no_agent_mode_or_model` (its schema's properties are `prompt`, `title` and `worktree`), `r06_tools_call_becomes_a_call` and `r06_unknown_method_is_an_error` pass
- [x] Gate check passes: `CEF_PATH=$HOME/.local/share/cef cargo test -p wai --bin wai -- r06_`
- [x] Test count: 5 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: answer MCP requests for wai's agent tools`

---

### T4: The loopback server and the call

**What**: `serve() -> io::Result<(String, Receiver<Call>)>` (`127.0.0.1:0`, a thread per connection, one `<token> {"tool","args"}` line of at most 8 KiB read within 2 s, a `Call` into the channel, the answer line `{"ok":…}` or `{"error":"…"}` written once the reply comes) and `call(addr_token, tool, args) -> Result<Value, String>` (a refused connection → "wai is not running.").
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T3
**Reuses**: `links::serve`, `receive`, `send` (`links.rs`)
**Requirement**: AT-04

**Done when**:

- [x] `agent_tools::tests::r06_call_round_trips_over_loopback` (the receiver gets the token, tool and args; `Ok` and `Err` answers come back as sent), `r06_call_without_wai_says_so` and `r06_server_drops_an_oversized_line` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 8 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: carry agent tool calls to wai over loopback`

---

### T5: The relay subcommand

**What**: `relay_with(stdin: impl BufRead, stdout: impl Write + Send, var: Option<String>)`: each line through `answer`; each `Step::Call` on its own thread through `call`, written as `{"content":[{"type":"text","text":…}],"isError":…}`, stdout behind a mutex; ends at EOF once the calls in flight answer. `relay()` calls it with the process's stdio and `WAI_AGENT_TOOLS`; `main.rs` dispatches `--agent-tools` to it next to `links::is_web`, before the update check and the instance lock.
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T4
**Reuses**: `main.rs:62-70` dispatch
**Requirement**: AT-04

**Done when**:

- [x] `agent_tools::tests::r06_relay_answers_a_tool_call` (initialize, tools/list and a tools/call answered through a real `serve`, `isError` true for an `Err`) and `r06_relay_ends_on_eof` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 10 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: run wai as a session's MCP server`

---

### T6: Every session gets the server while the switch is on

**What**: `AgentTools { addr }` global; `Workspace::serve_agent_tools` at init next to `serve_links`, looping the channel into `agent_tool` (a stub answering "Unknown tool" until T7); `with_tools(mcp, token, cx)` pushes `wai` = `<current_exe> --agent-tools` with `WAI_AGENT_TOOLS=<addr>/<token>` in env when the switch is on, called after every `with_browser`: `start.rs:203`, `workspace.rs:2322`, `workspace.rs:2944`, `chat/view.rs:874`, `chat/view.rs:1463`.
**Where**: `crates/wai/src/agent_tools.rs`, call sites in `start.rs`, `workspace.rs`, `chat/view.rs`
**Depends on**: None - starts once Phase 1 is done
**Reuses**: `browser::with_browser`, `serve_links` (`workspace.rs:3540`)
**Requirement**: AT-04, AT-05

**Done when**:

- [x] `agent_tools::tests::r06_sessions_get_the_wai_server_when_on` (with `--echo-mcp`: a session started from a draft, one an extension starts, one restored and loaded, and a fork each answer a list holding `wai=`; the env holds the address and the token, the args do not) and `r06_no_wai_server_when_off` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 12 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: give sessions wai's MCP server when the switch is on`

---

### T7: Dispatch rules and `list_sessions`

**What**: `Workspace::agent_tool(call, window, cx)` in `impl Workspace` of `agent_tools.rs`: switch off → "Tools for agents are off in wai's settings."; the caller by `browser_token`, else "This session is not open in wai."; a named session among `visible_sessions()` by id, else "No session <id> is open in wai."; `list_sessions` with `session, agent, title, state, lifecycle, folder, branch, pr, opened_by`.
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T6
**Reuses**: `listed_sessions` (`workspace.rs:2468`), `state_name`, `lifecycle::name`, `pr::ext_json`, `visible_sessions`
**Requirement**: AT-06, AT-07, AT-08, AT-10

**Done when**:

- [x] `agent_tools::tests::r06_calls_are_refused_when_off` (a session started while on; the switch turned off; its call gets the sentence), `r06_unknown_token_is_refused`, `r06_list_sessions_has_every_listed_session` (three sessions, one on a worktree branch with a PR and an opener: every field), `r06_hidden_session_is_neither_listed_nor_reached` and `r06_unknown_session_is_refused` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 17 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: list sessions for agents and refuse calls when off`

---

### T8: `read_session`

**What**: `read_session {session, from?, limit?}` answers as `sessions/read`; an unloaded session loads first and the answer follows the load.
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T7
**Reuses**: `read_session`, `ext_sessions::transcript`, `ext_sessions::page`, `load_restored`
**Requirement**: AT-09

**Done when**:

- [x] `agent_tools::tests::r06_read_session_pages_the_transcript` (from 0 and from 2 with limit 1; the total) and `r06_read_session_loads_an_unloaded_session` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 19 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents read another session's transcript`

---

### T9: `prompt_session`

**What**: Self → "A session cannot do this to itself." (shared by cancel and close); unloaded → `prompt_text` (loads, then sends), "Sent"; idle → `deliver`, "Sent"; working or needs you → `deliver` queues, "Queued".
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T8
**Reuses**: `prompt_text`, `deliver`, `release_queue` (`chat/input.rs`)
**Requirement**: AT-20, AT-21, AT-22, AT-23

**Done when**:

- [x] `agent_tools::tests::r06_prompt_idle_session_sends` (`--prompt-file` holds the text), `r06_prompt_busy_session_queues` ("Queued", then the text sent when the turn ends), `r06_prompt_unloaded_session_loads_then_sends`, `r06_session_cannot_target_itself` (prompt, cancel and close) and `r06_queued_prompt_stays_when_the_agent_exits` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 24 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents prompt another session`

---

### T10: `cancel_session` and `close_session`

**What**: `cancel_session` → `stop()`; `close_session`: working → "That session is working. Cancel its turn first."; in a pane → "The user is looking at that session, so it stays open."; else `archive_session`.
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T9
**Reuses**: `ChatSession::stop`, `archive_session` (`workspace.rs:4430`)
**Requirement**: AT-24, AT-25, AT-26, AT-27

**Done when**:

- [x] `agent_tools::tests::r06_cancel_stops_the_turn`, `r06_close_archives_like_the_row` (gone from the sidebar, in History, its saved entry gone), `r06_close_refuses_the_session_on_screen` and `r06_close_refuses_a_working_session` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 28 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents cancel and close other sessions`

---

### T11: `settle_session`

**What**: Target = named or caller; Done → "That session is already done."; the caller or a busy target → `ChatSession.settle_at_end = true` (not saved), "Done when its turn ends"; an idle other session → `mark_done`. The `TurnEnded` handler (`workspace.rs:1741`) calls `mark_done` after `settle` when the flag is set and `can_be_done`, and clears it.
**Where**: `crates/wai/src/agent_tools.rs`, `settle_at_end` in `chat/view.rs`, the check in `workspace.rs`
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `can_be_done`, `mark_done` (`workspace.rs:3187`, `3196`)
**Requirement**: AT-28, AT-29, AT-30

**Done when**:

- [x] `agent_tools::tests::r06_settle_self_at_turn_end` (still Active during the turn, Done after), `r06_settle_other_now_or_at_turn_end` (an idle one at once; a working one after its turn) and `r06_settle_done_session_changes_nothing` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 31 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents mark a session done`

---

### T12: A repository's name and a pull request reference

**What**: `pr::repo_name(gh, root) -> Result<String, String>` (`gh repo view --json nameWithOwner -q .nameWithOwner`) and the pure `pr::parse_ref(&str) -> Option<(Option<String>, u64)>` (`41`, `#41`, `https://github.com/<owner>/<repo>/pull/41`).
**Where**: `crates/wai/src/pr.rs`
**Depends on**: T11
**Reuses**: `pr::read`'s `gh` call, `pr::tests::fake_gh`
**Requirement**: AT-31, AT-32

**Done when**:

- [x] `pr::tests::r06_repo_name_reads_name_with_owner` (arguments and answer; a failing `gh` is an error) and `r06_pr_ref_reads_a_number_or_url` (the three forms; an issue URL and text are `None`) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 33 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: read a repository's name and a pull request reference`

---

### T13: `link_pr`

**What**: Target = named or caller; `parse_ref`; a URL whose `<owner>/<repo>` differs from `repo_name` → "That is not a pull request of <owner>/<repo>."; `pr::read`, R-03's `PullRequest { watching: true, .. }`, `pr_watch::link_pr`; the `gh` reads off the UI thread, the reply after.
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T12
**Reuses**: `pr::read`, `pr_watch::link_pr` (`pr_watch.rs:194`), `source_control.rs:590-620`
**Requirement**: AT-31, AT-32

**Done when**:

- [x] `agent_tools::tests::r06_link_pr_links_and_tags_the_row` (by number to a named session and by URL to the caller; the session's `pr` is #41 and its row shows the tag) and `r06_link_pr_refuses_another_repo` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 35 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents link a pull request to a session`

---

### T14: Keep a session's opener across a restart

**What**: `ChatSession.opened_by: Option<String>`, written to `OpenSession.opened_by` when the state is saved and read back when sessions are restored.
**Where**: `crates/wai/src/workspace.rs` (save and restore), the field in `chat/view.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: how `pr` is saved and restored, `tests::launch`, `tests::saved`
**Requirement**: AT-17

**Done when**:

- [x] `workspace::tests::r06_opener_survives_a_restart` (a saved state with `opened_by`; a new workspace restores it on the session) passes
- [x] Gate check passes: `Run wai`
- [x] Test count: 36 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: keep which session opened another across restarts`

---

### T15: `open_session` through a hidden draft

**What**: `open_session` builds a `DraftView` with the caller's agent and `cwd` and `by: Some(Opener { session, mode, title, reply })`, kept in `self.drafts` with no pane, and calls `send_draft` once `reading` is false. With `by`, `send_draft` records `opened_by`, renames with `title`, answers `{"session": id}` after `land`, and touches no pane or focus; `revert_draft` answers the error and removes the draft.
**Where**: `crates/wai/src/start.rs`, the `by` field in `chat/draft.rs`, the tool in `agent_tools.rs`
**Depends on**: T14
**Reuses**: `send_draft`, `revert_draft` (`start.rs`), `DraftView::new`, `ChatSession::rename`
**Requirement**: AT-11, AT-12, AT-15, AT-17

**Done when**:

- [x] `agent_tools::tests::r06_open_session_starts_with_the_callers_agent_and_folder` (the id answered is a listed session with the caller's agent and folder, its `opened_by` the caller, its `--prompt-file` holds the prompt), `r06_open_session_takes_the_title`, `r06_open_session_keeps_the_screen` (panes, focused pane and focus unchanged), `r06_two_open_sessions_at_once` (two ids, two sessions) and `r06_failed_open_answers_the_error_and_leaves_no_draft` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 41 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: let agents open a session`

---

### T16: A test agent that refuses a mode change on cue

**What**: `wai-fake-agent --reject-mode-file <path>`: once `<path>` exists, `session/set_mode` and a `mode` config option change fail; the doc comment lists it.
**Where**: `crates/wai-agent/src/bin/wai-fake-agent.rs`
**Depends on**: T15
**Reuses**: `--reject-config`
**Requirement**: AT-16

**Done when**:

- [x] `cargo build -p wai-agent --bin wai-fake-agent` passes
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `test: let the fake agent refuse a mode change on cue`

---

### T17: A child runs in its opener's mode

**What**: With `by`, `send_draft` applies the opener's mode (option or ACP mode) and sends the prompt only after the agent accepts it; a refused mode ends the child and answers "wai could not start the new session in this session's mode."
**Where**: `crates/wai/src/start.rs`
**Depends on**: T16
**Reuses**: `chat.set_option`, `chat.set_mode` (`chat/view.rs:1422`)
**Requirement**: AT-16

**Done when**:

- [x] `agent_tools::tests::r06_child_runs_in_the_openers_mode` (opener in `plan`, child in `plan` before its first prompt) and `r06_refused_mode_ends_the_child` (no session left, no prompt sent, the sentence answered) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 43 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: start a child session in its opener's mode`

---

### T18: Worktree children, the depth limit and a child's requests

**What**: `worktree: true` → no repo → "This session's folder is not in a Git repository." and nothing starts; else `set_worktree(true)` before `send_draft`. Depth = open sessions on the caller's `opened_by` chain; three → "Sessions nest at most four levels deep, and this session is on the fourth."
**Where**: `crates/wai/src/agent_tools.rs`
**Depends on**: T17
**Reuses**: `DraftView::set_worktree`, `prepare_worktree` (AD-018), `git::tests::repo_with`
**Requirement**: AT-13, AT-14, AT-18, AT-19, AT-06

**Done when**:

- [x] `agent_tools::tests::r06_open_session_in_a_new_worktree` (a new worktree of the caller's repo; with a project `setup` the child waits on the approval card), `r06_worktree_outside_git_is_refused`, `r06_fifth_level_is_refused`, `r06_closed_opener_frees_a_level`, `r06_child_requests_reach_the_user` (`--ask-permission`: the child needs you and its card shows when it is shown) and `r06_switch_off_while_a_child_starts` (the child starts; its own call is refused) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 49 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: open child sessions in worktrees up to four levels`

---

### T19: The nesting rule

**What**: Pure `sidebar::nest(list, listed, opener, needs) -> Nesting`: roots, children depth-first in open order, `depth` and `rails` per row, a child only under its opener, one more top-level row in Needs You for a child that needs the user and is not drawn inside Needs You, rows per section.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: `Bucket`, `place`
**Requirement**: AT-33, AT-35, AT-38, AT-39, AT-40, AT-41

**Done when**:

- [x] `sidebar::tests::nesting::r06_children_nest_under_their_opener` (depths 0 to 3 and the rails of the capture's family), `r06_siblings_in_open_order`, `r06_needing_child_also_shows_in_needs_you`, `r06_needing_family_shows_once`, `r06_counts_include_nested_rows`, `r06_orphan_moves_up_keeping_its_children` and `r06_child_of_unlisted_opener_is_a_root` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 56 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: unit
**Gate**: quick
**Commit**: `feat: nest child sessions under their opener`

---

### T20: Draw nested rows

**What**: `render_sessions` maps each section and group through `nest`; `open_row` takes the row's depth and rails: padding-left `depth * 22`, 1 px `nevoa` lines at 45 % (`row-rail-<i>`, `row-tick`, `row-stem` ids), the "Started by <opener's title>" tooltip; the section headers count the rows drawn.
**Where**: `crates/wai/src/sidebar.rs`
**Depends on**: T19
**Reuses**: `open_row`, `section`, `Tooltip`, `aurora::`
**Requirement**: AT-33, AT-36, AT-37, AT-38, AT-39

**Done when**:

- [x] `sidebar::tests::r06_nested_rows_step_in_with_lines` (a grandchild's row content 44 px further in than its root's; rails, tick and stem drawn), `r06_child_row_keeps_its_parts`, `r06_child_row_hover_names_its_opener`, `r06_needs_you_shows_the_child_again`, `r06_section_count_counts_nested_rows` and `r06_snoozed_opener_keeps_its_working_child` pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 62 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: draw child sessions nested with lines`

---

### T21: The Tools for Agents card

**What**: On Settings › AI, between Agents and Advanced, `titled("Tools for Agents", card([row]))` with the switch row "Let sessions manage other sessions" (`settings-agent-tools`, `settings-agent-tools-switch`) and AT-01's note; the switch writes `Change::AgentTools`.
**Where**: `crates/wai/src/settings_view.rs`
**Depends on**: T20
**Reuses**: the "Open agent links in wai" row (`settings_view.rs:1805`), `titled`, `card`
**Requirement**: AT-01, AT-02, AT-03

**Done when**:

- [x] `settings_view::tests::r06_ai_page_has_the_tools_card` (order Agents, Tools for Agents, Advanced; the row's words and note), `r06_switch_is_off_by_default` and `r06_switch_writes_agent_tools` (clicked on, the file holds `agent_tools = true`) pass
- [x] Gate check passes: `Run wai`
- [x] Test count: 65 `r06_` tests pass in `wai` (no silent deletions)

**Tests**: integration
**Gate**: full
**Commit**: `feat: add the Tools for Agents switch to Settings`

---

### T22: Design system entry

**What**: `docs/design-system.md` section "Agent tools additions" with "Nested session row": 22 px per level, 1 px `nevoa` lines at 45 %, the rail at `(level - 1) * 22 + 16`, the tick 22 px from the top and 12 px wide, the stem from the glyph at 32 px, the last child's 22 px rail, the tooltip, where it is used.
**Where**: `docs/design-system.md`
**Depends on**: None - starts once Phase 5 is done
**Reuses**: the R-02 entries' layout
**Requirement**: AT-42

**Done when**:

- [x] The C61 `grep` proof passes
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `docs: add the nested session row to the design system`

---

### T23: Capture trigger for the R-06 screen

**What**: `WAI_SHOT_AGENT_TOOLS=children` in `screenshot()`, `WAI_SHOT_SIZE=1512x982`, with the capture's sessions (L-032): "Release notes for 0.34" working, its children "Notes: fixes section", "Notes: Familiar section" (needs you) and "Notes: extensions section", the grandchild "Check the fix links", plus the capture's other rows; light or dark from the settings' `[theme] mode`.
**Where**: `crates/wai/src/app.rs`
**Depends on**: T22
**Reuses**: `lifecycle_shot` (`app.rs:856`), `screenshot()` (`app.rs:454`)
**Requirement**: AT-33, AT-34

**Done when**:

- [x] `.specs/features/agent-tools/captures/r06-children-light.running.png` and `r06-children-dark.running.png` saved at 1512x982 from the screenshot build (left untracked)
- [x] `**Build**` line passes

**Tests**: none
**Gate**: build
**Commit**: `chore: add a capture trigger for nested sessions`

---

## Checks

### P1: Turn the tools on

**C1** - Settings › AI shows "Tools for Agents" between Agents and Advanced, with the switch row and its note (AT-01, AC 1)
Proof: run wai | settings_view::tests::r06_ai_page_has_the_tools_card ... ok

**C2** - A settings file without `agent_tools` reads off (AT-02, AC 2)
Proof: run settings | tests::r06_agent_tools_is_off_without_the_key ... ok

**C3** - The switch shows off by default (AT-02, AC 2)
Proof: run wai | settings_view::tests::r06_switch_is_off_by_default ... ok

**C4** - `Change::AgentTools` writes `agent_tools = true` and `false`, keeping comments (AT-03, AC 3)
Proof: run settings | edit::tests::r06_writes_agent_tools ... ok

**C5** - Clicking the switch writes `agent_tools = true` (AT-03, AC 3)
Proof: run wai | settings_view::tests::r06_switch_writes_agent_tools ... ok

**C6** - The server lists exactly the eight tools (AT-04, AC 4)
Proof: run wai | agent_tools::tests::r06_lists_the_eight_tools ... ok

**C7** - Sessions started, started by an extension, loaded and forked get the server `wai` while on (AT-04, AC 4)
Proof: run wai | agent_tools::tests::r06_sessions_get_the_wai_server_when_on ... ok

**C8** - No session gets the server while off (AT-05, AC 5)
Proof: run wai | agent_tools::tests::r06_no_wai_server_when_off ... ok

**C9** - A call after the switch goes off is refused with "Tools for agents are off in wai's settings." (AT-06, AC 6)
Proof: run wai | agent_tools::tests::r06_calls_are_refused_when_off ... ok

**C10** - Turned off while a child starts, the child starts and its calls are refused (AT-06, AC 6)
Proof: run wai | agent_tools::tests::r06_switch_off_while_a_child_starts ... ok

**C62** - A project's settings file cannot turn the tools on, and its notice says so (AT-43, AC 7)
Proof: run settings | tests::r06_project_cannot_turn_tools_on ... ok

### P1: See and read other sessions

**C11** - `list_sessions` gives one entry per listed session with every AT-07 field (AT-07, AC 1)
Proof: run wai | agent_tools::tests::r06_list_sessions_has_every_listed_session ... ok

**C12** - A hidden session is not listed and every tool refuses it (AT-08, AC 2)
Proof: run wai | agent_tools::tests::r06_hidden_session_is_neither_listed_nor_reached ... ok

**C13** - `read_session` pages the transcript from `from`, at most `limit`, with the total (AT-09, AC 3)
Proof: run wai | agent_tools::tests::r06_read_session_pages_the_transcript ... ok

**C14** - `read_session` on an unloaded session loads it and answers (AT-09, AC 3)
Proof: run wai | agent_tools::tests::r06_read_session_loads_an_unloaded_session ... ok

**C15** - A session that is not open is refused with "No session <id> is open in wai." (AT-10, AC 4)
Proof: run wai | agent_tools::tests::r06_unknown_session_is_refused ... ok

### P1: Open a session

**C16** - `open_session` starts a session with the caller's agent and folder, sends the prompt and answers its id (AT-11, AC 1)
Proof: run wai | agent_tools::tests::r06_open_session_starts_with_the_callers_agent_and_folder ... ok

**C17** - Two calls at once start two sessions with two ids (AT-11, AC 1)
Proof: run wai | agent_tools::tests::r06_two_open_sessions_at_once ... ok

**C18** - `title` names the new session (AT-12, AC 2)
Proof: run wai | agent_tools::tests::r06_open_session_takes_the_title ... ok

**C19** - `worktree: true` starts the child in a new worktree, its setup waiting for approval (AT-13, AC 3)
Proof: run wai | agent_tools::tests::r06_open_session_in_a_new_worktree ... ok

**C20** - A worktree child outside Git is refused with "This session's folder is not in a Git repository." and nothing starts (AT-14, AC 4)
Proof: run wai | agent_tools::tests::r06_worktree_outside_git_is_refused ... ok

**C21** - Opening a session leaves panes and focus as they were (AT-15, AC 5)
Proof: run wai | agent_tools::tests::r06_open_session_keeps_the_screen ... ok

**C22** - `open_session` has no agent, mode or model argument (AT-16, AC 6)
Proof: run wai | agent_tools::tests::r06_open_session_takes_no_agent_mode_or_model ... ok

**C23** - The child runs in the opener's mode before its first prompt (AT-16, AC 6)
Proof: run wai | agent_tools::tests::r06_child_runs_in_the_openers_mode ... ok

**C24** - A child whose agent refuses the mode ends without a prompt (AT-16, AC 6)
Proof: run wai | agent_tools::tests::r06_refused_mode_ends_the_child ... ok

**C25** - `opened_by` round-trips in the state file (AT-17, AC 7)
Proof: run settings | tests::r06_open_session_keeps_its_opener ... ok

**C26** - A restored session keeps its opener (AT-17, AC 7)
Proof: run wai | workspace::tests::r06_opener_survives_a_restart ... ok

**C27** - A fourth-level caller is refused with "Sessions nest at most four levels deep, and this session is on the fourth." (AT-18, AC 8)
Proof: run wai | agent_tools::tests::r06_fifth_level_is_refused ... ok

**C28** - A closed opener no longer counts toward the depth (AT-18, AC 8)
Proof: run wai | agent_tools::tests::r06_closed_opener_frees_a_level ... ok

**C29** - A child's permission request reaches the user (AT-19, AC 9)
Proof: run wai | agent_tools::tests::r06_child_requests_reach_the_user ... ok

### P1: Prompt, cancel and close a session

**C30** - Prompting an idle session sends the text and answers "Sent" (AT-20, AC 1)
Proof: run wai | agent_tools::tests::r06_prompt_idle_session_sends ... ok

**C31** - Prompting a working session answers "Queued" and sends at its turn end (AT-21, AC 2)
Proof: run wai | agent_tools::tests::r06_prompt_busy_session_queues ... ok

**C63** - Prompting a session that waits on the user answers "Queued" and holds the text (AT-21, AC 2)
Proof: run wai | agent_tools::tests::r06_prompt_waiting_session_queues ... ok

**C32** - A queued prompt stays in the queue when the agent exits (AT-21, AC 2)
Proof: run wai | agent_tools::tests::r06_queued_prompt_stays_when_the_agent_exits ... ok

**C33** - Prompting an unloaded session loads it, then sends (AT-22, AC 3)
Proof: run wai | agent_tools::tests::r06_prompt_unloaded_session_loads_then_sends ... ok

**C34** - Prompt, cancel and close on itself are refused with "A session cannot do this to itself." (AT-23, AC 4)
Proof: run wai | agent_tools::tests::r06_session_cannot_target_itself ... ok

**C35** - `cancel_session` stops a working session's turn (AT-24, AC 5)
Proof: run wai | agent_tools::tests::r06_cancel_stops_the_turn ... ok

**C36** - `close_session` closes as the row does (AT-25, AC 6)
Proof: run wai | agent_tools::tests::r06_close_archives_like_the_row ... ok

**C37** - A session on screen is refused with "The user is looking at that session, so it stays open." (AT-26, AC 7)
Proof: run wai | agent_tools::tests::r06_close_refuses_the_session_on_screen ... ok

**C38** - A working session is refused with "That session is working. Cancel its turn first." (AT-27, AC 8)
Proof: run wai | agent_tools::tests::r06_close_refuses_a_working_session ... ok

### P1: Settle a session and link a pull request

**C39** - `settle_session` with no id moves the caller to Done when its turn ends (AT-28, AC 1)
Proof: run wai | agent_tools::tests::r06_settle_self_at_turn_end ... ok

**C40** - Another session goes to Done at once when idle, at its turn end when busy (AT-29, AC 2)
Proof: run wai | agent_tools::tests::r06_settle_other_now_or_at_turn_end ... ok

**C64** - Settling a session that waits on the user answers "Done when its turn ends" and leaves it Active (AT-29, AC 2)
Proof: run wai | agent_tools::tests::r06_settle_waiting_session_at_turn_end ... ok

**C41** - A Done session answers "That session is already done." and stays as it was (AT-30, AC 3)
Proof: run wai | agent_tools::tests::r06_settle_done_session_changes_nothing ... ok

**C42** - `link_pr` links #41 by number or URL and the row shows its tag (AT-31, AC 4)
Proof: run wai | agent_tools::tests::r06_link_pr_links_and_tags_the_row ... ok

**C43** - A pull request reference reads as a number, `#n` or a pull URL (AT-31, AC 4)
Proof: run wai | pr::tests::r06_pr_ref_reads_a_number_or_url ... ok

**C44** - Another repository's pull request is refused with "That is not a pull request of <owner>/<repo>." (AT-32, AC 5)
Proof: run wai | agent_tools::tests::r06_link_pr_refuses_another_repo ... ok

**C45** - The repository's `<owner>/<repo>` comes from `gh repo view` (AT-32, AC 5)
Proof: run wai | pr::tests::r06_repo_name_reads_name_with_owner ... ok

### P1: Children nest under their opener in the sidebar

**C46** - The sidebar draws the family as in `captures/r06-children-light.png` (AT-33, AC 1)
Proof: browser captures/r06-children-light.running.png

**C47** - Children sit under their opener one level further in (AT-33, AC 1)
Proof: run wai | sidebar::tests::nesting::r06_children_nest_under_their_opener ... ok

**C48** - Nested rows step in 22 px per level with rails, tick and stem (AT-33, AC 1)
Proof: run wai | sidebar::tests::r06_nested_rows_step_in_with_lines ... ok

**C49** - A snoozed opener keeps its working child under it with the working glyph (AT-33, AC 1)
Proof: run wai | sidebar::tests::r06_snoozed_opener_keeps_its_working_child ... ok

**C50** - The dark theme draws the family as in `captures/r06-children-dark.png` (AT-34, AC 2)
Proof: browser captures/r06-children-dark.running.png

**C51** - Siblings are in the order they were opened (AT-35, AC 3)
Proof: run wai | sidebar::tests::nesting::r06_siblings_in_open_order ... ok

**C52** - A child row shows its own glyph, title, subtitle, time and agent (AT-36, AC 4)
Proof: run wai | sidebar::tests::r06_child_row_keeps_its_parts ... ok

**C53** - Hovering a child row shows "Started by <opener's title>" (AT-37, AC 5)
Proof: run wai | sidebar::tests::r06_child_row_hover_names_its_opener ... ok

**C54** - A child that needs the user gets one more row in Needs You (AT-38, AC 6)
Proof: run wai | sidebar::tests::nesting::r06_needing_child_also_shows_in_needs_you ... ok

**C55** - A child whose family is already in Needs You shows once (AT-38, AC 6)
Proof: run wai | sidebar::tests::nesting::r06_needing_family_shows_once ... ok

**C56** - The drawn Needs You section shows the child again (AT-38, AC 6)
Proof: run wai | sidebar::tests::r06_needs_you_shows_the_child_again ... ok

**C57** - The rule counts every row a section shows (AT-39, AC 7)
Proof: run wai | sidebar::tests::nesting::r06_counts_include_nested_rows ... ok

**C58** - The section header shows that count (AT-39, AC 7)
Proof: run wai | sidebar::tests::r06_section_count_counts_nested_rows ... ok

**C59** - A closed opener's child moves to the top level, keeping its own children (AT-40, AC 8)
Proof: run wai | sidebar::tests::nesting::r06_orphan_moves_up_keeping_its_children ... ok

**C60** - A child of an opener the sidebar does not list is a root (AT-41, AC 9)
Proof: run wai | sidebar::tests::nesting::r06_child_of_unlisted_opener_is_a_root ... ok

### P3: Design system entry

**C61** - `docs/design-system.md` describes the nested session row (AT-42, AC 1)
Proof: `grep -q "### Nested session row" docs/design-system.md && grep -q "(level - 1) \* 22 + 16" docs/design-system.md && grep -q "nevoa" docs/design-system.md`

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** AT-43 (my call, found by B1): a project's `.wai/settings.toml` cannot set `agent_tools`, as it cannot set `browser` (R15: a cloned repository must not choose what wai runs)
**Dispatched:** B1 (Phase 1, T1-T5) batch worker, 2026-12-22, from 0eb64cd, returned (ac13eb9..27f1b16); B2 (Phase 2, T6-T10) batch worker, 2026-12-22, from 9b6fbb5, returned (24ff5bf..38e6402; full wai suite 1597 ok); B3 (Phases 3-4, T11-T18) batch worker, 2026-12-22, from 38e6402, returned (1d4bfca..235a9b9; full wai suite 1618 ok); B4 (Phases 5-6, T19-T23) batch worker, 2026-12-22, from 235a9b9, returned (693c67c..11fcd79; full wai suite 1634 ok); Verifier (validate.md) and screens sub-agent (verify-screens.md, round 1), 2026-12-22, at 57be091, proofs 62 pass with C46/C50 waiting on screens.md; both returned (Verifier 3 findings, closed in 7a54b0f; screens 8 rows differ per picture, all outside R-06, departures recorded in 088e4bc); screens sub-agent round 2 (rows that differed), 2026-12-22, at 70637b8, proofs 64 pass, returned (both pictures match)
**Walked:** 2026-12-22 at 11fcd79. wai is a native GPUI window, so no browser reaches it; the state the capture draws comes from the screenshot build, and the gestures (open a session or a child, send, read a transcript, link a pull request, close a session, the Settings switch) are driven by the window and server tests in `Run wai`. Build `cargo build --release -p wai --features screenshot && cargo build --release -p wai-agent --bin wai-fake-agent`; each picture runs wai with a throwaway HOME whose `.config/wai/settings.toml` holds the fake agent (`--sessions 12`) and `[theme] mode` light or dark, with `WAI_SHOT_AGENT_TOOLS=children WAI_SHOT_SIZE=1512x982` (doc comment in `app.rs`). The screen showed: "Release notes for 0.34" in Working with "Notes: fixes section" nested under it and "Check the fix links" nested one level deeper, "Notes: Familiar section" and "Notes: extensions section" as its other children, each drawn with the rail, tick and stem; Needs You also carrying "Notes: Familiar section" (asking to edit CHANGELOG) while it stays nested under its opener; section counts Needs You 3, Working 6, Active 2, Snoozed 1, Done 1. Left as they are: macOS clamps the window to 1512x883 logical (3024x1766 px), so the Done row is cut at the bottom (the owner accepted the monitor height on 2026-12-22); subtitles and transcript come from the fake agent; the extension icons in the left rail come from extensions and are absent.

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6

Phase 1:  T1 ------→ T2 ------→ T3 ------→ T4 ------→ T5
Phase 2:  T6 ------→ T7 ------→ T8 ------→ T9 ------→ T10
Phase 3:  T11 -----→ T12 -----→ T13
Phase 4:  T14 -----→ T15 -----→ T16 -----→ T17 -----→ T18
Phase 5:  T19 -----→ T20 -----→ T21
Phase 6:  T22 -----→ T23
```

Execution is strictly sequential. Batches of whole phases: B1 = Phase 1 (5 tasks), B2 = Phase 2 (5), B3 = Phases 3 and 4 (8), B4 = Phases 5 and 6 (5).
