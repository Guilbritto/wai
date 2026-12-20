# Review pane screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Pictures: retaken at HEAD 41bde1d (round 2) with `/tmp/shot-review.sh`. Both come out 3024x1766 (1512x883 @2x), not 1512x982: macOS clamps the window to about 883 pt tall on this display (environment). The `.running.png` files are git-excluded.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r04-review-light.running.png` | `captures/r04-review-light.png` | diverges | 4 rows differ (globe, cut-off lower part, bottom bar, sidebar): environment/fixture, no pane defect |
| `captures/r04-review-dark.running.png` | `captures/r04-review-dark.png` | diverges | 4 rows differ (same as light; palette matches the dark capture): environment/fixture, no pane defect |

User decisions on the round-2 differences (2026-12-20), with the source/product pairs in spec.md "Differences from the source":
- Globe button: user "1. wai" - kept.
- Cut-off lower part: user "2. isso é indiferente, vai ficar com a altura do monitor" - accepted.
- Bottom bar items: user "3. isso é irelevante, esses dados vem com uma extensão." - accepted.
- Sidebar: user "4. mockup" - the fixture now builds the capture's grouped sidebar.
- Tabs: user picked "Mockup (compactas)" - compact tabs, left-aligned, count in the muted regular weight.
- Range highlight: user picked "wai (azul claro)" - kept.
- `Add Comment`: user picked "wai (azul)" - kept.

Round 2: footer wraps/fits, inspector closed, range highlight + open box and hover "+" now drawn. Remaining differs are environment (883 pt clamp) or fixture/build; no pane defects.

### `captures/r04-review-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | differs | adds a globe (browser) button between terminal and search; inspector button also drawn pressed. Review button sits between Search and inspector, pressed: same. Globe: build feature, not the pane |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | same | inspector closed; Review fills the width beside the session pane |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same |  |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | same | lines 63-64 teal, box below with typed text, hint `cmd+return adds it`, Cancel, Add Comment |
| blue `+` gutter button on the hovered line 12/13 | same | blue `+` on line 15 (line 13 scrolled off at this height: environment) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | differs | still cut at the footer; 883 pt clamp. Environment |
| footer: left `2 comments, sent as one message` | same | `2 comments, sent as one message` on one line, not truncated |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | differs | shows only `wai 0.6.2`. Fixture/build, not the pane |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | differs | flat `Active 6` list, all Idle. Fixture, not the pane |

### `captures/r04-review-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | differs | adds a globe (browser) button between terminal and search; inspector button also drawn pressed. Review button sits between Search and inspector, pressed: same. Globe: build feature, not the pane |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | same | inspector closed; Review fills the width beside the session pane |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same |  |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | same | lines 63-64 teal, box below with typed text, hint `cmd+return adds it`, Cancel, Add Comment |
| blue `+` gutter button on the hovered line 12/13 | same | blue `+` on line 15 (line 13 scrolled off at this height: environment) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | differs | still cut at the footer; 883 pt clamp. Environment |
| footer: left `2 comments, sent as one message` | same | `2 comments, sent as one message` on one line, not truncated |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | differs | shows only `wai 0.6.2`. Fixture/build, not the pane |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | differs | flat `Active 6` list, all Idle. Fixture, not the pane |
