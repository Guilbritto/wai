# Session lifecycle verification

**Verdict**: FAIL
**Proofs**: proofs.md at d458568
**Verifier**: independent sub-agent (author != verifier)

No code changed between 564c1f1 (proofs header) and d458568. Own examples (throwaway tests, reverted): year-end Tomorrow/Monday presets (Dec 31 to Jan 1 and Jan 4), `day_ahead`/`day_behind` at the 6/7-day edges across the year boundary, banner text at 23:59, and an Error session marked Done then snoozed from the row menu. All passed.

## Checks

| Check | Test | Holds |
|---|---|---|
| C1 | capture r01-inbox-{light,dark}.png + `inbox_sections_in_order` | Picture owned by the screens sub-agent; structure held by the window test |
| C2 | capture r01-snoozed-{light,dark}.png + `inbox_snoozed_session_shows_the_banner` | Picture owned by the screens sub-agent; structure held by the window test |
| C3 | test named in tasks.md for C3 (reviewed in diff) | yes |
| C4 | test named in tasks.md for C4 (reviewed in diff) | yes |
| C5 | test named in tasks.md for C5 (reviewed in diff) | yes |
| C6 | test named in tasks.md for C6 (reviewed in diff) | yes |
| C7 | test named in tasks.md for C7 (reviewed in diff) | yes |
| C8 | test named in tasks.md for C8 (reviewed in diff) | yes |
| C9 | test named in tasks.md for C9 (reviewed in diff) | yes |
| C10 | test named in tasks.md for C10 (reviewed in diff) | yes |
| C11 | test named in tasks.md for C11 (reviewed in diff) | yes |
| C12 | test named in tasks.md for C12 (reviewed in diff) | yes |
| C13 | test named in tasks.md for C13 (reviewed in diff) | yes |
| C14 | test named in tasks.md for C14 (reviewed in diff) | weak: F6 |
| C15 | test named in tasks.md for C15 (reviewed in diff) | yes |
| C16 | test named in tasks.md for C16 (reviewed in diff) | yes |
| C17 | test named in tasks.md for C17 (reviewed in diff) | yes |
| C18 | test named in tasks.md for C18 (reviewed in diff) | yes |
| C19 | test named in tasks.md for C19 (reviewed in diff) | yes |
| C20 | test named in tasks.md for C20 (reviewed in diff) | weak: F3 |
| C21 | test named in tasks.md for C21 (reviewed in diff) | yes |
| C22 | test named in tasks.md for C22 (reviewed in diff) | yes |
| C23 | test named in tasks.md for C23 (reviewed in diff) | yes |
| C24 | test named in tasks.md for C24 (reviewed in diff) | yes |
| C25 | test named in tasks.md for C25 (reviewed in diff) | yes |
| C26 | test named in tasks.md for C26 (reviewed in diff) | yes |
| C27 | test named in tasks.md for C27 (reviewed in diff) | weak: F4 |
| C28 | test named in tasks.md for C28 (reviewed in diff) | weak: F5 |
| C29 | test named in tasks.md for C29 (reviewed in diff) | weak: F4 |
| C30 | test named in tasks.md for C30 (reviewed in diff) | weak: F4 |
| C31 | test named in tasks.md for C31 (reviewed in diff) | yes |
| C32 | test named in tasks.md for C32 (reviewed in diff) | yes |
| C33 | test named in tasks.md for C33 (reviewed in diff) | yes |
| C34 | test named in tasks.md for C34 (reviewed in diff) | yes |
| C35 | test named in tasks.md for C35 (reviewed in diff) | yes |
| C36 | test named in tasks.md for C36 (reviewed in diff) | yes |
| C37 | test named in tasks.md for C37 (reviewed in diff) | yes |
| C38 | test named in tasks.md for C38 (reviewed in diff) | yes |
| C39 | capture r01-snoozed-{light,dark}.png + topbar tests (`inbox_topbar_reads_snoozed_until`) | Picture owned by the screens sub-agent; text held by the topbar test |
| C40 | capture r01-inbox-{light,dark}.png + `inbox_why_*` agents_view tests | Picture owned by the screens sub-agent; but see F1 (agent label) |
| C41 | test named in tasks.md for C41 (reviewed in diff) | weak: F8 |
| C42 | test named in tasks.md for C42 (reviewed in diff) | yes |
| C43 | test named in tasks.md for C43 (reviewed in diff) | yes |
| C44 | test named in tasks.md for C44 (reviewed in diff) | yes |
| C45 | test named in tasks.md for C45 (reviewed in diff) | yes |
| C46 | test named in tasks.md for C46 (reviewed in diff) | yes |
| C47 | test named in tasks.md for C47 (reviewed in diff) | yes |
| C48 | test named in tasks.md for C48 (reviewed in diff) | weak: F10 |
| C49 | test named in tasks.md for C49 (reviewed in diff) | weak: F11 |
| C50 | test named in tasks.md for C50 (reviewed in diff) | yes |
| C51 | test named in tasks.md for C51 (reviewed in diff) | yes |
| C52 | test named in tasks.md for C52 (reviewed in diff) | yes |
| C53 | test named in tasks.md for C53 (reviewed in diff) | yes |
| C54 | test named in tasks.md for C54 (reviewed in diff) | yes |
| C55 | test named in tasks.md for C55 (reviewed in diff) | no: F2 |
| C56 | test named in tasks.md for C56 (reviewed in diff) | yes |
| C57 | test named in tasks.md for C57 (reviewed in diff) | yes |
| C58 | test named in tasks.md for C58 (reviewed in diff) | yes |
| C59 | test named in tasks.md for C59 (reviewed in diff) | yes |
| C60 | test named in tasks.md for C60 (reviewed in diff) | yes |
| C61 | test named in tasks.md for C61 (reviewed in diff) | yes |
| C62 | test named in tasks.md for C62 (reviewed in diff) | yes |
| C63 | test named in tasks.md for C63 (reviewed in diff) | yes |
| C64 | test named in tasks.md for C64 (reviewed in diff) | yes |
| C65 | test named in tasks.md for C65 (reviewed in diff) | yes |
| C66 | test named in tasks.md for C66 (reviewed in diff) | yes |
| C67 | test named in tasks.md for C67 (reviewed in diff) | yes |
| C68 | test named in tasks.md for C68 (reviewed in diff) | weak: F7 |
| C69 | test named in tasks.md for C69 (reviewed in diff) | yes |
| C70 | test named in tasks.md for C70 (reviewed in diff) | no: F1 |
| C71 | test named in tasks.md for C71 (reviewed in diff) | yes |
| C72 | test named in tasks.md for C72 (reviewed in diff) | yes |
| C73 | test named in tasks.md for C73 (reviewed in diff) | yes |
| C74 | test named in tasks.md for C74 (reviewed in diff) | yes |
| C75 | test named in tasks.md for C75 (reviewed in diff) | yes |
| C76 | test named in tasks.md for C76 (reviewed in diff) | yes |
| C77 | test named in tasks.md for C77 (reviewed in diff) | yes |
| C78 | test named in tasks.md for C78 (reviewed in diff) | yes |
| C79 | test named in tasks.md for C79 (reviewed in diff) | yes |
| C80 | test named in tasks.md for C80 (reviewed in diff) | yes |
| C81 | test named in tasks.md for C81 (reviewed in diff) | yes |

