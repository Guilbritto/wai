# Familiar resumes its chat session

## Why

The Familiar keeps its chat session (the one answering `@<name>`) only in memory. After every wai restart, the first `@` message opens a new hidden session and the old one stays open forever. On 2026-12-14 this piled up hidden chat sessions until wai's eager restore froze the Mac; after the cleanup, 7 of the 14 open sessions were Familiar chats.

## Goal

One chat session that survives restarts. Non-goals: turning the Familiar into an orchestrator with subagents; refreshing the brief (mood, PRs, level) on every message; changing fix or task sessions, which already close themselves.

## Approaches

- **Resume the chat (picked):** adopt the last chat on start, close the leftovers. Small, keeps the conversation's context and "Abrir sessão".
- Orchestrator with subagents: dropped; loses watching or taking over a fix, and subagents exist only in Claude Code.
- Only close the leftovers on start: dropped; every restart would lose the chat's context.

## Design (wai-familiar 0.16.2, no wai change)

1. On start, the chat is the last entry of `pet.json` `chats`.
2. On start, the other entries of `chats` get `sessions/close`. wai closes only hidden, idle sessions the Familiar opened, so one the owner showed stays; errors are ignored.
3. The `sessions/read` probe before each `@` message stays: wai answers `sessions/prompt` with null even for a session it does not have (it drops the prompt), so the probe is the only way to learn the chat is gone. A probe that errors with `... is not loaded yet ...` (a restored, unloaded session, wai with lazy restore) counts as alive: the Familiar sends `sessions/prompt`, and wai loads the session and sends after the replay. Any other probe error (`No open session ...`) opens a new chat, as today.
4. The answer is the last agent text after the last user item of the transcript, instead of counting from the item total the probe gave (an unloaded session's probe gives no total).

## Left to the builder

Tests in `chat_test.go`.
