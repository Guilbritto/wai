# Session lifecycle screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Round 2: the four pictures were retaken from the screenshot build and only the rows marked `differs` in round 1 were reopened; rows already `same` are untouched. Only the Mac's built-in display is connected, so the pictures come out 3024x1766 (2x, window clamped to about 883 pt tall) instead of the capture's 1512x982; this is an environment limit, not a build defect, and a section below the fold that the shorter window cannot show counts as `differs` with that reason. Common to every picture: the throwaway HOME has no Routines/Familiar extensions and no MCP/Week status items, and the fake agent supplies the data, so sample text, row titles and times can differ from the capture; rows are still marked `differs` where the capture's region or control is not drawn.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r01-inbox-light.running.png` | `captures/r01-inbox-light.png` | diverges | 10 rows differ |
| `captures/r01-inbox-dark.running.png` | `captures/r01-inbox-dark.png` | diverges | 10 rows differ |
| `captures/r01-snoozed-light.running.png` | `captures/r01-snoozed-light.png` | diverges | 7 rows differ |
| `captures/r01-snoozed-dark.running.png` | `captures/r01-snoozed-dark.png` | diverges | 7 rows differ |

### `captures/r01-inbox-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (active, badge 3), Files, Search, Agents, Routines, Familiar, More; Extensions and Settings at the bottom | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header `Sessions` with collapse button; `Open` / `History` tabs, Open selected | same | |
| sections in order Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups, each with count and fold chevron | differs | Needs You, Working, Active, Snoozed, Done, Drafts (1) drawn in order with counts 3, 1, 3, 2, 2, 1 and chevrons; Work Areas and Groups is not drawn: below the fold of the shorter window (the list ends at the Drafts row) |
| each row's trailing column: time since last activity (`0:42`, `1:12`, `41m`, `3d`) above the agent name | same | time above the agent name on every row (`1:12`, `0:42`, `5m`, `41m`, `3d`), agent name `Claude` |
| Needs You row 1: hand glyph, semibold title, subtitle "Wants to edit 2 files" in orange | same | hand glyph, semibold "Allow the release scrip…", orange "Wants to edit 2 files" |
| Needs You row 2 (open): question glyph (speech bubble with ?), semibold title, orange subtitle, highlighted | same | question glyph, semibold "Release notes for 0.34", orange "Explore asks: w…" with "1 subagent", row highlighted |
| Needs You row 3: red circle-x glyph, regular title, grey subtitle "Agent exited, restart to conti…" (error row) | same | red circle-x glyph, regular "Fix flaky ext_host tests", grey "Agent exited, restart to cont…" |
| Working row: spinner glyph, regular title, subtitle of what the agent does | same | spinner, "Thinking…" (sample data) |
| Active rows: green check "Finished, 3 files changed", green check "Waiting on review" with PR badge, plan-written glyph "Plan written" | same | green check "Finished, 3 files changed", green check "Finished" (the PR badge / "Waiting on review" is a confirmed departure), plan-written glyph "Plan written" |
| Active row under the menu: blue focus outline | same | blue focus outline around "Review the inbox spec" |
| Snoozed rows: clock glyph, "Until tomorrow, 9:00", second "Until checks finish…" | same | "Until tomorrow, 9…" and "Until Monday, 9:0…" (the PR subtitle is a confirmed departure) |
| Done rows: outlined green check, "Marked as done"; second "Merged in #40" with PR badge | same | two "Marked as done" rows (PR parts are confirmed departures) |
| Drafts row: pencil glyph, "Not started" | differs | pencil glyph and "New session" drawn, but the subtitle is clipped by the footer: below the fold of the shorter window |
| Work Areas and Groups: theme-import (1), Release 0.34 (4) | differs | not drawn: below the fold of the shorter window |
| sidebar footer: `+ New Session`, `...` | same | |
| row menu: Snooze (highlighted blue, clock icon, chevron), Mark as Done with `⌘E`, Archive, separator, Open to the Side, Rename… , each with a leading icon | differs | Snooze highlighted blue with clock icon and chevron, Mark as Done `⌘E`, Archive, separator, Open to the Side, Rename… all with leading icons; then Continue in terminal and Move to Release 0.34 (not in the capture, no icon) and New group with this session (AD-008); Fork not drawn |
| Snooze submenu: For 1 Hour, Until This Evening, Until Tomorrow, Until Monday with times right-aligned, separator, Custom… | same | For 1 Hour (highlighted), Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00 right-aligned, separator, Custom…, opened at the Snooze row; "Until Checks Finish" absent (confirmed departure) |
| header: title, breadcrumb pill `wai > release-notes | Explore asks… 1:12` | same | `wai > release-notes | Explore asks: which changelog format… 1:12` |
| header right icons: terminal, search, PR, panel toggle | differs | terminal, globe, search, panel toggle: no PR icon, globe kept (AD-009) |
| transcript: user bubble, agent name, tool-call row, text, subagent question card with options | same | user bubble, `Claude`, tool-call row "Read 14 merged pull requests", text, then the question card |
| question card: header, radio options with descriptions, Decline and Submit | differs | bell header "Explore: which changelog format to follow", options with descriptions, Decline, Submit and a third Cancel button; wai's question card kept (AD-009) |
| status line: "Waiting for you 1:12" left, "⌘. stops the turn" right | differs | "Waiting for you 0s" left, "Esc to stop" right (AD-009; the time is sample data) |
| composer: chips wai / branch / Claude Code, placeholder, attach, Default Mode, Opus, blue send | differs | chips wai / release-notes / Claude, placeholder same, `+` attach, `Default`, no model picker, red stop beside a grey send; wai's composer kept (AD-009) |
| inspector: `Agents` section (Claude with timer, subagent row) directly above `Why It Needs You` | same | `Agents` (Claude with timer "Waiting on Explore", Explore row) directly above `Why It Needs You` |
| `Why It Needs You` text: question sentence then "<agent> waits for your answer." | same | "Asks: Explore asks … to follow. fake waits for your answer." (spec wording) |
| status bar: `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right (no MCP/Remote/Week items in the throwaway HOME) |

### `captures/r01-inbox-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (active, badge 3), Files, Search, Agents, Routines, Familiar, More; Extensions and Settings at the bottom | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header `Sessions` with collapse button; `Open` / `History` tabs, Open selected | same | |
| sections in order Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups, each with count and fold chevron | differs | Needs You, Working, Active, Snoozed, Done, Drafts (1) drawn in order with counts 3, 1, 3, 2, 2, 1 and chevrons; Work Areas and Groups is not drawn: below the fold of the shorter window (the list ends at the Drafts row) |
| each row's trailing column: time since last activity (`0:42`, `1:12`, `41m`, `3d`) above the agent name | same | time above the agent name on every row (`1:12`, `0:42`, `5m`, `41m`, `3d`), agent name `Claude` |
| Needs You row 1: hand glyph, semibold title, subtitle "Wants to edit 2 files" in orange | same | hand glyph, semibold "Allow the release scrip…", orange "Wants to edit 2 files" |
| Needs You row 2 (open): question glyph (speech bubble with ?), semibold title, orange subtitle, highlighted | same | question glyph, semibold "Release notes for 0.34", orange "Explore asks: w…" with "1 subagent", row highlighted |
| Needs You row 3: red circle-x glyph, regular title, grey subtitle "Agent exited, restart to conti…" (error row) | same | red circle-x glyph, regular "Fix flaky ext_host tests", grey "Agent exited, restart to cont…" |
| Working row: spinner glyph, regular title, subtitle of what the agent does | same | spinner, "Thinking…" (sample data) |
| Active rows: green check "Finished, 3 files changed", green check "Waiting on review" with PR badge, plan-written glyph "Plan written" | same | green check "Finished, 3 files changed", green check "Finished" (the PR badge / "Waiting on review" is a confirmed departure), plan-written glyph "Plan written" |
| Active row under the menu: blue focus outline | same | blue focus outline around "Review the inbox spec" |
| Snoozed rows: clock glyph, "Until tomorrow, 9:00", second "Until checks finish…" | same | "Until tomorrow, 9…" and "Until Monday, 9:0…" (the PR subtitle is a confirmed departure) |
| Done rows: outlined green check, "Marked as done"; second "Merged in #40" with PR badge | same | two "Marked as done" rows (PR parts are confirmed departures) |
| Drafts row: pencil glyph, "Not started" | differs | pencil glyph and "New session" drawn, but the subtitle is clipped by the footer: below the fold of the shorter window |
| Work Areas and Groups: theme-import (1), Release 0.34 (4) | differs | not drawn: below the fold of the shorter window |
| sidebar footer: `+ New Session`, `...` | same | |
| row menu: Snooze (highlighted blue, clock icon, chevron), Mark as Done with `⌘E`, Archive, separator, Open to the Side, Rename… , each with a leading icon | differs | Snooze highlighted blue on the dark surface with clock icon and chevron, Mark as Done `⌘E`, Archive, separator, Open to the Side, Rename… all with leading icons; then Continue in terminal and Move to Release 0.34 (not in the capture, no icon) and New group with this session (AD-008); Fork not drawn |
| Snooze submenu: For 1 Hour, Until This Evening, Until Tomorrow, Until Monday with times right-aligned, separator, Custom… | same | For 1 Hour (highlighted), Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00 right-aligned, separator, Custom…, opened at the Snooze row; "Until Checks Finish" absent (confirmed departure) |
| header: title, breadcrumb pill `wai > release-notes | Explore asks… 1:12` | same | `wai > release-notes | Explore asks: which changelog format… 1:12` |
| header right icons: terminal, search, PR, panel toggle | differs | terminal, globe, search, panel toggle: no PR icon, globe kept (AD-009) |
| transcript: user bubble, agent name, tool-call row, text, subagent question card with options | same | user bubble, `Claude`, tool-call row "Read 14 merged pull requests", text, then the question card |
| question card: header, radio options with descriptions, Decline and Submit | differs | bell header "Explore: which changelog format to follow", options with descriptions, Decline, Submit and a third Cancel button; wai's question card kept (AD-009) |
| status line: "Waiting for you 1:12" left, "⌘. stops the turn" right | differs | "Waiting for you 0s" in orange left, "Esc to stop" right (AD-009; the time is sample data) |
| composer: chips wai / branch / Claude Code, placeholder, attach, Default Mode, Opus, blue send | differs | chips wai / release-notes / Claude, placeholder same, `+` attach, `Default`, no model picker, red stop beside a grey send; wai's composer kept (AD-009) |
| inspector: `Agents` section (Claude with timer, subagent row) directly above `Why It Needs You` | same | `Agents` (Claude with timer "Waiting on Explore", Explore row) directly above `Why It Needs You` |
| `Why It Needs You` text: question sentence then "<agent> waits for your answer." | same | "Asks: Explore asks … to follow. fake waits for your answer." (spec wording) |
| status bar: `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right (no MCP/Remote/Week items in the throwaway HOME) |

### `captures/r01-snoozed-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header, Open / History tabs | same | |
| sections Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups with counts and chevrons | differs | Needs You 3, Working 1, Active 2, Snoozed 2, Done 3, Drafts 1 drawn with counts and chevrons; Work Areas and Groups not drawn: below the fold of the shorter window |
| each row's trailing time column (`1d`, `2h`, `3d`) above the agent name | same | time above the agent name on every row (`1d`, `2h`, `3d`, `41m`), agent name `Claude` |
| Needs You rows: hand, question and red error glyphs, semibold titles, subtitles "Wants to edit 2 files", "Explore asks…", "Agent exited…" | same | hand, question and red error glyphs, semibold titles, "Wants to edit 2 files", "Explore asks: w…", "Agent exited, restart to cont…" |
| Active rows with Finished / Waiting on review / Plan written | same | green check "Finished, 3 files changed" and plan-written "Plan written" (the "Waiting on review" PR row is a confirmed departure) |
| Snoozed section: open row highlighted, clock glyph, "Until tomorrow, 9:00"; second row "Until checks finish on #44" | same | open row "Remote QR pairing" highlighted, clock, "Until tomorrow, 9:00"; second "Until Monday, 9:00" (PR subtitle is a confirmed departure) |
| Done rows: outlined check, "Marked as done"; "Merged in #40" with PR badge | same | three "Marked as done" rows (PR parts confirmed departures) |
| Drafts row and Work Areas rows | differs | Drafts row clipped by the footer (pencil glyph and "New session", no subtitle) and Work Areas and Groups not drawn: below the fold of the shorter window |
| sidebar footer `+ New Session`, `...` | same | |
| header: title, breadcrumb `wai > bump-gpui | Snoozed until tomorrow` | same | `wai > bump-gpui | Snoozed until tomorrow` |
| header right icons: terminal, search, PR, panel | differs | terminal, globe, search, panel toggle: no PR icon, globe kept (AD-009) |
| banner: clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right | same | clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right |
| transcript: user bubble, agent text, tool row | same | user bubble, `Claude`, tool row "Checked the GPUI releases", agent text |
| composer: chips wai / bump-gpui / Claude Code, placeholder "A new message wakes this session", attach, Default Mode, Opus, blue send | differs | chips wai / bump-gpui / Claude, placeholder "A new message wakes this session", `+`, `Default`, no model picker; the send button is covered by the Undo toast (wai's composer kept, AD-009) |
| inspector: only the `Snoozed` section: Snoozed "Today, 16:20", Early for "Approvals, questions, errors" | same | only the `Snoozed` section: Snoozed "Today, 14:46", Early for "Approvals, questions, errors" |
| Undo toast: green check, "Marked as done: <title>", "A new message makes it active again.", compact Undo button; sits bottom right beside the composer | differs | text same on one title line and a compact Undo button, but the toast overlaps the right end of the composer and covers its send button (the capture's toast sits beside the composer) |
| status bar `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right (no MCP/Remote/Week items in the throwaway HOME) |

### `captures/r01-snoozed-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header, Open / History tabs | same | |
| sections Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups with counts and chevrons | differs | Needs You 3, Working 1, Active 2, Snoozed 2, Done 3, Drafts 1 drawn with counts and chevrons; Work Areas and Groups not drawn: below the fold of the shorter window |
| each row's trailing time column (`1d`, `2h`, `3d`) above the agent name | same | time above the agent name on every row (`1d`, `2h`, `3d`, `41m`), agent name `Claude` |
| Needs You rows: hand, question and red error glyphs, semibold titles, subtitles "Wants to edit 2 files", "Explore asks…", "Agent exited…" | same | hand, question and red error glyphs, semibold titles, "Wants to edit 2 files", "Explore asks: w…", "Agent exited, restart to cont…" |
| Active rows with Finished / Waiting on review / Plan written | same | green check "Finished, 3 files changed" and plan-written "Plan written" (the "Waiting on review" PR row is a confirmed departure) |
| Snoozed section: open row highlighted, clock glyph, "Until tomorrow, 9:00"; second row "Until checks finish on #44" | same | open row "Remote QR pairing" highlighted, clock, "Until tomorrow, 9:00"; second "Until Monday, 9:00" (PR subtitle is a confirmed departure) |
| Done rows: outlined check, "Marked as done"; "Merged in #40" with PR badge | same | three "Marked as done" rows (PR parts confirmed departures) |
| Drafts row and Work Areas rows | differs | Drafts row clipped by the footer (pencil glyph and "New session", no subtitle) and Work Areas and Groups not drawn: below the fold of the shorter window |
| sidebar footer `+ New Session`, `...` | same | |
| header: title, breadcrumb `wai > bump-gpui | Snoozed until tomorrow` | same | `wai > bump-gpui | Snoozed until tomorrow` |
| header right icons: terminal, search, PR, panel | differs | terminal, globe, search, panel toggle: no PR icon, globe kept (AD-009) |
| banner: clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right | same | clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right |
| transcript: user bubble, agent text, tool row | same | user bubble, `Claude`, tool row "Checked the GPUI releases", agent text |
| composer: chips wai / bump-gpui / Claude Code, placeholder "A new message wakes this session", attach, Default Mode, Opus, blue send | differs | chips wai / bump-gpui / Claude, placeholder "A new message wakes this session", `+`, `Default`, no model picker; the send button is covered by the Undo toast (wai's composer kept, AD-009) |
| inspector: only the `Snoozed` section: Snoozed "Today, 16:20", Early for "Approvals, questions, errors" | same | only the `Snoozed` section: Snoozed "Today, 14:46", Early for "Approvals, questions, errors" |
| Undo toast: green check, "Marked as done: <title>", "A new message makes it active again.", compact Undo button; sits bottom right beside the composer | differs | dark toast surface, text same on one title line and a compact Undo button, but the toast overlaps the right end of the composer and covers its send button (the capture's toast sits beside the composer) |
| status bar `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right (no MCP/Remote/Week items in the throwaway HOME) |

