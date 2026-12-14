# Familiar Resumes Its Chat Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Familiar keeps one chat session across wai restarts instead of opening a new hidden one each time.

**Architecture:** On `initialize`, after `load()`, the chat adopts the last entry of `st.Chats` and closes the others. The probe before each `@` message treats wai's "not loaded yet" error as alive and prompts. The answer becomes the last agent text after the last user item, so `chat.from` goes away.

**Tech Stack:** Go (extension `extensions/wai-familiar`), Go 1.27 via mise: `unset GOROOT; export PATH="$HOME/.local/share/mise/installs/go/1.27/bin:$PATH" GOTOOLCHAIN=local`.

**Spec:** `docs/superpowers/specs/2026-12-14-familiar-resume-chat-design.md`

## Global Constraints

- No wai (Rust) change; only `extensions/wai-familiar`.
- Version 0.16.2 in `wai-extension.toml` and `mcp.go` `petVersion`.
- Commits `chore:` (extensions never trigger a wai release), no scope, no Co-Authored-By.
- wai's probe errors: unloaded `Session <agent> <id> is not loaded yet: it loads when shown or prompted`; gone `No open session <agent> <id>`.

## Review Focus

- A restart with an empty `chats`: no close, no adoption, first `@` opens a session (TestFirstMessageOpensABackgroundSession covers it).
- A leftover the owner showed: wai refuses the close ("is not hidden"); the Familiar ignores the error and does not retry next start (it trims `chats` to the adopted one).
- Adopted chat gone (closed by the owner while wai was off): probe gets `No open session`, a new chat opens with the brief (TestClosedSessionOpensANewOne).
- An answer page holding an older turn's agent text and no agent text after the last user item: bubble is `chat_done`, not the old answer.

---

### Task 1: Resume the last chat on start and close the leftovers

**Files:**
- Modify: `extensions/wai-familiar/chat.go` (new `chatResume`)
- Modify: `extensions/wai-familiar/main.go:556` (call it right after `s.load()`)
- Test: `extensions/wai-familiar/chat_test.go`

**Interfaces:**
- Produces: `func (s *server) chatResume()`: sets `s.chat.agent, s.chat.session` from the last `st.Chats` entry (`agent\x00session`), sends `sessions/close {agent, session}` with `pendingCall{}` for every other entry, sets `st.Chats` to just the last, saves. No-op when `st.Chats` is empty. A `sessions/close` answer for the chat falls through `answered`'s switch and is ignored.

- [ ] **Step 1: Write the failing test** `TestRestartResumesTheLastChat`: `dir := t.TempDir()`; `h := start(t, dir)`; `h.action("hatch")`; `h.s.st.Chats = []string{"claude\x00a", "claude\x00b", "claude\x00c"}`; `h.s.save()`; `h2 := start(t, dir)`. Assert: `h2.init` holds exactly two `sessions/close`, params `{agent:"claude",session:"a"}` and `{…"b"}`; `h2.s.st.Chats` equals `["claude\x00c"]`; `probe := find(h2.mention("oi"), "sessions/read")` has `session == "c"`, `limit == 1`, and that mention sent no `sessions/open`.
- [ ] **Step 2: Run** `go test -run TestRestartResumesTheLastChat ./...` in `extensions/wai-familiar`. Expected: FAIL (no close, mention opens a session).
- [ ] **Step 3: Implement** `chatResume` in `chat.go` and call it in `main.go` after `s.load()`.
- [ ] **Step 4: Run** `go test ./...`. Expected: PASS (all).
- [ ] **Step 5: Commit** `git add extensions/wai-familiar && git commit -m "chore: the Familiar resumes its chat after a restart"`

### Task 2: Prompt an unloaded chat, answer from the last user item, version 0.16.2

**Files:**
- Modify: `extensions/wai-familiar/chat.go` (`chat` struct drops `from`; `chatRead`; `chatAnswer`; `answered` `sessions/open` case)
- Modify: `extensions/wai-familiar/mcp.go:12`, `extensions/wai-familiar/wai-extension.toml:3`
- Test: `extensions/wai-familiar/chat_test.go`

**Interfaces:**
- Consumes: Task 1's adopted chat.
- Produces: `func (s *server) chatAnswer(items []struct{ Kind, Text string })`: scans from the end, stops at the first `user` item; the first non-empty `agent` text is the answer, else `chat_done`. In `chatRead`, a failed probe whose error message contains `is not loaded yet` sends `sessions/prompt {agent, session, text: call.text}`; any other failed probe keeps today's path (clear the chat, `chatOut(call.text)`). A successful probe sends the prompt as today without noting a total.

- [ ] **Step 1: Write the failing tests**
  - `TestUnloadedChatIsPrompted`: `h := opened(t)`; `h.answer(...ok...)`; `probe := find(h.mention("de novo"), "sessions/read")`; reply with error `{"code":-32000,"message":"Session claude s1 is not loaded yet: it loads when shown or prompted"}`; assert a `sessions/prompt` with `session == "s1"` and `text` ending `de novo`, and no `sessions/open`.
  - `TestAnswerAfterALongTurn` second half: replace `h.s.chat.from = 448` with items `[{"kind":"agent","text":"Velha."},{"kind":"user","text":"oi"},{"kind":"tool","text":"x"}]`; expect `fallback["chat_done"][0]`. First half unchanged.
  - `TestBusyQueuesUpToFive`: drop the `chat.from != 4` check.
- [ ] **Step 2: Run** `go test -run 'TestUnloadedChatIsPrompted|TestAnswerAfterALongTurn' ./...`. Expected: FAIL (opens a new session; old answer shown).
- [ ] **Step 3: Implement** the `chatRead`/`chatAnswer` changes, remove `chat.from`, bump both versions to 0.16.2.
- [ ] **Step 4: Run** `go vet ./... && go test ./...`. Expected: PASS (all).
- [ ] **Step 5: Commit** `git add extensions/wai-familiar && git commit -m "chore: the Familiar prompts its restored chat, familiar 0.16.2"`

### Task 3: Release wai-familiar 0.16.2

- [ ] **Step 1:** Rebase on `origin/development` if it moved; push `HEAD:development` (fast-forward only).
- [ ] **Step 2:** Tag `wai-familiar-v0.16.2` on that commit and push the tag; wait for `extensions.yml` to finish green.
- [ ] **Step 3:** Update the wai-familiar entry of `extensions/index.toml` from the release's `index-entry.toml` (version, URLs, sha256); commit `chore: list wai-familiar 0.16.2 in the official index`; push to `development`, and to `main` only after the running wai release finishes (`main` must be an ancestor).
