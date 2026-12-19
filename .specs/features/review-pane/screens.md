# Review pane screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 1

Pictures: retaken at HEAD ccec8bc with `/tmp/shot-review.sh`. Both come out 3024x1766 (1512x883 @2x), not 1512x982: macOS clamps the window to about 883 pt tall on this display (environment). The `.running.png` files are git-excluded.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r04-review-light.running.png` | `captures/r04-review-light.png` | diverges | 8 rows differ |
| `captures/r04-review-dark.running.png` | `captures/r04-review-dark.png` | diverges | 8 rows differ (same rows as light; palette matches the dark capture) |

Pane defects among them: footer text clipped to `2 comments, sent a...`; open comment box / range highlight not visible. Shot state: Agents inspector open and globe button. Fixture: sidebar, bottom bar, transcript. Environment: height clamp, no hover.

### `captures/r04-review-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | differs | adds a globe (browser) button between terminal and search; inspector button also drawn pressed. Review button sits between Search and inspector, pressed: same. Globe: build feature, not the pane |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | differs | an `Agents` inspector panel is open at the right (shot default), so Review is about 345 pt wide instead of about 620 pt. Shot state, not a pane defect |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same |  |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | differs | no teal range and no box in the visible area; the diff is cut at line 63 by the footer. The box state is not visible; the window clamp (883 pt) hides the lower part, but line 63 is not teal, so the open-box state is not shown either |
| blue `+` gutter button on the hovered line 12/13 | differs | not drawn; hover state not produced by the shot (no pointer) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | differs | cut at the footer; clamp hides it. Environment |
| footer: left `2 comments, sent as one message` | differs | reads `2 comments, sent a...` truncated. Pane defect at a narrow pane: the text clips instead of fitting or wrapping |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | differs | shows only `wai 0.6.2`. Fixture/build, not the pane |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | differs | flat `Active 6` list, all Idle. Fixture, not the pane |

### `captures/r04-review-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | differs | adds a globe (browser) button between terminal and search; inspector button also drawn pressed. Review button sits between Search and inspector, pressed: same. Globe: build feature, not the pane |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | differs | an `Agents` inspector panel is open at the right (shot default), so Review is about 345 pt wide instead of about 620 pt. Shot state, not a pane defect |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same |  |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | differs | no teal range and no box in the visible area; the diff is cut at line 63 by the footer. The box state is not visible; the window clamp (883 pt) hides the lower part, but line 63 is not teal, so the open-box state is not shown either |
| blue `+` gutter button on the hovered line 12/13 | differs | not drawn; hover state not produced by the shot (no pointer) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | differs | cut at the footer; clamp hides it. Environment |
| footer: left `2 comments, sent as one message` | differs | reads `2 comments, sent a...` truncated. Pane defect at a narrow pane: the text clips instead of fitting or wrapping |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | differs | shows only `wai 0.6.2`. Fixture/build, not the pane |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | differs | flat `Active 6` list, all Idle. Fixture, not the pane |
