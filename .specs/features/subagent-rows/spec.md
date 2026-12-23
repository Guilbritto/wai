# Subagent Rows in the Sidebar (R-15) Specification

**Approved**: 2026-12-23 - user: "Aprovo as quatro (Recomendado)"

Roadmap item R-15 (`docs/ROADMAP.md`, branch `docs/roadmap`). Orca's behaviour is binding (owner, 2026-12-23: "Vamos fazer igual ao Orca"). The owner's standing rule for the doubts (2026-12-23): "Sempre nessas dúvidas segue o que o orca faz, ou o recomendado", so each doubt takes Orca's behaviour when Orca's code has one, else the recommended option.

## Problem Statement

A session's sidebar row only counts its live subagents ("Finished · 3 subagents"). The user cannot see which subagent runs, what tool it is on, or that one waits on a permission, without opening the session. R-15 draws the session's running subagents (the Claude Code Task-tool subagents wai already receives over ACP) as child rows under that session's row, as Orca does.

## Goals

- [ ] The user sees each running subagent of a session, its state and its current tool, from the sidebar.
- [ ] Idle subagents never grow the list: two or more fold into one row, and a collapsed session still signals a child that needs the user.
- [ ] Clicking a subagent row opens its session on that subagent.
- [ ] A subagent updating never redraws the sidebar's rows.

## Out of Scope

| Feature | Reason |
| --- | --- |
| Finished subagents as rows (Orca keeps them in transcripts only) | Done, Stopped, Failed and Ended subagents stay in the session's drawer and inspector |
| A model chip on a row (Orca shows it when "show models" is on) | ACP gives no model per subagent; the row shows the subagent's kind instead |
| Stopping a subagent from its row | The drawer already has Stop; the row menu is Open and Session (SR-26) |
| Nesting a subagent under a subagent | Orca flattens owned children to one level |
| Mark Unread, Copy ID and Fork on a subagent row | Orca hides them for subagent rows; a subagent is not a session |
| Subagent rows in the History tab or in an extension's panel | The Open tab only |
| Folding R-06 nested sessions | R-06 left it out and AD-020's capture binds them visible; Orca's shared fold would hide them by default (see Differences) |
| Persisting which parents are open across a restart | Orca keeps it for the renderer session only |

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --------------------- | -------------- | --------- | ---------- |
| Which subagents get a row | Running and NeedsYou; the others leave the list when they settle | Orca keeps `!settled` children and settled owners of live work; wai's settled states are Done, Stopped, Failed, Ended | n - my call |
| What "idle" means for a wai subagent | A Running subagent with no text, tool or state event for 60 s; wai has no idle state, so `Subagent` gets a last-event time | Closest to Orca's idle dot; without a definition the fold never fires | y - user, 2026-12-23: "Sempre nessas dúvidas segue o que o orca faz, ou o recomendado"; recommended option taken: Orca's `idle` is reported by the agent, and its 30 min decay (`shared/agent-status/contracts/agent-status-freshness.ts`, `AGENT_STATUS_STALE_AFTER_MS`) skips `structuredHostOwned` rows, which every ACP chat is, so Orca has nothing to map to wai |
| Whether a session's rows start collapsed | Collapsed, with a chevron, `+N` and the dot of the most urgent child; opening is remembered per session until wai quits | Orca: "child lists start collapsed so spawning subagents cannot grow the card and shift the sidebar" | y - user, 2026-12-23: "Sempre nessas dúvidas segue o que o orca faz, ou o recomendado"; Orca taken: `renderer/src/components/sidebar/workspace-card/activity/worktree-card-agents-expansion-state.ts:9` |
| What the row's right-click menu holds | Open, and a "Session" submenu holding the parent's session menu | Orca: Open plus a Workspace submenu; no Mark Unread, Copy ID or Fork for subagent rows | y - user, 2026-12-23: "Sempre nessas dúvidas segue o que o orca faz, ou o recomendado"; Orca taken: `renderer/src/components/sidebar/workspace-actions/context-menu/agent-row-menu-target.ts` (`resolveAgentRowMenuTab` returns null for subagent rows) |
| The "N subagents" extra on the parent's subtitle | Removed; the `+N` chip is the only count | Orca has no such extra; two counts say the same twice | y - user, 2026-12-23: "Sempre nessas dúvidas segue o que o orca faz, ou o recomendado"; Orca taken: `activity/worktree-card-compact-agent-row.tsx` shows only the `childAgentCount` chip |
| Whether R-06 nested sessions and subagent rows share one disclosure | They do not: only subagent rows fold; nested sessions stay always visible as shipped; `+N` counts subagents only | R-06 shipped always-visible rows and drew no fold; Orca shares one `+N` across both | y - user, 2026-12-23, asked the conflict: "Só subagentes dobram (Recomendado)"; Orca's answer conflicts with AD-020 (see Differences): Orca shares one `expandedLineageParents` disclosure and one `+N` between lineage and subagent children (`activity/WorktreeCardAgents.tsx:279`) |
| What a click does | Opens the parent's session and its drawer on that subagent (`open_drawer(Some(id))`) | Orca activates the parent pane, then opens the child in its own view in a structured chat; the drawer is wai's equivalent, so this is not a departure | n - my call |
| What the row's text is | The subagent's title, then " - " and its running tool as "Tool: input"; with no running tool, its last words; with neither, its kind | Orca's `operation`, `message` and `role` details, in that order | n - my call |
| The age on the right | Time since the subagent started, refreshed every 30 s | Orca's `getCompactAgentTimestamp` for a running child | n - my call |
| A subagent that needs the user | Its row shows the hand glyph and amber text; it adds no second row to Needs You | The parent is already in Needs You and its subtitle leads with the request; Orca has no second row either | n - my call |
| Order of rows | Announcement order among the active ones, then the idle fold | Orca: active children first, then the idle group | n - my call |
| Does the section count include subagent rows | No; it counts sessions, nested ones included | A subagent is not a session | n - my call |
| A parent that is Done, Snoozed or whose agent exited | Shows no subagent rows; wai marks live subagents Unknown when the agent exits | A settled session has no live work | n - my call |