Notes: "weak" means the test would still pass if the claim were partly false; "no" means the claim is false or untestable as written. Check-to-test names for non-special rows follow the Test Coverage Matrix in tasks.md.

## Findings

| Finding | Evidence | Fix | Closed |
|---|---|---|---|
| F1 (C70) `why_text` prints the raw agent id ("claude waits for your answer."); spec and capture say "Claude". Test uses the fake agent whose id equals its label, so it cannot fail. | crates/wai/src/agents_view.rs:408; test at :995 | Use `wai_settings::agent_label(&s.agent)`; assert with a built-in id. | |
| F2 (C55) Approval and question both get the hand glyph; the capture draws different glyphs. `inbox_each_status_has_its_glyph` checks only the name. | crates/wai/src/sidebar.rs:2444; test :4455 | Pick glyph by Detail (question vs approval) and assert per kind. | |
| F3 (C20) Toast test accepts closing anywhere between 4 s and 6 s; the criterion is 5 s. | crates/wai/src/workspace.rs:11302 | Assert present at ~4.9 s, gone at ~5.1 s, or set autohide explicitly. | |
| F4 (C27, C29, C30) Menu label to Preset binding is untested except Hour and Evening; swapping Tomorrow and Monday labels passes. | crates/wai/src/sidebar.rs `snooze_presets` | UI test picking Until Tomorrow and Until Monday, asserting `until`. | |
| F5 (C28) Test checks the pure `snooze_presets` flag, not that the menu item is disabled. | crates/wai/src/sidebar.rs:4768 | Open the menu at a faked 18:00 and assert the item is disabled. | |
| F6 (C14) Menu test checks only relative order; no adjacency, separator, or shortcut shown on Mark as Done. | crates/wai/src/sidebar.rs:4584 | Assert the exact leading list and the shortcut on the item. | |
| F7 (C68) Topbar test covers 3 of 9 ladder words and does not compare to the row. | crates/wai/src/topbar.rs:488 | Cover every state or compare to the row label per state. | |
| F8 (C41) `soon` case compares to `lifecycle::topbar` itself (tautological, can cross midnight). | crates/wai/src/topbar.rs:469 | Assert literal "Snoozed until H:MM" at a fixed clock. | |
| F9 (C48) History may already list the session before archiving, so "lists in History" is weakly proven. | crates/wai/src/sidebar.rs:4698 | Assert History lacks the session before and has it after, by id. | |
| F10 (C49) Only the accessible label is asserted, not the tooltip. | crates/wai/src/sidebar.rs:4710 | Assert the tooltip text too. | |
