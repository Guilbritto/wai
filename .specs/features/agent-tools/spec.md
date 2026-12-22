# wai Tools for Agents (R-06) Specification

**Approved**: 2026-12-22 - user: "pode seguir"

Roadmap item R-06 (`docs/ROADMAP.md`, branch `docs/roadmap`). Defaults follow Orca where the owner's answers and the mockup are silent (owner's standing rule); the refusal of a stronger child follows T3 Code.

## Problem Statement

An agent in a wai session cannot hand work to another agent: only extensions reach the `sessions/*` calls, and only Familiar's own sessions get them as MCP tools. R-06 gives every session, once the user turns it on, an MCP server of wai's own to list, open, read and prompt sessions, start one in a new worktree, link a pull request and settle, so agents hand work to each other without an orchestration screen.

## Goals

- [ ] An agent hands part of its work to a new session, in a new worktree when it asks, and reads its result, with no screen of its own.
- [ ] The user sees which session opened which, and never misses a child that needs them.
- [ ] No session gets a permission its opener does not have, and nothing happens unless the user turned the tools on.

## Out of Scope

| Feature | Reason |
| --- | --- |
| Agents outside wai reaching the tools (T3 Code's HTTP server with OAuth) | R-06 serves the sessions wai runs |
| The settings tools of `docs/superpowers/specs/2026-11-12-wai-mcp-server-design.md` | The owner left them out; they become an item of their own |
| Folding a family of nested rows (Orca collapses a parent's children) | Not drawn |
| Familiar using the host tools instead of its own | Familiar's roadmap, not the host's |
| Answering another session's permission request or question | A child's requests go to the user; no tool answers them |
| Choosing another agent, mode or model for a child | The owner chose the opener's agent and mode |
| Showing or hiding a session on the user's screen | The user's screen stays the user's; Familiar keeps its own show and hide |
| Marking in a transcript which messages another session sent | Not drawn |
| Nesting in the sidebar's History tab | Not drawn |

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --------------------- | -------------- | --------- | ---------- |
| Which sessions a session may reach | Every session in wai: list, read, prompt, cancel, close, settle and link a PR on any of them | Owner's answer, as Orca does | y - user, 2026-12-22: "Todas" |
| The agent a child session runs | The parent's agent, in the parent's current mode; no tool parameter picks another agent or mode | Keeps "a child never gets more permissions than its parent" exact | y - user, 2026-12-22: "Mesmo agente e modo (Recomendado)" |
| Settings tools from the 2026-11-12 MCP design | Out of R-06; they become an item of their own | Keeps R-06 to sessions, worktrees, pull requests and settling | y - user, 2026-12-22: "Deixar fora (Recomendado)" |
| Showing which session opened which | The sidebar nests a child under its parent with a line joining them, as Orca does | Owner's answer | y - user, 2026-12-22: "Aninhar na barra lateral" |
| Where a child sits when its state differs from its parent's | Under its parent, in the parent's section, with its own state glyph; a child that needs the user also shows in Needs You | Nesting stays readable and a request is never missed | y - user, 2026-12-22: "Com a mãe; pedido sobe (Recomendado)" |
| How deep sessions may nest | Four levels (parent, child, grandchild, great-grandchild); a fifth open is refused with a message to the agent | Orca's default | y - user, 2026-12-22: "Até 4, como o Orca (Recomendado)" |
| Closing the session the user is looking at | Refused with a message to the agent; every other session closes | Familiar already refuses it | y - user, 2026-12-22: "Recusar (Recomendado)" |
| How the tools are turned on | A switch in wai's Settings, off at first; once on, every session started or loaded afterwards gets the tools | The roadmap makes them opt-in | y - user, 2026-12-22: "Ajuste, desligado de início (Recomendado)" |
| What the user's switch is called and where it sits | A card "Tools for Agents" on Settings › AI, between Agents and Advanced, with one switch | The page holds how wai runs each session | n - my call |
| How a session reaches wai | The wai binary runs as the session's stdio MCP server "wai" and calls the running wai over loopback with a token of that session, as the browser server does | Every agent wai runs speaks stdio MCP; the token tells wai which session calls | n - my call |
| A prompt to a session that is working | Queued as the composer queues it, sent when its turn ends | The roadmap's foundations note says "queue it instead"; Familiar's prompt_session queues too | n - my call |
| A child whose opener closes | It moves to the top level of its own section | Orca shows an orphaned child as a root | n - my call |
| Which sessions a tool sees | The sessions the sidebar lists; sessions an extension keeps hidden stay out | A hidden session is the extension's own | n - my call |
| Turning the switch off | Calls from sessions that already have the server are refused until it is on again | Off means off at once, without restarting sessions | n - my call |

**Open questions:** none.

---

## User Stories

### P1: Turn the tools on ⭐ MVP

**User Story**: As a wai user, I want one switch that gives my sessions wai's tools so that agents can hand work to each other only when I want them to.

**Why P1**: Every other story needs the server a session gets from this switch.

**Acceptance Criteria**:

1. WHEN the user opens Settings › AI THEN wai SHALL show the card "Tools for Agents" after the Agents card and before Advanced, holding the switch row "Let sessions manage other sessions" with the note "Each new session gets wai's tools to list, read, open and prompt other sessions, start one in a new worktree, link a pull request and mark a session done. Sessions already running get them when they start again." (AT-01)
2. The switch SHALL be off when wai's settings file has no `agent_tools` key (AT-02)
3. WHEN the user turns the switch on or off THEN wai SHALL write `agent_tools = true` or `false` to its settings file (AT-03)
4. WHILE the switch is on, every session wai starts or loads SHALL get the MCP server "wai" with the tools `list_sessions`, `read_session`, `open_session`, `prompt_session`, `cancel_session`, `close_session`, `settle_session` and `link_pr` (AT-04)
5. WHILE the switch is off, no session wai starts or loads SHALL get the server "wai" (AT-05)
6. IF the switch is off when a session that already has the server calls a tool THEN the call SHALL be refused with "Tools for agents are off in wai's settings." (AT-06)
7. IF a project's `.wai/settings.toml` sets `agent_tools` THEN wai SHALL ignore it and give the notice "Ignored agent_tools from <path>: only user settings can give sessions wai's tools." (AT-43)

**Independent Test**: Turn the switch on, start a session, and see `wai` in its MCP servers with the eight tools; turn it off, start another, and see no `wai` server.

---

### P1: See and read other sessions

**User Story**: As an agent in a wai session, I want to list the open sessions and read one's transcript so that I know what other agents did.

**Why P1**: An agent reads a child's result before it goes on.

**Acceptance Criteria**:

1. WHEN a session calls `list_sessions` THEN wai SHALL return one entry per session the sidebar lists, with its id, agent, title, state (`idle`, `working`, `needs_you` or `error`), lifecycle (`active`, `snoozed` or `done`), folder, worktree branch when it has one, linked pull request when it has one, and the id of the session that opened it when one did (AT-07)
2. A session an extension keeps hidden SHALL not be listed and SHALL be refused to every tool as "No session <id> is open in wai." (AT-08)
3. WHEN a session calls `read_session` with a session id THEN wai SHALL return that session's transcript items from `from` (0 when absent), at most `limit`, and the number of items, as the extension call `sessions/read` returns them (AT-09)
4. IF a tool names a session that is not open THEN wai SHALL refuse it with "No session <id> is open in wai." (AT-10)

**Independent Test**: With three sessions open, call `list_sessions` and see three entries; call `read_session` on one and see its first items and the total.

---

### P1: Open a session

**User Story**: As an agent in a wai session, I want to open a session with a prompt, in a new worktree when the work needs one, so that another agent does part of my work.

**Why P1**: Handing work over is the point of R-06.

**Acceptance Criteria**:

1. WHEN a session calls `open_session` with a prompt THEN wai SHALL start a new session with the caller's agent, in the caller's current mode, in the caller's folder, send it the prompt, and return its id (AT-11)
2. WHEN `open_session` gets a `title` THEN the new session SHALL carry that title as if the user had renamed it (AT-12)
3. WHEN `open_session` gets `worktree: true` THEN the new session SHALL start in a new worktree of the caller's repository, created and prepared as a session the user starts in a new worktree is, its setup script waiting for the user's approval in the new session (AT-13)
4. IF `worktree` is true and the caller's folder is not in a Git repository THEN wai SHALL refuse with "This session's folder is not in a Git repository." and start nothing (AT-14)
5. WHEN wai starts a session for `open_session` THEN the screen SHALL keep showing what it showed: no pane and no focus moves (AT-15)
6. `open_session` SHALL take no argument that picks an agent, a mode or a model, and the new session SHALL not run with a permission its opener's mode does not grant (AT-16)
7. The new session SHALL record its opener, and wai SHALL keep that link across a restart (AT-17)
8. IF the caller has three open sessions above it in its line of openers THEN `open_session` SHALL refuse with "Sessions nest at most four levels deep, and this session is on the fourth." and start nothing (AT-18)
9. A child's permission requests and questions SHALL reach the user as any session's do (AT-19)

**Independent Test**: From a session in a Git repository, call `open_session` with a prompt and `worktree: true`; see a new session start in a new worktree with the same agent and mode while the screen stays on the caller.

---

### P1: Prompt, cancel and close a session

**User Story**: As an agent in a wai session, I want to prompt, cancel and close other sessions so that I steer the work I handed out.

**Why P1**: An opener follows up on its children and closes them when done.

**Acceptance Criteria**:

1. WHEN a session calls `prompt_session` on an idle session THEN wai SHALL send the text to it as a user message and answer "Sent" (AT-20)
2. WHEN a session calls `prompt_session` on a working session or one that waits on the user THEN wai SHALL queue the text as the composer queues a message, send it when that session's turn ends, and answer "Queued" (AT-21)
3. WHEN a session calls `prompt_session` on a session that has not loaded since wai started THEN wai SHALL load it and then send the text (AT-22)
4. IF a session calls `prompt_session`, `cancel_session` or `close_session` on itself THEN wai SHALL refuse with "A session cannot do this to itself." (AT-23)
5. WHEN a session calls `cancel_session` on a working session THEN wai SHALL stop that session's turn as the user's stop does (AT-24)
6. WHEN a session calls `close_session` THEN wai SHALL close the session as closing it from its row does (AT-25)
7. IF the session to close is on screen THEN wai SHALL refuse with "The user is looking at that session, so it stays open." (AT-26)
8. IF the session to close is working THEN wai SHALL refuse with "That session is working. Cancel its turn first." (AT-27)

**Independent Test**: Prompt an idle session and see the message; prompt a working one and see it sent when its turn ends; try to close the session on screen and get the refusal.

---

### P1: Settle a session and link a pull request

**User Story**: As an agent in a wai session, I want to mark a session done and link a pull request to it so that the sidebar shows where the work stands.

**Why P1**: The roadmap names settle and link a PR as R-06 tools; they reuse R-01's Done and R-03's link.

**Acceptance Criteria**:

1. WHEN a session calls `settle_session` with no session id THEN wai SHALL move the caller to Done when its turn ends (AT-28)
2. WHEN a session calls `settle_session` on another session THEN wai SHALL move it to Done at once when it is idle, or when its turn ends when it works or waits on the user (AT-29)
3. IF the session is already Done THEN `settle_session` SHALL change nothing and answer "That session is already done." (AT-30)
4. WHEN a session calls `link_pr` with a pull request URL or number THEN wai SHALL link that pull request to the named session, or to the caller with no session id, as wai links the pull request a session opens, and the session's row SHALL show its tag (AT-31)
5. IF `link_pr` gets a URL that is not a pull request of the session's GitHub repository THEN wai SHALL refuse with "That is not a pull request of <owner>/<repo>." (AT-32)

**Independent Test**: A child calls `settle_session` at the end of its work and moves to Done after its turn; the opener links #41 to a child and sees the tag on its row.

---

### P1: Children nest under their opener in the sidebar

**User Story**: As a wai user, I want each session an agent opened to sit under the session that opened it so that I see who works for whom.

**Why P1**: The owner chose nesting as the way to show the link.

**Acceptance Criteria**:

1. WHEN a session has opened other sessions THEN the sidebar SHALL draw each child under its opener, in the opener's section, one step further in per level, joined to the opener by a line, as in `captures/r06-children-light.png` (AT-33)
2. WHILE the dark theme is on wai SHALL draw the nested rows as in `captures/r06-children-dark.png` (AT-34)
3. Children of one opener SHALL be in the order they were opened, oldest first (AT-35)
4. Each child row SHALL show its own state glyph, title, subtitle, time and agent as any row does (AT-36)
5. Hovering a child row SHALL show "Started by <opener's title>" (AT-37)
6. WHILE a child needs the user and its opener is not in Needs You, the child SHALL also show as a row of Needs You (AT-38)
7. A section's count SHALL count every row it shows, nested rows included (AT-39)
8. WHEN a child's opener closes THEN the child SHALL show at the top level of its own section, and its own children SHALL stay nested under it (AT-40)
9. A child whose opener the sidebar does not list SHALL show at the top level of its own section (AT-41)

**Independent Test**: Open three children from one session and one grandchild; see them nested under it with lines; let one ask for permission and see it under its opener and in Needs You.

---

### P3: Design system entry

**User Story**: As a wai contributor, I want the nested row in the design system so that later screens draw lineage the same way.

**Why P3**: The project rule asks for every reusable component in the doc.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL describe the nested session row: its step per level, the line's colour role and where the line meets each glyph (AT-42)

**Independent Test**: Read the entry and draw a nested row from it alone.

---

## Edge Cases

- IF an opener needs the user and so does its child THEN the child SHALL show once, nested under the opener in Needs You (AT-38)
- IF an opener is snoozed or done while its child works THEN the child SHALL show under it, in Snoozed or Done, with the working glyph (AT-33, AT-36)
- IF a session an extension keeps hidden opens a child THEN the child SHALL show at the top level of its own section (AT-41)
- IF an opener closes THEN its children's depth SHALL count only the open sessions above them, so they may open children again (AT-18, AT-40)
- IF two sessions call `open_session` at once THEN each SHALL get its own new session and id (AT-11)
- IF the agent of a queued prompt's session exits before its turn ends THEN the queued text SHALL stay in that session's composer queue, as a typed queued message does (AT-21)
- IF the user turns the switch off while a child is starting THEN the child SHALL still start, and its own calls SHALL be refused (AT-06)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Session ids must name an open, listed session (AT-08, AT-10); nesting stops at four levels (AT-18); `link_pr` takes only a pull request of the session's repository (AT-32); a session cannot prompt, cancel or close itself (AT-23) |
| Failure / partial-failure states | Every refusal is a tool error with its sentence and starts nothing (AT-14, AT-18, AT-26, AT-27); a failed worktree setup shows in the child as R-02 shows it (AT-13) |
| Idempotency / retry / duplicate handling | Settling a Done session changes nothing (AT-30); each `open_session` call starts one session (AT-11) |
| Auth boundaries & rate limits | Off by default (AT-02); off refuses calls at once (AT-06); only sessions wai started hold a token, and wai answers only on loopback; a child gets its opener's agent and mode and no other (AT-16); permission requests go to the user (AT-19) |
| Concurrency / ordering | A prompt to a busy session is queued until its turn ends (AT-21); settle waits for the turn end (AT-28, AT-29); close refuses a working session (AT-27) |
| Data lifecycle / expiry | The opener link lives in wai's state file with the session and goes when the child closes (AT-17); a closed opener's children move up (AT-40) |
| Observability | Children show under their opener with a hover naming it (AT-33, AT-37); a child that needs the user shows in Needs You (AT-38) |
| External-dependency failure | Git missing or a folder outside a repository refuses a worktree child (AT-14); `gh` failing leaves a linked pull request without checks, as R-03 does (AT-31) |
| State-transition integrity | A child: started → working → idle, needs you or error → done (settled) or closed; its opener link changes only when the opener closes (AT-40) |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| AT-01 | P1: Turn the tools on | Design | Pending |
| AT-02 | P1: Turn the tools on | Design | Pending |
| AT-03 | P1: Turn the tools on | Design | Pending |
| AT-04 | P1: Turn the tools on | Design | Pending |
| AT-05 | P1: Turn the tools on | Design | Pending |
| AT-06 | P1: Turn the tools on | Design | Pending |
| AT-07 | P1: See and read other sessions | Design | Pending |
| AT-08 | P1: See and read other sessions | Design | Pending |
| AT-09 | P1: See and read other sessions | Design | Pending |
| AT-10 | P1: See and read other sessions | Design | Pending |
| AT-11 | P1: Open a session | Design | Pending |
| AT-12 | P1: Open a session | Design | Pending |
| AT-13 | P1: Open a session | Design | Pending |
| AT-14 | P1: Open a session | Design | Pending |
| AT-15 | P1: Open a session | Design | Pending |
| AT-16 | P1: Open a session | Design | Pending |
| AT-17 | P1: Open a session | Design | Pending |
| AT-18 | P1: Open a session | Design | Pending |
| AT-19 | P1: Open a session | Design | Pending |
| AT-20 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-21 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-22 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-23 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-24 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-25 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-26 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-27 | P1: Prompt, cancel and close a session | Design | Pending |
| AT-28 | P1: Settle a session and link a pull request | Design | Pending |
| AT-29 | P1: Settle a session and link a pull request | Design | Pending |
| AT-30 | P1: Settle a session and link a pull request | Design | Pending |
| AT-31 | P1: Settle a session and link a pull request | Design | Pending |
| AT-32 | P1: Settle a session and link a pull request | Design | Pending |
| AT-33 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-34 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-35 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-36 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-37 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-38 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-39 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-40 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-41 | P1: Children nest under their opener in the sidebar | Design | Pending |
| AT-42 | P3: Design system entry | Design | Pending |
| AT-43 | P1: Turn the tools on | Design | Pending |

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| `r06-children`: the transcript's tool rows titled "wai: Opened Notes: fixes section in worktree notes-fixes" and the like | The agent's own titles for its tool calls; R-06 does not retitle them | y - user, 2026-12-22: "Nome do agente (Recomendado)" (AD-020) |
| `r06-children`: a window 982 pt tall, the Done row "Remote QR pairing" whole | The sidebar fills whatever height the monitor gives the window; on an 883 pt monitor the Done row is cut at the bottom | y - AD-022, 2026-12-20 user: "2. isso é indiferente, vai ficar com a altura do monitor" |
| `r06-children`: the left rail's Routines and Familiar entries, and the bottom bar's `MCP 4`, `Remote on`, `Week 38%` | Those come from extensions; the picture shows the build's own rail and bar | y - AD-022, 2026-12-20 user: "3. isso é irelevante, esses dados vem com uma extensão." |
| `r06-children`: the top bar's four buttons, the transcript (prompt, five tool rows, summary), the turn bar "Working 4:30" with "stops the turn", the composer (`release-notes`, `Claude Code`, `Default Mode`, `Opus`, blue send), the inspector with Agents only, and the row subtitles the agent writes | wai's existing top bar (with the browser button), transcript, turn bar, composer, inspector (Agents and Source Control) and the subtitles the running agent gives | y - AD-020 |

## Sources

- `docs/ROADMAP.md` R-06 (branch `docs/roadmap`) - an opt-in MCP server to list, open, read and prompt sessions, start one in a new worktree, link a PR and settle; a child never gets more permissions than its parent
- `crates/wai-ext/src/host.rs` `sessions/*` and `extensions/wai-familiar/mcp.go` - the calls and tools R-06 brings to every session
- `/tmp/wai-research/orca` - the nesting limit of four (`nested-worker-depth.ts`), a child never above its opener's mode (`worker-chat-permission.ts`), lineage lines in the sidebar (`lineage-guides.tsx`), a queued `agent send`
- `/tmp/wai-research/t3code` - `delegate_task` in a worktree, settle at the turn end, `link_pull_request`, `runtime_mode_escalation_denied`
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/r06-children.html` (copied as `captures/r06-children.html`) - quoted - "Started by Release notes for 0.34", "Notes: fixes section", "Notes: Familiar section", "Notes: extensions section", "Check the fix links"
- ![r06-children-light](captures/r06-children-light.png) - binding - the parent "Release notes for 0.34" in Working with three children and a grandchild nested under it and joined by lines, the child "Notes: Familiar section" also in Needs You; the sidebar's other rows, the transcript, the composer, the inspector and the bottom bar stay wai's existing ones (AD-020)
- ![r06-children-dark](captures/r06-children-dark.png) - binding - the same in the dark theme

---

## Success Criteria

- [ ] An agent opens a child in a new worktree, the child finishes and settles, and the opener reads its result, with no user action besides any approval the child asks for.
- [ ] No child ever runs with another agent or a mode its opener did not have.
- [ ] With the switch off, no session gets the server and every call is refused.