**Open questions:** none. Questions 1 to 5 are answered by the owner's standing rule; question 5 conflicted with AD-020, so the owner was asked and answered "Só subagentes dobram (Recomendado)"; it is listed under Differences from the source.

---

## User Stories

### P1: See a session's running subagents as child rows ⭐ MVP

**User Story**: As a wai user, I want each running subagent of a session under its row so that I see what runs without opening the session.

**Why P1**: This is the whole of R-15.

**Acceptance Criteria**:

1. WHEN a session has a subagent that is Running or NeedsYou THEN the sidebar SHALL draw one row for it under the session's row, in the session's section, one step in and joined to the session by a line, as in `captures/r15-running-light.png` (SR-01)
2. WHILE the dark theme is on wai SHALL draw the subagent rows as in `captures/r15-running-dark.png` (SR-02)
3. A subagent row SHALL be one line 24 pt high with its state glyph, its title, " - " and its detail, and its age at the right, and SHALL show no agent tag and no second line (SR-03)
4. A Running subagent's glyph SHALL be the spinner in the running colour role, and a NeedsYou subagent's the hand on the signal colour role, as in `captures/r15-needs-light.png` (SR-04)
5. WHEN a subagent has a running tool call THEN the row's detail SHALL be "<Tool>: <input>"; with none, the last line it said; with neither, its kind (SR-05)
6. The row's age SHALL be the time since the subagent started, and SHALL refresh every 30 s (SR-06)
7. Hovering a row SHALL show its whole line, and hovering its glyph SHALL show its state's name (SR-07)
8. WHEN a subagent becomes Done, Stopped, Failed or Ended, or its agent exits, THEN its row SHALL leave the list (SR-08)
9. Rows SHALL be in the order the subagents were announced, active ones first (SR-09)
10. WHILE a session is Done or Snoozed, or its agent has exited, the sidebar SHALL draw no subagent rows under it (SR-10)
11. A section's count SHALL not count subagent rows (SR-11)

**Independent Test**: Start a session that spawns two Task subagents; see two rows under it, one naming its running tool; let one finish and see its row go.

---

### P1: Fold idle subagents

**User Story**: As a wai user, I want idle subagents folded into one row so that they do not crowd the list.

**Why P1**: The roadmap line asks for it.

**Acceptance Criteria**:

