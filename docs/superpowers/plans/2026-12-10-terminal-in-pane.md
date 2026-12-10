# Claude in the terminal, in the session's pane — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** "Continue in terminal" turns the session's own pane into a terminal running `claude --resume`, keeping the session in the sidebar; "Continue in chat" turns it back.

**Architecture:** the terminal belongs to the `ChatSession` (`terminal: Option<(Entity<TerminalView>, Subscription)>`). While it is set, the session renders the terminal instead of the chat, so panes, splits, drag, hide, show and focus keep working unchanged. The workspace does the agent side (close the chat in the agent before, wait for `claude` to exit and `load` after) and the bottom panel loses its Claude handling.

**Tech Stack:** Rust, GPUI (`gpui_kit`), `wai-terminal` via `crate::terminal_view::TerminalView`, serde state in `wai-settings`.

**Spec:** `docs/superpowers/specs/2026-12-10-terminal-in-pane-design.md`

## Global Constraints

- Work in this worktree (`.claude/worktrees/terminal-pane`, branch `feat/terminal-pane`), with its own `target/`. Never point `CARGO_TARGET_DIR` at another checkout.
- Every cargo command: `export PATH="$HOME/.cargo/bin:$PATH" CEF_PATH=$HOME/.local/share/cef`.
- Before the first `cargo test -p wai`, run `cargo build --workspace --bins` once: the tests use the fake agent binary.
- Run tests with `-- --test-threads=4`. A full parallel run can hang in `git::run` on this Mac.
- Tests that use `/bin/cat` as the shell are `#[cfg(unix)]`, like the existing switch tests.
- Commits use `feat:` / `fix:` / `test:` / `refactor:` with no scope and no `Co-Authored-By`. Run `cargo fmt --all` before each commit.
- The switch stays Claude-only. Both entry points are gated on `agent == "claude"` today: the prompt bar's `to-terminal` button and the sidebar's "Continue in terminal" menu item.
- Copy, verbatim: button label and aria label `Continue in chat`, id `terminal-to-chat`, icon `Lucide::MessagesSquare`. The sidebar glyph's aria label is `In the terminal`.

## Review Focus

