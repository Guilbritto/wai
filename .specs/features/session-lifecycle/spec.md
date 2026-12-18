# Session Lifecycle Specification

**Approved**: 2026-12-18 - user: "aprovo"

Roadmap item R-01 (`docs/ROADMAP.md`). Decisions D1 to D8 in `context.md`; departures in AD-006, AD-007 and AD-008.

## Problem Statement

wai sorts open sessions only by what the agent is doing. A session that finished stays in the list next to the ones that still need attention, there is no way to park a session until later, and a crashed agent lands in Done, out of sight. With many sessions open the sidebar stops telling the user what to look at next. R-01 adds a lifecycle the user controls (Active, Snoozed, Done, Archive) on top of the agent's status.

## Goals

- [ ] The user can see at a glance which sessions need them: Needs You holds every session waiting on an approval, a question or in error, and the rail badge counts exactly those.
- [ ] The user can park a session (Snooze) or put it away (Mark as Done) in one gesture, and nothing that needs them stays hidden: a parked session wakes on its own when it asks for something.
- [ ] Lifecycle survives a relaunch, and extensions can read it.

## Out of Scope

| Feature | Reason |
| --- | --- |
| "Until Checks Finish" snooze, PR badges, "Waiting on review", "Merged in #N", "Until checks finish on #N" | Need PR data; arrive with R-03 (AD-006) |
| Unread state and bold titles for unread rows | User kept bold for sessions that need them only (AD-007) |
| A wai-owned archive list or an Archive screen | Archive is End session; History already lists ended sessions (D1) |
| Auto-settle (after N days, on PR merge) | Roadmap: auto-settle on merge waits for R-03 |
| Snooze or mark done from an extension | R-01 gives extensions read access only; a write method is its own API change |
| Snooze "Indefinitely", user-defined presets | Not drawn; the four times plus Custom… were chosen (D3) |
| Acting on a whole group or a multi-selection | Not drawn; each row acts on its own session |
| A notification when a snooze ends | Not drawn; the session reappears in its section |
| Lifecycle for Drafts and for sessions an extension hides | Drafts have not started; hidden sessions are not in the sidebar |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --- | --- | --- | --- |
| Where a session lists | Lifecycle first (Snoozed, Done), then status (Needs You, Working, Active) | A parked session stays parked while it works in the background, as in T3 Code; anything that needs the user wakes it first | n |
| Priority of a row's status | approval > question > error > working > plan written > finished > idle | Roadmap R-01 ladder | n |
| What wakes a snoozed session early | an approval, a question, an error, or a turn starting (a message from the user or an extension) | Roadmap R-01 and the banner text; a turn ending does not wake it | n |
| What makes a Done session active | the same four triggers | Undo toast text: "A new message makes it active again." | n |
| Snooze while the session waits on an approval or a question | Disabled | It would wake at once | n |
| Mark as Done while working or waiting on an approval or a question | Disabled | Done means finished for now; an error row can be marked done | n |
| Menu of a Done row | "Mark as Active" in place of "Mark as Done", same ⌘E | The capture draws only an Active row; ⌘E toggles | n |
| Menu of a Snoozed row | "Wake Now" right after Snooze | Same action as the banner's | n |
| Undo after the lifecycle changed again | Does nothing | Restoring an older state would undo the user's newer action | n |
| Undo toast duration | Closes by itself after 5 s | The toast component's own autohide time | n |
| Time words | 24-hour `H:MM`; day is `today`, `tomorrow`, a weekday name within the next 6 days, else `Mon D` (`Dec 24`); a past day is `Today`, `Yesterday`, a weekday within the last 6 days, else `Mon D` | The capture's "Until tomorrow, 9:00", "18:00", "Today, 16:20" | n |
| Wake time storage | An absolute instant (Unix seconds); presets use local time when picked | A timezone change or DST does not move a wake | n |
| Wake check | Within 60 s of the wake time, also after the Mac slept | A one-minute check costs nothing at idle and survives sleep | n |
| Order inside Snoozed | Wake time, soonest first | The next to wake is the next to matter | n |
| Fold state | Active and Snoozed fold like today's sections; the new Done reuses today's `done` key; Snoozed and Done start open | The capture draws them open | n |
| Custom… | A dialog with a date and a time, prefilled with tomorrow 9:00; the moment must be at least 1 minute ahead | gpui-component ships a date picker and a time field | n |
| Question and approval subtitles | `Asks: <question>`, `Wants to edit <file>` (the request carries a diff), else `Wants approval: <title>`; a subagent's name leads: `Explore asks: …` | The capture's "Wants to edit 2 files" and "Explore asks which…" are sample data | n |
| "Why It Needs You" wording | The row's subtitle as a sentence, then "<agent> waits for your answer."; for an error, the error text | The capture's "Explore asks which changelog format to follow. Claude waits for your answer." | n |
| Sessions in a work area | Stay in their area with their lifecycle words | An area is a layout of panes; moving its rows out hides a shown pane from the list that draws it | n |
| Extension fields | `lifecycle` (`active`, `snoozed`, `done`) and `snoozed_until` (Unix seconds, only while snoozed) in `event/session_state` and `sessions/list`; API 1.25 | Roadmap: extensions receive the state in the existing event | n |