1. A Running subagent that has had no text, tool or state event for 60 s SHALL count as idle (wai's own rule: Orca reports idle from the agent and never ages a structured chat's rows), and wai SHALL record the time of each subagent's last event to know it (SR-12)
2. WHEN a session has two or more idle subagents THEN their rows SHALL fold into one row "<N> idle" with a chevron, after the active rows, as in `captures/r15-folded-light.png` (SR-13)
3. A session with one idle subagent SHALL show it as its own row, not a fold (SR-14)
4. WHEN the user clicks a fold row THEN wai SHALL show or hide the idle rows under it, with aria-label "Show <N> idle subagents" or "Hide <N> idle subagents", and SHALL remember it per session until wai quits (SR-15)
5. A fold row SHALL be 24 pt high with a muted glyph at 60% opacity and the chevron at the right, as in `captures/r15-folded-dark.png` (SR-16)
6. WHEN an idle subagent gets an event THEN it SHALL go back among the active rows (SR-17)

**Independent Test**: Spawn three subagents, let two stop reporting for a minute, and see them fold into "2 idle"; click it to open them.

---

### P1: Collapsed sessions signal a child

**User Story**: As a wai user, I want a collapsed session to tell me its subagents' state so that I never miss one that needs me.

**Why P1**: Rows start collapsed (question 2), so the signal has to carry the news.

**Acceptance Criteria**:

1. A session that has subagent rows SHALL show a chevron before its time; WHILE its rows are hidden it SHALL also show "+<N>", N being the count of subagents with rows, and WHILE shown the chevron SHALL point down and no count SHALL show, as in `captures/r15-folded-light.png` (SR-18)
2. A session's subagent rows SHALL start hidden, and WHEN the user clicks its chevron THEN wai SHALL show or hide them and remember it per session until wai quits (SR-19)
3. WHILE a session's rows are hidden, a dot before "+<N>" SHALL show its most urgent subagent: NeedsYou first, then Running; the dot SHALL show nothing when every subagent is idle (SR-20)
4. WHILE a session is in Needs You because a subagent waits, its row SHALL lead with that request as it does today, and the subagent SHALL not add a row to Needs You, as in `captures/r15-needs-light.png` (SR-21)
5. WHILE the dark theme is on wai SHALL draw the chip and the amber row as in `captures/r15-needs-dark.png` (SR-22)
6. WHILE a session's rows are hidden, wai SHALL not build them (SR-23)

**Independent Test**: Collapse a session whose subagent asks for a permission and see the amber dot and "+1" on its row.

---

### P1: Open the subagent

**User Story**: As a wai user, I want a click on a subagent row to open that subagent so that I read what it did or answer it.

**Why P1**: The roadmap line asks for it.

**Acceptance Criteria**:

1. WHEN the user clicks a subagent row, or presses Enter or Space on it, THEN wai SHALL open its session and the drawer on that subagent (SR-24)
2. IF its session is already on screen THEN wai SHALL only open the drawer on that subagent (SR-25)
3. WHEN the user right-clicks a subagent row, or presses Shift+F10 on it, THEN wai SHALL show Open and a "Session" submenu with the session's own menu, and no Mark Unread, Copy ID or Fork (SR-26)
4. A session's subtitle SHALL not carry the "N subagents" extra, and its permission lead SHALL stay (SR-27)

**Independent Test**: Click a subagent row in another session and see that session open with the drawer on it.

---

### P1: Tell subagents from nested sessions

**User Story**: As a wai user, I want subagent rows to look different from sessions an agent opened so that I know which I can open as a session.

**Why P1**: R-06 and R-15 both draw children under a row.

**Acceptance Criteria**:

1. WHEN a session has nested sessions (R-06) and subagents THEN the sidebar SHALL draw the nested sessions first, with their own two-line rows, and the subagent rows after them, as in `captures/r15-needs-light.png` (SR-28)
2. Nested sessions SHALL stay always visible and SHALL not fold, and the chip's "+<N>" SHALL count subagents only (SR-29)
3. Hovering a nested session SHALL still show "Started by <opener's title>" (SR-30)

**Independent Test**: Open a session that has a nested session and two subagents; see one tall row and two 24 pt rows under it.

---

### P1: Subagents never slow the sidebar

**User Story**: As a wai user, I want the sidebar to stay still while subagents work so that wai stays smooth.

**Why P1**: Subagents stream text and tools many times a second, and the owner asked that they not redraw the sidebar.

**Acceptance Criteria**:

1. WHEN a subagent's text or tool chunk arrives THEN wai SHALL not rebuild the sidebar's rows (SR-31)
2. WHEN a subagent is added, removed, renamed or changes state, or becomes idle, THEN wai SHALL rebuild the rows once (SR-32)
3. wai SHALL set one timer per Running subagent for its idle threshold, and SHALL not poll (SR-33)
4. A row's detail line and age SHALL be a view of their own that observes only that subagent (SR-34)

