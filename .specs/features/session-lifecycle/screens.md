# Session lifecycle screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 1

All four pictures retaken from the screenshot build at 1512x982, 1x. Common to every picture: the throwaway HOME has no Routines/Familiar extensions and the fake agent supplies the data, so some rows below are sample-data effects; they are still marked `differs` where the capture's region or control is not drawn.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r01-inbox-light.running.png` | `captures/r01-inbox-light.png` | diverges | 20 rows differ |
| `captures/r01-inbox-dark.running.png` | `captures/r01-inbox-dark.png` | diverges | 20 rows differ |
| `captures/r01-snoozed-light.running.png` | `captures/r01-snoozed-light.png` | diverges | 14 rows differ |
| `captures/r01-snoozed-dark.running.png` | `captures/r01-snoozed-dark.png` | diverges | 14 rows differ |

### `captures/r01-inbox-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (active, badge 3), Files, Search, Agents, Routines, Familiar, More; Extensions and Settings at the bottom | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header `Sessions` with collapse button; `Open` / `History` tabs, Open selected | same | |
| sections in order Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups, each with count and fold chevron | differs | Drafts and Work Areas and Groups are not drawn; the other five in order with counts 3, 1, 2, 2, 2 |
| each row's trailing column: time since last activity (`0:42`, `1:12`, `41m`, `3d`) above the agent name | differs | agent name `fake` only; no time on any row |
| Needs You row 1: hand glyph, semibold title, subtitle "Wants to edit 2 files" in orange | differs | subtitle "Waiting for you…" (approval carries no diff or title in this data); glyph and orange colour same |
| Needs You row 2 (open): question glyph (speech bubble with ?), semibold title, orange subtitle, highlighted | differs | the bell/hand glyph, not the question glyph; subtitle "Asks: Explore asks which chan…" (spec wording, note); highlight same |
| Needs You row 3: red circle-x glyph, regular title, grey subtitle "Agent exited, restart to conti…" (error row) | differs | no error row; the third row is another approval "Waiting for you…" |
| Working row: spinner glyph, regular title, subtitle of what the agent does | same | spinner, "Thinking…" (sample data) |
| Active rows: green check "Finished, 3 files changed", green check "Waiting on review" with PR badge, plan-written glyph "Plan written" | differs | two rows, both grey empty circle "Idle"; no Finished and no Plan written row (PR parts are confirmed departures) |
| Active row under the menu: blue focus outline | differs | no outline visible on the row under the menu |
| Snoozed rows: clock glyph, "Until tomorrow, 9:00", second "Until checks finish…" | same | "Until tomorrow, 9…" and "Until Monday, 9:0…" (the PR subtitle is a confirmed departure) |
| Done rows: outlined green check, "Marked as done"; second "Merged in #40" with PR badge | same | two "Marked as done" rows (PR parts are confirmed departures) |
| Drafts row: pencil glyph, "Not started" | differs | not drawn |
| Work Areas and Groups: theme-import (1), Release 0.34 (4) | differs | not drawn |
| sidebar footer: `+ New Session`, `...` | same | |
| row menu: Snooze (highlighted blue, clock icon, chevron), Mark as Done with `⌘E`, Archive, separator, Open to the Side, Rename… , each with a leading icon | differs | same items and order, then Fork, separator, New Group with this session (confirmed AD-008); no leading icons; Snooze highlighted grey not blue |
| Snooze submenu: For 1 Hour, Until This Evening, Until Tomorrow, Until Monday with times right-aligned, separator, Custom… | differs | same items, times inline after the label (`Until This Evening 18:00`); "Until Checks Finish" absent (confirmed); submenu opens beside the menu, not at its row |
| header: title, breadcrumb pill `wai > release-notes | Explore asks… 1:12` | differs | pill `wai | Asks: Explore asks which changelog format to follow`: no branch segment, no time (sample data) |
| header right icons: terminal, search, PR, panel toggle | differs | terminal, globe, search, panel toggle: no PR icon, an added globe |
| transcript: user bubble, agent name, tool-call row, text, subagent question card with options | differs | user bubble "previous prompt", "fake", "previous answer" (sample data); no tool-call row |
| question card: header, radio options with descriptions, Decline and Submit | differs | one card: bell icon, question title, Submit, Decline, Cancel; no options, a third button |
| status line: "Waiting for you 1:12" left, "⌘. stops the turn" right | differs | "Waiting for you 0s", "Esc to stop" |
| composer: chips wai / branch / Claude Code, placeholder, attach, Default Mode, Opus, blue send | differs | chips wai / fake, placeholder same, `+` for attach, `Default` only, no model picker, red stop button beside a grey send |
| inspector: `Agents` section (Claude with timer, subagent row) directly above `Why It Needs You` | differs | `Context` (Mode) and `Agents` (all ten sessions, "Needs you"/"Working" tags) fill the panel; `Why It Needs You` sits at the bottom |
| `Why It Needs You` text: question sentence then "<agent> waits for your answer." | same | "Asks: Explore asks … to follow. fake waits for your answer." (spec wording) |
| status bar: `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right |

### `captures/r01-inbox-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (active, badge 3), Files, Search, Agents, Routines, Familiar, More; Extensions and Settings at the bottom | differs | no Routines and no Familiar (not installed in the throwaway HOME); badge 3 and the rest same |
| sidebar header `Sessions` with collapse button; `Open` / `History` tabs, Open selected | same | |
| sections in order Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups, each with count and fold chevron | differs | Drafts and Work Areas and Groups are not drawn; the other five in order with counts 3, 1, 2, 2, 2 |
| each row's trailing column: time since last activity (`0:42`, `1:12`, `41m`, `3d`) above the agent name | differs | agent name `fake` only; no time on any row |
| Needs You row 1: hand glyph, semibold title, subtitle "Wants to edit 2 files" in orange | differs | subtitle "Waiting for you…" (approval carries no diff or title in this data); glyph and orange colour same |
| Needs You row 2 (open): question glyph (speech bubble with ?), semibold title, orange subtitle, highlighted | differs | the bell/hand glyph, not the question glyph; subtitle "Asks: Explore asks which chan…" (spec wording, note); highlight same |
| Needs You row 3: red circle-x glyph, regular title, grey subtitle "Agent exited, restart to conti…" (error row) | differs | no error row; the third row is another approval "Waiting for you…" |
| Working row: spinner glyph, regular title, subtitle of what the agent does | same | spinner, "Thinking…" (sample data) |
| Active rows: green check "Finished, 3 files changed", green check "Waiting on review" with PR badge, plan-written glyph "Plan written" | differs | two rows, both grey empty circle "Idle"; no Finished and no Plan written row (PR parts are confirmed departures) |
| Active row under the menu: blue focus outline | differs | no outline visible on the row under the menu |
| Snoozed rows: clock glyph, "Until tomorrow, 9:00", second "Until checks finish…" | same | "Until tomorrow, 9…" and "Until Monday, 9:0…" (the PR subtitle is a confirmed departure) |
| Done rows: outlined green check, "Marked as done"; second "Merged in #40" with PR badge | same | two "Marked as done" rows (PR parts are confirmed departures) |
| Drafts row: pencil glyph, "Not started" | differs | not drawn |
| Work Areas and Groups: theme-import (1), Release 0.34 (4) | differs | not drawn |
| sidebar footer: `+ New Session`, `...` | same | |
| row menu: Snooze (highlighted blue, clock icon, chevron), Mark as Done with `⌘E`, Archive, separator, Open to the Side, Rename… , each with a leading icon | differs | same items and order, then Fork, separator, New Group with this session (confirmed AD-008); no leading icons; Snooze highlighted grey not blue |
| Snooze submenu: For 1 Hour, Until This Evening, Until Tomorrow, Until Monday with times right-aligned, separator, Custom… | differs | same items, times inline after the label (`Until This Evening 18:00`); "Until Checks Finish" absent (confirmed); submenu opens beside the menu, not at its row |
| header: title, breadcrumb pill `wai > release-notes | Explore asks… 1:12` | differs | pill `wai | Asks: Explore asks which changelog format to follow`: no branch segment, no time (sample data) |
| header right icons: terminal, search, PR, panel toggle | differs | terminal, globe, search, panel toggle: no PR icon, an added globe |
| transcript: user bubble, agent name, tool-call row, text, subagent question card with options | differs | user bubble "previous prompt", "fake", "previous answer" (sample data); no tool-call row |
| question card: header, radio options with descriptions, Decline and Submit | differs | one card: bell icon, question title, Submit, Decline, Cancel; no options, a third button |
| status line: "Waiting for you 1:12" left, "⌘. stops the turn" right | differs | "Waiting for you 0s", "Esc to stop" |
| composer: chips wai / branch / Claude Code, placeholder, attach, Default Mode, Opus, blue send | differs | chips wai / fake, placeholder same, `+` for attach, `Default` only, no model picker, red stop button beside a grey send |
| inspector: `Agents` section (Claude with timer, subagent row) directly above `Why It Needs You` | differs | `Context` (Mode) and `Agents` (all ten sessions, "Needs you"/"Working" tags) fill the panel; `Why It Needs You` sits at the bottom |
| `Why It Needs You` text: question sentence then "<agent> waits for your answer." | same | "Asks: Explore asks … to follow. fake waits for your answer." (spec wording) |
| status bar: `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" on the right |

### `captures/r01-snoozed-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | differs | no Routines and no Familiar (not installed in the throwaway HOME) |
| sidebar header, Open / History tabs | same | |
| sections Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups with counts and chevrons | differs | Drafts and Work Areas and Groups not drawn; the other five present |
| each row's trailing time column (`1d`, `2h`, `3d`) above the agent name | differs | agent name `fake` only, no time |
| Needs You rows: hand, question and red error glyphs, semibold titles, subtitles "Wants to edit 2 files", "Explore asks…", "Agent exited…" | differs | three approval/question rows, bell/hand glyphs, "Waiting for you…" and "Asks: …"; no error row |
| Active rows with Finished / Waiting on review / Plan written | differs | one row "Idle" |
| Snoozed section: open row highlighted, clock glyph, "Until tomorrow, 9:00"; second row "Until checks finish on #44" | same | open row "Remote QR pairing" highlighted, clock, "Until tomorrow, 9:00"; second "Until Monday, 9:00" (PR subtitle is a confirmed departure) |
| Done rows: outlined check, "Marked as done"; "Merged in #40" with PR badge | same | three "Marked as done" rows (PR parts confirmed departures) |
| Drafts row and Work Areas rows | differs | not drawn |
| sidebar footer `+ New Session`, `...` | same | |
| header: title, breadcrumb `wai > bump-gpui | Snoozed until tomorrow` | differs | `wai | Snoozed until tomorrow`: no branch segment; "Snoozed until tomorrow" same |
| header right icons: terminal, search, PR, panel | differs | terminal, globe, search, panel: no PR icon, extra globe |
| banner: clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right | differs | two lines (bold "Snoozed until tomorrow at 9:00." above "Wakes early on an approval, a question or an error."); clock, Change…, Wake Now same |
| transcript: user bubble, agent text, tool row | differs | "previous prompt" / "previous answer" (sample data); no tool row |
| composer: chips wai / bump-gpui / Claude Code, placeholder "A new message wakes this session", attach, Default Mode, Opus, blue send | differs | placeholder same; chips wai / fake, `+`, `Default`, no model picker, grey disabled send |
| inspector: only the `Snoozed` section: Snoozed "Today, 16:20", Early for "Approvals, questions, errors" | differs | Snoozed section same ("Today, 11:50"), but `Context` and `Agents` sections follow it |
| Undo toast: green check, "Marked as done: <title>", "A new message makes it active again.", compact Undo button; sits bottom right beside the composer | differs | text same (title wraps to two lines); Undo is a full-width button, the toast is taller and covers the bottom of the inspector's Agents list (rows cut off) |
| status bar `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" |

### `captures/r01-snoozed-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | differs | no Routines and no Familiar (not installed in the throwaway HOME) |
| sidebar header, Open / History tabs | same | |
| sections Needs You, Working, Active, Snoozed, Done, Drafts, Work Areas and Groups with counts and chevrons | differs | Drafts and Work Areas and Groups not drawn; the other five present |
| each row's trailing time column (`1d`, `2h`, `3d`) above the agent name | differs | agent name `fake` only, no time |
| Needs You rows: hand, question and red error glyphs, semibold titles, subtitles "Wants to edit 2 files", "Explore asks…", "Agent exited…" | differs | three approval/question rows, bell/hand glyphs, "Waiting for you…" and "Asks: …"; no error row |
| Active rows with Finished / Waiting on review / Plan written | differs | one row "Idle" |
| Snoozed section: open row highlighted, clock glyph, "Until tomorrow, 9:00"; second row "Until checks finish on #44" | same | open row "Remote QR pairing" highlighted, clock, "Until tomorrow, 9:00"; second "Until Monday, 9:00" (PR subtitle is a confirmed departure) |
| Done rows: outlined check, "Marked as done"; "Merged in #40" with PR badge | same | three "Marked as done" rows (PR parts confirmed departures) |
| Drafts row and Work Areas rows | differs | not drawn |
| sidebar footer `+ New Session`, `...` | same | |
| header: title, breadcrumb `wai > bump-gpui | Snoozed until tomorrow` | differs | `wai | Snoozed until tomorrow`: no branch segment; "Snoozed until tomorrow" same |
| header right icons: terminal, search, PR, panel | differs | terminal, globe, search, panel: no PR icon, extra globe |
| banner: clock glyph, one line "Snoozed until tomorrow at 9:00. Wakes early on an approval, a question or an error.", Change… and Wake Now on the right | differs | two lines (bold "Snoozed until tomorrow at 9:00." above "Wakes early on an approval, a question or an error."); clock, Change…, Wake Now same |
| transcript: user bubble, agent text, tool row | differs | "previous prompt" / "previous answer" (sample data); no tool row |
| composer: chips wai / bump-gpui / Claude Code, placeholder "A new message wakes this session", attach, Default Mode, Opus, blue send | differs | placeholder same; chips wai / fake, `+`, `Default`, no model picker, grey disabled send |
| inspector: only the `Snoozed` section: Snoozed "Today, 16:20", Early for "Approvals, questions, errors" | differs | Snoozed section same ("Today, 11:50"), but `Context` and `Agents` sections follow it |
| Undo toast: green check, "Marked as done: <title>", "A new message makes it active again.", compact Undo button; sits bottom right beside the composer | differs | text same (title wraps to two lines); Undo is a full-width button, the toast is taller and covers the bottom of the inspector's Agents list (rows cut off) |
| status bar `MCP 4`, `Remote on`, `Week 38%` | differs | only "wai 0.6.2" |

