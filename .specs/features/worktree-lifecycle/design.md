# Worktree Lifecycle Design

**Spec**: `.specs/features/worktree-lifecycle/spec.md`
**Status**: Approved

---

## Approaches

The spec fixes the behaviour (D1 to D6, WT-01 to WT-62), so the open choices are only where code runs. One way fits; the alternatives each break a criterion.

| Approach | What it does | Trade-off | Picked |
| --- | --- | --- | --- |
| Captured scripts in the start task | `send_draft`'s background task creates the worktree, copies, waits for the card, runs the setup through `proc::run` with a cancel flag, then starts the agent | Output captured for the failed step (WT-43); the agent waits on one `await` (WT-44); stop kills the child (WT-45) | Yes |
| Setup in a terminal tab (Orca) | The setup runs in a terminal panel tab the user watches | No exit code or last 40 lines for the step (WT-43); the agent cannot wait on it (WT-44); the mockup draws a step, not a tab | No |
| Setup as the agent's first instruction | The first message asks the agent to run the script | Runs unapproved commands with the agent's own permissions (WT-37); no step or duration | No |

The project's `[worktree]` table is read straight from `<root>/.wai/settings.toml`, not merged into `Settings`: a user-level `[worktree]` is out of scope, and creation reads the main checkout's file of the worktree's repository, which may not be the workspace's project.

---

## Architecture Overview

```mermaid
graph TD
    TOML["&lt;root&gt;/.wai/settings.toml [worktree]"] -->|wai_settings::worktree::read| CFG[WorktreeConfig]
    STATE["state.json: approved_scripts, worktrees"] --> WS[Workspace]
    CFG --> START[start.rs send_draft]
    WS -->|script_approved| START
    START -->|git::create_worktree| GIT[git.rs]
    START -->|git::copy_untracked| GIT
    START -->|ask_script, prepare steps| CHAT[ChatSession / ChatModel]
    CHAT -->|ScriptAnswer| START
    START -->|worktrees::run_script| RUN[worktrees.rs runner on proc::run_until]
    START -->|record| WS
    WS -->|SettingsData.worktrees| PAGE[settings_view/worktrees.rs]
    PAGE -->|SettingsEvent::Worktree| WS
    WS -->|worktrees::read_page off thread| GIT
    WS -->|pr::merged| GH[gh pr list --state merged]
    WS -->|close_session, sessions/close| ARCH[archive_worktree]
    ARCH --> RUN
    ARCH -->|git::remove_worktree + delete_merged_branch| GIT
    WS -->|launch + hourly timer| CLEAN[cleanup_merged]
    CLEAN --> GH
    CLEAN --> GIT
    WS -->|render_agents| INSP[agents_view Worktree section]
```

Every rule that changes words, icons, order or what is removed is a pure function in `crates/wai/src/worktrees.rs` with unit tests; `git.rs`, `pr.rs` and the runner do the I/O; the views only draw what those functions return.

---

## Code Reuse Analysis

### Existing Components to Leverage

