# Subagent Rows (R-15) Design

**Spec**: `.specs/features/subagent-rows/spec.md`
**Status**: Approved

---

## Architecture Overview

The model already holds each session's subagents (`chat/model.rs` `Subagent`, filled by `patch_subagent`). The sidebar draws today only a count (`line_two`'s "N subagents"). This feature adds three layers, each in a place the tests reach:

1. Model: a per-subagent last-event time, idle test, detail text (pure, take `now`).
2. Session: two open flags (rows shown, idle fold shown), one idle timer per Running subagent, and one event, `SubagentsChanged`, sent only when the row set changes.
3. Sidebar: a pure `child_rows` (order, fold, counts) feeding the row renderers; each row's detail and age is its own entity.

```mermaid
flowchart LR
    A[ACP subagent event] --> M[model::patch_subagent: stamps last_event]
    M -->|add, remove, rename, state| E[SessionEvent::SubagentsChanged]
    M -->|text or tool chunk| N[no event: ItemsChanged only]
    T[idle timer per Running subagent] -->|60 s without events| E
    E --> W[Workspace notify: sidebar rebuild]
    N --> L[SubagentLine entity: detail, age]
    W --> S[sidebar::child_rows -> rows]
```

Text and tool chunks never notify the Workspace (`ItemsChanged` does not call `cx.notify`, `workspace.rs`), so the sidebar is not rebuilt; only the row's own `SubagentLine` entity repaints (SR-31, SR-34). Perf precedent: dfe2158, 30ad84c, 5c1642e (folded sections build no rows), cd76bbf.

## Code Reuse Analysis

| Component | Location | How to Use |
| --- | --- | --- |
| `Subagent`, `SubagentState`, `patch_subagent`, `shown_subagents` | `chat/model.rs`, `wai-agent/src/types.rs` | Source of rows; add `last_event` |
| `doing(&kind, &title)`, `running_tool` | `chat/model.rs` | The "<Tool>: <input>" detail (SR-05), as the activity line does |
| `live_subagents`, `line_two`, `detail` | `sidebar.rs` | `line_two` loses its subagent extra (SR-27); `detail` keeps the permission lead |
| R-06 nesting: `Rail`, `NestedRow`, `nest`, `NEST_STEP`, `nest_lines` | `sidebar.rs` | Same step (22) and lines for child rows (AD-020) |
| `section` folded skip | `sidebar.rs` | Hidden rows are not built (SR-23), same as folded sections |
| `open_drawer(id)` | `chat/agents.rs` | The open action (SR-24, SR-25) |
| `state_look` | `chat/agents.rs` | Glyph and state name for the tooltip (SR-04, SR-07) |
| Notify counter pattern | `ext_panel.rs` tests (`cx.observe` count) | SR-31, SR-32 tests |
| Row context menu | `sidebar.rs` session row menu | Open and Session submenu (SR-26) |

## Components

### Subagent clock (`chat/model.rs`)
- **Purpose**: Idle test and detail text, pure.
- **Interfaces**: `Subagent.last_event: Instant` (stamped by every patch, text and tool event); `Subagent::idle(now, after) -> bool`; `Subagent::detail(&ChatModel) -> String`; `IDLE_AFTER = 60 s`.

### Session state and timers (`chat/view.rs`)
- **Purpose**: Open flags and the idle timers.
- **Interfaces**: `subagents_open: bool`, `idle_open: bool` (per session, lost at quit); `SessionEvent::SubagentsChanged`; one `Task` per Running subagent, `cx.background_executor().timer(IDLE_AFTER - elapsed)`, re-armed by an event, dropped when the subagent ends. No polling.

### Workspace handler (`workspace.rs`)
- **Purpose**: `SubagentsChanged` notifies, `ItemsChanged` still does not.

### Child rows (`sidebar.rs`)
- **Interfaces**: `child_rows(subs, now, show_idle) -> Vec<Child>` where `Child` is `Sub(id)` or `Fold(n)`; `SubagentLine` entity (detail + age, 30 s refresh, observes only its subagent); parent chip (chevron, "+N", dot); open on click, Enter, Space; context menu.

### Drawer entry (`chat/agents.rs`)
- `open_drawer(Some(id))` reachable from the sidebar.

### Docs and captures
- `docs/design-system.md` entry (SR-35); screenshot trigger for six pictures (`app.rs`).

## Data Models

`Subagent` gains `last_event: Instant`. No saved state: open flags and timers die with the process (SR-15, SR-19).

## Error Handling Strategy

| Error Scenario | Handling | User Impact |
| --- | --- | --- |
| Subagent id unknown at click | No-op | Nothing |
| Agent exits with live subagents | `wind_down` marks them Unknown, timers dropped, rows leave (SR-08) | Rows disappear |
| Event for an ended subagent | Ignored as today | None |

## Risks & Concerns

| Concern | Location | Impact | Mitigation |
| --- | --- | --- | --- |
| Rebuilding the sidebar on every chunk | `workspace.rs` `ItemsChanged`, `sidebar.rs` | CPU, as before dfe2158 | Notify counter tests (SR-31, SR-32) |
| `line_two` coupling to `live_subagents` | `sidebar.rs` `open_row`, `draft_row` | Duplicate signal | Remove the extra in one task, test it (SR-27) |
| Timers leaking when a subagent ends | `chat/view.rs` | Wakeups | One timer per Running subagent, test counts them (SR-33) |
| Real clock in tests | timers, age | Flaky | gpui test executor `advance_clock`, pure fns take `now` (L-029) |

## Tech Decisions

| Decision | Choice | Rationale |
| --- | --- | --- |
| Idle threshold | 60 s, recorded `last_event` | Owner's rule: Orca's idle is agent-reported, no equivalent; recommended |
| Fold scope | Subagent rows only | User, 2026-12-23: "Só subagentes dobram (Recomendado)". Keeps AD-020 / R-06 AT-33 (nested sessions always shown); departs from Orca's shared disclosure |
| Detail/age repaint | Own entity per row | SR-34 without a sidebar rebuild |
| Row title weight | Never semibold from a subagent | AD-007: only the session needing the user |
