# Worktree lifecycle screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Pictures retaken with `/tmp/shot-wt.sh` (3024x1766 px, 1512 pt wide as the captures; the window height is clamped by macOS, so the bottom of the Worktrees page is below the fold). Approved differences applied (spec `## Differences from the source`, AD-013, AD-019): inspector order Agents, Worktree, Source Control; no toolbar activity viewer; wai's existing nav entries, sidebar rows, composer, status line and bottom bar.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r02-worktrees-light.running.png` | `captures/r02-worktrees-light.png` | matches | 0 rows differ; 3 rows were approved as departures after round 2 |
| `captures/r02-worktrees-dark.running.png` | `captures/r02-worktrees-dark.png` | matches | 0 rows differ (same as light) |
| `captures/r02-setup-light.running.png` | `captures/r02-setup-light.png` | matches | 0 rows differ |
| `captures/r02-setup-dark.running.png` | `captures/r02-setup-dark.png` | matches | 0 rows differ |

### `captures/r02-worktrees-light.running.png` and `captures/r02-worktrees-dark.running.png`

Both modes give the same result row by row.

| Element | Result | Picture draws |
| --- | --- | --- |
| header: `Back to Sessions` pill, title `Worktrees` | same | |
| intro sentence "Each session can work in its own worktree of wai, so two agents never edit the same checkout." | same | |
| section title `Worktrees` with count `4` | same | |
| row `main` with `Main checkout` chip, path, `...` button | same | path reads `~/Project/wai` (fixture path) |
| row `theme-import`, orange mark, "4 uncommitted files" | same | |
| row `ext-host-flake`, commit mark, "2 commits ahead of main" | same | |
| row `lazy-restore`, green merge mark, "Merged in #40, 3 days ago" | same | the capture's open menu covers the Delete button; the picture draws a red `Delete` pill before `...` |
| order of the rows: main, theme-import, ext-host-flake, lazy-restore | same | approved departure after round 2 (spec Differences, user 2026-12-22); round 2 drew main, ext-host-flake, lazy-restore, theme-import (theme-import last, its menu open under it). The page pictures were retaken after the fixture dated its first commit before the merge, so lazy-restore reads "Merged in #40, 3 days ago" again |
| row menu open under the `theme-import` button: Show in Finder, Open in Terminal, Go to Its Session, divider, Delete Worktree... with icons in one column | same | the menu is in the same place, under the last row's button; the button is drawn highlighted |
| menu item states: `Delete Worktree...` dimmed, others normal | same | round 2: `Delete Worktree...` dimmed, Show in Finder, Open in Terminal, Go to Its Session normal |
| section `When a Worktree Is Created`: `Copy files` + note + field `.env, .env.local` | same | field partly under the menu, as in the capture; round 2: field now drawn with a border |
| `Setup script` + green check "Approved by you" + field | same | round 2: field now bordered |
| section `When Its Session Is Archived`: `Archive script` + orange "Not approved yet. wai asks before the first run" + `cargo clean` | same | round 2: field now bordered (faint in dark) |
| `Remove the worktree` + "Only when it has no uncommitted changes." + switch on | same | |
| section `Clean Up`: title, row label and note "Never while a session still uses it." | same | |
| `After 7 Days` control: plain text with an up/down chevron on the right | same | approved departure after round 2 (spec Differences, user 2026-12-22); round 2 drew a bordered pill with a single down chevron on the left of the text |
| footnote "Saved in `.wai/settings.toml` under `[worktree]`... approve the exact command." | same | approved departure after round 2 (spec Differences, user 2026-12-22); round 2: not visible, the page is cut at the window bottom inside the Clean Up card |
| settings nav: `This Project` group with `Worktrees` selected, green branch icon | same | other nav entries are wai's own (D6) |
| bottom bar, other nav entries | same | wai's existing ones (D6) |

### `captures/r02-setup-light.running.png` and `captures/r02-setup-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| session title `Dark mode for the dock` | same | |
| user message "Make the dock follow dark mode, including the composer chips." | same | |
| step group `Preparing worktree dock-dark`, "2 of 3 done" | same | |
| step 1 check + `git worktree add .worktrees/dock-dark -b wai/dock-dark` + duration | same | duration is the run's own (0.0 to 0.1s) |
| step 2 check + "Copied .env and .env.local" | same | |
| step 3 hand mark + `pnpm install && cargo fetch` + "Waiting for you" | same | |
| card icon (orange terminal) and title "Run this project's setup script?" | same | |
| card sentence "The repository asks wai to run this in every new worktree. Claude starts once it finishes." | same | |
| code block: `.wai/settings.toml`, `[worktree]`, copy, setup lines | same | |
| buttons `Don't Run`, note "Asks again if the command changes", `Always Run This Command`, `Run Once` (blue) | same | |
| sidebar row "Dark mode for the dock", orange hand, "Waiting to run setup", under `Needs You` | same | the row is third in the group, not first; the group's order is wai's (D6) |
| inspector section `Worktree`: Branch wai/dock-dark, From main, Path .worktrees/dock-dark, Copied 2 files, Setup Waiting for you | same | |
| inspector section `Agents`: `Claude` row, time, "Starts after setup" | same | round 2: grey clock and `0:00`, "Starts after setup" |
| inspector order | same | Agents, Worktree, Source Control (approved, AD-019) |
| toolbar activity viewer | same | absent (approved, AD-013) |
| rest of sidebar, composer, status line, bottom bar | same | wai's existing ones (D6) |