**Independent Test**: Stream 1000 chunks to one subagent and count zero sidebar rebuilds; add a subagent and count one.

---

### P3: Design system entry

**User Story**: As a wai contributor, I want the subagent row in the design system so that later screens draw it the same way.

**Why P3**: The project rule asks for every reusable component in the doc.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL describe the subagent row, the idle fold row and the child chip: their height, glyphs, colour roles and where the line meets the glyph, after the nested session row (SR-35)

**Independent Test**: Read the entry and draw a subagent row from it alone.

---

## Edge Cases

- IF a session has one NeedsYou and one Running subagent THEN the chip's dot SHALL be the signal colour (SR-20)
- IF every subagent of a session is idle and its rows are hidden THEN the chip SHALL show "+<N>" with no dot (SR-20)
- IF a session's last subagent settles while its rows are open THEN the chevron and chip SHALL go with the last row (SR-08, SR-18)
- IF the agent exits while subagents run THEN their rows SHALL leave the list (SR-10)
- IF a subagent has no title THEN the row SHALL show its kind in its place (SR-05)
- IF a subagent's text is long THEN the row SHALL cut it with an ellipsis and the tooltip SHALL show it whole (SR-03, SR-07)
- IF a subagent was open in the drawer and its row leaves THEN the drawer SHALL stay until the model drops the subagent, as it does today (SR-08)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Only Running and NeedsYou subagents get rows (SR-01, SR-08); a lone idle one is no fold (SR-14); rows nest one level (SR-01) |
| Failure / partial-failure states | A failed or stopped subagent leaves the list; its outcome stays in the drawer (SR-08); the agent exiting clears the rows (SR-10) |
| Idempotency / retry / duplicate handling | Two subagents with one title still get one row each, keyed by id (SR-01) |
| Auth boundaries & rate limits | The row's menu holds no stop or answer; a permission is answered in the session (SR-21, SR-26) |
| Concurrency / ordering | Announcement order (SR-09); an idle subagent that speaks again goes back up (SR-17) |
| Data lifecycle / expiry | Which sessions are open lives for the app run and is not saved (SR-19); the last-event time lives with the subagent in the model (SR-12) |
| Observability | State glyph, detail line, age and tooltip (SR-03 to SR-07); the chip's dot for a hidden child (SR-20) |
| External-dependency failure | An agent that gives no title, tool or words still shows its kind (SR-05) |
| State-transition integrity | Running ⇄ idle by events and the 60 s timer (SR-12, SR-17); Running or NeedsYou to settled leaves the list (SR-08) |
| Accessibility | Rows are buttons with the fold's aria-label (SR-15); Enter, Space and Shift+F10 work (SR-24, SR-26); glyphs carry labels (SR-07) |
| Performance | No row rebuild on a chunk (SR-31); folded and hidden rows are not built (SR-23); one timer, no polling (SR-33) |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| SR-01 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-02 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-03 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-04 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-05 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-06 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-07 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-08 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-09 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-10 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-11 | P1: See a session's running subagents as child rows | Design | Pending |
| SR-12 | P1: Fold idle subagents | Design | Pending |
| SR-13 | P1: Fold idle subagents | Design | Pending |
| SR-14 | P1: Fold idle subagents | Design | Pending |
| SR-15 | P1: Fold idle subagents | Design | Pending |
| SR-16 | P1: Fold idle subagents | Design | Pending |
| SR-17 | P1: Fold idle subagents | Design | Pending |
| SR-18 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-19 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-20 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-21 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-22 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-23 | P1: Collapsed sessions signal a child | Design | Pending |
| SR-24 | P1: Open the subagent | Design | Pending |
| SR-25 | P1: Open the subagent | Design | Pending |
| SR-26 | P1: Open the subagent | Design | Pending |
| SR-27 | P1: Open the subagent | Design | Pending |
| SR-28 | P1: Tell subagents from nested sessions | Design | Pending |
| SR-29 | P1: Tell subagents from nested sessions | Design | Pending |
| SR-30 | P1: Tell subagents from nested sessions | Design | Pending |
| SR-31 | P1: Subagents never slow the sidebar | Design | Pending |
| SR-32 | P1: Subagents never slow the sidebar | Design | Pending |
| SR-33 | P1: Subagents never slow the sidebar | Design | Pending |
| SR-34 | P1: Subagents never slow the sidebar | Design | Pending |
| SR-35 | P3: Design system entry | Design | Pending |

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| `r15-*`: a window 982 pt tall with the Done row "Remote QR pairing" whole | The sidebar fills whatever height the monitor gives the window | y - AD-022, 2026-12-20 user: "2. isso é indiferente, vai ficar com a altura do monitor" |
| `r15-*`: the left rail's Routines and Familiar entries, and the bottom bar's `MCP 4`, `Remote on`, `Week 38%` | Those come from extensions; the picture shows the build's own rail and bar | y - AD-022, 2026-12-20 user: "3. isso é irelevante, esses dados vem com uma extensão." |