| Component | Location | How to Use |
| --- | --- | --- |
| `git::command`, `run`, `ok`, `run_with`, `first_error_line` | `crates/wai/src/git.rs:1-120, 700` | Every new Git call (prune, list, remove, branch, ls-files, rev-list) |
| `git::create_worktree`, `Worktree` | `git.rs:443-516` | Unchanged; its path and branch feed the add step's title |
| `git::head`, `Head { root, folder, branch, worktree }` | `git.rs:380` | Inspector: worktree root, main checkout, branch; already on `ChatSession.head` |
| `git::repo` (`default`) | `git.rs:114` | Default branch for "ahead of" and the branch rule |
| `git::tests::repo_with`, `commit_all` | `git.rs:777` | Temporary repositories in every Git and flow test |
| `proc::run`, `RunError`, `kill` | `crates/wai/src/proc.rs:49` | Becomes `run_until` with a cancel flag; `run` calls it |
| `pr::gh_run`, `pr::duration`, `pr::tests::fake_gh` | `crates/wai/src/pr.rs:653, 184, 1521` | One merged-PR read; durations at 10 s and up; fake `gh` in tests |
| `wai_settings::edit::write_change`, `table`, `set` | `crates/wai-settings/src/edit.rs` | Writes `[worktree]` keys into `<project>/.wai/settings.toml`, keeping comments; refuses a file that does not parse |
| `wai_settings::read_config` (1 MB cap) | `crates/wai-settings/src/lib.rs` | Reads the project file for `worktree::read` |
| `AppState` field pattern (`hidden_sessions`, `last_bases`) | `lib.rs:601` | `approved_scripts`, `worktrees` with `serde(default, skip_serializing_if)` |
| `ChatSession::step` / `end_step`, `ChatModel::push_step` | `chat/view.rs:511`, `chat/model.rs:375` | Kept for "Starting <agent>"; the prepare group is a new item beside them |
| `ChatModel.waiting`, `TurnState::NeedsYou` | `chat/model.rs` | The setup card waits there like a permission card, so the row goes to Needs You |
| `permission::frame`, `closed` | `chat/permission.rs:230, 373` | The setup card's frame and its answered line |
| `render_group`, `step_line`, `status_icon` | `chat/render.rs:358` | The prepare group's head and step lines |
| `sidebar::detail`, `Detail` | `sidebar.rs:149` | "Waiting to run setup" for a session whose card waits |
| `agents_view::section`, `fact`, `agent_rows` | `agents_view.rs:411, 491, 519` | The Worktree section and "Starts after setup" |
| `settings_view` `Section`, `NAV`, `card`, `titled`, `setting`, `named`, `field` | `settings_view.rs:41, 195, 342, 397` | The "This Project" group and the page's four cards |
| `settings_view/account.rs`, `claude.rs` | `crates/wai/src/settings_view/` | Pattern for the new `settings_view/worktrees.rs` |
| `Workspace::confirm` | `workspace.rs:4323` | The delete dialog |
| `Workspace::close_session`, `hidden` `sessions/close`, `end_session` | `workspace.rs:4379, 2716, 3781` | The archive hook wraps the first two, never `end_session` (`/clear` uses it) |
| `ProjectWatcher::disk_changed` → `reload_settings` | `workspace.rs:1147, 883` | Already fires on `<project>/.wai/settings.toml`; refreshes the page |
| `campo::toast::warn`, `fail`, `campo::alert`, `alert_actions` | `campo.rs` | Toasts and the archive question |
| `open_terminal` | `terminals.rs:213` | Gains a folder argument for "Open in Terminal" |
| `cx.reveal_path` | gpui | "Show in Finder" |
| `shell_path::import`, `settings.terminal.shell` | `shell_path.rs` | The script's shell and environment |
| `screenshot()` scenarios (`WAI_SHOT_SOURCE_CONTROL`) | `app.rs:416-447, 1331` | `WAI_SHOT_WORKTREES=page|setup` for the `.running.png` pictures |

### Integration Points

| System | Integration Method |
| --- | --- |
| Git | New functions in `git.rs`, all through `git::command` (no prompt, null stdin) |
| `gh` | `pr::merged(gh, root)`: one `gh pr list --state merged --json number,headRefName,mergedAt --limit 200` |
| Project settings file | `wai_settings::worktree::read(root)`; writes through `write_change(&root.join(".wai"), …)` |
| wai state file | `AppState.approved_scripts`, `AppState.worktrees`, saved by `Workspace::save_state` |
| Extensions | `sessions/close` takes the archive path (no API change) |

---

## Components

### Project config (`wai_settings::worktree`)

- **Purpose**: The `[worktree]` table of one repository.
- **Location**: `crates/wai-settings/src/worktree.rs` (new), `pub mod worktree;` in `lib.rs`
- **Interfaces**:
  - `read(root: &Path) -> Result<WorktreeConfig, String>` - `Ok(default)` when the file or table is missing; `Err` when the file is not TOML
- **Dependencies**: `read_config`
- **Reuses**: the 1 MB cap and the parse error words of the user file

### Project writes (`wai_settings::edit`)

- **Purpose**: Write one `[worktree]` key, keeping the rest of the file.
- **Location**: `crates/wai-settings/src/edit.rs`
- **Interfaces**: `Change::WorktreeCopy(Vec<String>)`, `WorktreeSetup(Option<String>)`, `WorktreeOnArchive(Option<String>)`, `WorktreeRemoveOnArchive(bool)`, `WorktreeRemoveMerged(Option<u32>)`; an empty list, `None` or `false` removes the key, an empty `[worktree]` table goes. The caller passes `<project>/.wai`; `write_change` creates the folder when missing.
- **Reuses**: `write_change`, `table`, `set`

### Approvals and records (`AppState`)

- **Purpose**: What the user approved on this Mac, and what wai did when it created a worktree.
- **Location**: `crates/wai-settings/src/lib.rs`
- **Interfaces**: `approved_scripts: BTreeMap<PathBuf, BTreeSet<String>>` (main checkout to commands); `worktrees: BTreeMap<PathBuf, WorktreeRecord>` (worktree root to record)
- **Reuses**: `hidden_sessions` serde attributes

### Processes (`proc`)

