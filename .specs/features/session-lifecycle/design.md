# Session Lifecycle Design

**Spec**: `.specs/features/session-lifecycle/spec.md`
**Status**: Approved - 2026-12-18 - user: "Aprovado"

---

## Approaches

| Approach | Trade-off | Verdict |
| --- | --- | --- |
| **A. The lifecycle lives on the session** (`ChatModel.lifecycle`), changed in the funnel every state change already passes through (`ChatSession::update_model`); the workspace owns the timer, the state file and the extension event | One place sees every trigger (approval, question, error, message); the chat view reads it for the banner and the placeholder; persisted beside `name` | **Chosen** |
| B. A side map in the workspace (`HashMap<EntityId, Lifecycle>`, like `hidden`) | The chat view (banner, placeholder) would need it pushed in; a message sent into a turn reaches the workspace by no event today | Rejected |
| C. A global lifecycle store | A second source of truth for one field per session | Rejected |

## Architecture Overview

```mermaid
flowchart TD
    U[Row menu, ⌘E, banner, Custom dialog] -->|set_lifecycle| CS[ChatSession]
    A[Agent: permission, question, error] --> UM[ChatSession::update_model]
    M[User or extension message: push_user, push_steered] --> UM
    UM -->|state became NeedsYou or Error, or a message: wake| CM[ChatModel.lifecycle]
    CS --> CM
    T[Workspace wake loop, every 30 s, wall clock] -->|until passed: wake| CS
    CM -->|ChatEvent::LifecycleChanged| W[Workspace]
    W --> S[save_state: OpenSession fields]
    W --> E[event/session_state with lifecycle]
    W --> SB[Sidebar sections, badge, rows]
    CM --> TB[Topbar status]
    CM --> IN[Inspector: Why It Needs You, Snoozed]
    CM --> CV[Chat view: banner, placeholder]
```

Every rule a user sees (placement, order, badge count, row words, preset times, time words, wake) runs in Rust that `#[gpui_kit::test]` and plain `#[test]` reach: pure functions in `lifecycle.rs` and `sidebar.rs`, and the workspace in its window tests.

---

## Code Reuse Analysis

