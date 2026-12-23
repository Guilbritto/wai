# LESSONS - auto-maintained by scripts/lessons.py

> Machine-owned. Do NOT hand-edit. Changes are overwritten on the next `lessons.py` write.
> Canonical state lives in `.specs/lessons.json`. Edit lessons only via the script.
> promote_threshold=2 distinct features · window_days=45 · quarantine_threshold=2

## Confirmed (load these at Plan/Checks)

Corroborated across multiple features. Safe to apply as guidance.

### L-019 - Prove a criterion through the code path the app calls, not a helper nothing uses
- signal: `weak_test` · recurrence: 2 feature(s) · scope: `tests` · harmful: 0
- features: wai-login, worktree-lifecycle
- evidence: C9, C10 (tests) (+1 more)
- last seen: 2026-12-22T11:05:04Z

### L-029 - Compare against a literal expected value at a fixed clock, never against the function under test
- signal: `weak_test` · recurrence: 2 feature(s) · scope: `tests` · harmful: 0
- features: session-lifecycle, worktree-lifecycle
- evidence: verification.md F8 (C41) (tests) (+1 more)
- last seen: 2026-12-22T11:05:04Z

### L-032 - Take screen captures with the mockup's extensions and window size so environment rows do not hide real differences
- signal: `spec_deviation` · recurrence: 2 feature(s) · scope: `screenshots` · harmful: 0
- features: session-lifecycle, review-pane
- evidence: screens.md round 2 (C1 C2 C39 C40) (screenshots) (+1 more)
- last seen: 2026-12-19T19:04:54Z

### L-035 - Prove a disabled rule in every state the criterion lists, at the control the user clicks
- signal: `weak_test` · recurrence: 2 feature(s) · scope: `ui` · harmful: 0
- features: review-pane, worktree-lifecycle
- evidence: verification.md F3 (C64) (ui) (+1 more)
- last seen: 2026-12-22T11:05:04Z

## Candidates (under observation - do NOT load as guidance yet)

Seen once or not yet corroborated. Tracked, not trusted.

### L-001 - When matching a Host header against a configured URL, drop the scheme's default port on both sides.
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · scope: `extensions/wai-remoto` · harmful: 0
- features: remote-access
- evidence: EDGE-02 (extensions/wai-remoto)
- last seen: 2026-11-21T15:17:58Z

### L-002 - A client-side 'has a value' rule must use the same definition as the server's validator (blank text, non-finite numbers).
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `wai-mobile` · harmful: 0
- features: remote-access
- evidence: QST-07 (wai-mobile)
- last seen: 2026-11-21T15:17:58Z

### L-003 - On a stream reconnect, re-read every piece of state the stream keeps in step, not only the content.
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `wai-mobile` · harmful: 0
- features: remote-access
- evidence: REMO-09 (wai-mobile)
- last seen: 2026-11-21T15:17:58Z

### L-004 - A criterion that names a screen needs a widget/app test that checks the screen, not the store behind it.
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `wai-mobile` · harmful: 0
- features: remote-access
- evidence: C30 (wai-mobile)
- last seen: 2026-11-21T15:17:58Z

### L-005 - Validate display names with unicode.IsPrint, not unicode.IsControl, so line separators and invisible or bidi characters are refused
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `go-extensions` · harmful: 0
- features: escritorio
- evidence: office/rules.go:70 (OFC-63) (go-extensions)
- last seen: 2026-11-27T02:08:33Z

### L-006 - Count length limits in characters, not bytes, and test a multi-byte value
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `go-extensions` · harmful: 0
- features: escritorio
- evidence: server/config.go:38 (C16) (go-extensions)
- last seen: 2026-11-27T02:08:33Z

### L-007 - Validate user input before normalising it, or state the normalisation in the spec, and test through the real form action
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `go-extensions` · harmful: 0
- features: escritorio
- evidence: main.go:229 (C2) (go-extensions)
- last seen: 2026-11-27T02:08:33Z

### L-008 - Assert the exact user-facing message a criterion names, driven through the real loop, not a hand-built view
- signal: `weak_test` · recurrence: 1 feature(s) · harmful: 0
- features: escritorio
- evidence: client_test.go:185 (C4, C35)
- last seen: 2026-11-27T02:08:33Z

### L-009 - Prove a focus-gated input rule with the negative case before focus and through the host wiring to the wire params
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `panels` · harmful: 0
- features: escritorio
- evidence: ext_panel.rs:3170 (C27) (panels)
- last seen: 2026-11-27T02:08:33Z

### L-010 - Prove every bounded field with an at-limit and an over-limit pair, and every required field missing
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `panels` · harmful: 0
- features: escritorio
- evidence: panel.rs:1308 (C30, C25) (panels)
- last seen: 2026-11-27T02:08:33Z

