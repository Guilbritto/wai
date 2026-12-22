# wai Tools for Agents (R-06) Design

**Spec**: `.specs/features/agent-tools/spec.md`
**Status**: Approved
**Approved**: 2026-12-22 - user: "pode sim"

---

## Architecture Overview

The wai binary is the session's MCP server. A session wai starts with the switch on gets the stdio server `wai` = `<current_exe> --agent-tools`, with `WAI_AGENT_TOOLS=127.0.0.1:<port>/<token>` in its environment. The relay speaks MCP to the agent and sends each tool call to the running wai over a loopback connection, as `links.rs` does for `BROWSER`. The token is the calling session's `browser_token`, so the token says who calls: no new map. The running wai answers in `Workspace::agent_tool`, on the UI thread, with the calls the extension API already has (`sessions/*`) and the user's own paths (the draft's start, the row's close, Done, the PR link).

```mermaid
sequenceDiagram
    participant A as Agent (claude, codex...)
    participant R as wai --agent-tools (relay, per session)
    participant S as agent_tools::serve (thread per connection)
    participant W as Workspace::agent_tool (UI thread)
    A->>R: tools/call open_session {prompt, worktree}
    R->>S: TCP "<token> {tool, args}\n"
    S->>W: Call {token, tool, args, reply}
    W->>W: caller = session whose browser_token == token
    W->>W: switch on? rules (depth, self, on screen...)
    W-->>S: reply Ok(json) / Err(sentence) (later for open_session)
    S-->>R: one JSON line
    R-->>A: result {content:[text], isError}
```

Rules that change what the user sees run in tested Rust: the nesting of rows, the Needs You duplicate and the counts in a pure `sidebar::nest`, every refusal in `Workspace::agent_tool`.

---

## Code Reuse Analysis

### Existing Components to Leverage

| Component | Location | How to Use |
| --- | --- | --- |
| Loopback server with a token | `crates/wai/src/links.rs` `serve`, `receive`, `send` | Same shape for `agent_tools::serve` and `call`: `127.0.0.1:0`, one `<token> <payload>` line, 8 KiB cap; the answer comes from the workspace instead of `ok` |
| Server started at workspace init | `workspace.rs:3540` `serve_links` | `serve_agent_tools` next to it: start, set the global, loop on the channel into `this.update` |
| Subcommand dispatch before the app starts | `main.rs:62-70` (`links::is_web` → `send_link`) | `--agent-tools` → `agent_tools::relay()`, before the update check and the instance lock |
| Per-session token | `ChatSession::browser_token` (`chat/view.rs:193`) | The relay's token and the caller's identity |
| MCP list of a session | `browser::with_browser` at `start.rs:203`, `workspace.rs:2322`, `workspace.rs:2944`, `chat/view.rs:874`, `chat/view.rs:1463` | `agent_tools::with_tools` right after each call, same token |
| MCP over stdio, initialize echoing the client's version | `extensions/wai-familiar/mcp.go:87-117` | Same answers to `initialize`, `tools/list`, `tools/call` (`isError`) |
| List and read | `listed_sessions`, `read_session`, `ext_sessions::transcript`, `ext_sessions::page` (`workspace.rs:2468`, `ext_sessions.rs`) | `read_session` as `sessions/read`; the list gets AT-07's fields (folder, branch, opener) from `cwd`, `head`, `opened_by` |
| Prompt, queue, load | `ChatSession::prompt_text`, `deliver`, `after_load` (`chat/input.rs`) | `prompt_session`: `deliver` (sends or queues) on a loaded session, `prompt_text` on an unloaded one |
| Stop a turn | `ChatSession::stop` (`chat/view.rs`) | `cancel_session` |
| Close as the row does | `close_session` / `archive_session` (`workspace.rs:4408`, `4430`) | `close_session` after the working and on-screen refusals |
| A session the user starts | `start.rs` `send_draft`, `revert_draft`; `chat/draft.rs` `DraftView` (`set_worktree`, `read_repo`, `can_send`) | `open_session` builds a draft with no pane and sends it: worktree, setup approval (AD-018), MCP list and land come for free |
| Rename | `ChatSession::rename` (`chat/view.rs:1173`) | `open_session`'s `title` |
| Done | `Workspace::can_be_done`, `mark_done`; the `TurnEnded` handler (`workspace.rs:1741`) | `settle_session`, now or at the turn end |
| PR link | `pr::read`, `pr_watch::link_pr`, `set_pr`; R-03's `PullRequest` (`source_control.rs:590-620`) | `link_pr` |
| Saved session | `wai_settings::OpenSession` (`wai-settings/src/lib.rs:714`) | New `opened_by` |
| Settings switch | `Change::OpenLinks` (`wai-settings/src/edit.rs:218`), `write_setting` (`workspace.rs:5388`), the switch row (`settings_view.rs:1805`) | `Change::AgentTools(bool)` → `agent_tools = true/false`; same row shape |
| Sidebar sections | `sidebar.rs` `render_sessions` (965-1140), `open_row`, `section`, `Bucket`, `place` | The nesting runs on each section's and group's members before the rows are built |