1. Esc pressed in the pane's terminal reaches Claude Code, which uses it to interrupt. It must not hit the chat's `CancelTurn`: the terminal-mode root has no `"ChatSession"` key context. (Task 1 test.)
2. ⌘W in the pane's terminal hides the pane like ⌘W in a chat. The session stays open, Claude keeps running, and no bottom-panel tab closes. (Task 2 test.)
3. An extension prompt (`ExtEvent::Prompt`, Familiar's `prompt_session`) for a session in the terminal is dropped. It must not be sent through the closed chat, which would fork the conversation. (Task 1 test: `send_text` returns false.)
4. A session in the terminal counts as not working for close and quit: `busy()` is false and `status()` is `Idle`. Closing its row asks nothing. (Task 1 and Task 2 tests.)
5. A session restored in the terminal but shown in no pane still has its shell running Claude right after restore, before any focus. (Task 4 test.)

---

### Task 1: The session's terminal mode

**Files:**
- Modify: `crates/wai/src/terminal_view.rs` (`activate`, `refresh`, a new event)
- Modify: `crates/wai/src/chat/view.rs` (field, methods, `ChatEvent::ContinueInChat`, `focus`, `status`, `busy`, tests)
- Modify: `crates/wai/src/chat/input.rs:504` (`send_text`)
- Modify: `crates/wai/src/chat/render.rs:~930` (terminal-mode root)

**Interfaces:**
- Produces, in `terminal_view.rs`:
  - `pub struct TerminalExited;` with `impl EventEmitter<TerminalExited> for TerminalView`, emitted from `refresh` when `exited`.
  - `pub fn ensure_started(&mut self, cx: &mut Context<Self>)`: starts the shell if none runs. `activate` becomes `ensure_started` plus the focus.
- Produces, in `ChatSession`:
  - `pub(crate) fn open_terminal(&mut self, shell: Option<String>, cx: &mut Context<Self>)`: a `TerminalView::new(shell, self.cwd.clone())` that is started at once (`ensure_started`, so it runs even in no pane). It types `crate::workspace::resume_command(&self.cwd, &self.id)` plus `"\r"` and subscribes to `TerminalExited`, which emits `ChatEvent::ContinueInChat`.
  - `pub(crate) fn take_terminal(&mut self, cx: &mut Context<Self>) -> bool`: drops the subscription first, then `stop()`s the shell. Returns whether there was a terminal.
  - `pub fn in_terminal(&self) -> bool`
  - `pub(crate) fn terminal_view(&self) -> Option<&Entity<TerminalView>>` (tests and the workspace)
  - `ChatEvent::ContinueInChat`
  - While in the terminal: `status()` returns `&TurnState::Idle`, `busy()` returns false, `send_text` returns false and sends nothing, and `focus` activates the terminal instead of the prompt box.

- [ ] **Step 1: Write the failing tests** in `chat/view.rs` `mod tests`, using the existing `open`, `fake_settings`, `start_session` and `turn` helpers, all `#[cfg(unix)]`:

```rust
/// In the terminal the pane draws the terminal and its "Continue in chat", not the chat.
fn the_terminal_takes_the_chats_place(cx) {
    // start_session + turn, then session.update(|s, cx| s.open_terminal(Some("/bin/cat".into()), cx))
    // render_frame: window.try_find_by_label("Continue in chat").is_some()
    // the prompt box is gone: window.try_find(("to-terminal")) is none (no prompt bar drawn)
    // wait_until the terminal's rows show "claude --resume 'fake-1'" twice (cat echoes after Enter)
    // s.in_terminal() && !s.busy() && matches!(s.status(), TurnState::Idle)
    // !s.send_text("hi", cx)   // Review Focus 3
}

/// Esc goes to the terminal, not to the chat's CancelTurn (Review Focus 1).
fn escape_reaches_the_terminal(cx) {
    // open_terminal with /bin/cat, focus the session (s.focus), simulate_keystrokes("escape a enter")
    // wait_until the terminal rows contain "^[a" (the tty echoes ESC as ^[)
}

/// The shell exiting asks to go back to the chat; taking the terminal does not.
fn an_exited_shell_asks_for_the_chat(cx) {
    // subscribe to the session's ChatEvent and count ContinueInChat
    // open_terminal with /bin/cat, terminal.type_text("\u{4}") (EOF ends cat): count == 1
    // open_terminal again, take_terminal(cx) == true, wait 300 ms of real time: count still 1
    // !s.in_terminal()
}
```

- [ ] **Step 2: Run them and check they fail**

Run: `cargo test -p wai chat::view::tests::the_terminal_takes -- --test-threads=4` (and the other two by name)
Expected: they do not compile (`open_terminal` not found).

- [ ] **Step 3: Implement.** Add the `terminal_view.rs` event and `ensure_started`, then the `ChatSession` field and methods above. In `render.rs`, when `self.terminal` is set, return a different root:
  - It has **no** `key_context("ChatSession")` and none of the chat's actions or drop handler.
  - It does have `.on_action(|_: &crate::app::CloseTerminal, ..| cx.emit(ChatEvent::Hide))`, so ⌘W hides the pane.
  - Its layout: `self.in_split.then(|| self.render_header(cx))`, then a 32 px strip on `terminal_view::ground(cx)` holding, right-aligned, the "Continue in chat" button (emits `ContinueInChat`), then the terminal view at `flex_1().min_h_0()`.
  - The button's style is the one `terminals.rs::chat_button` uses today.

- [ ] **Step 4: Run the three tests and the existing chat tests**

Run: `cargo test -p wai chat:: -- --test-threads=4`
Expected: all pass.

- [ ] **Step 5: Commit**: `feat: let a chat session show Claude Code in a terminal in its place`

---

### Task 2: Switch in place from the workspace

**Files:**
- Modify: `crates/wai/src/workspace.rs` (`continue_in_terminal` ~3131, `end_session` ~3095, the `ChatEvent` match ~1419, the switch tests ~8083–8165)
- Modify: `crates/wai/src/terminals.rs`. Delete `TerminalTab::claude`, `chat_button` and its use in the strip, `resume_in_terminal` and `continue_in_chat`.

**Interfaces:**
- Consumes: Task 1's `open_terminal`, `take_terminal`, `in_terminal`, `terminal_view` and `ChatEvent::ContinueInChat`.
- Produces:
  - `Workspace::continue_in_terminal(&mut self, session: &Entity<ChatSession>, window, cx)` keeps its name and its busy confirm, but runs `to_terminal` instead of `end_session` + `resume_in_terminal`.
  - `fn to_terminal(&mut self, session, window, cx)`, private: `stop()`, `self.ended.insert(id, now)`, `close_in_agent(agent, id)`, `session.open_terminal(self.shell.clone())`, `save_state`. If the session is in the focused pane, `focus_pane`. The session stays in `sessions` and in its pane.
  - `pub(crate) fn continue_in_chat(&mut self, session: &Entity<ChatSession>, window, cx)`: `take_terminal`, then the existing up-to-3 s wait on `crate::elsewhere::named_by` (moved from `terminals.rs`), then `session.load(false)` on the same entity, then `save_state`.
  - `end_session` calls `take_terminal` first.

- [ ] **Step 1: Rewrite the tests** in `workspace.rs`. Use the existing `fake_claude`, `closes_file`, `closed`, `terminal_shows`, `menu_item`, `click` and `start_now` helpers.
  - `continue_in_terminal_keeps_the_session_and_runs_the_resume`, the renamed old test. After the menu item: `sessions.len() == 1`, the pane at `focused_pane` still holds that session, `!terminal_visible`, `terminals.is_empty()`, the agent close file shows `fake-1`, and the session's terminal shows `claude --resume 'fake-1'` twice.
  - `the_prompt_bar_and_the_pane_switch_a_conversation_back_and_forth`, the renamed old test. Click `to-terminal`, wait for `in_terminal()` and the resume line, then click `terminal-to-chat`. Wait until it is `!in_terminal()`, the same entity is `sessions[0]`, its pane is unchanged and `model.items` is not empty again. Assert `sessions.len() == 1` and `!terminal_visible`.
  - `closing_the_terminal_pane_keeps_claude_running` (Review Focus 2). Open a bottom terminal first (`NewTerminal`), then switch the session to the terminal and focus it. `simulate_keystrokes("secondary-w")` leaves the session in `sessions` but in no pane, its terminal `has_shell()`, and `terminals.len() == 1`. Clicking its Open row (`("open", 0usize)`) shows it again with `in_terminal()`.
  - `closing_a_session_in_the_terminal_ends_its_shell` (Review Focus 4). Switch, take a handle on the terminal view, then `click_close(cx)`. Expect `!asked(cx)`, `sessions.is_empty()` and `!terminal.has_shell()`.
  - Keep `continue_in_terminal_is_only_for_claude` and `resume_command_quotes_the_folder_and_id` as they are.

- [ ] **Step 2: Run them and check they fail**

Run: `cargo test -p wai workspace::tests::continue_in_terminal -- --test-threads=4`
Expected: FAIL, because the session leaves `sessions`.

- [ ] **Step 3: Implement** `to_terminal`, the new `continue_in_terminal` body, `continue_in_chat`, the `ChatEvent::ContinueInChat => return this.continue_in_chat(session, window, cx)` arm and the `end_session` change. Then delete the bottom-panel Claude code in `terminals.rs`.

- [ ] **Step 4: Run the workspace and terminal tests**

Run: `cargo test -p wai workspace:: terminals:: -- --test-threads=4`
Expected: all pass.

- [ ] **Step 5: Commit**: `feat: continue a Claude conversation in the terminal in its own pane`

---

### Task 3: The sidebar row of a session in the terminal

**Files:**
- Modify: `crates/wai/src/sidebar.rs` (`open_row` ~1728, the by-state slot in `render_sessions` ~786, a new `terminal_glyph` next to `draft_glyph` ~2256)

**Interfaces:**
- Consumes: `ChatSession::in_terminal()`.
- Produces: `pub(crate) fn terminal_glyph(cx: &App) -> Div`, the ring glyph with `Lucide::SquareTerminal`, in the style of `draft_glyph`. The row's glyph wrapper carries `aria_label("In the terminal")`.

- [ ] **Step 1: Write the failing test** `a_session_in_the_terminal_sits_in_done_with_a_terminal_mark`. Use `fake_claude`, then send a turn and switch. Assert `window.try_find_by_label("In the terminal").is_some()`, and that the row is under the Done section: the existing section test pattern with id `sec-done`.

- [ ] **Step 2: Run it and check it fails.** Run: `cargo test -p wai sidebar::tests::a_session_in_the_terminal -- --test-threads=4`. Expected: FAIL, no label.

- [ ] **Step 3: Implement.** `open_row` uses `terminal_glyph` while `s.in_terminal()`. The Done slot follows from `status()` being `Idle`. Check it, and only add an explicit `in_terminal()` arm if needed.

- [ ] **Step 4: Run** `cargo test -p wai sidebar:: -- --test-threads=4`. Expected: all pass.

- [ ] **Step 5: Commit**: `feat: mark a session that continues in the terminal in the sidebar`

---

### Task 4: Survive a restart in the terminal

**Files:**
- Modify: `crates/wai-settings/src/lib.rs:669` (`OpenSession`)
- Modify: every `OpenSession { .. }` literal (14, mostly tests): add `terminal: false, title: None`.
- Modify: `crates/wai/src/workspace.rs` (`save_state`'s `open_sessions` map ~1170, `restore` ~1020, a `fake_claude_at` test helper)

**Interfaces:**
- Produces, on `OpenSession`:
  - `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub terminal: bool`
  - `#[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>`. It is saved only for a session in the terminal: a chat gets its title back from its load.
- `restore`: for `saved.terminal`, set `s.model.title = saved.title` and call `s.open_terminal(self.shell.clone())` instead of `s.load(true)`. Do not call `close_in_agent`: the session was never loaded.
- Test helper: `fake_claude_at(cx, flag, state: Option<PathBuf>)`; `fake_claude` calls it with `None`.

- [ ] **Step 1: Write the failing tests**
  - In `wai-settings`: `open_session_without_terminal_fields_loads`. A JSON `OpenSession` with neither field deserializes with `terminal == false` and `title == None`, and one with `terminal: false` serializes without the `terminal` key.
  - In `workspace.rs`: `a_session_in_the_terminal_comes_back_in_the_terminal` (Review Focus 5). With `fake_claude_at` and a temp `state.json`: start, turn, switch. `AppState::load` has `open_sessions[0].terminal` and `title == Some(<the session's shown title>)`. Then `open_at` a second workspace on the same path, with the same fake-claude settings and shell `/bin/cat`, and `restore`. Expect `sessions.len() == 1`, `in_terminal()`, the terminal `has_shell()` before any focus, it shows `claude --resume 'fake-1'`, and the open row's title equals the saved title.

- [ ] **Step 2: Run them and check they fail.** Run `cargo test -p wai-settings open_session_without` and `cargo test -p wai workspace::tests::a_session_in_the_terminal_comes_back -- --test-threads=4`. Expected: FAIL, no field.

- [ ] **Step 3: Implement** the fields, the literals, `save_state` (`terminal: s.in_terminal()`, `title: s.in_terminal().then(|| s.model.shown_title()).flatten()`) and `restore`.

- [ ] **Step 4: Run everything**

Run: `cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace -- --test-threads=4`
Expected: fmt is clean, clippy has no warnings, all tests pass.

- [ ] **Step 5: Commit**: `feat: reopen a session in the terminal after a restart`
