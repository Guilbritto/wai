# Subagent rows screens

**Verifier**: independent sub-agent (author != verifier)
**Round**: 2

| Screen | Compared with | Verdict | Finding |
| --- | --- | --- | --- |
| `captures/r15-running-light.running.png` | `captures/r15-running-light.png` | matches | round 2: all rows same |
| `captures/r15-running-dark.running.png` | `captures/r15-running-dark.png` | matches | round 2: all rows same |
| `captures/r15-folded-light.running.png` | `captures/r15-folded-light.png` | matches | round 2: all rows same |
| `captures/r15-folded-dark.running.png` | `captures/r15-folded-dark.png` | matches | round 2: all rows same |
| `captures/r15-needs-light.running.png` | `captures/r15-needs-light.png` | matches | round 2: all rows same; Needs You count 3 approved in Differences (AD-020) |
| `captures/r15-needs-dark.running.png` | `captures/r15-needs-dark.png` | matches | round 2: all rows same; Needs You count 3 approved in Differences (AD-020) |

### `captures/r15-running-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You: `Fix flaky ext_host tests` bold, hand glyph, amber line `Wants to edit 2 files` | same | Note: time 0:43 vs 0:42 (clock) |
| Working: `Release notes for 0.34` open, chevron down before time, `Running a tool` | same | Note: title truncates earlier (allowed) |
| Two subagent rows under it, one step in, joined by an L-shaped line: `Explore - Grep NEST_STEP` 2:10, `general-purpose - Chec...` 1:06 | same | Note: Running glyph is wai's blue dotted spinner (running role) where the capture draws a grey ring; 24 pt one-line rows, no tag, no second line; title in strong weight, detail muted |
| `Theme import from Zed` collapsed: chip is chevron right, running dot, `+2`, then time `12:08` | same | round 2: fixed at 08a27f8 |
| `Theme import` second line `wai, worktree theme-i...` | same | round 2: fixed at 08a27f8 |
| `Bump GPUI to 0.4` plain row, no chip, `wai, worktree gpui-bump` | same |  |

### `captures/r15-running-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You: `Fix flaky ext_host tests` bold, hand glyph, amber line `Wants to edit 2 files` | same | Note: time 0:43 vs 0:42 (clock) |
| Working: `Release notes for 0.34` open, chevron down before time, `Running a tool` | same | Note: title truncates earlier (allowed) |
| Two subagent rows under it, one step in, joined by an L-shaped line: `Explore - Grep NEST_STEP` 2:10, `general-purpose - Chec...` 1:06 | same | Note: Running glyph is wai's blue dotted spinner (running role) where the capture draws a grey ring; 24 pt one-line rows, no tag, no second line; title in strong weight, detail muted |
| `Theme import from Zed` collapsed: chip is chevron right, running dot, `+2`, then time `12:08` | same | round 2: fixed at 08a27f8 |
| `Theme import` second line `wai, worktree theme-i...` | same | round 2: fixed at 08a27f8 |
| `Bump GPUI to 0.4` plain row, no chip, `wai, worktree gpui-bump` | same |  |

### `captures/r15-folded-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You: `Fix flaky ext_host t...` collapsed, chip chevron, signal-colour dot, `+3`, time | same | round 2: fixed at 08a27f8 |
| Needs You subtitle `Explore wants to run ca...` | same | Reads `Explore wants ap...` (declared in Walked: permission without diffs; truncation allowed) |
| `Release notes` open: `Explore - Grep NEST_STEP` 2:10 active row, joined by line | same | Running glyph as in the running picture (blue spinner vs grey ring) |
| `Release notes` fold row `3 idle`: ring-with-centre-dot muted glyph, chevron right at the right edge, no time | same | round 2: fixed at 08a27f8 |
| `Theme import from Zed` open: chevron down, `wai, worktree theme-import` | same | round 2: fixed at 08a27f8 |
| `Theme import` fold `2 idle` unfolded (chevron down) and idle rows `Plan - Wrote the steps` 6m, `general-purpose - Checke...` 9m, last joined by the corner line | same | Note: `Plan` and `general-purpose` titles are bold here, regular weight in the capture; `6:01`/`9:01` clock format vs `6m`/`9m` is the age format, not judged |
| Idle rows' glyph: ring with centre dot, muted | same | round 2: fixed at 08a27f8 |
| `Bump GPUI to 0.4` collapsed: chip chevron, running dot, `+1`, time `8:51`; subtitle `wai, worktree gpui-bump` | same | round 2: fixed at 08a27f8 |
| Active, Snoozed, Done sections | same | Notes as above |