### Integration Points

| System | Integration Method |
| --- | --- |
| Agents (ACP `new_session` / `load_session`) | A stdio `McpServer` in the list, like the browser's; agents read env from it |
| Terminal sessions (`claude --resume`) | The same server in the MCP config file `open_terminal` writes |
| State file | `OpenSession.opened_by`, saved and restored with the session |
| Settings file | Top-level `agent_tools` key |
| GitHub | `gh pr view` (exists) and `gh repo view --json nameWithOwner` (new) in the session's repository |

---

## Components

### Relay (`wai --agent-tools`)

- **Purpose**: The stdio MCP server the agent runs; it forwards each tool call to the running wai.
- **Location**: `crates/wai/src/agent_tools.rs`, dispatched from `main.rs`.
- **Interfaces**:
  - `relay() -> ExitCode`: reads stdin lines until EOF; each `tools/call` runs on its own thread so a long `open_session` never blocks a `ping`; stdout writes behind a mutex.
  - `answer(line: &str) -> Step` (pure): `initialize` (echo `protocolVersion`, server name `wai`), `notifications/*` (no reply), `ping`, `tools/list` (the eight tools, `TOOLS`), `tools/call` → `Step::Call { id, name, args }`, others → JSON-RPC error -32601.
  - `call(addr: &str, tool: &str, args: Value) -> Result<Value, String>`: one TCP connection, writes `<token> {"tool","args"}`, reads one line `{"ok":…}` or `{"error":"…"}`. A refused connection answers "wai is not running." No read timeout: wai answers every call.
- **Dependencies**: `serde_json`, std only (no gpui: it runs before the app).
- **Reuses**: `links::send`'s address split and connect; Familiar's MCP answers.

### Server and tool schemas

- **Purpose**: Accept the relay's calls in the running wai and hand them to the workspace.
- **Location**: `crates/wai/src/agent_tools.rs`.
- **Interfaces**:
  - `serve() -> io::Result<(String, Receiver<Call>)>`: binds `127.0.0.1:0`, a thread per connection; reads one line (8 KiB cap, read timeout 2 s for the request only), sends `Call { token, tool, args, reply: Sender<Result<Value, String>> }`, waits on `reply`, writes the answer line.
  - `AgentTools { addr }` global, set by `Workspace::serve_agent_tools` at init.
  - `with_tools(mcp: &mut Vec<McpServer>, token: &str, cx)`: pushes `McpServer { name: "wai", command: current_exe, args: ["--agent-tools"], env: [("WAI_AGENT_TOOLS", "<addr>/<token>")] }` when the global exists and `settings.agent_tools` is on (AT-04, AT-05). The token stays out of `args`.
  - `TOOLS`: name, description, JSON schema of each tool: `list_sessions {}`; `read_session {session, from?, limit?}`; `open_session {prompt, title?, worktree?}`; `prompt_session {session, text}`; `cancel_session {session}`; `close_session {session}`; `settle_session {session?}`; `link_pr {pr, session?}` (`pr`: number or URL). No agent, mode or model argument exists (AT-16).