- **Purpose**: A run the user can stop, and the minutes wording.
- **Location**: `crates/wai/src/proc.rs`
- **Interfaces**: `run_until(cmd, timeout, stdin, cancel: &AtomicBool) -> Result<Output, RunError>` with `RunError::Cancelled` (the group is killed within 50 ms of the flag); `run` calls it with a fresh flag; `timed_out` stays ("Timed out after 120s"); `timed_out_minutes(d)` gives "Timed out after 10m"

### Git worktree functions (`git`)

- **Purpose**: List, inspect, remove and fill worktrees.
- **Location**: `crates/wai/src/git.rs`
- **Interfaces**:
  - `worktree_list(root) -> Result<Vec<WorktreeEntry { path, branch: Option<String>, main: bool }>, String>` - runs `git worktree prune` first, then `worktree list --porcelain`; main checkout first
  - `uncommitted(path) -> usize` - lines of `status --porcelain` (untracked included, the files `worktree remove` refuses)
  - `ahead(root, default, branch) -> usize` - `rev-list --count <default>..<branch>`
  - `contains(root, default, branch) -> bool` - `merge-base --is-ancestor <branch> <default>`
  - `remove_worktree(root, path) -> Result<(), String>` - `worktree remove <path>`, no `--force`; the error is Git's first line
  - `delete_branch(root, branch) -> Result<(), String>` - `branch -D`, called only when the branch rule holds; Git's refusal (checked out elsewhere) keeps it
  - `copy_untracked(main, worktree, patterns) -> Vec<String>` - `ls-files --others -z -- <pathspecs>` (ignored and not ignored, two calls), skips absolute and `..` patterns, copies each file to the same path, never overwrites, returns the copied relative paths

### Merged pull requests (`pr::merged`)

- **Purpose**: One read of merged PRs per repository.
- **Location**: `crates/wai/src/pr.rs`
- **Interfaces**: `merged(gh, root) -> Result<Vec<MergedPr { number, head, merged_at: i64 }>, String>`
- **Reuses**: `gh_run`, `GH_TIMEOUT`

### Worktree rules and runner (`worktrees`)

- **Purpose**: Every rule the user sees, and the I/O that composes Git, `gh` and scripts.
- **Location**: `crates/wai/src/worktrees.rs` (new), `mod worktrees;` in `main.rs`
- **Interfaces** (pure):
  - `status_line(row: &RowFacts, default: &str, now: i64) -> StatusLine { icon, tone, text }` - the WT-06 ladder; `merged_age(merged_at, now)`
  - `delete_block(row: &RowFacts) -> Option<String>` - WT-19, WT-20, WT-21 tooltips, in that priority: main, uncommitted, in use
  - `delete_title(name)`, `DELETE_BODY` - WT-15 words
  - `copy_field(&[String]) -> String`, `parse_copy(&str) -> Vec<String>` - ", " joined; split on commas, trimmed, empties dropped
  - `script_note(command: Option<&str>, approved: bool) -> Option<Note>` - WT-25
  - `cleanup_label(Option<u32>) -> String`, `CLEANUP_OPTIONS` - WT-28
  - `add_title(name)`, `step_duration(Duration) -> String`, `copied_title(&[String]) -> String`, `prepare_head(name, steps) -> (String, String)`, `failure_text(code | timeout, output) -> String` (last 40 lines) - WT-31, WT-33, WT-34, WT-43
  - `inspector_rows(head: &Head, record: Option<&WorktreeRecord>, home) -> Option<Vec<(&'static str, String)>>` - WT-47 to WT-49, WT-51
  - `cleanup_selection(rows, merged, days, now) -> Vec<PathBuf>` - WT-58
  - `branch_goes(contains: bool, pr_merged: bool) -> bool` - WT-17
- **Interfaces** (I/O, blocking, run on a background thread):
  - `run_script(command, folder, root, shell, env, cancel) -> ScriptOutcome { Done(Duration) | Failed(String) | Cancelled }` - `<shell> -c` (`cmd /C` on Windows), cwd the worktree, `WAI_ROOT_PATH`, `WAI_WORKTREE_PATH`, 10 minutes
  - `read_page(project, gh) -> Page` - `NotGit` or `Listed { name, default, rows: Vec<RowFacts> }`, one `pr::merged` call
  - `remove(root, entry, merged) -> Result<(), String>` - `remove_worktree`, then the branch rule
  - `cleanup_merged(project, gh, days, used, now) -> Vec<String>` - the removed names; nothing when `gh` fails

### Settings page (`settings_view/worktrees.rs`)