**Open questions:** none - all resolved or logged above.

---

## User Stories

### P1: Sections by lifecycle and status ⭐ MVP

**User Story**: As a wai user with many sessions open, I want the sidebar sorted into Needs You, Working, Active, Snoozed and Done so that I see what to look at next.

**Why P1**: Every other story moves sessions between these sections.

**Acceptance Criteria**:

1. WHEN the user opens the Sessions panel THEN the sidebar SHALL list the Open sessions in the sections Needs You, Working, Active, Snoozed, Done, Drafts and then Work Areas and Groups, in that order, as in `captures/r01-inbox-light.png` (LIFE-01)
2. WHILE the dark theme is on the sidebar SHALL draw the sections and rows as in `captures/r01-inbox-dark.png` (LIFE-02)
3. WHILE a session outside a work area is Snoozed the sidebar SHALL list it in Snoozed, whatever the agent is doing (LIFE-03)
4. WHILE a session outside a work area is Done the sidebar SHALL list it in Done (LIFE-04)
5. WHILE a session is Active and waits on an approval, a question, or is in error, the sidebar SHALL list it in Needs You (LIFE-05)
6. WHILE a session is Active and its agent is working, with nothing waiting on the user, the sidebar SHALL list it in Working (LIFE-06)
7. WHILE a session is Active, not working and not waiting on the user, the sidebar SHALL list it in Active (LIFE-07)
8. WHILE a grouped session is Snoozed or Done the sidebar SHALL list it in Snoozed or Done and not inside its group (LIFE-08)
9. WHEN a grouped session becomes Active THEN the sidebar SHALL list it inside its group again (LIFE-09)
10. The sidebar SHALL order the Snoozed section by wake time, soonest first (LIFE-10)
11. WHEN the user folds Active or Snoozed and relaunches wai THEN the section SHALL still be folded (LIFE-11)
12. The Sessions rail badge SHALL count the open sessions shown to the user that are Active and wait on an approval, a question, or are in error (LIFE-12)
13. The sidebar SHALL draw no section heading for a section with no sessions (LIFE-13)

**Independent Test**: Open sessions in each state with the fake agent; the rows land in the five sections and the badge counts Needs You.

---

### P1: Mark as Done ⭐ MVP

**User Story**: As a wai user, I want to mark a finished session as done so that it leaves my active list but stays one message away.

**Why P1**: Settling is the inbox's main gesture.

**Acceptance Criteria**:

1. WHEN the user right-clicks a started session's row THEN wai SHALL show the menu in `captures/r01-inbox-light.png`: Snooze, Mark as Done ⌘E, Archive, a separator, Open to the Side, Rename…, then today's Fork, Continue in terminal and group items (LIFE-14)
2. WHEN the user picks Mark as Done THEN the session SHALL move to Done with the subtitle "Marked as done" (LIFE-15)
3. WHEN the user presses ⌘E THEN the session in the focused pane SHALL be marked done (LIFE-16)
4. WHEN a session is marked done THEN wai SHALL show the toast "Marked as done: <session title>" with the line "A new message makes it active again." and an Undo button, as in `captures/r01-snoozed-light.png` (LIFE-17)
5. WHEN the user clicks Undo THEN the session SHALL return to the lifecycle it had before, a snooze with its same wake time (LIFE-18)
6. IF the session's lifecycle changed again after the toast appeared THEN Undo SHALL leave the session as it is (LIFE-19)
7. WHEN 5 seconds pass after the Undo toast appears THEN wai SHALL close the toast (LIFE-20)
8. WHEN a Done session starts a turn (a message from the user or an extension) THEN it SHALL become Active (LIFE-21)
9. WHEN a Done session asks for an approval, asks a question or enters error THEN it SHALL become Active (LIFE-22)
10. WHILE a session is working or waits on an approval or a question, wai SHALL disable Mark as Done in its menu and ignore ⌘E for it (LIFE-23)
11. WHILE a session is Done its menu SHALL show "Mark as Active" with ⌘E in place of "Mark as Done", and picking it or pressing ⌘E SHALL make it Active (LIFE-24)

**Independent Test**: Finish a fake-agent turn, press ⌘E, see the row in Done and the toast; Undo puts it back in Active; a new message also does.

---

### P1: Snooze ⭐ MVP

**User Story**: As a wai user, I want to snooze a session until a time so that it leaves my list and comes back when it matters, or earlier if it needs me.

**Why P1**: The second inbox gesture; the roadmap's reason for R-01.

**Acceptance Criteria**:

1. WHEN the user hovers Snooze in a row's menu THEN wai SHALL show the submenu in `captures/r01-inbox-light.png` without "Until Checks Finish": For 1 Hour, Until This Evening 18:00, Until Tomorrow 9:00, Until Monday 9:00, a separator, Custom… (LIFE-25)
2. WHEN the user picks For 1 Hour THEN the session SHALL be Snoozed until 60 minutes after that moment (LIFE-26)
3. WHEN the user picks Until This Evening THEN the session SHALL be Snoozed until 18:00 local time that day (LIFE-27)
4. IF the local time is 18:00 or later THEN wai SHALL disable Until This Evening (LIFE-28)
5. WHEN the user picks Until Tomorrow THEN the session SHALL be Snoozed until 9:00 local time the next day (LIFE-29)
6. WHEN the user picks Until Monday THEN the session SHALL be Snoozed until 9:00 local time on the next Monday, 7 days ahead when today is Monday (LIFE-30)
7. WHILE a session is Snoozed its row SHALL show the clock glyph and the subtitle "Until <day>, <H:MM>", as in `captures/r01-snoozed-light.png` (LIFE-31)
8. WHEN a snoozed session's wake time passes THEN within 60 seconds it SHALL become Active, also when the Mac slept through the wake time (LIFE-32)
9. WHEN a snoozed session asks for an approval THEN it SHALL become Active at once (LIFE-33)
10. WHEN a snoozed session asks a question THEN it SHALL become Active at once (LIFE-34)
11. WHEN a snoozed session enters error THEN it SHALL become Active at once (LIFE-35)
12. WHEN a snoozed session starts a turn (a message from the user or an extension) THEN it SHALL become Active at once (LIFE-36)
13. WHILE a session is Snoozed, WHEN its turn ends THEN it SHALL stay Snoozed (LIFE-37)
14. WHILE a session waits on an approval or a question, wai SHALL disable Snooze in its menu (LIFE-38)
15. WHEN the user opens a Snoozed session THEN wai SHALL show the screen in `captures/r01-snoozed-light.png`: the banner "Snoozed until <day> at <H:MM>." then "Wakes early on an approval, a question or an error." with Change… and Wake Now (LIFE-39)
16. WHILE the dark theme is on wai SHALL draw the Snoozed screen as in `captures/r01-snoozed-dark.png` (LIFE-40)
17. WHILE an open session is Snoozed the activity viewer SHALL read "Snoozed until <H:MM>" when it wakes today and "Snoozed until <day>" otherwise (LIFE-41)
18. WHILE an open session is Snoozed the inspector SHALL show the Snoozed section with "Snoozed" set to when it was snoozed ("Today, 16:20") and "Early for" set to "Approvals, questions, errors" (LIFE-42)
19. WHILE an open session is Snoozed its composer SHALL show the placeholder "A new message wakes this session" (LIFE-43)
20. WHEN the user clicks Wake Now on the banner THEN the session SHALL become Active and the banner SHALL close (LIFE-44)
21. WHEN the user clicks Change… on the banner THEN wai SHALL show the Snooze options, and picking one SHALL replace the wake time (LIFE-45)
22. WHILE a session is Snoozed its row menu SHALL show Wake Now right after Snooze, and picking it SHALL make the session Active (LIFE-46)
23. WHEN the user snoozes a Snoozed session again THEN its wake time and its snooze moment SHALL be replaced (LIFE-47)