- **Dependencies**: `smol::channel`, the `Settings` the workspace holds.
- **Reuses**: `links::serve` / `receive`.

### Tool dispatch (`Workspace::agent_tool`)

- **Purpose**: Apply each call's rules and run it with the user's own paths.
- **Location**: `crates/wai/src/agent_tools.rs`, `impl Workspace` (as `pr_watch.rs` and `start.rs` do).
- **Interfaces**:
  - `agent_tool(call: Call, window, cx)`: in order, (1) switch off → "Tools for agents are off in wai's settings." (AT-06); (2) caller = the session in `self.sessions` whose `browser_token` is the token, else "This session is not open in wai."; (3) the named session = a session of `visible_sessions()` with that id, else "No session <id> is open in wai." (AT-08, AT-10); (4) the tool's own rules; (5) `reply.send(..)`, now or later.
  - `list_sessions`: one entry per `visible_sessions()`: `session, agent, title, state` (`state_name`), `lifecycle` (`lifecycle::name`), `folder` (`cwd`), `branch` (`head`, when on a worktree branch), `pr` (`pr::ext_json`), `opened_by` (AT-07).
  - `read_session`: `read_session(..)` of `sessions/read`; an unloaded session loads first and the answer follows the load (AT-09).
  - `open_session`: refuse at depth (count the open sessions on the caller's `opened_by` chain, three → "Sessions nest at most four levels deep, and this session is on the fourth.", AT-18). Build a `DraftView` with the caller's agent and `cwd`, the draft's default model, and a new field `by: Some(Opener { session: caller id, mode: caller's model.current_mode, title, reply })`. It goes to `self.drafts` with no pane (AT-15). Once `reading` is false: with `worktree`, no repo → "This session's folder is not in a Git repository." and the draft goes (AT-14); else `set_worktree(true)`. Then `send_draft`. With `by` set, `send_draft` (a) records `opened_by` on the chat, (b) applies the opener's mode and sends the prompt only after the agent accepts it; a refused mode ends the child and answers "wai could not start the new session in this session's mode." (AT-16), (c) renames with `title` (AT-12), (d) answers `{"session": id}` after `land` (AT-11), (e) never touches panes or focus. `revert_draft` with `by` answers the error and removes the draft instead of keeping it.
  - `prompt_session`: self → "A session cannot do this to itself." (AT-23). Unloaded → `prompt_text` (loads, then sends; AT-22), "Sent". Idle → `deliver`, "Sent" (AT-20). Working or needs you → `deliver` queues, "Queued" (AT-21).
  - `cancel_session`: self refusal; `stop()` (AT-24).
  - `close_session`: self refusal; working → "That session is working. Cancel its turn first." (AT-27); in a pane (`self.panes.iter().any(|p| p.session() == Some(&s))`) → "The user is looking at that session, so it stays open." (AT-26); else `archive_session` (AT-25).
  - `settle_session`: target = named or caller. Done → "That session is already done." (AT-30). The caller, or a target that is busy → `settle_at_end = true`, answer "Done when its turn ends"; an idle other session → `mark_done` now (AT-28, AT-29). The `TurnEnded` handler checks `settle_at_end` after `settle` and calls `mark_done` when `can_be_done`.
  - `link_pr`: target = named or caller. Parse `pr` (a number, or `https://github.com/<owner>/<repo>/pull/<n>`). Read the repo's `nameWithOwner` in the target's repository; a URL of another repo → "That is not a pull request of <owner>/<repo>." (AT-32). `pr::read` the number, build R-03's `PullRequest` (`watching: true`) and `link_pr` (AT-31). The `gh` reads run in the background; the reply follows.
- **Dependencies**: `start.rs`, `chat/draft.rs`, `pr.rs`, `pr_watch.rs`, `lifecycle.rs`.
- **Reuses**: every row of the reuse table above.