- **Purpose**: Settings › This Project › Worktrees.
- **Location**: `crates/wai/src/settings_view/worktrees.rs` (new); `Section::Worktrees` and the `NAV` group in `settings_view.rs`
- **Interfaces**: `SettingsData.worktrees: WorktreesPage { page: Option<Page>, config: Result<WorktreeConfig, String>, approved: (bool, bool), used: Vec<PathBuf> }`; `SettingsEvent::ShowWorktrees`, `SettingsEvent::Worktree(WorktreeAction { Reveal, Terminal, GoToSession, Delete, Save(Change) })`
- **Reuses**: `card`, `titled`, `setting`, `named`, `field`, the inputs' Enter/Blur commit, `campo` switch and popup menu

### Prepare group and setup card (chat)

- **Purpose**: "Preparing worktree <name>" and "Run this project's setup script?" in the transcript.
- **Location**: `chat/model.rs` (data), `chat/render.rs` (drawing), `chat/view.rs` (`ChatSession` API)
- **Interfaces**:
  - `ChatItem::Prepare(Prepare { name, steps: Vec<PrepStep { title, code: bool, state: StepState, meta: String, output: String } > })` - its own item, drawn as one group, expanded
  - `ChatItem::ScriptAsk(ScriptAsk { kind: Setup | Archive, agent, command, block })` in `waiting`; answered, it closes into a `permission::closed` line
  - `ChatSession::prepare(name) -> usize`, `prepare_step(ix, step)`, `set_prepare_step(ix, k, state, meta, output)`, `ask_script(ask, Sender<ScriptChoice>)`, `answer_script(ScriptChoice)`, `preparing: bool` (agent row words)
- **Reuses**: `render_group`'s head line, `status_icon`, `permission::frame`, `closed`

### Start flow (`start.rs`)

- **Purpose**: Gate the agent on the worktree's preparation.
- **Location**: `crates/wai/src/start.rs`
- **Flow**: create (add step) → read `[worktree]` of `head.folder` → copy step when `copy` is set → setup step when `setup` is set: approved runs; else the card, and the task awaits the answer → record → "Starting <agent>" and `new_session` as today. `StopStart` sets the cancel flag and drops the answer channel; the task ends and `revert_draft` gives the draft back.

### Inspector Worktree section (`agents_view.rs`)

- **Purpose**: Branch, From, Path, Copied, Setup between Agents and Source Control.
- **Location**: `crates/wai/src/agents_view.rs`
- **Interfaces**: `worktree_section(s, records, cx) -> Option<Stateful<Div>>` from `s.head` and `worktrees::inspector_rows`; `agent_rows` gives "Starts after setup" while `s.preparing`

### Archive and cleanup (`workspace.rs`)

- **Purpose**: The archive hook, its question, and the merged cleanup timer.
- **Location**: `crates/wai/src/workspace.rs`
- **Interfaces**: `archive_session(session)` (used by `close_session` and `sessions/close`): reads the session's `head`, calls `end_session`, then `archive_worktree(head)` when no other open session's `head.root` is that worktree; `ask_archive_script` dialog; `cleanup_merged` spawned at launch and every hour; `script_approved(main, command)`, `approve_script(main, command)`
- **Reuses**: `confirm`, `campo::alert`, toasts, `save_state`

---

## Data Models

```rust
// wai-settings: worktree.rs
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WorktreeConfig {
    pub copy: Vec<String>,
    pub setup: Option<String>,
    pub on_archive: Option<String>,
    pub remove_on_archive: bool,
    pub remove_merged_after_days: Option<u32>,
}

// wai-settings: lib.rs (AppState)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeRecord {
    pub from: String,                 // base branch
    pub copied: Option<usize>,        // None when `copy` was not set
    pub setup: Option<SetupState>,    // None when `setup` was not set
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SetupState { Waiting, Running, Done, Failed, Skipped }

// crates/wai: worktrees.rs
pub struct RowFacts {
    pub path: PathBuf, pub name: String, pub branch: Option<String>, pub main: bool,
    pub uncommitted: usize, pub ahead: usize, pub merged: Option<(u64, i64)>, // (number, merged_at)
    pub used: bool,                   // an open session's folder is in it
}
pub enum ScriptChoice { RunOnce, Always, DontRun }
```

**Relationships**: a `WorktreeRecord` is keyed by the worktree's canonical root; an approval by the repository's main checkout path (`Head.folder`). Removing a worktree, by any path, drops its record.

---

## Error Handling Strategy