**Independent Test**: Snooze a fake-agent session for 1 hour, advance the clock, see it return to Active; snooze another and make the fake agent ask for permission: it returns to Needs You at once.

---

### P1: Archive and persistence ⭐ MVP

**User Story**: As a wai user, I want archived sessions out of the Open list and every lifecycle kept across relaunches so that the inbox is the same tomorrow.

**Why P1**: A lifecycle that resets on relaunch is no lifecycle.

**Acceptance Criteria**:

1. WHEN the user picks Archive in a row's menu THEN wai SHALL end the session as End session does today, and the session SHALL be listed in History (LIFE-48)
2. The row's × button SHALL be named "Archive" in its tooltip and accessible name, in place of "End session" (LIFE-49)
3. WHILE a session is working, WHEN the user archives it THEN wai SHALL ask "This session is still working" / "Archiving it stops its turn. Archive it anyway?" with the button "Archive" (LIFE-50)
4. WHEN the user resumes a session from History THEN it SHALL open Active (LIFE-51)
5. WHEN wai relaunches THEN every open session SHALL keep its lifecycle, its wake time and its snooze moment (LIFE-52)
6. IF a restored session's wake time has passed THEN it SHALL be Active (LIFE-53)
7. IF the saved state has no lifecycle for a session (written by an older wai) THEN the session SHALL be Active (LIFE-54)

**Independent Test**: Snooze one session and mark another done, relaunch with the same state file, see both in place; archive a third and find it in History.

---

### P2: One status per row and its words

**User Story**: As a wai user, I want each row and the activity viewer to say in plain words why a session is where it is so that I don't open it to find out.

**Why P2**: The sections work without it; the words make them readable (D4).

**Acceptance Criteria**:

