# Commit and Pull Request screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Pictures: retaken by the verifier with `PROFILE=release /tmp/shot-cpr.sh <state> <mode> <capture>` at HEAD ab88499 (round 2: only the rows that differed in round 1 were re-judged) (3024x1766 px, 1512x883 pt; height accepted in R-04). Not findings: bottom-bar extension items (MCP, Remote, Week), the Routines and Familiar rail items, Work Areas and Groups, clock values. Applied from `## Differences from the source`: Agents above Source Control (AD-014), Agents/Why It Needs You ahead of the PR sections, subtitle = agent activity (AD-007), bold only while the session needs the user (AD-007, applied to every row title), Watching section holding both buttons (AD-015), wai's globe in the toolbar (AD-009).

After round 2 the user decided what still differed (AD-017): the file-row name and icon were fixed in b8c81bc, and the existing app's transcript, composer and bottom bar, the shot agent's sidebar subtitles and the menu header's `↑ 1` were accepted as differences. The orchestrator retook `r03-source-control-light` and `r03-source-control-dark` at 8b97a0d and re-marked only those rows; the other pictures are unchanged by b8c81bc (their lists hold only short names and the document icon already).

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r03-source-control-light.running.png` | `captures/r03-source-control-light.png` | matches | file rows fixed (b8c81bc); shot data and existing app accepted (AD-017) |
| `captures/r03-source-control-dark.running.png` | `captures/r03-source-control-dark.png` | matches | file rows fixed (b8c81bc); shot data and existing app accepted (AD-017) |
| `captures/r03-source-control-menu.running.png` | `captures/r03-source-control-menu.png` | matches | header `↑ 1` and existing app accepted (AD-017) |
| `captures/r03-source-control-pr.running.png` | `captures/r03-source-control-pr.png` | matches | existing app accepted (AD-017) |
| `captures/r03-pr-light.running.png` | `captures/r03-pr-light.png` | matches | existing app accepted (AD-017) |
| `captures/r03-pr-dark.running.png` | `captures/r03-pr-dark.png` | matches | existing app accepted (AD-017) |

### `captures/r03-source-control-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar: title left; terminal, search, source-control, inspector toggle in a capsule on the right; no activity viewer, no project/branch words | same | globe added between terminal and search (AD-009) |
| rail: Sessions (badge 3), Files, Search, Agents, More; Extensions, Settings at the bottom | same | Routines/Familiar absent (extension) |
| sidebar: Sessions title, Open/History, groups Needs You 3, Working 1, Active 3, Snoozed 2, Done 2, Drafts 1 | same | |
| sidebar rows: titles, subtitles, agent names, `#41`, `#44`, green `#40` tags, "Until checks finish on #44", "Merged in #40" | same | |
| sidebar Working row subtitle "wai, worktree theme-import" | same | "Thinking..." (shot data, AD-017) |
| sidebar Drafts row "Split bottom bar items / Not started" | same | "New session" (shot data, AD-017) |
| sidebar row titles bold for Routines: weekly digest, Terminal tab reorder, selected row | same | regular weight, per AD-007 |
| inspector order: Source Control first | same | Agents section above it (AD-014) |
| header "Source Control", branch icon + `fix/updater-502`, `↑ 0 ↓ 0` | same | `↑ 0 ↓ 0` |
| message box with "Message" placeholder, sparkle at top right, about 55 pt tall | same | box about 54 pt tall, as the capture |
| hint "Write or draft a message first" under the box | same | |
| primary button: grey-disabled "Commit" with a check icon, chevron in a matching disabled segment | same | grey-disabled Commit with the check icon, chevron segment matching |
| Staged 2 with "−" action; rows updater.rs `crates/wai/src`, then tests.rs `crates/wai/src/up...` with +38 −6 M, +54 −0 A | same | updater.rs `crates/wai/src`, then tests.rs whole with its folder cut to `crates/wai/src...` (b8c81bc) |
| file-row icon: plain document icon | same | every row draws the document icon (b8c81bc) |
| Changes 2 with discard and "+" actions; CHANGELOG.md +2 −2 M, notes.md `.wai` +4 −0 U | same | |
| chat transcript: user bubble centred low, "Claude", collapsed rows "Edited 3 files +94 −8" and "Ran the updater tests 12 passed", reply paragraph | same | bubble at the top, "Edited updater.rs, net.rs, retry.rs" and an open "Edits (3 files)" card with Open/Revert buttons, "Ran the updater tests" as a one-line row, copy icons (existing app, AD-017) |
| composer: chips `wai`, `fix/updater-502`, `Claude Code`; attach icon, "Default Mode", "Opus" selectors, blue send | same | chip `Claude`; "+" and terminal icons, "Default" only, no model selector, grey send (existing app, AD-017) |
| bottom bar: MCP, Remote, Week | same | accepted; "wai 0.6.2" label at the right instead |

### `captures/r03-source-control-dark.running.png`

Same inventory as the light picture, in the dark theme. Retaken at 8b97a0d: the staged names are whole and every row draws the document icon; transcript and composer (existing app) and the Working and Drafts subtitles (shot data) are accepted (AD-017). Header `↑ 0 ↓ 0`, message box height, primary button and staged order now match. Colours otherwise follow the capture.