| Orca folds R-06 lineage children and subagent children under one disclosure and one `+N`, closed by default (`activity/WorktreeCardAgents.tsx:279`) | Only subagent rows fold; R-06 nested sessions stay always visible and `+N` counts subagents (SR-18, SR-29) | y - user, 2026-12-23, asked the conflict: "Só subagentes dobram (Recomendado)"; Orca's answer conflicts with AD-020 (the R-06 capture binds the nested rows) and R-06's AT-33, so the recommended option stands; adopting Orca here would change shipped R-06 behaviour |
| `r15-needs-*`: Needs You counts 2 (Release notes, Palette fuzzy ranking) | Needs You counts 3: the nested session "Notes: fixes section" counts too, and the rail badge follows | y - AD-020, user, 2026-12-23, asked the conflict: "Manter 3, regra do R-06 (Recomendado)"; R-06 counts nested rows (`r06_counts_include_nested_rows`) |

## Sources

- `docs/ROADMAP.md` R-15 (branch `docs/roadmap`) - a session's running subagents as child rows under it in the sidebar: name, state, current tool; two or more idle ones fold into one row; clicking one opens the session on that subagent
- `/tmp/r08-research/orca/src` (commit 513ea0e7) - `running-agent-child-rows.ts` (which children show), `worktree-card-idle-child-agents.tsx` (fold at two, "<N> idle"), `worktree-card-compact-agent-row.tsx` (collapsed `+N` and dot, click), `agent-row-menu-target.ts` (menu), `worktree-card-agents-expansion-state.ts` (per-parent state)
- `crates/wai/src/sidebar.rs` - `live_subagents` (:512), `line_two` (~:3018), nested rows (:296-470), `section` skips folded rows (:1335)
- `crates/wai/src/chat/model.rs` - `Subagent` (:289), `patch_subagent` (:728), `shown_subagents` (:788), `wind_down` sets live subagents Unknown (:1140)
- `crates/wai/src/chat/agents.rs` - `open_drawer` (~:241)
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/build-r15.mjs` (copied as `captures/r15-*.html`, `captures/r15.css`) - quoted - "Explore", "general-purpose", "Grep NEST_STEP", "Checked 9 links", "3 idle", "Run cargo test?", "Release notes for 0.34"
- ![r15-running-light](captures/r15-running-light.png) - binding - "Release notes for 0.34" open in Working with two subagent rows, "Explore - Grep NEST_STEP" and "general-purpose - Checked 9 links", joined by a line, and "Theme import from Zed" collapsed with "+2" and a running dot; the sidebar's other rows, the transcript, the composer, the inspector and the bottom bar stay wai's existing ones; the parents are drawn open to show their rows, though they start collapsed (SR-19)
- ![r15-running-dark](captures/r15-running-dark.png) - binding - the same in the dark theme
- ![r15-folded-light](captures/r15-folded-light.png) - binding - one active row and a "3 idle" fold under a session, another session with its fold open, and collapsed sessions with "+3" and an amber dot and "+1" and a running dot
- ![r15-folded-dark](captures/r15-folded-dark.png) - binding - the same in the dark theme
- ![r15-needs-light](captures/r15-needs-light.png) - binding - a session in Needs You with a nested session (two-line row), an amber subagent row "Explore - Run cargo test?" and a running subagent row beneath it
- ![r15-needs-dark](captures/r15-needs-dark.png) - binding - the same in the dark theme

---

## Success Criteria

- [ ] A session that spawns subagents shows each running one under its row with its current tool, and the row leaves when the subagent settles.
- [ ] A hidden or folded subagent that needs the user is still signalled on its session's row.
- [ ] Streaming a subagent's output never rebuilds the sidebar's rows.