### Sidebar nesting

- **Purpose**: Draw each child under its opener with lines, and a child that needs the user again in Needs You.
- **Location**: `crates/wai/src/sidebar.rs`.
- **Interfaces**:
  - `nest(list: &[usize], listed: &HashSet<usize>, opener: impl Fn(usize) -> Option<usize>, needs: impl Fn(usize) -> bool) -> Nesting` (pure): for each list (state section or group), the roots are its members whose opener is not listed (AT-40, AT-41); under each root, its children depth-first, siblings by index in `sessions`, the open order (AT-35); each row carries `depth` and `rails` (which ancestor columns still have a sibling below: the line or the short last line). A child is drawn only under its opener; a child that needs the user and is not already drawn inside Needs You gets one more top-level row in Needs You (AT-38). The row count of each section is the rows it draws (AT-39).
  - `open_row(ix, session, grouped, nested: Option<&Row>, cx)`: padding-left `depth * 22`; the lines are absolutely placed 1 px `nevoa` divs at 45 % opacity: a rail per open ancestor at `(level - 1) * 22 + 16`, the last child's rail 22 px tall, the tick at 22 px from the top, 12 px wide, and the stem from the opener's glyph at 32 px (`roadmap.css:89-94`) (AT-33, AT-34). A child row keeps its glyph, title, subtitle, time and agent (AT-36) and gets the tooltip "Started by <opener's title>" (AT-37).
  - Work areas list their panes as today: no nesting there.
- **Dependencies**: `ChatSession::opened_by`.
- **Reuses**: `render_sessions`, `section`, `open_row`, `Bucket`, `place`, the `Tooltip` the sidebar already uses.

### Settings card

- **Purpose**: The one switch (AT-01 to AT-03).
- **Location**: `crates/wai/src/settings_view.rs` (AI page, between the Agents card and Advanced); `wai-settings` (`Settings.agent_tools`, `Change::AgentTools`).
- **Interfaces**: card "Tools for Agents" with the switch row "Let sessions manage other sessions" (`settings-agent-tools`, `settings-agent-tools-switch`) and AT-01's note under it.
- **Reuses**: the `Open agent links in wai` row (`settings_view.rs:1805`), `titled`, `card`, `write_setting`.

### Design-system entry