### L-011 - Cap the product of size parameters that decides an allocation, not each parameter alone
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `panels` · harmful: 0
- features: escritorio
- evidence: ext_scene.rs:59 raster (panels)
- last seen: 2026-11-27T02:08:33Z

### L-012 - Time every state transition a latency criterion covers, not one of them
- signal: `weak_test` · recurrence: 1 feature(s) · harmful: 0
- features: escritorio
- evidence: e2e_test.go:85 (C41)
- last seen: 2026-11-27T02:08:33Z

### L-013 - Point each check's proof at a test in the layer the test matrix names for it
- signal: `weak_test` · recurrence: 1 feature(s) · harmful: 0
- features: escritorio
- evidence: office/map_test.go:61 (C43)
- last seen: 2026-11-27T02:08:33Z

### L-014 - Prove a drawing rule on the rendered elements, not on the helper that computes their positions
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `panels` · harmful: 0
- features: escritorio
- evidence: ext_scene.rs shared_tile_labels_stack (C44) (panels)
- last seen: 2026-11-27T02:08:33Z

### L-015 - Re-validate persisted settings on load with the same rules as the form before acting on them
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `go-extensions` · harmful: 0
- features: escritorio
- evidence: main.go:268-277 saved setup (go-extensions)
- last seen: 2026-11-27T02:08:33Z

### L-016 - Reject an optional field present with the wrong type when the docs promise it, and treat null as absent
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `panels` · harmful: 0
- features: escritorio
- evidence: panel.rs scene optional fields (panels)
- last seen: 2026-11-27T02:08:33Z

### L-017 - Read a GitHub gist file from its raw_url when the API marks it truncated
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `github-api` · harmful: 0
- features: wai-login
- evidence: verification.md finding 1 (gist.rs) (github-api)
- last seen: 2026-12-13T20:38:46Z

### L-018 - Strip user credentials from URLs before they leave the computer
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `sync` · harmful: 0
- features: wai-login
- evidence: verification.md finding 2 (store.rs recorded) (sync)
- last seen: 2026-12-13T20:38:46Z

### L-020 - A no-secrets-on-disk test must hand its folder to the code under test and scan for every secret
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: wai-login
- evidence: C11 (tests)
- last seen: 2026-12-13T20:38:46Z

### L-021 - Assert a user-visible message where the screen reads it, not on an intermediate value
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: wai-login
- evidence: C40 (tests)
- last seen: 2026-12-13T20:38:46Z

### L-022 - Fakes record every field the criterion fixes so the test can assert it
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: wai-login
- evidence: C25 (tests)
- last seen: 2026-12-13T20:38:47Z

### L-023 - Give every state a design adds its own criterion before building it
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · scope: `spec` · harmful: 0
- features: wai-login
- evidence: verification.md finding 8 (SYNC-07) (spec)
- last seen: 2026-12-13T20:38:47Z

### L-024 - Give test fixtures a display label that differs from their id so a test can tell which one is shown
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F1 (C70) (tests)
- last seen: 2026-12-18T18:43:02Z

### L-025 - Assert the rendered glyph for each variant, not only the variant name
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F2 (C55) (ui)
- last seen: 2026-12-18T18:43:02Z

### L-026 - Assert a timed UI event just before and just after its stated duration, not within a wide window
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F3 (C20) (ui)
- last seen: 2026-12-18T18:43:02Z

### L-027 - Test a menu through its rendered items: every item's exact label, order, enabled state and shortcut
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F4 F5 F6 (C14 C27-C30) (ui)
- last seen: 2026-12-18T18:43:02Z

### L-028 - Cover every state of a label mapping, not a sample of them
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F7 (C68) (ui)
- last seen: 2026-12-18T18:43:02Z

### L-030 - Assert absence before and presence after an action, by id
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F9 (C48) (tests)
- last seen: 2026-12-18T18:43:02Z

### L-031 - Assert a control's tooltip as well as its accessible label
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: session-lifecycle
- evidence: verification.md F10 (C49) (ui)
- last seen: 2026-12-18T18:43:02Z

### L-033 - Drive every input a criterion names, keys as well as clicks
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: review-pane
- evidence: verification.md F1 (C42, C43, C49) (ui)
- last seen: 2026-12-19T19:04:54Z

### L-034 - Pass git explicit format flags so user config cannot change the output a parser reads
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `git` · harmful: 0
- features: review-pane
- evidence: verification.md F2 (C21-C23) (git)
- last seen: 2026-12-19T19:04:54Z

### L-036 - Decide a file size limit from the file on disk, not from git's own threshold
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `git` · harmful: 0
- features: review-pane
- evidence: verification.md F4 (C70) (git)
- last seen: 2026-12-19T19:04:54Z

