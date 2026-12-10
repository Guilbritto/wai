# Claude in the terminal, in the session's own pane

## Intent

The owner wants a Claude conversation running in the terminal to look the way Orca shows it:
the terminal takes the chat's place, as big as the chat was. Today the prompt bar's terminal
button (v0.40.0) ends the chat and runs `claude --resume <id>` in a tab of the bottom terminal
panel, and the session leaves the sidebar until that tab's "Continue in chat" brings it back.

## Goals

- "Continue in terminal" (the prompt bar's button and the sidebar menu item) keeps the session
  where it is: same sidebar row, same pane. The pane shows a terminal running Claude Code on
  that conversation instead of the chat. With one pane, that is the whole main area.
- "Continue in chat" turns the same pane back into the chat of the same conversation.
- A session in the terminal behaves like any other open session: it can be hidden, shown again
  from its row, dragged to another pane, and it survives a restart in the terminal.

## Non-goals

- Starting a new session directly in the terminal (later, if the owner asks).
- Reading Working / Needs You from the terminal: the pty can't tell them apart. A terminal
  session's row sits under Done with a terminal mark.
- Other agents: the switch stays Claude-only, as today.
- Moving a plain bottom-panel shell into a pane.

## Approaches

- **A, picked by the owner:** the session switches mode in place. Its pane draws the terminal
  instead of the chat; the session stays in `sessions` and in the sidebar.
- B: a terminal pane kind of its own (Zed's center terminal). The session still leaves the
  sidebar, so showing something else in that pane loses the way back.
- C: maximize the bottom panel over the panes (VS Code). Cheapest, but it covers every split
  and the session still leaves the sidebar.

## Behavior

- **To the terminal:** the same busy confirm as today. Then the chat's turn stops and the agent
  closes the session (as `end_session` does: `stop`, `close_in_agent`, `ended`), but the
  session entity stays open and in its pane. The pane gets a new terminal in the session's cwd
  that types `claude --resume <id>` plus Enter, and takes the focus.
- **The pane in terminal mode:** a thin strip on top with the "Continue in chat" button (and,
  in a split, the title as the drag grip and the close-pane ×, like the chat's header), then
  the terminal filling the rest. A lone pane keeps its title in the toolbar, as the chat does.
- **Back to the chat:** "Continue in chat" drops the terminal (the shell's hangup ends Claude),
  waits until no `claude` process names the conversation (the existing up-to-3-s wait), then
  loads the conversation into the chat of the same session, same pane, same sidebar slot.
- **The shell exits** (the user typed `exit`): the pane goes back to the chat the same way.
- **Hiding the pane** or showing another session in it: the terminal keeps running in the
  background; clicking the row shows it again, still in the terminal.
- **Closing the session** (its row's ×): drops the terminal too, which ends Claude. No question
  (the pty can't tell whether Claude is mid-turn), as the current "Continue in chat" does.
- **Restart:** `OpenSession` records that the session was in the terminal
  (`#[serde(default)]`, so old state files load). Restore opens the terminal with the resume
  command instead of loading the chat.
- **The bottom panel** goes back to plain shells only: `TerminalTab::claude` and its strip's
  "Continue in chat" are removed, since the switch no longer goes there.

## Left to the builder

- Where the terminal lives: a `Workspace` map keyed by the session's entity id (as `browsers`
  is) or a field on `ChatSession`.
- How "back to the chat" reloads in place: reset and `load` the same entity, or swap a fresh
  `loading_session` into the same index of `sessions` and the same pane.
- Rewrite the existing `continue_in_terminal_*` and "Continue in chat" tests for the pane; keep
  them `#[cfg(unix)]` as today.
