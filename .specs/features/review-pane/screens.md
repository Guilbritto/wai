# Review pane screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

Pictures: retaken at HEAD 5d7f4cc, 2026-12-20 (round 2) with `/tmp/shot-review.sh`. Both come out 3024x1766 (1512x883 @2x), not 1512x982: macOS clamps the window to about 883 pt tall on this display (environment). The `.running.png` files are git-excluded.

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r04-review-light.running.png` | `captures/r04-review-light.png` | matches | the 4 round-1 rows now `same` (3 accepted departures, sidebar fixed); tabs `same` |
| `captures/r04-review-dark.running.png` | `captures/r04-review-dark.png` | matches | the 4 round-1 rows now `same` (3 accepted departures, sidebar fixed); tabs `same`; palette matches the dark capture |

User decisions on the round-2 differences (2026-12-20), with the source/product pairs in spec.md "Differences from the source":
- Globe button: user "1. wai" - kept.
- Cut-off lower part: user "2. isso é indiferente, vai ficar com a altura do monitor" - accepted.
- Bottom bar items: user "3. isso é irelevante, esses dados vem com uma extensão." - accepted.
- Sidebar: user "4. mockup" - the fixture now builds the capture's grouped sidebar.
- Tabs: user picked "Mockup (compactas)" - compact tabs, left-aligned, count in the muted regular weight.
- Range highlight: user picked "wai (azul claro)" - kept.
- `Add Comment`: user picked "wai (azul)" - kept.

Round 2: the re-opened rows are `same`; the departures are user-accepted in spec.md "Differences from the source".

### `captures/r04-review-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | same | globe (browser) button between terminal and search; user kept it ("1. wai"). Review button pressed between Search and inspector |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | same | inspector closed; Review fills the width beside the session pane |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same | compact left-aligned track of three equal tabs, `Uncommitted 3` selected pill, counts muted regular (REV-80) |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | same | lines 63-64 teal, box below with typed text, hint `cmd+return adds it`, Cancel, Add Comment |
| blue `+` gutter button on the hovered line 12/13 | same | blue `+` on line 15 (line 13 scrolled off at this height: environment) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | same | cut at the footer by the 883 pt clamp; user accepted ("vai ficar com a altura do monitor") |
| footer: left `2 comments, sent as one message` | same | `2 comments, sent as one message` on one line, not truncated |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | same | only `wai 0.6.2`; items come from extensions, user accepted |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | same | grouped Needs You, Active, Snoozed, Done, Drafts, Work Areas and Groups as in the capture; row texts and states differ by fixture (note only) |

### `captures/r04-review-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| toolbar capsule: terminal, search, Review (pressed, git-compare), inspector | same | globe (browser) button between terminal and search; user kept it ("1. wai"). Review button pressed between Search and inspector |
| activity viewer: `wai > theme-import` and `Reviewing 3 changed files` | same |  |
| inspector closed; session pane and Review fill the width | same | inspector closed; Review fills the width beside the session pane |
| session pane beside Review (title, transcript, composer) | same | fixture text differs (pane has a close x and no `Claude` label, composer chips and controls differ); not Review |
| Review header: `Review` left, x close right | same |  |
| tabs: `This Turn 2`, `Uncommitted 3` selected pill, `Against main 5` | same | compact left-aligned track of three equal tabs, `Uncommitted 3` selected pill, counts muted regular (REV-80) |
| file header: path, green `+n`, red `-n` | same | fixture paths, counts and file order (mod.rs before zed.rs) |
| diff rows: line number, sign, text; added green, removed red, unchanged plain; long line wraps | same | wrapping the 16 line is REV-37; context length differs by fixture |
| comment card on a range: `You`, `Lines 58 to 60`, pencil, trash, text | same |  |
| comment card on a single line: `You`, `Line 16`, pencil, trash, text | same |  |
| range highlight on lines 63-64 (teal) with the open comment box below: field with text, hint `cmd+return adds it`, `Cancel`, `Add Comment` | same | lines 63-64 teal, box below with typed text, hint `cmd+return adds it`, Cancel, Add Comment |
| blue `+` gutter button on the hovered line 12/13 | same | blue `+` on line 15 (line 13 scrolled off at this height: environment) |
| lines after the box (`65 Ok(...)`) and the second file's closing area, empty space under the diff | same | cut at the footer by the 883 pt clamp; user accepted ("vai ficar com a altura do monitor") |
| footer: left `2 comments, sent as one message` | same | `2 comments, sent as one message` on one line, not truncated |
| footer: `Discard` button and blue `Send 2 Comments to Claude` | same | Discard drawn a little heavier than the capture's; note only |
| bottom bar `MCP 4`, `Remote on`, `Week 38%` | same | only `wai 0.6.2`; items come from extensions, user accepted |
| sidebar: grouped sessions (Needs You, Active, Snoozed...) | same | grouped Needs You, Active, Snoozed, Done, Drafts, Work Areas and Groups as in the capture; row texts and states differ by fixture (note only) |