1. The row SHALL show one status, the highest of approval, question, error, working, plan written, finished, idle, with that status's glyph as in `captures/r01-inbox-light.png` (LIFE-55)
2. WHILE a session waits on an approval whose request carries a diff, its row SHALL read "Wants to edit <file name>" (LIFE-56)
3. WHILE a session waits on an approval with no diff, its row SHALL read "Wants approval: <title>" (LIFE-57)
4. WHILE a session waits on a question, its row SHALL read "Asks: <question>" (LIFE-58)
5. WHILE a subagent's approval or question waits on the user, the row SHALL lead with the subagent's name: "<name> wants to edit <file name>", "<name> wants approval: <title>", "<name> asks: <question>" (LIFE-59)
6. WHILE a session is in error its row SHALL read "Agent exited, restart to continue" (LIFE-60)
7. WHEN a turn ends with the agent's end of turn and the session has changed files THEN the row SHALL read "Finished, <N> files changed", or "Finished, 1 file changed" for one (LIFE-61)
8. WHEN a turn ends with the agent's end of turn and the session changed no file THEN the row SHALL read "Finished" (LIFE-62)
9. WHEN a turn ends while the session's mode is `plan` THEN the row SHALL read "Plan written" with the plan glyph (LIFE-63)
10. WHILE a session is working its row SHALL read what the agent does, as today (LIFE-64)
11. WHILE a session is Active, idle and none of the above holds, its row SHALL read "Idle" (LIFE-65)
12. WHILE a session is Done its row SHALL show the outlined check and read "Marked as done" (LIFE-66)
13. WHILE a session waits on an approval or a question its title SHALL be semibold, and every other row's title regular (LIFE-67)
14. WHILE an open session is Active the activity viewer SHALL show the same words as its row (LIFE-68)
15. WHILE an open session is Done the activity viewer SHALL read "Marked as done" (LIFE-69)
16. WHILE a session waits on an approval whose request carries diffs for more than one file, its row SHALL read "Wants to edit <N> files" (LIFE-82)
17. WHILE a row's context menu is open, that row SHALL carry a `boreal` outline, as in `captures/r01-inbox-light.png` (LIFE-85)
18. WHILE the pointer or the keyboard is on an item of a row's menu or of its Snooze submenu, that item SHALL be filled `boreal` with `on_boreal` text and icon, as in `captures/r01-inbox-light.png` (LIFE-86)
19. Each row SHALL name its agent as the agent's display name ("Claude"), not its id ("claude") (LIFE-87)

**Independent Test**: Drive the fake agent through `--ask-permission`, `--ask-question`, `--crash-after` and a plain reply; each row reads as listed.

---

### P2: Why It Needs You

**User Story**: As a wai user, I want the inspector to tell me what a session waits for so that I can answer without scrolling the transcript.

**Why P2**: The row truncates; the inspector has room (D4).

**Acceptance Criteria**:

1. WHILE the open session waits on an approval or a question, the inspector SHALL show the section "Why It Needs You" with the row's words as a sentence followed by "<agent name> waits for your answer.", as in `captures/r01-inbox-light.png` (LIFE-70)
2. WHILE the open session is in error, the inspector SHALL show "Why It Needs You" with the error text wai holds for the session (LIFE-71)
3. WHILE the open session waits on nothing, the inspector SHALL show no "Why It Needs You" section (LIFE-72)
4. WHILE a session that is not Snoozed is open, the inspector SHALL show an "Agents" section that lists only that session's agent and its subagents, each with its status glyph and status words, as in `captures/r01-inbox-light.png`, and no "Context" section and no list of other sessions (LIFE-83)
5. WHILE a Snoozed session is open, the inspector SHALL show the Snoozed section and nothing else, as in `captures/r01-snoozed-light.png` (LIFE-84)

**Independent Test**: Open a session on `--ask-question`; the inspector shows the section; answer it and the section goes.

---

### P2: Custom snooze

**User Story**: As a wai user, I want to snooze until a date and time I choose so that I am not limited to four presets.

**Why P2**: The presets cover most cases (D3 chose to include it).

**Acceptance Criteria**:

1. WHEN the user picks Custom… THEN wai SHALL open a dialog with a date and a time, prefilled with tomorrow at 9:00, and the buttons Cancel and Snooze (LIFE-73)
2. IF the chosen moment is less than 1 minute ahead THEN wai SHALL disable Snooze in the dialog (LIFE-74)
3. WHEN the user clicks Snooze THEN the session SHALL be Snoozed until the chosen moment and the dialog SHALL close (LIFE-75)
4. WHEN the user clicks Cancel or presses Escape THEN the dialog SHALL close and the session SHALL keep its lifecycle (LIFE-76)