- **Purpose**: AT-42.
- **Location**: `docs/design-system.md`, a new "Agent tools additions" section: the nested session row (22 px per level, `nevoa` 1 px lines at 45 %, rail at `(level - 1) * 22 + 16`, tick at 22 px from the top, stem from the glyph at 32 px, the last child's short rail).

---

## Data Models

```rust
// wai-settings/src/lib.rs
pub struct Settings {
    // ...
    #[serde(default)]
    pub agent_tools: bool, // AT-02: absent = off
}

pub struct OpenSession {
    // ...
    /// The id of the session that opened this one with `open_session` (AT-17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_by: Option<String>,
}

// crates/wai/src/chat/view.rs, ChatSession
pub opened_by: Option<String>,   // saved and restored with `OpenSession`
pub(crate) settle_at_end: bool,  // not saved: a restart drops a pending settle

// crates/wai/src/agent_tools.rs
pub(crate) struct Call {
    pub token: String,
    pub tool: String,
    pub args: serde_json::Value,
    pub reply: smol::channel::Sender<Result<serde_json::Value, String>>,
}
```

**Relationships**: `opened_by` holds an agent session id. The opener is found among open sessions by id; a closed opener leaves the id dangling, which makes the child a root (AT-40) and drops it from the depth count.

---

## Error Handling Strategy

| Error Scenario | Handling | User Impact |
| --- | --- | --- |
| Switch off | "Tools for agents are off in wai's settings." | None; the agent says it cannot |
| Token of no open session | "This session is not open in wai." | None |
| Unknown or hidden session | "No session <id> is open in wai." | None |
| Fifth level | "Sessions nest at most four levels deep, and this session is on the fourth." | Nothing starts |
| Worktree outside Git | "This session's folder is not in a Git repository." | Nothing starts |
| Worktree creation or agent start fails | `revert_draft`'s error, answered to the caller; the hidden draft goes | Nothing stays in Drafts |
| Mode refused by the child's agent | Child ended; "wai could not start the new session in this session's mode." | The child disappears |
| Self-target | "A session cannot do this to itself." | None |
| Close a working session | "That session is working. Cancel its turn first." | None |
| Close a session on screen | "The user is looking at that session, so it stays open." | None |
| Settle a Done session | "That session is already done." | None |
| PR of another repo | "That is not a pull request of <owner>/<repo>." | None |
| `gh` fails | `pr::read`'s error, answered | None |
| wai not running when the relay calls | "wai is not running." | None |
| Agent exits with a queued prompt | The text stays in that session's composer queue | Seen in the composer |

---

## Risks & Concerns

| Concern | Location (file:line) | Impact | Mitigation |
| --- | --- | --- | --- |
| Security: any local process of the same user that reads a session's env gets its token | `agent_tools::with_tools` | It could act as that session | Loopback only; the token is random per session per run (`browser::token`); env, not `args`, so `ps` does not show it; the switch is off by default; same boundary as the browser and links servers |
| Windows release build is a GUI-subsystem binary | `main.rs:2` (`windows_subsystem = "windows"`) | The relay may get no stdio from the agent | A GUI-subsystem child still gets the pipes its parent passes (`STARTF_USESTDHANDLES`); tests run debug builds, which are console builds, so the release check is a manual run of the Windows asset before its release; if it fails, the server ships macOS-only until a console shim exists |
| A long `open_session` | `start.rs` worktree path, AD-018 approval | The agent's MCP client may time out its call while the user has not approved the setup script (I could not confirm the clients' default timeouts) | The child still starts; `list_sessions` shows it with `opened_by`; the tool's description says the call waits for the user's approval |
| Six places build a session's MCP list | `start.rs:203`, `workspace.rs:2322`, `2944`, `chat/view.rs:874`, `1463` | One forgotten site leaves a session without the server | `with_tools` sits next to each `with_browser`; AT-04's tests cover start, load and fork |
| `render_sessions` is a 175-line function | `sidebar.rs:965-1140` | The nesting tangles with the section build | The rule lives in the pure `nest`; `render_sessions` only maps its rows |
| `send_draft` is long and pane-aware | `start.rs:127-440` | A hidden draft could move panes or focus | `by` skips every pane and focus branch; AT-15's test asserts panes and focus unchanged |
| A draft with no pane is listed in Drafts while it prepares | `sidebar.rs` drafts section | A child shows as a starting draft before it nests | Accepted: it is a real starting session; it nests once it lands |
| Ids are looked up across agents | `Workspace::session` | Two agents with one id | Agent ids are UUIDs; the first listed match wins |
| Relay lifetime | `agent_tools::relay` | An orphaned relay | It exits on stdin EOF, as stdio servers do |

---

## Tech Decisions (only non-obvious ones)

| Decision | Choice | Rationale |
| --- | --- | --- |
| Where the server runs | The wai binary as a stdio relay to the running wai (AD-021) | Owner's choice; every agent speaks stdio MCP; no Node or npx |
| Caller identity | The session's existing `browser_token` | One token per session already exists and reaches every MCP list site |
| Starting a child | A hidden `DraftView` sent through `send_draft` | The user's start already does worktree, setup approval, mode and land; `start_session` always uses the project root |
| Child's model | The draft's default model | The owner fixed agent and mode only; the model is no permission |
| Answer of `open_session` | After the child lands, with its id | The id exists only then |
| Pending settle | Not saved | A restart ends the turn it waited on |
| Lines in the sidebar | Absolutely placed 1 px divs per row | gpui has no CSS pseudo-elements; the mockup's offsets map 1:1 |
| Nesting scope | State sections and groups; work areas list their panes as today | An area's rows are its panes |