| Component | Location | How to use |
| --- | --- | --- |
| `ChatSession::update_model` | `chat/view.rs:1038` | Already diffs `state` and emits `StateChanged`; add the wake and the `LifecycleChanged` emit there |
| `ChatModel::push_user`, `push_steered` | `chat/model.rs:402,413` | Wake: a new message |
| `ChatModel::on_turn_ended` | `chat/model.rs:940` | Sets `plan_written` when `EndTurn` and `current_mode == "plan"` |
| `sidebar::Detail`, `detail`, `line_two`, `status_glyph` | `sidebar.rs:119,130,2378,2253` | Grow the variants; one `words(&Detail)` feeds row, topbar and inspector |
| `render_sessions` buckets and `section` | `sidebar.rs:783,925` | Five buckets instead of three; same `section` and fold keys |
| `render_rail` badge | `sidebar.rs:385` | Count NeedsYou or Error and lifecycle Active |
| `session_menu`, `item` | `sidebar.rs:1962,2473` | New items on top; `PopupMenu::submenu` (gpui-component `menu/popup_menu.rs:703`) for Snooze; `.action(Box::new(ToggleDone))` only to show ⌘E (the item's handler wins over the action, `popup_menu.rs:890`) |
| `close_session`, `end_session` | `workspace.rs:3805,3214` | Archive is `close_session`; only the words change |
| `save_state`, `restore` | `workspace.rs:1274,1094` | Write and read the new `OpenSession` fields |
| `HostEvent::SessionState`, `ListSessions` | `wai-ext/src/host.rs:187`, `workspace.rs:2229` | Add `lifecycle`, `snoozed_until` |
| `campo::toast::done` + `Below` | `campo.rs:270-311` | The Undo toast; `.autohide(true)` after `.below` |
| `campo::alert`, `confirm` | `workspace.rs:3780` | Archive confirm words |
| `agents_view::section`, `fact` | `agents_view.rs:367,384` | Why It Needs You, Snoozed |
| `DatePickerState::time_precision`, `set_date_time` | gpui-component `time/date_picker.rs:269,329` | Custom…: one picker with date and time |
| `changed_files` | `chat/edits.rs:360` | "Finished, N files changed" |
| chrono `Local` | already a dependency of `crates/wai` | Presets and time words |

### Integration Points

| System | Integration method |
| --- | --- |
| State file (`state.json`) | Three optional fields on `OpenSession`; absent means Active (older files load) |
| Extension host | `event/session_state` and `sessions/list` carry two more fields; API 1.24 → 1.25 |
| Keymap | `secondary-e` → `ToggleDone`, Workspace context (`app.rs:85`); unused today |

---

## Components

### `lifecycle.rs` (new, pure)

- **Purpose**: The lifecycle type and every rule about time that needs no window.
- **Location**: `crates/wai/src/lifecycle.rs`
- **Interfaces**:
  - `enum Lifecycle { Active, Snoozed { until: i64, at: i64 }, Done }` (Unix seconds)
  - `enum Preset { Hour, Evening, Tomorrow, Monday }`; `fn preset_until(p, now: DateTime<Local>) -> Option<DateTime<Local>>` (`None`: Evening at or after 18:00)
  - `fn custom_ok(at, now) -> bool` (at least 60 s ahead)
  - `fn row_until(until, now) -> String` "Until tomorrow, 9:00"; `fn banner(until, now)` "Snoozed until tomorrow at 9:00."; `fn topbar(until, now)` "Snoozed until 9:00" or "Snoozed until tomorrow"; `fn snoozed_on(at, now)` "Today, 16:20"
  - `fn restored(l: Lifecycle, now) -> Lifecycle` (a passed `until` is Active)
  - `fn name(&Lifecycle) -> &'static str` (`active`, `snoozed`, `done`)
- **Dependencies**: chrono
- **Reuses**: nothing; pure functions, `#[test]` each

### `ChatModel` and `ChatSession` (changed)

- **Purpose**: Hold the lifecycle and wake it.
- **Interfaces**:
  - `ChatModel.lifecycle: Lifecycle`, `ChatModel.lifecycle_rev: u32` (bumped on each change; Undo compares it), `ChatModel.plan_written: bool`
  - `ChatModel::set_lifecycle(l)`; `push_user` and `push_steered` set Active
  - `update_model`: when `state` changed into `NeedsYou` or `Error`, set Active; when `lifecycle_rev` changed, emit `ChatEvent::LifecycleChanged`
  - `ChatSession::set_lifecycle(l, cx)` for the workspace and the banner
  - Render: the snooze banner above the list while Snoozed; composer placeholder "A new message wakes this session"
- **Dependencies**: `lifecycle.rs`
- **Reuses**: `update_model`'s state diff. Loading a session sets `Working`, never `NeedsYou`, so opening a snoozed session does not wake it.

### Sidebar (changed)

- **Purpose**: Sections, rows, menu, badge.
- **Interfaces**:
  - `fn place(s: &ChatSession) -> Bucket` (`Needs`, `Working`, `Active`, `Snoozed`, `Done`), pure and tested
  - `Detail` gains `Edit { who, file }`, `Approval { who, title }`, `Question { who, text }`, `Finished(usize)`, `PlanWritten`, `MarkedDone`, `Until(String)`; `fn words(&Detail) -> String`
  - `session_menu(menu, workspace, session, window, cx: &mut Context<PopupMenu>)`: Snooze ▸, Wake Now (snoozed), Mark as Done / Mark as Active ⌘E, Archive, separator, Open to the Side, Rename…, then today's items
  - Snoozed sorted by `until`; fold keys `active`, `snoozed`, `done`
- **Reuses**: `section`, `open_row`, `line_two`, `status_glyph`, `item`

### Workspace (changed)

- **Purpose**: Actions, the toast, the wake loop, persistence, extensions.
- **Interfaces**:
  - `ToggleDone` action (⌘E) on the focused pane's session
  - `fn mark_done(&mut self, session, window, cx)` with the Undo toast; `fn snooze(&mut self, session, until: i64, cx)`; `fn wake(&mut self, session, cx)`; `fn custom_snooze(&mut self, session, window, cx)` (the dialog)
  - Wake loop: spawned once in `Workspace::new`, every 30 s compares `SystemTime::now()` with each `until` (wall clock, so a sleep in between counts)
  - `ChatEvent::LifecycleChanged` → `save_state` and `event/session_state`
- **Reuses**: `close_session`, `confirm`, `save_state`, `restore`, `campo::toast`

### Topbar and inspector (changed)

- **Topbar**: the status reads `words(detail)`; Snoozed reads `lifecycle::topbar`, Done "Marked as done".
- **Inspector**: "Why It Needs You" while NeedsYou or Error (row words as a sentence, then "<agent> waits for your answer."; an error shows its text); "Snoozed" with the facts "Snoozed" and "Early for".

### Extension API 1.25 (changed)

- `HostEvent::SessionState { …, lifecycle: String, snoozed_until: Option<i64> }`; `sessions/list` entries carry the same; `docs/extensions.md`; pins in `wai-ext/src/manifest.rs:180`, `wai-ext/tests/manifest.rs`, `wai-ext/tests/host.rs`.

---

## Data Models

```rust
// wai-settings OpenSession: three optional fields, skipped when default.
#[serde(default, skip_serializing_if = "std::ops::Not::not")]
pub done: bool,
#[serde(default, skip_serializing_if = "Option::is_none")]
pub snoozed_until: Option<i64>,
#[serde(default, skip_serializing_if = "Option::is_none")]
pub snoozed_at: Option<i64>,
```

Allowed moves: Active → Snoozed, Done; Snoozed → Active, Done, Snoozed (replaces); Done → Active, Snoozed; any → archived (ended).

---

## Error Handling Strategy

| Error scenario | Handling | User impact |
| --- | --- | --- |
| State file from an older wai | Missing fields deserialize to Active | None |
| `snoozed_until` already passed at launch | `lifecycle::restored` gives Active | Session shows in its status section |
| Custom moment less than 60 s ahead | Snooze button disabled | Cannot confirm |
| Undo after another change | `lifecycle_rev` differs: no-op | Session stays as is |
| A snoozed session fails to load when opened | The load error is an error: it wakes | Shows in Needs You |

---

## Risks & Concerns

| Concern | Location (file:line) | Impact | Mitigation |
| --- | --- | --- | --- |
| `load` sets `Working` while replaying | `chat/view.rs:1286` | Treating Idle→Working as "turn start" would wake every snoozed session the user opens | Wake only on `push_user`/`push_steered` and on a change into NeedsYou or Error |
| Large files (`workspace.rs` 10.7k lines, `sidebar.rs` 3.7k) | both | Merge pain, slow review | New rules live in `lifecycle.rs`; edits in the big files stay call sites |
| The menu shows ⌘E only if the binding resolves from the menu's focus | gpui-component `popup_menu.rs:1169` | Shortcut missing in the menu | Test asserts the label; fall back to an `ElementItem` with the text "⌘E" |
| An endless timer loop in tests | `Workspace::new` | `run_until_parked` could spin | `background_executor().timer` only fires when a test advances the clock |
| Errors land in Done today | `sidebar.rs:789` | Existing tests may assert that | Update them: error is Needs You (LIFE-05) |
| `End session` words in tests and the screenshot demo | `workspace.rs:3818`, `app.rs:622`, `sidebar.rs:1867` | Old label asserted | Rename with the tests |

---

## Tech Decisions

| Decision | Choice | Rationale |
| --- | --- | --- |
| Sessions in a work area | Stay in their area, with their lifecycle words; they do not move to Snoozed or Done | An area is a layout of panes on screen; moving a row out would hide a pane's session from the list that draws the layout. Spec LIFE-03/LIFE-04 say "outside a work area" |
| A message sent into a running turn | Wakes too | The placeholder promises "A new message wakes this session" |
| "Plan written" | A flag set when the turn ends in plan mode | Reading the mode at draw time would change the row when the user switches mode later |
| Wake check period | 30 s | Meets "within 60 s" with margin |
| Custom… | One `DatePicker` with `time_precision` | gpui-component draws date and time in one field |
