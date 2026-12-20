# Review Pane Specification

**Approved**: 2026-12-19 - user: "sim"

Roadmap item R-04 (`docs/ROADMAP.md`). Decisions D1 and D2 in `context.md`; departure in AD-011. Defaults follow Orca where the mockup is silent (owner's standing rule, `context.md`).

## Problem Statement

wai shows an agent's edits only inside the transcript, turn by turn, with no view of everything a session has left uncommitted or of the whole branch against its base. To ask for changes the user retypes file names and line numbers into the composer. R-04 adds a Review pane beside the session: the session's changes in three diffs, comments on lines, and one message that sends them all to the agent.

## Goals

- [ ] From any session, one click or ⌘⌥R shows its changes as this turn's edits, the uncommitted work, or the branch against its base, without leaving wai.
- [ ] The user leaves comments on lines or ranges and sends all of them to the agent as one message, with file and line for each.
- [ ] Comments are never lost by closing Review, switching tabs or relaunching wai.

## Out of Scope

| Feature | Reason |
| --- | --- |
| Commit, stage, revert or discard from Review | R-03 owns committing; the roadmap puts Commit in the inspector |
| Picking which turn This Turn shows | Not drawn; the newest turn that edited files |
| Picking the base branch of Against | Not drawn; the repository's default branch |
| Comments on deleted lines | Orca: a deleted line is not in the file the agent edits |
| Syntax highlighting, side-by-side diff, image previews | Not drawn; the mockup draws a plain unified diff |
| Fetching the remote before Against | Review reads the repository as it is; no network |
| Keeping the Review pane open across a relaunch | The editor pane is not kept either; comments are |
| An extension API for Review or its comments | No extension needs it yet |
| Comments on This Turn lines wai cannot place in the current file | They have no line number to send |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --- | --- | --- | --- |
| Where Review opens | The first empty pane, else a new pane at the right end while there are fewer than 4, else the last pane that is not the focused one; that pane's session stays in the open list | The editor pane's rule (`editor_pane`), keeping the session under review in view | n |
| Panes | At most one Review pane | Like the editor pane | n |
| Whose changes Review shows | The session of the most recently focused pane that shows a session | T3 follows the active thread; the mockup puts Review beside its session | n |
| Tab on open | Uncommitted; This Turn in a folder outside Git | The mockup's selected tab | n |
| Tab when the shown session changes | Stays, unless it is disabled for the new session; then This Turn | The user's pick is kept | n |
| This Turn | The newest turn of the session with an Edits block, the running one included, from the diffs the agent reported | The Edits block's data (`chat/edits.rs`) | n |
| This Turn line numbers | New-file numbers where the edit's new text is found once in the current file; otherwise no numbers, no commenting, and the notice "File changed since this edit — open it to compare" | The Edits block's Open and Revert already place a snippet this way | n |
| Uncommitted | The working tree against `HEAD` (staged and unstaged), plus untracked files Git does not ignore | Orca includes untracked files | n |
| Against | The working tree against the merge base of `HEAD` and the default branch (`origin/<default>` when it exists, else `<default>`), plus untracked files | Orca's base; `git::repo` already resolves the default branch | n |
| Tab counts | Files each tab lists | The mockup's "Uncommitted 3" beside a two-file sample is sample data | n |
| Paths | Relative to the repository root; This Turn relative to the session folder, absolute outside it | Git's paths; the Edits block's paths | n |
| When diffs refresh | On open, on a tab pick, when the shown session's turn ends, and within 2 s of a file change under the session folder; no polling while open, no work while closed | Orca refreshes on file events and turn end; wai does no work at idle | n |
| Git runs | One at a time; requests during a run coalesce into one more run | Burst of agent writes costs one extra run | n |
| Refresh under an open comment box | The shown diff does not change until the box closes | Lines would move under the box | n |
| Comment targets | A single line, or a range by dragging over the line numbers; added and unchanged lines only | Orca | n |
| Where comments live | One list per session, shown in every tab where its file and line appear, saved with the session in wai's state | Orca keeps notes across tabs and restarts | n |
| A comment whose line is not in the shown diff | Under its file's diff, after the last line | It stays visible and deletable | n |
| A comment whose file is not in the shown tab | In a section "Not in this diff" after the last file, under its path | It stays visible and deletable | n |
| Opening a second comment box | Not possible while the open box holds text; an empty box gives way to the new one | No typed text is lost | n |
| Delete a comment | At once, no confirmation | The mockup's trash; Orca deletes at once | n |
| Message format | Each comment as `File: <path>`, then `Line: <n>` or `Lines: <a>-<b>`, then `User comment: "<body>"` with `\`, `"`, CR and LF escaped as `\\`, `\"`, `\r`, `\n`; comments joined by a blank line, sorted by path then first line | Orca's `formatDiffComments` | n |
| Sending mid-turn | Steers when the agent supports it, else queues, as the composer does | Orca sends mid-turn | n |
| When comments leave | When the message reaches the transcript or the queue | A failed hand-off keeps them; a second click finds none | n |
| Send to an unloaded session | Loads it, then sends | As an extension prompt does (`prompt_text`) | n |
| Discard | Asks "Discard N comments?" (or "Discard 1 comment?") with Cancel and Discard | Orca confirms clearing all notes | n |
| Limits | 2,000 lines per file, then "Open file to see all"; Binary or over 10 MB: "Binary file changed"; 300 files per tab, then "<N> more files not shown" | The Edits block's 2,000; Orca's 10 MB; 300 is wai's own cap so a huge branch stays responsive | n |
| Long lines | Wrap | Panes are narrow at 4 across; a review shows the whole line. Departs from Orca, whose Monaco scrolls sideways | n |
| Review button tooltip and hide | "Show/Hide Review (⌘⌥R)"; listed as "Review" in the toolbar's hide menu | The Browser button's wording; every toolbar item can be hidden | n |

**Open questions:** none - D1 and D2 answered by the user; the rest logged above.

---

## User Stories

### P1: Open Review beside the session ⭐ MVP

**User Story**: As a wai user, I want a Review pane beside my session so that I read its changes without leaving the conversation.

**Why P1**: Every other story lives in this pane.

**Acceptance Criteria**:

1. WHEN the user clicks the Review button THEN wai SHALL open the Review pane beside the session, as in `captures/r04-review-light.png` (REV-01)
2. WHILE the dark theme is on wai SHALL draw the Review pane as in `captures/r04-review-dark.png` (REV-02)
3. The toolbar capsule SHALL hold the Review button between Search and the Inspector button, with the git-compare icon and the tooltip "Show/Hide Review (⌘⌥R)" (REV-03)
4. WHILE Review is open the Review button SHALL be drawn pressed (REV-04)
5. WHEN the user presses ⌘⌥R THEN wai SHALL open Review when it is closed and close it when it is open (REV-05)
6. WHEN the user clicks the Review pane's × ("Close Review, ⌘⌥R") or the pressed Review button THEN wai SHALL close the Review pane (REV-06)
7. WHEN Review opens THEN it SHALL take the first empty pane, else a new pane at the right end while there are fewer than 4 panes, else the last pane that is not the focused one (REV-07)
8. The workspace SHALL hold at most one Review pane (REV-08)
9. WHEN the user focuses a pane that shows another session THEN Review SHALL show that session's changes (REV-09)
10. IF no pane shows a session THEN Review SHALL read "Open a session to review its changes." (REV-10)
11. WHEN wai relaunches THEN Review SHALL be closed (REV-11)
12. WHILE Review is open on an Active session that is neither working nor waiting on the user, and its tab lists N files (N ≥ 1), the activity viewer SHALL read "Reviewing N changed files", or "Reviewing 1 changed file" (REV-12)
13. WHILE the session under review is working, waits on the user or is in error, the activity viewer SHALL show the session's own words (REV-13)
14. WHEN the user hides "Review" in the toolbar's hide menu THEN the toolbar SHALL not show the Review button, and ⌘⌥R SHALL still toggle Review (REV-14)
15. IF the last pane that is not the focused one is the editor's THEN Review SHALL take the last pane that is neither the focused one nor the editor's (REV-76)
16. WHILE Review has the focus the sidebar SHALL mark the row of the session Review shows as the shown session, as in `captures/r04-review-light.png` (REV-79)

**Independent Test**: With a fake-agent session open, press ⌘⌥R: Review opens to its right, the button is pressed; press ⌘⌥R again: it closes.

---

### P1: Three diffs of the session ⭐ MVP

**User Story**: As a wai user, I want to see this turn's edits, my uncommitted work and the whole branch so that I pick how much of the change to read.

**Why P1**: The roadmap's diff tabs.

**Acceptance Criteria**:

1. Review SHALL show the tabs "This Turn", "Uncommitted" and "Against <default branch>", each followed by the number of files it lists (REV-15)
2. WHEN Review opens on a session in a Git repository THEN it SHALL select Uncommitted (REV-16)
3. WHEN the user picks a tab THEN Review SHALL show that tab's diff (REV-17)
4. WHEN the shown session changes THEN Review SHALL keep the selected tab, or select This Turn when the tab is disabled for that session (REV-18)
5. WHILE This Turn is selected Review SHALL show the diffs of the newest turn of the session that edited files, the running turn included (REV-19)
6. WHILE Uncommitted is selected Review SHALL show the working tree against `HEAD`, staged and unstaged, plus untracked files Git does not ignore (REV-20)
7. WHILE Against is selected Review SHALL show the working tree against the merge base of `HEAD` and the default branch, using `origin/<default>` when it exists, plus untracked files Git does not ignore (REV-21)
8. Each file SHALL show its path and its added and removed line counts ("+46 −2"), then its lines, each with its line number, its sign and its text, as in `captures/r04-review-light.png` (REV-22)
9. An added or unchanged line SHALL carry its number in the current file, and a removed line its number in the old file (REV-23)
10. WHERE a This Turn edit's new text is found exactly once in the current file, its lines SHALL carry their numbers in the current file (REV-24)
11. IF a This Turn edit's new text is not found exactly once in the current file THEN its lines SHALL carry no numbers and the file SHALL show "File changed since this edit — open it to compare" (REV-25)
12. IF the session's folder is not in a Git repository THEN Review SHALL select This Turn and disable Uncommitted and Against with the tooltip "Not a Git repository" (REV-26)
13. IF the repository has no commits THEN Uncommitted SHALL list every file Git does not ignore as added, and Against SHALL be disabled with the tooltip "No commits yet" (REV-27)
14. IF `HEAD` and the default branch share no commit THEN Against SHALL be disabled with the tooltip "No common commit with <default branch>" (REV-28)
15. IF a tab lists no files THEN Review SHALL read "No turn has changed files yet.", "No uncommitted changes." or "No changes against <default branch>." for This Turn, Uncommitted and Against (REV-29)
16. WHILE a tab's first diff is loading Review SHALL read "Loading changes…" (REV-30)
17. IF Git fails THEN Review SHALL read "Could not read the changes: <first line of Git's error>" (REV-31)
18. WHEN the shown session's turn ends THEN Review SHALL refresh the counts and the shown diff (REV-32)
19. WHEN a file under the session's folder changes THEN Review SHALL show the change within 2 seconds (REV-33)
20. WHILE Review is closed wai SHALL run no Git command for it (REV-34)
21. WHILE a Git run for Review is in progress, further refresh requests SHALL coalesce into one run after it (REV-35)
22. WHILE a comment box is open the shown diff SHALL not change, and a refresh that came meanwhile SHALL apply when the box closes (REV-36)
23. Review SHALL wrap a line longer than the pane's width (REV-37)
24. The tabs SHALL sit on the left in a track only as wide as its three tabs, each tab as wide as the widest, its count in the regular weight and the muted colour, as in `captures/r04-review-light.png` (REV-80)
25. WHILE the pane is narrower than the three tabs the track SHALL fill the pane's width, keep the tabs equal and cut their names with an ellipsis, so every tab stays inside the pane and can be clicked (REV-81)

**Independent Test**: In a temporary repository with one commit on `main` and a branch: commit a change, edit a file, add an untracked file; Uncommitted lists two files, Against three, This Turn the fake agent's edit.

---

### P1: Comment on lines ⭐ MVP

**User Story**: As a wai user, I want to comment on a line or a range in the diff so that the agent gets my feedback tied to the code.

**Why P1**: The roadmap's inline comments.

**Acceptance Criteria**:

1. WHILE the pointer is on an added or unchanged line with a number, Review SHALL show a "+" in its gutter named "Comment on line <n>" (REV-38)
2. WHEN the user clicks that "+" THEN Review SHALL open a comment box under the line, as in `captures/r04-review-light.png` (REV-39)
3. WHEN the user drags over the numbers of lines in one file THEN Review SHALL highlight the added and unchanged lines from the first to the last line dragged over and open the comment box under the last (REV-40)
4. The comment box SHALL show a text field, the hint "⌘↩ adds it", and the buttons "Cancel" and "Add Comment" (REV-41)
5. WHILE the comment box's text is empty or only spaces, "Add Comment" SHALL be disabled and ⌘↩ SHALL do nothing (REV-42)
6. WHEN the user clicks "Add Comment" or presses ⌘↩ THEN Review SHALL close the box and show the comment card under the last line of its range (REV-43)
7. The comment card SHALL show "You", "Line <n>" or "Lines <a> to <b>", an Edit Comment button, a Delete Comment button and the comment's text, as in `captures/r04-review-light.png` (REV-44)
8. WHEN the user clicks "Cancel" or presses Escape in the box THEN Review SHALL close the box without saving (REV-45)
9. Review SHALL offer no comment gesture on removed lines and on lines with no number (REV-46)
10. WHILE a comment box holds text, Review SHALL open no other comment box (REV-47)
11. WHEN the user starts a comment elsewhere while an empty box is open THEN the empty box SHALL close and the new one open (REV-48)
12. WHEN the user clicks Edit Comment THEN Review SHALL show the box with the comment's text, the hint "⌘↩ saves it" and the buttons "Cancel" and "Save" (REV-49)
13. WHEN the user saves an edit THEN the card SHALL show the new text (REV-50)
14. WHEN the user clicks Delete Comment THEN Review SHALL remove the comment at once (REV-51)
15. The session's comments SHALL show in every tab whose diff has their file and line (REV-52)
16. IF a comment's line is not in the shown diff of its file THEN its card SHALL show after that file's last line (REV-53)
17. IF a comment's file is not in the shown tab THEN its card SHALL show under its path in a section "Not in this diff" after the last file (REV-54)
18. WHEN the user closes Review, switches tabs or relaunches wai THEN the session's comments SHALL remain (REV-55)
19. WHEN the session ends THEN wai SHALL drop its comments (REV-56)

**Independent Test**: Comment on one line and on a three-line range, switch tabs, close and reopen Review, relaunch: both cards are there with their text.

---

### P1: Send all comments in one message ⭐ MVP

**User Story**: As a wai user, I want to send every comment to the agent at once so that it gets my whole review in one turn.

**Why P1**: The point of commenting.

**Acceptance Criteria**:

1. WHILE the session has at least one comment Review SHALL show a footer with "N comments, sent as one message" (or "1 comment, sent as one message"), a "Discard" button and the button "Send N Comments to <agent name>" (or "Send 1 Comment to <agent name>"), as in `captures/r04-review-light.png` (REV-57)
2. WHILE the session has no comments Review SHALL show no footer (REV-58)
3. WHEN the user clicks Send THEN wai SHALL send the session one message holding every comment as `File: <path>`, `Line: <n>` or `Lines: <a>-<b>`, and `User comment: "<text>"`, comments separated by a blank line (REV-59)
4. The message SHALL list comments sorted by path, then by first line (REV-60)
5. The message SHALL escape `\`, `"`, carriage return and line feed in a comment's text as `\\`, `\"`, `\r` and `\n` (REV-61)
6. WHEN the message reaches the transcript or the session's queue THEN wai SHALL delete the session's comments (REV-62)
7. WHILE the session is in a turn, WHEN the user clicks Send THEN wai SHALL steer the turn when the agent supports steering, else queue the message, as the composer does (REV-63)
8. WHILE the session is starting, waits on an approval or a question, is in error or runs in the terminal, Send SHALL be disabled (REV-64)
9. WHEN the user sends to a session that is not loaded THEN wai SHALL load it and then send the message (REV-65)
10. WHEN the user clicks Discard THEN wai SHALL ask "Discard N comments?" (or "Discard 1 comment?") with "Cancel" and "Discard" (REV-66)
11. WHEN the user confirms Discard THEN wai SHALL delete the session's comments (REV-67)
12. WHEN the user clicks Send twice quickly THEN wai SHALL send one message (REV-68)
13. The Discard question SHALL read "They are deleted and not sent." under its title (REV-77)

**Independent Test**: Add two comments in two files, click Send: the fake agent receives one prompt with both blocks in path order, and the footer goes away.

---

### P2: Large and unusual changes

**User Story**: As a wai user, I want Review to stay responsive on big branches and odd files so that a large change does not freeze the app.

**Why P2**: The P1 stories work on ordinary changes without these bounds.

**Acceptance Criteria**:

1. IF a file's diff has more than 2,000 lines THEN Review SHALL show the first 2,000 and the line "Open file to see all" (REV-69)
2. IF a file is binary or larger than 10 MB THEN Review SHALL show its header and "Binary file changed" in place of lines (REV-70)
3. IF a tab lists more than 300 files THEN Review SHALL show the first 300 and the line "<N> more files not shown" (REV-71)
4. WHEN a file was deleted THEN Review SHALL show all its lines as removed (REV-72)
5. WHEN a file was renamed THEN its header SHALL read "<old path> → <new path>" (REV-73)
6. WHEN the user clicks "Open file to see all" THEN wai SHALL open the file in the editor pane (REV-74)
7. IF a tab lists 301 files THEN the line under the last file SHALL read "1 more file not shown" (REV-78)

**Independent Test**: A repository with a 3,000-line change, a PNG, a renamed file and a deleted file shows each as listed.

---

### P3: Design system entries

**User Story**: As a wai contributor, I want Review's pieces in the design system so that the next screen reuses them.

**Why P3**: `CLAUDE.md` requires a new reusable component in `docs/design-system.md` in the same change.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL list the Review button in the toolbar capsule and describe the review diff, the comment box, the comment card and the review footer (REV-75)

**Independent Test**: Read the entries in the doc.

---

## Edge Cases

- IF the session's folder is a subfolder of the repository THEN Review SHALL show the whole repository's changes with repository-relative paths (REV-20, REV-21)
- IF the shown session ends while Review is open THEN Review SHALL show the next most recently focused session, or "Open a session to review its changes." (REV-09, REV-10)
- IF a comment's line moved after the user commented THEN the comment SHALL keep its saved line number (REV-53)
- WHEN the agent writes many files in a burst THEN Review SHALL run at most one Git refresh after the running one (REV-35)
- IF Send is clicked while a permission prompt is open THEN nothing SHALL be sent (REV-64)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Empty comments refused (REV-42); 2,000 lines per file, 300 files per tab, 10 MB binary threshold (REV-69 to REV-71); comment text escaped in the message (REV-61) |
| Failure / partial-failure states | A Git error shows its first line (REV-31); comments leave only once the message is in the transcript or queue (REV-62) |
| Idempotency / retry / duplicate handling | A double Send sends once (REV-68); refreshes coalesce (REV-35) |
| Auth boundaries & rate limits | N/A because wai is a single-user desktop app and Review reads only the local repository |
| Concurrency / ordering | One Git run at a time (REV-35); no diff change under an open box (REV-36); comments change on the main thread in arrival order |
| Data lifecycle / expiry | Comments live with the session, survive relaunch (REV-55), leave on send, discard, delete or session end (REV-51, REV-56, REV-62, REV-67) |
| Observability | N/A because Review adds no background work worth logging; a Git failure is shown in the pane (REV-31) |
| External-dependency failure | Git missing or failing shows the error (REV-31); a folder outside Git keeps This Turn (REV-26) |
| State-transition integrity | Comment: none → box → saved → editing → saved, or deleted/sent/discarded; Send disabled while the session cannot take a message (REV-64) |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| REV-01 | P1: Open Review beside the session | Design | Pending |
| REV-02 | P1: Open Review beside the session | Design | Pending |
| REV-03 | P1: Open Review beside the session | Design | Pending |
| REV-04 | P1: Open Review beside the session | Design | Pending |
| REV-05 | P1: Open Review beside the session | Design | Pending |
| REV-06 | P1: Open Review beside the session | Design | Pending |
| REV-07 | P1: Open Review beside the session | Design | Pending |
| REV-08 | P1: Open Review beside the session | Design | Pending |
| REV-09 | P1: Open Review beside the session | Design | Pending |
| REV-10 | P1: Open Review beside the session | Design | Pending |
| REV-11 | P1: Open Review beside the session | Design | Pending |
| REV-12 | P1: Open Review beside the session | Design | Pending |
| REV-13 | P1: Open Review beside the session | Design | Pending |
| REV-14 | P1: Open Review beside the session | Design | Pending |
| REV-15 | P1: Three diffs of the session | Design | Pending |
| REV-16 | P1: Three diffs of the session | Design | Pending |
| REV-17 | P1: Three diffs of the session | Design | Pending |
| REV-18 | P1: Three diffs of the session | Design | Pending |
| REV-19 | P1: Three diffs of the session | Design | Pending |
| REV-20 | P1: Three diffs of the session | Design | Pending |
| REV-21 | P1: Three diffs of the session | Design | Pending |
| REV-22 | P1: Three diffs of the session | Design | Pending |
| REV-23 | P1: Three diffs of the session | Design | Pending |
| REV-24 | P1: Three diffs of the session | Design | Pending |
| REV-25 | P1: Three diffs of the session | Design | Pending |
| REV-26 | P1: Three diffs of the session | Design | Pending |
| REV-27 | P1: Three diffs of the session | Design | Pending |
| REV-28 | P1: Three diffs of the session | Design | Pending |
| REV-29 | P1: Three diffs of the session | Design | Pending |
| REV-30 | P1: Three diffs of the session | Design | Pending |
| REV-31 | P1: Three diffs of the session | Design | Pending |
| REV-32 | P1: Three diffs of the session | Design | Pending |
| REV-33 | P1: Three diffs of the session | Design | Pending |
| REV-34 | P1: Three diffs of the session | Design | Pending |
| REV-35 | P1: Three diffs of the session | Design | Pending |
| REV-36 | P1: Three diffs of the session | Design | Pending |
| REV-37 | P1: Three diffs of the session | Design | Pending |
| REV-38 | P1: Comment on lines | Design | Pending |
| REV-39 | P1: Comment on lines | Design | Pending |
| REV-40 | P1: Comment on lines | Design | Pending |
| REV-41 | P1: Comment on lines | Design | Pending |
| REV-42 | P1: Comment on lines | Design | Pending |
| REV-43 | P1: Comment on lines | Design | Pending |
| REV-44 | P1: Comment on lines | Design | Pending |
| REV-45 | P1: Comment on lines | Design | Pending |
| REV-46 | P1: Comment on lines | Design | Pending |
| REV-47 | P1: Comment on lines | Design | Pending |
| REV-48 | P1: Comment on lines | Design | Pending |
| REV-49 | P1: Comment on lines | Design | Pending |
| REV-50 | P1: Comment on lines | Design | Pending |
| REV-51 | P1: Comment on lines | Design | Pending |
| REV-52 | P1: Comment on lines | Design | Pending |
| REV-53 | P1: Comment on lines | Design | Pending |
| REV-54 | P1: Comment on lines | Design | Pending |
| REV-55 | P1: Comment on lines | Design | Pending |
| REV-56 | P1: Comment on lines | Design | Pending |
| REV-57 | P1: Send all comments in one message | Design | Pending |
| REV-58 | P1: Send all comments in one message | Design | Pending |
| REV-59 | P1: Send all comments in one message | Design | Pending |
| REV-60 | P1: Send all comments in one message | Design | Pending |
| REV-61 | P1: Send all comments in one message | Design | Pending |
| REV-62 | P1: Send all comments in one message | Design | Pending |
| REV-63 | P1: Send all comments in one message | Design | Pending |
| REV-64 | P1: Send all comments in one message | Design | Pending |
| REV-65 | P1: Send all comments in one message | Design | Pending |
| REV-66 | P1: Send all comments in one message | Design | Pending |
| REV-67 | P1: Send all comments in one message | Design | Pending |
| REV-68 | P1: Send all comments in one message | Design | Pending |
| REV-69 | P2: Large and unusual changes | Design | Pending |
| REV-70 | P2: Large and unusual changes | Design | Pending |
| REV-71 | P2: Large and unusual changes | Design | Pending |
| REV-72 | P2: Large and unusual changes | Design | Pending |
| REV-73 | P2: Large and unusual changes | Design | Pending |
| REV-74 | P2: Large and unusual changes | Design | Pending |
| REV-75 | P3: Design system entries | Design | Pending |
| REV-76 | P1: Open Review beside the session | Verification fix (F7) | Pending |
| REV-77 | P1: Send all comments in one message | Verification fix (F9) | Pending |
| REV-78 | P2: Large and unusual changes | Verification fix (F8) | Pending |
| REV-79 | P1: Open Review beside the session | Screens fix (user 2026-12-20: "4. mockup") | Pending |
| REV-80 | P1: Three diffs of the session | Screens fix (user 2026-12-20: "Mockup (compactas)") | Pending |
| REV-81 | P1: Three diffs of the session | Follows REV-80 (compact tabs in a narrow pane) | Pending |

**Coverage:** 81 total, 0 mapped to tasks, 81 unmapped ⚠️

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| Review button in the toolbar capsule, which the locked Layout lists as terminal, search, inspector | The button, and `docs/design-system.md` lists it | y - AD-011 |
| Toolbar capsule without a globe | wai's globe (browser) button stays between terminal and search | y - 2026-12-20 user: "1. wai" |
| Window 982 pt tall, the diff's end and the space under it in view | Review fills whatever height the monitor gives the window | y - 2026-12-20 user: "2. isso é indiferente, vai ficar com a altura do monitor" |
| Bottom bar with `MCP 4`, `Remote on`, `Week 38%` | Those items come from extensions; the picture shows the build's own bar | y - 2026-12-20 user: "3. isso é irelevante, esses dados vem com uma extensão." |
| Range highlight teal | wai's light blue selection | y - 2026-12-20 user picked "wai (azul claro)" |
| `Add Comment` a grey small button | wai's blue primary button | y - 2026-12-20 user picked "wai (azul)" |

## Sources

- `docs/ROADMAP.md` R-04 (branch `docs/roadmap`) - diff tabs, line comments, one message, Review toggle in the capsule
- `/tmp/wai-research/orca` `src/shared/file-review/diff-comments-format.ts` - message format and escaping
- ![r04-review-light](captures/r04-review-light.png) - binding - Review pane beside the session, tabs, diff, comment card, open comment box, footer, Review button pressed, activity "Reviewing 3 changed files"
- ![r04-review-dark](captures/r04-review-dark.png) - binding - the same in the dark theme

---

## Success Criteria

- [ ] From a session with changes, the user reads each of the three diffs and sends two comments to the agent in under a minute, with no typing of paths or line numbers.
- [ ] No comment is lost across closing Review, switching tabs or relaunching.
- [ ] On a branch with 300 changed files, Review shows its first file within 2 s of opening the tab.