**Independent Test**: Snooze until a custom moment two days ahead; the row reads "Until <weekday>, <H:MM>".

---

### P3: Lifecycle for extensions

**User Story**: As an extension author, I want each session's lifecycle in the session events so that my extension can follow the inbox without asking.

**Why P3**: No first-party extension needs it yet; the roadmap asks for it.

**Acceptance Criteria**:

1. The `event/session_state` notification SHALL carry `lifecycle` (`active`, `snoozed` or `done`) and, while snoozed, `snoozed_until` in Unix seconds (LIFE-77)
2. WHEN a session's lifecycle changes THEN wai SHALL send `event/session_state` for it (LIFE-78)
3. Each `sessions/list` entry SHALL carry the same `lifecycle` and `snoozed_until` fields (LIFE-79)
4. The extension API version SHALL be 1.25, and `docs/extensions.md` SHALL describe both fields (LIFE-80)

**Independent Test**: An extension test host reads `sessions/list` and receives the event after a snooze.

---

### P3: Design system entries

**User Story**: As a wai contributor, I want the new pieces in the design system so that the next screen reuses them.

**Why P3**: `CLAUDE.md` requires a new reusable component in `docs/design-system.md` in the same change.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL describe the menu submenu, the Undo toast, the date and time dialog and the snooze banner (LIFE-81)

**Independent Test**: Read the four entries in the doc.

---

## Edge Cases

