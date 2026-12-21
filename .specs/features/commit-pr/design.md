# Commit and Pull Request Design

**Spec**: `.specs/features/commit-pr/spec.md`
**Status**: Draft

---

## Approaches

The one open architectural choice was how the agent drafts the commit message and the PR text: wai had no way to ask an agent something without it landing in a transcript.

| Approach | Trade-off | Picked |
| --- | --- | --- |
| A hidden ACP session on the session's own agent: open, prompt, collect the reply, close | Works for every agent wai runs; 2 to 5 s to open the session; the agent may keep it in its own history, so wai hides those ids from History | yes - 2026-12-20 user: "1" (AD-016) |
| The agent's own command line (`claude -p`, Orca's way) | Faster and leaves no trace, but Claude only: other agents would lose the sparkles button, against AD "wai is agnostic" | no |

Everything else follows the code's existing patterns: Git and `gh` as child processes off the UI thread (Review's way), state saved on `OpenSession` (Review comments' way), inspector sections as functions of the session (`agents_view.rs`).

---

## Architecture Overview

```mermaid
flowchart TD
    UI[Inspector: Source Control, Pull Request, Watching] -->|stage, commit, push...| SC[SourceControl entity per session]
    SC -->|background_spawn| GIT[git.rs: status, stage, commit, push, pull, fetch, undo]
    SC -->|draft| ASK[Workspace::ask_hidden]
    ASK -->|new_session, prompt, close| ACP[AgentRegistry handle]
    ACP -->|AgentText, TurnEnded| ROUTE[Workspace::route: hidden ids first]
    ROUTE --> ASK
    SC -->|Create PR| GH[pr.rs: gh pr create, gh pr view, gh api]
    GH --> REC[PullRequest on ChatSession, saved in OpenSession]
    TICK[2-minute loop, one read at a time] --> GH
    GH -->|read| RULES[pr::step: baseline, wake, stop, settle]
    RULES -->|Wake| SEND[ChatSession: deliver when idle, load when unloaded]
    RULES -->|merged or closed| LIFE[Lifecycle Done, subtitle]
    REC --> ROW[Sidebar row: tag and subtitle]
    REC --> EXT[sessions/list pr, event/session_pr]
    SEND --> TX[Transcript: a wake message drawn as the event row]
```

Every rule that decides what the user sees is a pure function with unit tests: the status parse, the primary-button ladder and menu states (`source_control/rules.rs`), the PR read diff, wake, stop and settle rules, the wake message and its parse back into the event row, the row's tag and subtitle (`pr.rs`). Views only draw what those functions return.

---

## Code Reuse Analysis

### Existing Components to Leverage

| Component | Location | How to Use |
| --- | --- | --- |
| `git::command` | `crates/wai/src/git.rs:39` | Every new Git call; it already sets `GIT_TERMINAL_PROMPT=0` and null stdin (SC-65) |
| `claude_plugins::run` | `crates/wai/src/claude_plugins.rs:83` | Moved to `proc.rs` as `proc::run(cmd, timeout, stdin)`; its callers keep their messages |
| Review's coalescing (`refresh`, `pending`, `settling`) | `crates/wai/src/review.rs:952-994` | Same pattern in `SourceControl::refresh` (SC-23) |
| `ProjectWatcher` + `disk_changed` | `crates/wai/src/workspace.rs:771, 1119` | A second filter, `touches_source_control`, adds `.git/index` |
| `TurnEnded` hook that refreshes Review | `crates/wai/src/workspace.rs:1643-1648` | Also refreshes the session's Source Control and flushes a held PR wake |
| `section(title, body)` | `crates/wai/src/agents_view.rs:381` | Source Control, Pull Request and Watching sections |
| `Workspace::confirm` | `crates/wai/src/workspace.rs:4181` | Discard dialogs; `body` becomes `String` for the file count |
| `TextareaState::auto_grow` | `review.rs:744`, `chat/draft.rs:324` | The message box |
| `DropdownButton`, `PopupMenu` | `gpui_kit::component::button`, `::menu` | Primary button with the chevron menu |
| `Spinner` / `sidebar::Spinning` | `crates/wai/src/sidebar.rs:2613` | Running action, checks running |
| `ChatSession::deliver`, `after_load`, `load_restored` | `chat/input.rs:409, 539`, `chat/view.rs:1335` | Sending a wake, loading an unloaded session first |
| `review_comments` persistence path | `wai-settings/src/lib.rs:685`, `workspace.rs:1355-1379, 1161-1210` | The `pr` record follows it field for field |
| `session_state_event`, `listed_sessions` | `workspace.rs:476, 2346` | `event/session_pr` and the `pr` field |
| Snooze menu, `wake_due` loop | `sidebar.rs:2808-2848`, `workspace.rs:637, 3013` | "Until Checks Finish" item; the PR read wakes it instead of the clock |
| `git::tests::repo_with`, `commit_all` | `git.rs:619, 773` | Temporary repositories, with a bare remote for push and pull |
| `claude_plugins::tests::fake` | `claude_plugins.rs:157` | A fake `gh` script that answers from a JSON file the test rewrites |
| `screenshot` feature, `WAI_SHOT_*` | `app.rs:416-447, 1331` | New scenarios for the `.running.png` pictures |

### Integration Points

| System | Integration Method |
| --- | --- |
| Git | `git` child processes in the session's repository root, one at a time per section |
| GitHub | `gh` child processes: `pr create`, `pr view --json`, `api repos/{o}/{r}/pulls/{n}/comments`, `api user`; path from `wai_settings::find_program("gh")`, overridable in tests |
| ACP agents | `AgentHandle::new_session`, `prompt`, `close_session` on the registry's process for the session's agent |
| State file | `OpenSession.pr`; `AppState.hidden_sessions` (ids hidden from History, last 200) |
| Extension host | `HostEvent::SessionPr`, `pr` in `sessions/list`, API 1.26 |

---

## Components

### `proc.rs` (new, small)

- **Purpose**: run a child process with captured output, optional stdin and a deadline.
- **Interfaces**: `run(cmd: Command, timeout: Duration, stdin: Option<&[u8]>) -> Result<Output, RunError>`; `RunError::{Spawn(String), TimedOut}`.
- **Reuses**: the body of `claude_plugins::run`, which becomes a call to it.

### `git.rs` (changed)

- **Purpose**: the Git commands Source Control needs; blocking, run on a background thread.
- **Interfaces**:
  - `status(root) -> Result<Status, String>` - `git --no-optional-locks status --porcelain=v2 --branch -z -uall`, `git diff --numstat -z` and `--cached`, untracked line counts; ahead without upstream from `rev-list --count HEAD --not --remotes`; parsed by `source_control::rules::parse_status`.
  - `stage(root, paths)`, `unstage(root, paths)` (`git restore --staged`, `git rm --cached` before the first commit), `discard(root, tracked, untracked)` (`git restore --worktree`, then `git clean -f`).
  - `commit(root, message)` - `git commit -F -` through `proc::run` with stdin; hooks run.
  - `push(root)`, `publish(root)` (`push --set-upstream origin HEAD`), `pull(root)` (`--ff-only`), `fetch(root)`, each with the 120 s deadline.
  - `undo_last(root) -> Result<String, String>` - reads `log -1 --format=%B`, then `reset --soft HEAD~1`; returns the message.
  - `default_branch` (exists) for the PR base.
- **Reuses**: `command`, `first_error_line`, `default_branch`.

### `source_control/rules.rs` (new, pure)

- **Purpose**: every Source Control decision as data.
- **Interfaces**:
  - `parse_status(porcelain, numstat_unstaged, numstat_staged, untracked_lines) -> Status`.
  - `groups(&Status) -> Groups` - Conflicts, Staged, Changes with letters, counts, the 300 cap and "<N> more files".
  - `primary(&Facts) -> Primary { label, hint, enabled, action, error }` - the ladder, first match wins (SC-34 to SC-44, PR-04, PR-06).
  - `menu(&Facts) -> Vec<MenuItem { label, enabled, note }>` (SC-48 to SC-51, SC-58, SC-63, PR-07).
  - `discard_dialog(&[File]) -> (title, body, confirm)` - Orca's copy (SC-16 to SC-18).
  - `draft_prompt(branch, name_status, patch) -> String` - the caps (200,000 characters, 10 MB) and the fixed first line `wai draft:` that also marks the hidden session.
  - `branch_line(&Status) -> (String, ahead, behind)` with "Detached at <hash>" (SC-04, SC-05).

### `source_control.rs` (new entity) — `SourceControl`

- **Purpose**: one session's Source Control state and actions.
- **Location**: owned by `ChatSession` (created when its folder is in a repository).
- **Interfaces**: `refresh(cx)`, `stage/unstage/discard(paths)`, `stage_all`, `unstage_all`, `commit(chain: Chain)`, `push`, `pull`, `fetch`, `undo`, `draft(cx)`, `create_pr(cx)`.
- **State**: `root`, `status: Option<Status>`, `running: Option<Action>`, `error: Option<String>`, `drafting: Option<Task>`, `message: Option<Entity<TextareaState>>` (made at first render), `pending`, `settling`.
- **Chains** (SC-52 to SC-54): commit → push or publish → create PR, each step only after the previous succeeded.
- **Reuses**: Review's coalescing; `proc::run`; `Workspace::ask_hidden` through a callback the workspace gives it.

### Inspector (`agents_view.rs`, changed)

- `source_control_section`, `pull_request_section`, `watching_section` drawn after Agents and Why It Needs You, in place of `changes_section` when the session has a `SourceControl` (AD-014, SC-01, SC-03). A snoozed session still shows only Snoozed (AD-009).
- Rows: icon, name, folder, `+N −N`, letter; hover actions; click opens Review at the file.

### Review (`review.rs`, changed)

- `ReviewPane::show(tab, file)` - picks the tab and scrolls the file's card to the top; `Workspace::open_review_at(file)` (SC-21).

### Hidden asks (`workspace.rs` + `hidden_ask.rs`, new)

- **Purpose**: ask the session's agent one question with no transcript (AD-016).
- **Interfaces**: `Workspace::ask_hidden(agent, cwd, prompt, timeout: Duration) -> Task<Result<String, String>>`.
- **Flow**: `new_session(cwd, [])` → record `(agent, id)` in `hidden: HashMap<_, HiddenAsk>` and in `AppState.hidden_sessions` → `prompt` → `route` sends that id's `AgentText` to the ask, answers permissions and questions with a refusal, and ends it on `TurnEnded` → `close_session`. At the deadline: `cancel`, `close_session`, `Err("Drafting timed out after 60s")`.
- `route` checks `hidden` before `sessions` and `early`; a hidden id's `TurnEnded` never reaches extensions.
- History drops summaries whose id is in `hidden_sessions`.

### `pr.rs` (new, pure rules + `gh`)

- **Purpose**: the PR's record, the `gh` calls and every watch rule.
- **Interfaces**:
  - `create(root, base, title, body) -> Result<Link, String>`; `fill` fallback (PR-01 to PR-05).
  - `read(root, number) -> Result<Read, String>` - one `gh pr view --json number,url,title,state,headRefName,baseRefName,headRefOid,mergeable,reviewDecision,statusCheckRollup,reviews,comments` and one `gh api .../pulls/<n>/comments`.
  - `me(root) -> Result<String, String>` - `gh api user --jq .login`, once per run.
  - `step(record, read, me) -> Step { record, wake: Option<Wake>, settle: Option<Settle>, stop: Option<Stop> }` - baseline, new failed checks on the head, new reviews and comments by others, conflict on, resets, the 10-wake and 8-failure limits (PR-19 to PR-24, PR-30 to PR-34).
  - `wake_message(&Wake, agent) -> String` - first line `wai: <event words>`, then the PR URL, the items (500 characters, 10 items) and the instruction (PR-27).
  - `parse_wake(text) -> Option<WakeRow>` - the transcript draws a user message that parses as the event row (PR-25, PR-26).
  - `row(&PullRequest) -> RowPr { tag, tone, subtitle }` (PR-39 to PR-45), `checks_line(&PullRequest)` (PR-10 to PR-14).

### PR watch (`pr_watch.rs`, new, `impl Workspace`)

- **Purpose**: read every watched PR on time, one at a time, and apply the step.
- **Flow**: a loop like `WAKE_EVERY` ticks every 10 s and queues each watched PR whose next read is due (10 s after a link, then 2 minutes); one `gh` read runs at a time (PR-38). A step's `wake` is held on the record until the session is idle and needs nothing, then sent through `deliver` (loading an unloaded session first) (PR-28, PR-29). `settle` marks the session Done when its turn is over (PR-44 to PR-46) and ends an "until checks" snooze (PR-51). Archive drops the watch (PR-31).

### Chat (`chat/render.rs`, `chat/view.rs`, changed)

- A `User` item whose text parses with `pr::parse_wake` draws as the collapsed event row with its meta, expandable like a tool row.
- `ChatSession` gains `source_control: Option<Entity<SourceControl>>` and `pr: Option<PullRequest>`, with `ChatEvent::PrChanged` that saves state and notifies extensions.

### Sidebar (`sidebar.rs`, changed)

- `meta()` takes an optional `RowPr` and draws the tag in place of the agent name (PR-39 to PR-41).
- `detail()` uses `pr::row(...).subtitle` for Active and Done sessions (PR-42, PR-44, PR-45); Working and Needs You keep theirs (AD-007).
- `snooze_menu` gains "Until Checks Finish" after the presets (PR-47 to PR-49).

### Extensions (`wai-ext`, `workspace.rs`, changed)

- `HostEvent::SessionPr { agent, session, pr }` → `event/session_pr`, needs `sessions:read`; `listed_sessions` adds `pr`; `API = "1.26"`; `docs/extensions.md` (PR-53 to PR-55).

### Toolbar (`topbar.rs`, changed)

- Removes `status_words`, the project chip, the rule and the status capsule, the `wai.status` hide entry, and the helpers left without callers (`lifecycle::topbar`, `review::diff::status`) with their tests (SC-66, AD-013).

### Screenshots (`app.rs`, `screenshot` feature)

- `WAI_SHOT_SOURCE_CONTROL=<state>` builds the captures' states with a temporary repository and a set `PullRequest` (no `gh`), at the capture's window size and with the mockup's bottom-bar extensions (L-032).

---

## Data Models

```rust
// wai-settings, saved on OpenSession as `pr` (serde default, skip when None)
pub struct PullRequest {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub head: String,
    pub base: String,
    pub state: PrState,            // Open, Merged, Closed
    pub checks: Vec<Check>,        // name, status (Running, Passed, Failed), started, finished, link
    pub review: Review,            // None, Approved, ChangesRequested { by: String }
    pub conflict: bool,
    pub watching: bool,
    pub stopped: Option<String>,   // "Stopped after 10 wakes from comments alone", or the read error
    pub head_sha: String,
    pub seen_failed: Vec<String>,  // "<head sha>/<check name>" already woken for
    pub seen_items: Vec<String>,   // review and comment ids already seen
    pub comment_wakes: u32,
    pub failures: u32,
    pub baselined: bool,
    pub until_checks: bool,        // snoozed until checks finish
    pub held: Option<String>,      // a wake message waiting for the turn to end
}

// AppState
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub hidden_sessions: Vec<String>,  // last 200 hidden ask ids
```

**Relationships**: one `PullRequest` per session; the session's `Lifecycle::Snoozed { until: i64::MAX, .. }` pairs with `until_checks`, and `sessions/list` omits `snoozed_until` for it.

---

## Error Handling Strategy

| Error Scenario | Handling | User Impact |
| --- | --- | --- |
| A Git command fails (hook, identity, rejected push) | First error line kept on `SourceControl.error` | Red hint under the button until the next action; the message stays (SC-24, SC-47) |
| A network command hangs | `proc::run` kills it at 120 s | "Timed out after 120s" (SC-64) |
| A chain step fails | Later steps never start | Only the failed step's error shows (SC-54) |
| The draft fails or times out | `ask_hidden` cancels and closes the hidden session | Red hint; box text kept (SC-31, SC-32) |
| The PR text draft fails | `gh pr create --fill` | PR created with `gh`'s text (PR-03) |
| `gh` missing | `find_program` returns none | Create PR disabled with "Install gh to create a pull request" (PR-06) |
| A PR read fails | `failures += 1`; at 8 the watch stops | The Watching section shows the error's first line (PR-34) |
| The session is archived with a wake held | Watch dropped with the session | Nothing is sent (PR-31) |

---

## Risks & Concerns

| Concern | Location (file:line) | Impact | Mitigation |
| --- | --- | --- | --- |
| `route` drops unknown session ids but still broadcasts their `TurnEnded` to extensions | `workspace.rs:1459-1500` | Extensions would see hidden asks end | `route` handles hidden ids first and returns before the broadcast |
| The agent keeps hidden sessions in its own history | `sidebar.rs:386` (`list_sessions`) | Draft sessions would show in History | Ids kept in `AppState.hidden_sessions` (last 200) and filtered; ceiling: an id older than 200 asks may show again |
| `.git/index` is filtered out of the watcher because every Git run writes it | `workspace.rs:274` | Staging in a terminal would not refresh Source Control; adding it naively loops | Source Control's status uses `--no-optional-locks`, so its reads never write the index; the new filter adds `index` for Source Control only |
| A worktree's index lives under the main repository's `.git/worktrees/`, outside the watched folder | `ProjectWatcher` | Terminal staging in a worktree refreshes at turn end or the next action, not within 2 s | Accepted for R-03; R-02 (worktrees) owns watching the common Git folder |
| Host rows in the transcript are not saved; `load()` replays from the agent | `chat/view.rs:1353` | A host-only event row would vanish on relaunch | The event row is drawn from the wake message itself, which the agent replays |
| `workspace.rs` is 12,164 lines | `workspace.rs` | Harder reviews, merge conflicts with other sessions | New code goes in `source_control*.rs`, `pr.rs`, `pr_watch.rs`, `hidden_ask.rs`; workspace only wires |
| Removing the activity viewer touches tests in four files | `topbar.rs:505-713`, `workspace.rs:7135-7215`, `ext_host.rs:2124`, `chat/view.rs:4918` | Tests that pin the viewer fail | The task removes those tests with the viewer; `top_bar_fits_*` tests are rewritten for the toolbar without it (AD-013) |
| `gh` rate limits on many watched PRs | `pr_watch.rs` | Reads fail and count toward the limit | One read at a time, every 2 minutes per PR (T3's numbers) |
| Two Git actions overlap (staging while a commit runs) | `source_control.rs` `finish` | The last action to end sets the hint, so a success can clear the red hint of a failure that ended just before it | Accepted: the hint means "the last action", and the next action clears it anyway (SC-24) |
| "Until Checks Finish" on a PR that is not watched | `pr_watch.rs` (T39) | The watch starts again: baseline and seen lists reset, so items seen before the stop can wake once more | Accepted: the spec is silent; a stopped watch has no baseline worth keeping |
| PR-33 resets the comment-only count only on a read that wakes for a failed check or a conflict, or that sees a new head | `pr_watch.rs` | A failed check already reported before does not reset it | Accepted: a failure that wakes no one is not news; the text of PR-33 is read as "a new failed check" |
| Counts are not pluralised: "1 checks running", "1 other checks passed" | `pr.rs` summary | Grammar at N = 1 | Literal to the spec and the capture text; pluralising is a later copy change |

---

## Tech Decisions

| Decision | Choice | Rationale |
| --- | --- | --- |
| Drafting | Hidden ACP session on the session's agent | User's pick (AD-016); agent-agnostic |
| Wake rendering | The wake message's first line `wai: ...` marks it; the transcript draws it as the event row | Survives replay without saving transcript items |
| Until checks finish | `Snoozed { until: i64::MAX }` plus `PullRequest.until_checks` | No change to `Lifecycle`'s shape or its many matches |
| Hidden ask marker | Prompt starts `wai draft:`; ids filtered from History | Ids are exact; the marker helps a reader of the agent's own history |
| Status read | `--no-optional-locks` porcelain v2 | Machine-readable, no index writes, ahead and behind in one call |
| Fake `gh` in tests | A configurable `gh` path on `Workspace`, script from `claude_plugins::tests::fake` | The repo's existing way to fake a binary |
| Test prefix | `cpr_` | No existing test name contains it; `Run` lines select the feature's tests only |