### L-037 - Remove pending user data only after the step that consumes it succeeds
- signal: `ac_gap` · recurrence: 1 feature(s) · harmful: 0
- features: review-pane
- evidence: verification.md F5 (C62)
- last seen: 2026-12-19T19:04:54Z

### L-038 - Drop a held async result whenever the view it was held for changes
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: review-pane
- evidence: verification.md F6 (REV-36) (ui)
- last seen: 2026-12-19T19:04:54Z

### L-039 - Write every exception the code makes into the criterion it refines
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · scope: `spec` · harmful: 0
- features: review-pane
- evidence: verification.md F7 (C7) (spec)
- last seen: 2026-12-19T19:04:54Z

### L-040 - Give every counted message its singular form in the criterion
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · scope: `spec` · harmful: 0
- features: review-pane
- evidence: verification.md F8 (C71) (spec)
- last seen: 2026-12-19T19:04:54Z

### L-041 - Write every line of text a dialog shows into its criterion
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · scope: `spec` · harmful: 0
- features: review-pane
- evidence: verification.md F9 (C66) (spec)
- last seen: 2026-12-19T19:04:54Z

### L-042 - Prove a rule on each path it covers, idle and busy, not one of them
- signal: `weak_test` · recurrence: 1 feature(s) · harmful: 0
- features: review-pane
- evidence: verification.md F10 (C35)
- last seen: 2026-12-19T19:04:54Z

### L-043 - Give fixtures distinct visible values so a wait cannot pass on the old screen
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: review-pane
- evidence: verification.md F11 (C18) (tests)
- last seen: 2026-12-19T19:04:54Z

### L-044 - Handle a drag's release anywhere, not only over its targets
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: review-pane
- evidence: verification.md F12 (REV-40) (ui)
- last seen: 2026-12-19T19:04:54Z

### L-045 - When a control takes its content's width, test it in the narrowest pane layout the app allows, or it spills out of the pane and stops taking clicks
- signal: `gate_fail` · recurrence: 1 feature(s) · scope: `ui-layout` · harmful: 0
- features: review-pane
- evidence: REV-81 / rev_switching_session_keeps_the_tab_or_falls_back (ui-layout)
- last seen: 2026-12-20T13:43:07Z

