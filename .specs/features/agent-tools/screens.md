# agent-tools screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Round 2: both pictures retaken at HEAD 70637b8; only the 8 differs rows reopened, each now a confirmed departure.

Pictures taken with the release screenshot build (`/tmp/shot-r06.sh`, `WAI_SHOT_AGENT_TOOLS=children`, 1512x982 asked). macOS clamped the window to 1512x883 logical (3024x1766 px) in both modes. Rows 9 to 16 are outside the sidebar nesting that AT-33/AT-34 name; the sidebar rows (1 to 8, 10) match.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r06-children-light.running.png` | `captures/r06-children-light.png` | matches | round 2: the 8 round-1 rows are approved departures in Differences from the source |
| `captures/r06-children-dark.running.png` | `captures/r06-children-dark.png` | matches | round 2: the 8 round-1 rows are approved departures in Differences from the source |

### `captures/r06-children-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| sidebar header: `Sessions`, collapse button, Open/History toggle (Open selected) | same |  |
| section `Needs You` 3: Fix flaky ext_host tests (Wants to edit 2 files), Notes: Familiar section (Wants to edit CHANGELOG...), Palette fuzzy ranking (exited, red x) | same | note: Fix flaky subtitle/ellipsis identical; time 0:43/0:21 follow the clock |
| section `Working` 6: Release notes for 0.34 (selected, 4:30), children Notes: fixes section, Check the fix links, Notes: Familiar sect..., Notes: extensions s..., then Theme import from Zed | same | order and counts match |
| nesting: children one step in, grandchild two steps, rail line from the opener, tick per child, stem down to the grandchild | same | note: rail, ticks and stem drawn as in the capture |
| child glyphs: working ring (fixes section), green check (Check the fix links, extensions), orange hand (Familiar) | same | note: working glyph is the animated spinner, not the static arc |
| child `Notes: Familiar sect...` repeated in Needs You while nested under its opener | same |  |
| row subtitles: `wai, worktree release-notes`, `Finished, 14 links ch...`, `Finished, 1 file changed` | same | note: copy from the fake agent; `Finished` without `14 links ch...`, worktree subtitles truncated with an ellipsis |
| section `Active` 2, `Snoozed` 1 (Until tomorrow, 9:00), PR chip `#41` | same |  |
| section `Done` 1: Remote QR pairing visible with its subtitle `Marked as done` | same | approved departure (Differences from the source, Confirmed y): window clamped to 1512x883 logical: row cut at the bottom, subtitle and `Claude` hidden (owner accepted the clamp, 2026-12-22, per Walked; listed in Differences from the source, Confirmed y) |
| sidebar footer: `+ New Session`, `...` | same |  |
| left rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | same | approved departure (Differences from the source, Confirmed y): Routines and Familiar absent (extension icons, per Walked) |
| top bar: title `Release notes for 0.34`; right group of four icons (terminal, search, git, panel) | same | approved departure (Differences from the source, Confirmed y): five icons: an extra globe (browser) between terminal and search |
| transcript: user bubble `Write the release notes for 0.34 ...`, Claude, five tool rows, summary sentence | same | approved departure (Differences from the source, Confirmed y): `previous prompt`, `previous answer` and one `wai, worktree release-notes` row (fake agent transcript; tool-row titles are the agent's own per Differences) |
| turn bar: `Working 4:30` and `stops the turn` | same | approved departure (Differences from the source, Confirmed y): `wai, worktree release-notes 0s` and `Esc to stop` |
| composer: chips `wai`, `release-notes`, `Claude Code`; row `Default Mode`, `Opus`, blue send | same | approved departure (Differences from the source, Confirmed y): chips `wai`, `main`, `Claude`; `+`, terminal button, `Default`; red stop and grey send |
| inspector: card `Agents` only, Claude 4:30 `Merging the extensions draft`, empty below | same | approved departure (Differences from the source, Confirmed y): `Agents` with two header buttons, Claude 4:31 with the worktree subtitle, plus a Source Control card (main, Message, Publish Branch, Staged, Changes) |
| bottom bar: `MCP 4`, `Remote on`, `Week 38%` | same | approved departure (Differences from the source, Confirmed y): only `wai 0.6.2` at the right |

### `captures/r06-children-dark.running.png`

Same rows and results as the light picture; dark palette applied throughout (nest lines, ticks, glyphs and subtitles readable).

| Element | Result | Picture draws |
| --- | --- | --- |
| sidebar header: `Sessions`, collapse button, Open/History toggle (Open selected) | same |  |
| section `Needs You` 3: Fix flaky ext_host tests (Wants to edit 2 files), Notes: Familiar section (Wants to edit CHANGELOG...), Palette fuzzy ranking (exited, red x) | same | note: Fix flaky subtitle/ellipsis identical; time 0:43/0:21 follow the clock |
| section `Working` 6: Release notes for 0.34 (selected, 4:30), children Notes: fixes section, Check the fix links, Notes: Familiar sect..., Notes: extensions s..., then Theme import from Zed | same | order and counts match |
| nesting: children one step in, grandchild two steps, rail line from the opener, tick per child, stem down to the grandchild | same | note: rail, ticks and stem drawn as in the capture |
| child glyphs: working ring (fixes section), green check (Check the fix links, extensions), orange hand (Familiar) | same | note: working glyph is the animated spinner, not the static arc |
| child `Notes: Familiar sect...` repeated in Needs You while nested under its opener | same |  |
| row subtitles: `wai, worktree release-notes`, `Finished, 14 links ch...`, `Finished, 1 file changed` | same | note: copy from the fake agent; `Finished` without `14 links ch...`, worktree subtitles truncated with an ellipsis |
| section `Active` 2, `Snoozed` 1 (Until tomorrow, 9:00), PR chip `#41` | same |  |
| section `Done` 1: Remote QR pairing visible with its subtitle `Marked as done` | same | approved departure (Differences from the source, Confirmed y): window clamped to 1512x883 logical: row cut at the bottom, subtitle and `Claude` hidden (owner accepted the clamp, 2026-12-22, per Walked; listed in Differences from the source, Confirmed y) |
| sidebar footer: `+ New Session`, `...` | same |  |
| left rail: Sessions (badge 3), Files, Search, Agents, Routines, Familiar, More, Extensions, Settings | same | approved departure (Differences from the source, Confirmed y): Routines and Familiar absent (extension icons, per Walked) |
| top bar: title `Release notes for 0.34`; right group of four icons (terminal, search, git, panel) | same | approved departure (Differences from the source, Confirmed y): five icons: an extra globe (browser) between terminal and search |
| transcript: user bubble `Write the release notes for 0.34 ...`, Claude, five tool rows, summary sentence | same | approved departure (Differences from the source, Confirmed y): `previous prompt`, `previous answer` and one `wai, worktree release-notes` row (fake agent transcript; tool-row titles are the agent's own per Differences) |
| turn bar: `Working 4:30` and `stops the turn` | same | approved departure (Differences from the source, Confirmed y): `wai, worktree release-notes 0s` and `Esc to stop` |
| composer: chips `wai`, `release-notes`, `Claude Code`; row `Default Mode`, `Opus`, blue send | same | approved departure (Differences from the source, Confirmed y): chips `wai`, `main`, `Claude`; `+`, terminal button, `Default`; red stop and grey send |
| inspector: card `Agents` only, Claude 4:30 `Merging the extensions draft`, empty below | same | approved departure (Differences from the source, Confirmed y): `Agents` with two header buttons, Claude 4:31 with the worktree subtitle, plus a Source Control card (main, Message, Publish Branch, Staged, Changes) |
| bottom bar: `MCP 4`, `Remote on`, `Week 38%` | same | approved departure (Differences from the source, Confirmed y): only `wai 0.6.2` at the right |