### `captures/r15-folded-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You: `Fix flaky ext_host t...` collapsed, chip chevron, signal-colour dot, `+3`, time | same | round 2: fixed at 08a27f8 |
| Needs You subtitle `Explore wants to run ca...` | same | Reads `Explore wants ap...` (declared in Walked: permission without diffs; truncation allowed) |
| `Release notes` open: `Explore - Grep NEST_STEP` 2:10 active row, joined by line | same | Running glyph as in the running picture (blue spinner vs grey ring) |
| `Release notes` fold row `3 idle`: ring-with-centre-dot muted glyph, chevron right at the right edge, no time | same | round 2: fixed at 08a27f8 |
| `Theme import from Zed` open: chevron down, `wai, worktree theme-import` | same | round 2: fixed at 08a27f8 |
| `Theme import` fold `2 idle` unfolded (chevron down) and idle rows `Plan - Wrote the steps` 6m, `general-purpose - Checke...` 9m, last joined by the corner line | same | Note: `Plan` and `general-purpose` titles are bold here, regular weight in the capture; `6:01`/`9:01` clock format vs `6m`/`9m` is the age format, not judged |
| Idle rows' glyph: ring with centre dot, muted | same | round 2: fixed at 08a27f8 |
| `Bump GPUI to 0.4` collapsed: chip chevron, running dot, `+1`, time `8:51`; subtitle `wai, worktree gpui-bump` | same | round 2: fixed at 08a27f8 |
| Active, Snoozed, Done sections | same | Notes as above |

### `captures/r15-needs-light.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You count `2` | same | Draws `3`; approved in spec.md `## Differences from the source` (last row, AD-020: "Manter 3, regra do R-06"), rail badge follows |
| `Release notes for 0.34` bold, hand glyph, open (chevron down), amber `Explore wants to run cargo t...` | same | Note: subtitle text `Explore wants approva...` (declared); title truncates earlier |
| Nested session `Notes: fixes section` two-line row, `wai, worktree notes-fixes`, 2:10, first under the parent, joined by line | same | Note: blue spinner vs grey ring |
| Subagent `Explore - Run cargo test?` hand glyph, whole row in signal/brasa colour, 0:42 | same | Note: brasa title weight slightly lighter than the capture's semibold |
| Subagent `general-purpose - Chec...` 1:05 last on the line | same |  |
| `Palette fuzzy ranking` red error glyph, `Agent exited, restart to conti...` | same |  |
| Working holds `Theme import from Zed` and `Bump GPUI to 0.4` with no chip (count `2`) | same | round 2: fixed at 08a27f8 |
| Active, Snoozed, Done sections | same | Notes as above |

### `captures/r15-needs-dark.running.png`

| Element | Result | Picture draws |
| --- | --- | --- |
| Sidebar header, Open/History tabs, section headers and counts, rail | same |  |
| Needs You count `2` | same | Draws `3`; approved in spec.md `## Differences from the source` (last row, AD-020: "Manter 3, regra do R-06"), rail badge follows |
| `Release notes for 0.34` bold, hand glyph, open (chevron down), amber `Explore wants to run cargo t...` | same | Note: subtitle text `Explore wants approva...` (declared); title truncates earlier |
| Nested session `Notes: fixes section` two-line row, `wai, worktree notes-fixes`, 2:10, first under the parent, joined by line | same | Note: blue spinner vs grey ring |
| Subagent `Explore - Run cargo test?` hand glyph, whole row in signal/brasa colour, 0:42 | same | Note: brasa title weight slightly lighter than the capture's semibold |
| Subagent `general-purpose - Chec...` 1:05 last on the line | same |  |
| `Palette fuzzy ranking` red error glyph, `Agent exited, restart to conti...` | same |  |
| Working holds `Theme import from Zed` and `Bump GPUI to 0.4` with no chip (count `2`) | same | round 2: fixed at 08a27f8 |
| Active, Snoozed, Done sections | same | Notes as above |

Round 2: pictures retaken at 08a27f8; this Mac now has only the 1512x982 built-in display, so the window is clamped under the menu bar and the pictures are 3024x1766 (1512x883 pt at 2x), shorter than the capture (sidebar height follows the monitor, per Differences). Round 1: pictures retaken from this worktree's debug build (`--features screenshot`), 1512x982, throwaway HOME, per the Walked line. Dark pictures show the same rows as light; colours checked per theme (amber/hand, dots, chevrons follow the palette).