### L-046 - Assert a cut label by comparing its box with the same box at full width, not just that it stays inside its parent
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui-layout` · harmful: 0
- features: review-pane
- evidence: C81 / F13 (ui-layout)
- last seen: 2026-12-20T13:43:07Z

### L-047 - gpui tests run background tasks inline, so test a one-at-a-time guard by holding work in flight (a hand-set state or a delayed task) before the second call
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `gpui-tests` · harmful: 0
- features: commit-pr
- evidence: verification.md F1 (C103) (gpui-tests)
- last seen: 2026-12-21T09:58:42Z

### L-048 - Test a coalescing guard on both paths: calls inside the debounce window and calls while a run is in flight
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `coalescing` · harmful: 0
- features: commit-pr
- evidence: verification.md F2 (C23) (coalescing)
- last seen: 2026-12-21T09:58:42Z

### L-049 - Assert what crosses the boundary (the prompt sent, the label drawn, which extension receives the event), not only the end result
- signal: `weak_test` · recurrence: 1 feature(s) · harmful: 0
- features: commit-pr
- evidence: verification.md F5 (C67), F7 (C90), F8 (C119)
- last seen: 2026-12-21T09:58:42Z

### L-050 - In-memory state that decides a later transition is persisted or rebuilt at launch, and tested across a relaunch
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `state` · harmful: 0
- features: commit-pr
- evidence: verification.md F3 (C111) (state)
- last seen: 2026-12-21T09:58:42Z

### L-051 - Test every failure mode a fallback covers (timeout, error, unparseable reply), not one
- signal: `ac_gap` · recurrence: 1 feature(s) · harmful: 0
- features: commit-pr
- evidence: verification.md F6 (C68)
- last seen: 2026-12-21T09:58:42Z

### L-052 - Every entry point to an action (menu item, button, shortcut) goes through the same enable rule, tested on each entry point
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `source-control` · harmful: 0
- features: commit-pr
- evidence: verification.md F9 (source-control)
- last seen: 2026-12-21T09:58:42Z

### L-053 - A limit the spec names lives in one constant that every caller uses, and its value matches the spec
- signal: `spec_precision_gap` · recurrence: 1 feature(s) · harmful: 0
- features: commit-pr
- evidence: verification.md F10 (C64)
- last seen: 2026-12-21T09:58:42Z

### L-054 - Format times and counts as the binding capture draws them, or confirm a Differences row before building
- signal: `spec_deviation` · recurrence: 1 feature(s) · harmful: 0
- features: commit-pr
- evidence: verification.md F4 (C75)
- last seen: 2026-12-21T09:58:42Z

### L-055 - A deadline on a child process kills its process group, not only the direct child
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `proc` · harmful: 0
- features: commit-pr
- evidence: verification.md F12 (proc)
- last seen: 2026-12-21T09:58:42Z

### L-056 - A row with a name and a secondary path keeps the name whole and truncates the path
- signal: `spec_deviation` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: commit-pr
- evidence: screens.md round 2, r03-source-control-light rows 33-34 (ui)
- last seen: 2026-12-21T09:58:42Z

### L-057 - Screenshot fixtures hold the capture's data state (branch names, ahead counts, file names), or the picture differs on shot data
- signal: `spec_deviation` · recurrence: 1 feature(s) · scope: `screenshots` · harmful: 0
- features: commit-pr
- evidence: screens.md round 2, r03-source-control-menu header (screenshots)
- last seen: 2026-12-21T09:58:42Z

### L-058 - Send every control that runs an action through the same guard as its menu item
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F1 (ui)
- last seen: 2026-12-22T11:05:04Z

### L-059 - Match a merged pull request to a branch by its tip and merge time, not its name alone
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `git` · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F2 (git)
- last seen: 2026-12-22T11:05:04Z

### L-060 - Keep a timed-out process's captured output for its failure message
- signal: `ac_gap` · recurrence: 1 feature(s) · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F3
- last seen: 2026-12-22T11:05:04Z

### L-061 - Count untracked files with git status -uall, since plain porcelain folds a folder into one line
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `git` · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F5 (git)
- last seen: 2026-12-22T11:05:04Z

### L-062 - Read and write a setting at the same path its consumer reads
- signal: `ac_gap` · recurrence: 1 feature(s) · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F6
- last seen: 2026-12-22T11:05:04Z

### L-063 - Expose a glyph's tone where a test can read it, and assert it
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `ui` · harmful: 0
- features: worktree-lifecycle
- evidence: .specs/features/worktree-lifecycle/verification.md F9 (ui)
- last seen: 2026-12-22T11:05:04Z

### L-064 - Test a refusal with malformed and foreign inputs, not only one well-formed wrong input
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: agent-tools
- evidence: verification.md finding 1 (AT-32, C43/C44) (tests)
- last seen: 2026-12-22T22:16:21Z

### L-065 - Assert every case a criterion enumerates, not one representative
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `tests` · harmful: 0
- features: agent-tools
- evidence: verification.md finding 2 (AT-07, C11) (tests) (+1 more)
- last seen: 2026-12-22T22:16:21Z

### L-066 - When a child view streams updates, count the parent's re-renders in a test; a GPUI child notify dirties every ancestor view
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `gpui-render` · harmful: 0
- features: subagent-rows
- evidence: verification.md F1 (SR-31/SR-34) (gpui-render)
- last seen: 2026-12-23T19:54:32Z

### L-067 - Bind every keyboard gesture the spec names and drive it with the key press in a test, not with the equivalent mouse action
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `keyboard` · harmful: 0
- features: subagent-rows
- evidence: verification.md F2 (SR-26) (keyboard)
- last seen: 2026-12-23T19:54:32Z

### L-068 - Start a view's periodic timer only while the view is shown, and stop it when the view is hidden or folded
- signal: `ac_gap` · recurrence: 1 feature(s) · scope: `gpui-render` · harmful: 0
- features: subagent-rows
- evidence: verification.md F3 (SR-33/SR-23) (gpui-render)
- last seen: 2026-12-23T19:54:32Z

### L-069 - Reach a control with Tab in keyboard tests; focusing it directly skips the focus order the criterion is about
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `keyboard` · harmful: 0
- features: subagent-rows
- evidence: verification.md F4 (SR-24) (keyboard)
- last seen: 2026-12-23T19:54:32Z

### L-070 - Read time from the executor clock the tests advance, never from Instant::now, so a timer test proves the outcome
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `time` · harmful: 0
- features: subagent-rows
- evidence: verification.md F5 (SR-12/SR-32) (time)
- last seen: 2026-12-23T19:54:32Z

### L-071 - Assert the drawn element's role and shape, not its accessibility label or a constant
- signal: `weak_test` · recurrence: 1 feature(s) · scope: `glyphs` · harmful: 0
- features: subagent-rows
- evidence: verification.md F6 (SR-04/SR-16) (glyphs)
- last seen: 2026-12-23T19:54:32Z

### L-072 - Gate test helpers with the same cfg as the only tests that use them, or Windows clippy fails on dead code
- signal: `gate_fail` · recurrence: 1 feature(s) · scope: `windows` · harmful: 0
- features: subagent-rows
- evidence: verification.md F7 (windows)
- last seen: 2026-12-23T19:54:32Z

## Quarantined (failed when applied - ignore)

A confirmed lesson that recurred alongside failure. Kept for the maintainer to review.

_none_