| Element | Result | Picture draws |
| --- | --- | --- |
| theme: dark panel, text, counts, status letters, tags | same | |
| header `↑ 0 ↓ 0` | same | `↑ 0 ↓ 0` |
| message box height | same | as the capture |
| primary button disabled look and check icon | same | check icon present, chevron segment matching |
| Staged order and names | same | order and names match, document icon on every row (b8c81bc) |
| chat transcript and composer | same | as in light (existing app, AD-017) |
| sidebar Working and Drafts subtitles | same | as in light (shot data, AD-017) |

### `captures/r03-source-control-menu.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail, sidebar groups, toolbar | same | as the light picture (globe per AD-009; Working and Drafts subtitles differ as shot data) |
| inspector: Source Control under Agents; branch, `↑ 0 ↓ 0` | same | `↑ 1 ↓ 0` (the shot repo's unpushed commit, AD-017) |
| message box holding the drafted subject and four-line body, fully visible | same | subject and body fully visible; larger type wraps the subject on two lines (note only) |
| hint "Commit the staged files" | same | |
| primary button: blue "Commit" with a check icon, chevron segment | same | blue Commit with the check icon |
| menu opens under the button, same width as the panel (about 240 pt) | same | opens under the button at the panel width |
| menu items and groups: Commit, Commit & Push, Commit, Push & Create PR / Push, Pull, Fetch / Undo Last Commit, separators between the groups | same | |
| item hints: only "Nothing to pull" on Pull | same | only "Nothing to pull" on Pull |
| disabled items drawn muted | same | no item is drawn unavailable except Pull, as in the capture |
| menu text size and row height | same | larger type, note only |
| Staged and Changes lists hidden under the menu | same | |
| chat transcript, composer | same | as in the light picture (existing app, AD-017) |

### `captures/r03-source-control-pr.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar, rail, sidebar groups | same | |
| sidebar row for the session: "Checks running on #42" with grey `#42` tag | same | |
| header `↑ 0 ↓ 0` | same | `↑ 0 ↓ 0` |
| message box, sparkle | same | same box height; sparkle dimmed, nothing staged (note) |
| hint "Stage every change" | same | |
| primary button: blue "+ Stage All" with chevron | same | blue "+ Stage All" with chevron |
| Staged 0 with "Nothing staged"; Changes 2 with CHANGELOG.md and notes.md | same | |
| Pull Request section: icon, `#42 Retry update downloads on...`, `fix/updater-502 into main` | same | title cut as `o...` (width) |
| "7 checks running" with a spinner and the elapsed time at the right (0:40) | same | grey spinner, elapsed time `0:43` at the right |
| Stop Watching and Open in Browser directly under the checks, no Watching section | same | Watching section with Checks/Wakes/Stops rows added, holding both buttons (AD-015); Stop Watching and Open in Browser sit at the foot |
| chat transcript, composer, bottom bar | same | as in the light picture (existing app, AD-017) |

### `captures/r03-pr-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| inspector begins with Pull Request; no Agents, Source Control or Proposed changes | same | Agents (AD-014) and Source Control (AD-012) above Pull Request, both approved; no Proposed changes list |
| PR header, `#42 Retry update downloads on...`, `fix/updater-502 into main` | same | title cut to `o...` |
| failed checks `clippy 1m 12s`, `test (windows-latest) 6m 40s` with red marks | same | |
| "5 other checks" in the left column with "passed" muted at the right | same | "5 other checks" left, muted "passed" right |
| Watching: Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive", Stop Watching, Open in Browser | same | |
| toolbar, rail, sidebar group set | same | Needs You 2, Working 2, Active 2, Done 1; the rail badge is 2, as in the capture (Snoozed and Drafts also listed, shot data) |
| sidebar #42 row: "Fixing failed checks on #42" under Working, selected, red `#42` | same | first under Working, selected, subtitle "Editing updater.rs..." (AD-007), red `#42` |
| sidebar rows "Waiting on review", "Until checks finish on #44", green "Merged in #40" | same | |
| transcript event row "Checks failed on #42, wai woke Claude" with a chevron and red "2 failed" | same | row and red "2 failed" drawn; the chevron sits after "2 failed" instead of before the icon (note only) |
| transcript: "Edited 3 files", "Ran the updater tests", reply, "Editing updater.rs" with chevron and 0:21 | same | open Edits card with Open/Revert, one-line rows, "Edit updater.rs" without chevron or elapsed time (existing app, AD-017) |
| turn footer "Working 2:14 / ⌘. stops the turn" | same | "Editing updater.rs 0s / Esc to stop" and a red stop button beside send (existing app, AD-017) |
| composer chips `wai`, `fix/updater-502`, `Claude Code`, selectors | same | chips `wai`, `fix/updater-502`, `Claude`; "Default" only, no model selector (existing app, AD-017) |

### `captures/r03-pr-dark.running.png`

Same inventory as `r03-pr-light`, in the dark theme. The transcript, turn footer and composer chips are the existing app (AD-017). Red marks, `#42` tag, "2 failed" and Watching rows follow the capture's dark colours.

| Element | Result | Picture draws |
| --- | --- | --- |
| theme colours of panel, checks, tag, event row | same | |
| Agents and Proposed changes above Pull Request | same | Agents and Source Control above Pull Request (approved), no Proposed changes |
| "5 other checks" + muted "passed" | same | two columns |
| Watching section, buttons | same | |
| sidebar counts/rows, #42 row | same | as in light |
| event row chevron | same | chevron after "2 failed" (note only) |
| transcript, turn footer, composer chips | same | as in light (existing app, AD-017) |
