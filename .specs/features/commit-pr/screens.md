# Commit and Pull Request screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 1

Pictures: retaken by the verifier with `PROFILE=release /tmp/shot-cpr.sh <state> <mode> <capture>` at HEAD 1e47bc7 (3024x1766 px, 1512x883 pt; height accepted in R-04). Not findings: bottom-bar extension items (MCP, Remote, Week), the Routines and Familiar rail items, Work Areas and Groups, clock values. Applied from `## Differences from the source`: Agents above Source Control (AD-014), Agents/Why It Needs You ahead of the PR sections, subtitle = agent activity (AD-007), bold only while the session needs the user (AD-007, applied to every row title), Watching section holding both buttons (AD-015), wai's globe in the toolbar (AD-009).

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r03-source-control-light.running.png` | `captures/r03-source-control-light.png` | diverges | 6 rows differ |
| `captures/r03-source-control-dark.running.png` | `captures/r03-source-control-dark.png` | diverges | 6 rows differ (same as light) |
| `captures/r03-source-control-menu.running.png` | `captures/r03-source-control-menu.png` | diverges | 8 rows differ |
| `captures/r03-source-control-pr.running.png` | `captures/r03-source-control-pr.png` | diverges | 5 rows differ |
| `captures/r03-pr-light.running.png` | `captures/r03-pr-light.png` | diverges | 9 rows differ |
| `captures/r03-pr-dark.running.png` | `captures/r03-pr-dark.png` | diverges | 9 rows differ (same as light) |

### `captures/r03-source-control-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar: title left; terminal, search, source-control, inspector toggle in a capsule on the right; no activity viewer, no project/branch words | same | globe added between terminal and search (AD-009) |
| rail: Sessions (badge 3), Files, Search, Agents, More; Extensions, Settings at the bottom | same | Routines/Familiar absent (extension) |
| sidebar: Sessions title, Open/History, groups Needs You 3, Working 1, Active 3, Snoozed 2, Done 2, Drafts 1 | same | |
| sidebar rows: titles, subtitles, agent names, `#41`, `#44`, green `#40` tags, "Until checks finish on #44", "Merged in #40" | same | |
| sidebar Working row subtitle "wai, worktree theme-import" | differs | "Thinking..." (fake agent's activity; shot data) |
| sidebar Drafts row "Split bottom bar items / Not started" | differs | "New session" (shot data) |
| sidebar row titles bold for Routines: weekly digest, Terminal tab reorder, selected row | same | regular weight, per AD-007 |
| inspector order: Source Control first | same | Agents section above it (AD-014) |
| header "Source Control", branch icon + `fix/updater-502`, `↑ 0 ↓ 0` | differs | `↑ 1 ↓ 0` (throwaway repo's init commit counts as ahead; shot repo has no remote) |
| message box with "Message" placeholder, sparkle at top right, about 55 pt tall | differs | box about 70 pt tall with larger inset and the placeholder lower |
| hint "Write or draft a message first" under the box | same | |
| primary button: grey-disabled "Commit" with a check icon, chevron in a matching disabled segment | differs | pale blue Commit without the check icon, and the chevron segment drawn solid blue (enabled look) |
| Staged 2 with "−" action; rows updater.rs `crates/wai/src`, then tests.rs `crates/wai/src/up...` with +38 −6 M, +54 −0 A | differs | order swapped (test... first, updater.rs second); the first row's name is cut to `test...` and its path to `crates/wai/src/ex...` (the capture names the file tests.rs; shot data names the file differently) |
| file-row icon: plain document icon | differs | the two staged rows draw a code-file icon, the others a document icon |
| Changes 2 with discard and "+" actions; CHANGELOG.md +2 −2 M, notes.md `.wai` +4 −0 U | same | |
| chat transcript: user bubble centred low, "Claude", collapsed rows "Edited 3 files +94 −8" and "Ran the updater tests 12 passed", reply paragraph | differs | bubble at the top, "Edited updater.rs, net.rs, retry.rs" and an open "Edits (3 files)" card with Open/Revert buttons, "Ran the updater tests" as a one-line row, copy icons (the app's current transcript, not changed by R-03) |
| composer: chips `wai`, `fix/updater-502`, `Claude Code`; attach icon, "Default Mode", "Opus" selectors, blue send | differs | chip `Claude`; "+" and terminal icons, "Default" only, no model selector, grey send |
| bottom bar: MCP, Remote, Week | same | accepted; "wai 0.6.2" label at the right instead |

### `captures/r03-source-control-dark.running.png`

Same inventory as the light picture, in the dark theme. Rows that differ: header `↑ 1`, message box height, primary button (dim navy Commit without the check, chevron segment brighter than the body), staged order and cut file name, code-file icon, transcript, composer. Colours otherwise follow the capture (green/red counts, orange rows, dark panel). Sidebar Working and Drafts subtitles differ as in light.

| Element | Result | Picture draws |
| --- | --- | --- |
| theme: dark panel, text, counts, status letters, tags | same | |
| header `↑ 0 ↓ 0` | differs | `↑ 1 ↓ 0` |
| message box height | differs | taller than the capture |
| primary button disabled look and check icon | differs | no check icon; chevron segment lit |
| Staged order and names | differs | test... before updater.rs |
| chat transcript and composer | differs | as in light |
| sidebar Working and Drafts subtitles | differs | as in light |

### `captures/r03-source-control-menu.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| rail, sidebar groups, toolbar | same | as the light picture (globe per AD-009; Working and Drafts subtitles differ as shot data) |
| inspector: Source Control under Agents; branch, `↑ 0 ↓ 0` | differs | `↑ 1 ↓ 0` |
| message box holding the drafted subject and four-line body, fully visible | differs | the box is about 110 pt tall and the body is cut off mid-line at the bottom ("...before it shows") with larger type |
| hint "Commit the staged files" | same | |
| primary button: blue "Commit" with a check icon, chevron segment | differs | blue Commit without the check icon |
| menu opens under the button, same width as the panel (about 240 pt) | differs | a popover about 330 pt wide that extends left over the transcript, beyond the panel's edge |
| menu items and groups: Commit, Commit & Push, Commit, Push & Create PR / Push, Pull, Fetch / Undo Last Commit, separators between the groups | same | |
| item hints: only "Nothing to pull" on Pull | differs | also "Add a remote named origin to publish" on Commit & Push, Commit, Push & Create PR and Push, and "Nothing to undo" on Undo Last Commit (the shot repo has no origin and one commit; disabled-reason copy) |
| disabled items drawn muted | differs | Commit & Push, Commit Push & Create PR, Push drawn at full strength though their hint says they are unavailable |
| menu text size and row height | same | larger type, note only |
| Staged and Changes lists hidden under the menu | same | |
| chat transcript, composer | differs | as in the light picture |

### `captures/r03-source-control-pr.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar, rail, sidebar groups | same | |
| sidebar row for the session: "Checks running on #42" with grey `#42` tag | same | |
| header `↑ 0 ↓ 0` | differs | `↑ 1 ↓ 0` |
| message box, sparkle | differs | box taller; sparkle dimmed (nothing staged) |
| hint "Stage every change" | same | |
| primary button: blue "+ Stage All" with chevron | differs | blue Stage All without the plus icon, chevron present |
| Staged 0 with "Nothing staged"; Changes 2 with CHANGELOG.md and notes.md | same | |
| Pull Request section: icon, `#42 Retry update downloads on...`, `fix/updater-502 into main` | same | title cut as `o...` (width) |
| "7 checks running" with a spinner and the elapsed time at the right (0:40) | differs | spinner drawn blue, time `44s` (format `0:40` vs `44s`) |
| Stop Watching and Open in Browser directly under the checks, no Watching section | same | Watching section with Checks/Wakes/Stops rows added, holding both buttons (AD-015); Stop Watching and Open in Browser sit at the foot |
| chat transcript, composer, bottom bar | differs | as in the light picture |

### `captures/r03-pr-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| inspector begins with Pull Request; no Agents, Source Control or Proposed changes | differs | Agents (AD-014, approved) and a Proposed changes list (updater.rs, net.rs, retry.rs, +1 -0) above Pull Request; no Source Control because the shot repo is outside Git (the capture draws none of the three) |
| PR header, `#42 Retry update downloads on...`, `fix/updater-502 into main` | same | title cut to `o...` |
| failed checks `clippy 1m 12s`, `test (windows-latest) 6m 40s` with red marks | same | |
| "5 other checks" in the left column with "passed" muted at the right | differs | one line "5 other checks passed" in the main colour |
| Watching: Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive", Stop Watching, Open in Browser | same | |
| toolbar, rail, sidebar group set | differs | Needs You 3 (capture 2: Palette fuzzy ranking present), Working 2, Active 2, Done 2 (capture 1: Remote QR pairing present); shot data |
| sidebar #42 row: "Fixing failed checks on #42" under Working, selected, red `#42` | differs | subtitle "Editing Editing updater.rs..." (AD-007; the repeated word is the fake agent's activity text); red `#42` tag same; row listed second under Working (capture first) |
| sidebar rows "Waiting on review", "Until checks finish on #44", green "Merged in #40" | same | |
| transcript event row "Checks failed on #42, wai woke Claude" with a chevron and red "2 failed" | differs | row and "2 failed" drawn, but no chevron (not expandable) |
| transcript: "Edited 3 files", "Ran the updater tests", reply, "Editing updater.rs" with chevron and 0:21 | differs | open Edits card with Open/Revert, one-line rows, no chevron or elapsed time on the editing row |
| turn footer "Working 2:14 / ⌘. stops the turn" | differs | "Editing Editing updater.rs 0s / Esc to stop", red stop button beside send |
| composer chips `wai`, `fix/updater-502`, `Claude Code`, selectors | differs | chips `T` and `Claude` (no branch chip: outside a repository; folder named T), "Default" only |

### `captures/r03-pr-dark.running.png`

Same inventory as `r03-pr-light`, in the dark theme: inspector has Agents and Proposed changes above Pull Request (capture none), "5 other checks passed" in one line, sidebar group counts and the #42 row's subtitle and order, event row without chevron, transcript and turn footer, composer chips. Red marks, `#42` tag, "2 failed" and Watching rows follow the capture's dark colours.

| Element | Result | Picture draws |
| --- | --- | --- |
| theme colours of panel, checks, tag, event row | same | |
| Agents and Proposed changes above Pull Request | differs | as in light |
| "5 other checks" + muted "passed" | differs | one line |
| Watching section, buttons | same | |
| sidebar counts/rows, #42 row | differs | as in light |
| event row chevron | differs | none |
| transcript, turn footer, composer chips | differs | as in light |