- WHEN the Mac sleeps through a wake time THEN the session SHALL be Active within 60 s of waking (LIFE-32)
- IF the clock's timezone changes while a session is snoozed THEN its wake instant SHALL not move (covered by storing Unix seconds, LIFE-52)
- IF a snoozed session's wake time passed while wai was closed THEN it SHALL relaunch Active (LIFE-53)
- IF Undo comes after the lifecycle changed again THEN nothing SHALL change (LIFE-19)
- WHEN the user snoozes the session in the focused pane THEN the pane SHALL keep showing it, with the banner (LIFE-39)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Custom… refuses a moment less than 1 minute ahead (LIFE-74); presets are computed, not typed |
| Failure / partial-failure states | An unreadable or missing lifecycle loads as Active (LIFE-54); a past wake loads as Active (LIFE-53) |
| Idempotency / retry / duplicate handling | Snoozing again replaces the wake (LIFE-47); a stale Undo is a no-op (LIFE-19); Mark as Done on a Done row is not offered (LIFE-24) |
| Auth boundaries & rate limits | N/A because wai is a single-user desktop app; extensions read lifecycle under the existing `sessions:read` capability and cannot change it |
| Concurrency / ordering | N/A because every lifecycle change runs on GPUI's main thread in arrival order; an early wake and a timer wake both end in Active |
| Data lifecycle / expiry | A snooze expires at its wake time (LIFE-32); archive ends the session and drops its lifecycle with it (LIFE-48) |
| Observability | Lifecycle changes reach extensions through `event/session_state` (LIFE-78); wai logs no sidebar action today and R-01 adds none |
| External-dependency failure | The agent process exiting is the error status (LIFE-35, LIFE-60); nothing else external is called |
| State-transition integrity | Allowed moves: Active → Snoozed, Done; Snoozed → Active, Done, Snoozed; Done → Active, Snoozed; any → archived. Guards LIFE-23, LIFE-38 |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| LIFE-01 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-02 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-03 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-04 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-05 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-06 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-07 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-08 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-09 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-10 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-11 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-12 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-13 | P1: Sections by lifecycle and status | Design | Pending |
| LIFE-14 | P1: Mark as Done | Design | Pending |
| LIFE-15 | P1: Mark as Done | Design | Pending |
| LIFE-16 | P1: Mark as Done | Design | Pending |
| LIFE-17 | P1: Mark as Done | Design | Pending |
| LIFE-18 | P1: Mark as Done | Design | Pending |
| LIFE-19 | P1: Mark as Done | Design | Pending |
| LIFE-20 | P1: Mark as Done | Design | Pending |
| LIFE-21 | P1: Mark as Done | Design | Pending |
| LIFE-22 | P1: Mark as Done | Design | Pending |
| LIFE-23 | P1: Mark as Done | Design | Pending |
| LIFE-24 | P1: Mark as Done | Design | Pending |
| LIFE-25 | P1: Snooze | Design | Pending |
| LIFE-26 | P1: Snooze | Design | Pending |
| LIFE-27 | P1: Snooze | Design | Pending |
| LIFE-28 | P1: Snooze | Design | Pending |
| LIFE-29 | P1: Snooze | Design | Pending |
| LIFE-30 | P1: Snooze | Design | Pending |
| LIFE-31 | P1: Snooze | Design | Pending |
| LIFE-32 | P1: Snooze | Design | Pending |
| LIFE-33 | P1: Snooze | Design | Pending |
| LIFE-34 | P1: Snooze | Design | Pending |
| LIFE-35 | P1: Snooze | Design | Pending |
| LIFE-36 | P1: Snooze | Design | Pending |
| LIFE-37 | P1: Snooze | Design | Pending |
| LIFE-38 | P1: Snooze | Design | Pending |
| LIFE-39 | P1: Snooze | Design | Pending |
| LIFE-40 | P1: Snooze | Design | Pending |
| LIFE-41 | P1: Snooze | Design | Pending |
| LIFE-42 | P1: Snooze | Design | Pending |
| LIFE-43 | P1: Snooze | Design | Pending |
| LIFE-44 | P1: Snooze | Design | Pending |
| LIFE-45 | P1: Snooze | Design | Pending |
| LIFE-46 | P1: Snooze | Design | Pending |
| LIFE-47 | P1: Snooze | Design | Pending |
| LIFE-48 | P1: Archive and persistence | Design | Pending |
| LIFE-49 | P1: Archive and persistence | Design | Pending |
| LIFE-50 | P1: Archive and persistence | Design | Pending |
| LIFE-51 | P1: Archive and persistence | Design | Pending |
| LIFE-52 | P1: Archive and persistence | Design | Pending |
| LIFE-53 | P1: Archive and persistence | Design | Pending |
| LIFE-54 | P1: Archive and persistence | Design | Pending |
| LIFE-55 | P2: One status per row and its words | Design | Pending |
| LIFE-56 | P2: One status per row and its words | Design | Pending |
| LIFE-57 | P2: One status per row and its words | Design | Pending |
| LIFE-58 | P2: One status per row and its words | Design | Pending |
| LIFE-59 | P2: One status per row and its words | Design | Pending |
| LIFE-60 | P2: One status per row and its words | Design | Pending |
| LIFE-61 | P2: One status per row and its words | Design | Pending |
| LIFE-62 | P2: One status per row and its words | Design | Pending |
| LIFE-63 | P2: One status per row and its words | Design | Pending |
| LIFE-64 | P2: One status per row and its words | Design | Pending |
| LIFE-65 | P2: One status per row and its words | Design | Pending |
| LIFE-66 | P2: One status per row and its words | Design | Pending |
| LIFE-67 | P2: One status per row and its words | Design | Pending |
| LIFE-68 | P2: One status per row and its words | Design | Pending |
| LIFE-69 | P2: One status per row and its words | Design | Pending |
| LIFE-70 | P2: Why It Needs You | Design | Pending |
| LIFE-71 | P2: Why It Needs You | Design | Pending |
| LIFE-72 | P2: Why It Needs You | Design | Pending |
| LIFE-73 | P2: Custom snooze | Design | Pending |
| LIFE-74 | P2: Custom snooze | Design | Pending |
| LIFE-75 | P2: Custom snooze | Design | Pending |
| LIFE-76 | P2: Custom snooze | Design | Pending |
| LIFE-77 | P3: Lifecycle for extensions | Design | Pending |
| LIFE-78 | P3: Lifecycle for extensions | Design | Pending |
| LIFE-79 | P3: Lifecycle for extensions | Design | Pending |
| LIFE-80 | P3: Lifecycle for extensions | Design | Pending |
| LIFE-81 | P3: Design system entries | Design | Pending |
| LIFE-82 | P2: One status per row and its words | Design | Pending |
| LIFE-83 | P2: Why It Needs You | Design | Pending |
| LIFE-84 | P2: Why It Needs You | Design | Pending |
| LIFE-85 | P2: One status per row and its words | Design | Pending |
| LIFE-86 | P2: One status per row and its words | Design | Pending |
| LIFE-87 | P2: One status per row and its words | Design | Pending |