| Error Scenario | Handling | User Impact |
| --- | --- | --- |
| `worktree add` fails | Today's path: `revert_draft` with the error | The draft comes back with the note |
| `[worktree]` table does not parse at creation | Treated as unset; the add step alone | The agent starts; the page shows the parse toast |
| A copy fails for one file (permissions) | That file is skipped; the step counts the others | "Copied …" lists what copied |
| Setup exits non-zero or times out | Step failed with `failure_text`; agent starts | WT-43 |
| Shell missing (spawn error) | Step failed with "Could not run <shell>: <error>"; agent starts | Same as a failure |
| Stop during card or script | Cancel flag kills the group; record setup `Skipped`; `revert_draft` | Draft back, worktree kept |
| `gh` missing or failing on the page | `merged` empty; no merged lines | WT-13 |
| `gh` missing or failing on cleanup | Run ends with nothing removed, no toast | WT-59 |
| `git worktree remove` refuses | Toast "Could not delete <name>" + Git's first line; row stays | WT-22 |
| Branch delete refused (checked out elsewhere) | Kept silently | WT-17 edge case |
| Project file does not parse or cannot be written | `write_change` refuses; toast with the error; field shows the file's value again | WT-30 |
| Archive script fails | Toast "Archive script failed in <name>" + code or timeout; worktree kept | WT-56 |

---

## Risks & Concerns

| Risk | Impact | Mitigation |
| --- | --- | --- |
| The page edits `<project>/.wai/settings.toml`, creation reads the main checkout's file; when the workspace's project is itself a linked worktree they differ | A setting saved on the page would not apply to sessions started from the main checkout | The page writes the project file (WT-24 says `<project>`); creation reads the main checkout's (spec assumption). A test pins each path; noted in the handoff if a user hits it |
| `workspace.rs` (12k lines) and `start.rs` grow | Harder review, merge conflicts with other sessions | New logic lives in `worktrees.rs` and `settings_view/worktrees.rs`; `workspace.rs` gets wiring only |
| `proc::run` has no cancel | A stop could leave `pnpm install` running for 10 minutes | `run_until` with an `AtomicBool` checked every 20 ms; the group kill reaches grandchildren on macOS |
| Windows has no process group kill | A stopped script's grandchildren may live on | Accepted as today's `proc::run`; Windows tests of fake scripts skip where `#[cfg(unix)]` |
| A retry after a stop reuses the worktree (`use_worktree`) and skips the preparation | Setup not run on that retry | Builder's call: the retry starts the agent at once, as a retry does today; the record keeps Setup "Skipped" |
| `git worktree list` lists worktrees of the main repository only; a submodule's are not shown | None for `.worktrees/` worktrees wai creates | Out of scope (spec: workspace project only) |
| Cleanup removes a worktree while an agent writes in it | Lost work | `used` comes from every open session's `head.root`, read on the UI thread when the run starts; removal still refuses uncommitted files |
| Two starts ask the same unapproved command | Two cards | Each card is its own; "Always" approves, and a waiting card of the same command and repository answers itself as Run (edge case WT-37/40) |
| `ls-files --others` on a large ignored tree (`node_modules/`) | Slow copy step | Patterns are pathspecs, so Git lists only what matches |

---

## Tech Decisions

| Decision | Choice | Rationale |
| --- | --- | --- |
| Where `[worktree]` is read | Its own reader, not `Settings::load` | User-level `[worktree]` is out of scope; creation reads another repository's file |
| Prepare group as a new `ChatItem` | `ChatItem::Prepare` | The head ("2 of 3 done"), the right-aligned meta and the failure output are not tool-row fields; tool runs keep their own head |
| Setup card in `waiting` | `ChatItem::ScriptAsk` | `waiting` already drives Needs You, the drawer position and the rail badge |
| Awaiting the answer | `futures::channel::oneshot` held by the session | A stop drops it, so the start task ends on `Canceled` |
| Archive hook placement | `close_session` and `sessions/close` call `archive_session`; `end_session` unchanged | `/clear` calls `end_session` (WT-53) |
| Archive question | A dialog (`campo::alert` with three actions) | The session leaves at once (WT-55), so there is no transcript to hold a card |
| Copy listing | `git ls-files --others` (with and without `--ignored --exclude-standard`) | Untracked and ignored files only, pathspec globs, no new crate |
| Durations | `step_duration`: `{:.1}s` under 10 s, else `pr::duration` | WT-33 |
| Merged state | One `gh pr list` per read, matched by `headRefName` | WT-13, WT-59 |
| Cleanup timer | `cx.spawn` loop with `Timer::after(3600 s)`, first run at launch | Tests drive it with `advance_clock` |
| Setup on stop | Record `Skipped` | The five Setup values have no "Stopped"; nothing ran to the end |
| Test prefix | `wt_` | No existing test name contains it; the `Run` lines select R-02's tests only |