**Coverage:** 82 total, 0 mapped to tasks, 82 unmapped ⚠️

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| Snooze submenu item "Until Checks Finish" (disabled) | No such item | y - AD-006 |
| Row subtitle "Until checks finish on #44" | Not reachable without that item | y - AD-006 |
| PR badges "#41", "#40" on rows | No PR badge | y - AD-006 |
| Row subtitles "Waiting on review", "Merged in #40" | No PR subtitles; a finished row reads "Finished…", a done row "Marked as done" | y - AD-006 |
| Working row subtitle "wai, worktree theme-import" | What the agent does, as today | y - AD-007 |
| Semibold titles on finished, unread rows ("Updater retries on 502", "Terminal tab reorder") | Semibold only while a session waits on an approval or a question | y - AD-007 |
| Row menu with five items | The five items in the drawn order, then today's Fork, Continue in terminal and group items | y - AD-008 |
| Question card with radio options, Decline and a blue Submit | wai's question card as it is (options in boxes, Submit, Decline, Cancel) | y - AD-009, user: "8: sugestão" |
| Status line "Waiting for you 1:12" and "⌘. stops the turn" | wai's status line as it is: the turn's timer and "Esc to stop" | y - AD-009, user: "9: sugestão" |
| Composer with an attach clip, "Default Mode", an "Opus" picker and a blue send | wai's composer as it is ("+", the terminal button, "Default", the stop button) | y - AD-009, user: "10: sugestão" |
| Header icons: terminal, search, pull request, panel | Terminal, the native browser's globe, search, panel; the pull request icon arrives with R-03 | y - AD-009, user: "13: Sugestão" |
| Undo toast beside the composer | The toast in the same place and width, over the end of wai's wider composer (its send button) for 5 s | y - AD-010, user: "segue o recomendado" |

## Sources

- `docs/ROADMAP.md` R-01 (branch `docs/roadmap`) - scope, priority ladder, wake triggers
- `context.md` D1 to D8 - the user's answers
- T3 Code `docs/user/thread-sidebar.md` (Settle, snooze, and archive) - prior art for settle and snooze
- ![r01-inbox-light](captures/r01-inbox-light.png) - binding - sidebar sections, row glyphs and subtitles, the row menu with the Snooze submenu, inspector "Why It Needs You", light theme
- ![r01-inbox-dark](captures/r01-inbox-dark.png) - binding - the same screen, dark theme
- ![r01-snoozed-light](captures/r01-snoozed-light.png) - binding - a snoozed session open: banner, activity viewer, inspector Snoozed section, composer placeholder, the Undo toast, light theme
- ![r01-snoozed-dark](captures/r01-snoozed-dark.png) - binding - the same screen, dark theme

---

## Success Criteria

- [ ] With 10 or more sessions open, every session waiting on the user is in Needs You and counted by the badge, none in Done.
- [ ] A snoozed session that asks for an approval is back in Needs You in under 1 second.
- [ ] After a relaunch, every snoozed and done session is where it was.
