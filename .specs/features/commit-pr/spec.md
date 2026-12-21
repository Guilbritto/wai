# Commit and Pull Request Specification

**Approved**: 2026-12-20 - user: "pode seguir"

Roadmap item R-03 (`docs/ROADMAP.md`). Decisions D1 and D2 in `context.md`; departures in AD-007, AD-009, AD-012, AD-013, AD-014 and AD-015. Defaults follow Orca where the mockups are silent (owner's standing rule, `context.md`); the PR watch follows T3 Code, since Orca has none.

## Problem Statement

wai cannot commit. After an agent finishes, the user leaves wai for a terminal or another app to stage, commit, push and open a pull request, and then watches the PR's checks and reviews by hand, coming back to tell the agent what broke. R-03 puts an Orca-style Source Control section in the inspector, creates the PR with `gh`, and watches it: failed checks, reviews and conflicts wake the session's agent, and a merge settles the session.

## Goals

- [ ] From a session, the user commits with an agent-drafted message, pushes and opens a PR without leaving wai.
- [ ] Once a PR is open, failed checks, reviews and conflicts reach the agent with no action from the user, and the session row shows where the PR stands.
- [ ] A merged or closed PR moves its session to Done.

## Out of Scope

| Feature | Reason |
| --- | --- |
| Staging hunks or lines | Not drawn; Orca's list stages whole files |
| Amend, stash, branch switch or create, merge and rebase controls | Not drawn |
| A form for the PR's title, body, base or draft flag | The mockups create the PR in one click, as Orca's one-click path does |
| Draft PRs | Orca creates ready PRs by default |
| `glab` and forges other than GitHub | The roadmap puts `gh` first and `glab` next; a later item |
| Merging, approving or closing the PR from wai | Not drawn |
| "Fix with AI" after a failed commit hook | Not drawn; the hook's error shows |
| Check logs inside the wake message | The agent reads them with `gh`; T3 links instead of pasting |
| Watching a PR wai did not create or link from the session | It would wake an agent on work nobody handed it |
| Fetching on a timer | wai does no network work the user did not ask for, apart from the PR watch |
| Choosing the push remote | `origin`, Orca's default for a branch without an upstream |
| Commit signing prompts | Git's own config applies; there is no prompt UI |
| Committing from the Review pane | Review stays read-only (R-04) |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --- | --- | --- | --- |
| Which repository | The Git repository holding the session's folder; a subfolder shows the whole repository, with repository-relative paths | R-04 Review's rule | n |
| Status letters | M modified, A added, D deleted, R renamed, U untracked, C conflicted | Git's letters; the capture draws M, A and U | n |
| Line counts | Each group's own diff: staged against `HEAD`, unstaged against the index; an untracked file counts its lines as added | The capture's `+4 −0` on an untracked file | n |
| Clicking a file row | Opens Review on its Uncommitted tab at that file | Orca opens the file's diff; Review is wai's diff view | n |
| Discard copy | Orca's: `Discard changes to "<name>"?` / "This will revert the unstaged changes to this file. This cannot be undone." / Discard; `Delete "<name>"?` / "This will permanently delete this file. This cannot be undone." / Delete; "Discard all unstaged changes?" / "This will revert unstaged changes and permanently delete any untracked files among these <N> files. This cannot be undone." / Discard All | Orca `discard-confirmation.ts` | n |
| Untracked files on discard | Deleted for good, not moved to the Trash | Orca (`git clean`) | n |
| Who drafts the commit message | The session's agent, in a separate request that never shows in the transcript | Orca runs the agent headless, apart from the chat | n |
| What the draft reads | The branch name, `git diff --cached --name-status` and the staged patch cut to 200,000 characters; over 10 MB, the file list only | Orca `staged-commit-context.ts`, `commit-message-prompt.ts` | n |
| Draft prompt | "Write a single git commit message for the staged changes below. First line: imperative mood, at most 72 characters, no trailing period. Then a blank line and a short body when the change needs one. Reply with the message only." | Orca's prompt rules | n |
| Draft timeout | 60 s | Orca | n |
| A draft over typed text | Replaces it | Orca | n |
| The message box text | Kept per session while wai runs; emptied by a successful commit; not saved across a relaunch | A draft is quick to redo | n |
| Commit | `git commit` of the staged files with the box's text, hooks run | Orca | n |
| Ahead count (↑) | With an upstream, commits in `HEAD` not in it; without one, commits in `HEAD` on no remote branch | The capture's `↑ 2` before the first publish | n |
| Behind count (↓) | Commits in the upstream not in `HEAD`, as of the last fetch; 0 without an upstream | No fetch on a timer | n |
| Push | `git push` to the upstream; with none, `git push --set-upstream origin HEAD` | Orca `remote.ts` | n |
| Pull | `git pull --ff-only` | Never makes a merge commit the user did not ask for | n |
| Fetch | `git fetch` from the upstream's remote, else `origin` | Orca | n |
| Network timeout | Push, pull, fetch and `gh` stop after 120 s with "Timed out after 120s" | A hung remote must not hold the section | n |
| Undo Last Commit | `git reset --soft HEAD~1`; the files return to Staged and the commit's message to the box | The mockup's Undo; Orca has no undo | n |
| When Undo is allowed | Only while `HEAD` is unpushed (counted in ↑), has a parent and is not a merge | Undoing a pushed commit would need a force push | n |
| PR base | The repository's default branch (`origin/HEAD`) | Orca's fallback base; R-04's Against base | n |
| PR title and body | Drafted by the session's agent from the commits since the base; if that fails, `gh pr create --fill` | Orca's one-click path drafts after the push | n |
| PR creation | `gh pr create --base <base> --title <t> --body-file -`, ready (not draft), 60 s | Orca `create-github-pull-request.ts` | n |
| A PR that already exists for the branch | Linked to the session and watched | The user asked for a PR on this branch | n |
| Watch interval | First read within 10 s of the link, then every 2 minutes | T3 `SWEEP_MINUTES = 2` | n |
| Watch baseline | The first read records what exists; only later items wake the agent | T3: "only new ones wake you" | n |
| What wakes the agent | A check that failed on the PR's head commit; a review that requests changes or has text, or a comment, by anyone but the signed-in `gh` account; the PR turning conflicted | Roadmap R-03; T3 `PullRequestWatchChange` | n |
| Comment-only wake limit | 10 wakes in a row that came only from reviews and comments; a failed check, a conflict or a new head commit resets the count | T3 `PULL_REQUEST_WATCH_WAKE_LIMIT = 10` | n |
| Read failure limit | 8 failed reads in a row | T3 `READ_FAILURE_LIMIT = 8` | n |
| Wake message | Names the PR's number and URL, lists each item (a check's name and link; a comment's author, file and line when given, and its text cut at 500 characters with "…", at most 10, then "Read the rest with `gh pr view <N> --comments`"), and asks the agent to fix only what this branch caused, to answer instead when no change is needed, and not to commit or push | Orca's checks and conflict prompts; T3's item cap | n |
| Wake while the agent works or needs the user | Waits; sent when the turn ends and nothing waits on the user | A wake never interrupts | n |
| Wake on an unloaded session | Loads it, then sends | As an extension prompt does (`prompt_text`) | n |
| Wake on a Snoozed or Done session | Returns it to Active, as any message does (R-01 `wake`) | R-01's rule for a message | n |
| Settle on merge or close while the agent works | Waits for the turn to end | Done while working would hide a running turn | n |
| Closed subtitle | "Closed #N" | Not drawn; mirrors "Merged in #N" | n |
| Row subtitle order | "Conflict on #N", "Checks failed on #N", "Changes requested on #N", "Checks running on #N", "Waiting on review" | Most urgent first; the captures draw the last two | n |
| Row tag colour | Red while checks failed, conflicted or changes requested; green with the merge icon once merged; grey otherwise | The captures' red `#42` and green `#40` | n |
| Two sessions linked to one PR | Each watches it | Rare; the second link is the user's act | n |
| Reads | `gh` runs one at a time across every watch | Bursts cost the account's shared quota (T3) | n |
| A watch across a relaunch | Kept with the session, resumed on launch with its baseline | The PR outlives wai's process | n |
| Until Checks Finish without a watch | Stopping the watch ends the snooze | Nothing would read the checks | n |
| Extension field | `pr` in `sessions/list`, `event/session_pr` on change, API 1.26 | Roadmap: "an event and a field in `sessions/list`" | n |
| File limit per group | 300, then "<N> more files" | R-04's cap | n |
| Git runs | One at a time; requests during a run coalesce into one more run | R-04's rule | n |

**Open questions:** none.

---

## User Stories

### P1: Source Control section ⭐ MVP

**User Story**: As a wai user, I want the session's changes listed in the inspector so that I stage, unstage and discard them without a terminal.

**Why P1**: Commit, push and PR start from this section.

**Acceptance Criteria**:

1. WHEN the user opens the inspector on a session whose folder is in a Git repository THEN wai SHALL draw the Source Control section as in `captures/r03-source-control-light.png`, under Agents and Why It Needs You, in place of Proposed changes (AD-014) (SC-01)
2. WHILE the dark theme is on wai SHALL draw the Source Control section as in `captures/r03-source-control-dark.png` (SC-02)
3. IF the session's folder is not in a Git repository THEN the inspector SHALL show Proposed changes and no Source Control section (SC-03)
4. The section's first line SHALL show the branch name, then ↑ with the ahead count and ↓ with the behind count, with the tooltip "Commits ahead and behind origin" (SC-04)
5. IF `HEAD` is detached THEN the first line SHALL read "Detached at <7-character hash>" (SC-05)
6. The Staged group SHALL list each file with staged changes, and the Changes group each file with unstaged changes or untracked and not ignored; a file with both SHALL be in both (SC-06)
7. Each file row SHALL show a file icon, the file name, its folder relative to the repository root in muted text, its group's added and removed line counts, and its status letter (SC-07)
8. Each group heading SHALL show the group's name and file count (SC-08)
9. IF Staged is empty THEN it SHALL read "Nothing staged"; IF Changes is empty THEN it SHALL read "No changes" (SC-09)
10. WHEN the user hovers or focuses a Changes row THEN it SHALL show Discard (tooltip "Discard changes…") and Stage (tooltip "Stage") (SC-10)
11. WHEN the user hovers or focuses a Staged row THEN it SHALL show Unstage (tooltip "Unstage") (SC-11)
12. WHEN the user clicks Stage on a row THEN wai SHALL stage that file, and it SHALL move to Staged (SC-12)
13. WHEN the user clicks Unstage on a row THEN wai SHALL unstage that file keeping its changes, and it SHALL move to Changes (SC-13)
14. WHEN the user clicks "Stage all" in the Changes heading THEN wai SHALL stage every file in Changes, untracked files included (SC-14)
15. WHEN the user clicks "Unstage all" in the Staged heading THEN wai SHALL unstage every staged file keeping its changes (SC-15)
16. WHEN the user clicks Discard on a tracked file THEN wai SHALL ask `Discard changes to "<name>"?` with "This will revert the unstaged changes to this file. This cannot be undone.", Cancel and Discard (SC-16)
17. WHEN the user clicks Discard on an untracked file THEN wai SHALL ask `Delete "<name>"?` with "This will permanently delete this file. This cannot be undone.", Cancel and Delete (SC-17)
18. WHEN the user clicks "Discard all…" in the Changes heading THEN wai SHALL ask "Discard all unstaged changes?" with "This will revert unstaged changes and permanently delete any untracked files among these <N> files. This cannot be undone.", Cancel and Discard All (SC-18)
19. WHEN the user confirms a discard THEN wai SHALL revert the unstaged changes of the files it names and delete the untracked ones, leaving their staged changes (SC-19)
20. WHEN the user cancels a discard THEN no file SHALL change (SC-20)
21. WHEN the user clicks a file row THEN wai SHALL open Review on its Uncommitted tab with that file at the top (SC-21)
22. WHEN the inspector opens on the session, its turn ends, a Source Control action finishes, or a file under the repository changes THEN the section SHALL show the new state within 2 s (SC-22)
23. WHILE a Git command of the section runs, further refresh requests SHALL coalesce into one more run after it (SC-23)
24. IF a Git or `gh` command of the section fails THEN the hint SHALL show the first line of its error in red until the next action (SC-24)
25. IF a group holds more than 300 files THEN it SHALL list the first 300 and "<N> more files" (SC-25)
26. IF the repository has conflicted files THEN a "Conflicts" group SHALL list them above Staged with the letter C, and staging one SHALL mark it resolved (SC-26)

**Independent Test**: In a repository with one staged, one modified and one untracked file, open the inspector, stage the modified file, unstage it, discard it (confirming), and see each list change.

---

### P1: Commit with a drafted message

**User Story**: As a wai user, I want the agent to draft the commit message and one button to commit so that committing takes one click.

**Why P1**: The roadmap's first verb.

**Acceptance Criteria**:

1. The message box SHALL show the placeholder "Message" and a sparkles button with the tooltip "Draft with <agent>" (SC-27)
2. WHEN the user clicks the sparkles button THEN the session's agent SHALL draft the message from the branch name and the staged diff in a request that never shows in the session's transcript, the hint reading "<agent> is drafting from the staged diff…" while it runs (SC-28)
3. WHEN the draft arrives THEN it SHALL replace the box's text, as in `captures/r03-source-control-menu.png` (SC-29)
4. IF nothing is staged THEN the sparkles button SHALL be disabled with the tooltip "Stage changes to draft a message" (SC-30)
5. IF the draft fails THEN the hint SHALL read "Failed to draft the commit message" in red and the box SHALL keep its text (SC-31)
6. IF the draft takes more than 60 s THEN wai SHALL stop it and the hint SHALL read "Drafting timed out after 60s" in red (SC-32)
7. The message box SHALL grow with its text up to 168 px, then scroll (SC-33)
8. WHILE a Git action of the section runs the primary button SHALL be disabled and show a spinner with that action's label (SC-34)
9. IF the repository has conflicted files THEN the primary button SHALL read Commit, disabled, with the hint "Resolve conflicts first" (SC-35)
10. WHILE files are staged and the message has text the primary button SHALL read Commit, enabled, with the hint "Commit the staged files", as in `captures/r03-source-control-menu.png` (SC-36)
11. WHILE files are staged and the message is empty the primary button SHALL read Commit, disabled, with the hint "Write or draft a message first", as in `captures/r03-source-control-light.png` (SC-37)
12. WHILE nothing is staged and Changes has files the primary button SHALL read Stage All with the hint "Stage every change", as in `captures/r03-source-control-pr.png` (SC-38)
13. WHILE the tree is clean and ↓ is above 0 the primary button SHALL read "Pull <N>" with the hint "Pull from origin" (SC-39)
14. WHILE the tree is clean, ↓ is 0, ↑ is above 0 and the branch has an upstream the primary button SHALL read "Push <N>" with the hint "Push to origin" (SC-40)
15. WHILE the tree is clean, ↑ is above 0 and the branch has no upstream the primary button SHALL read "Publish Branch <N>" with the hint "Push and set origin as upstream" (SC-41)
16. WHILE the tree is clean, ↑ and ↓ are 0, the branch has an upstream, is not the default branch and the session has no PR the primary button SHALL read Create PR with the hint "Open a pull request into <base> with gh" (SC-42)
17. WHILE the tree is clean and the session's PR is watched the primary button SHALL read Commit, disabled, with the hint "Nothing to commit. wai is watching #<N>" (SC-43)
18. WHILE no other rule applies the primary button SHALL read Commit, disabled, with the hint "Nothing to commit" (SC-44)
19. WHEN the user clicks Commit, or presses ⌘↩ in the message box while Commit is enabled, THEN wai SHALL commit the staged files with the message, running the repository's hooks (SC-45)
20. WHEN a commit succeeds THEN the message box SHALL empty, the committed files SHALL leave Staged and ↑ SHALL grow by one (SC-46)
21. IF a commit fails THEN the message SHALL stay in the box (SC-47)
22. WHEN the user clicks the chevron ("More commit and remote actions") THEN a menu SHALL open with Commit, Commit & Push, "Commit, Push & Create PR", Push, Pull, Fetch and Undo Last Commit in the groups of `captures/r03-source-control-menu.png` (SC-48)
23. WHILE nothing is staged or the message is empty the menu's three Commit items SHALL be disabled (SC-49)
24. WHILE ↓ is 0 the menu's Pull SHALL be disabled with the note "Nothing to pull" (SC-50)
25. WHILE ↑ is 0 the menu's Push SHALL be disabled with the note "Nothing to push" (SC-51)
26. WHEN the user picks Commit & Push THEN wai SHALL commit, then push or publish (SC-52)
27. WHEN the user picks "Commit, Push & Create PR" THEN wai SHALL commit, push or publish, then create the PR, as in `captures/r03-source-control-pr.png` (SC-53)
28. IF a step of a menu chain fails THEN wai SHALL run none of the steps after it (SC-54)
29. WHEN the user presses Escape or clicks outside the open menu THEN it SHALL close (SC-55)

**Independent Test**: Stage a file, click the sparkles button, see a message, press ⌘↩, and see Staged empty and ↑ 1.

---

### P1: Push, pull, fetch and undo

**User Story**: As a wai user, I want to sync the branch with its remote and take back a commit I have not pushed so that the branch is ready for a PR.

**Why P1**: A PR needs the branch on the remote.

**Acceptance Criteria**:

1. WHEN the user clicks "Push <N>" or picks Push THEN wai SHALL push the branch to its upstream (SC-56)
2. WHEN the user clicks "Publish Branch <N>" or picks Push on a branch without an upstream THEN wai SHALL push `HEAD` to `origin` and set it as the upstream (SC-57)
3. IF the branch has no upstream and the repository has no remote named `origin` THEN Publish Branch and Push SHALL be disabled with the hint "Add a remote named origin to publish" (SC-58)
4. WHEN the user clicks "Pull <N>" or picks Pull THEN wai SHALL pull with fast-forward only (SC-59)
5. WHEN the user picks Fetch THEN wai SHALL fetch the upstream's remote, or `origin` without an upstream, and update ↓ (SC-60)
6. The ↓ count SHALL change only after a Fetch, Pull or Push (SC-61)
7. WHEN the user picks Undo Last Commit THEN wai SHALL undo `HEAD` keeping its changes staged, and put its message in the box (SC-62)
8. WHILE `HEAD` is pushed, has no parent or is a merge, Undo Last Commit SHALL be disabled with the note "Nothing to undo" (SC-63)
9. IF a push, pull, fetch or `gh` call runs for 120 s THEN wai SHALL stop it and the hint SHALL read "Timed out after 120s" (SC-64)
10. Git and `gh` SHALL run without a terminal prompt, so a missing credential fails with Git's error (SC-65)

**Independent Test**: In a clone with a bare remote, commit twice, Undo Last Commit once, Publish Branch 1, and see ↑ 0 and the branch on the remote.

---

### P1: Create the pull request

**User Story**: As a wai user, I want to open the PR from the session so that the branch goes to review in one click.

**Why P1**: The roadmap's third verb, and what the watch follows.

**Acceptance Criteria**:

1. WHEN the user clicks Create PR or picks "Commit, Push & Create PR" THEN wai SHALL push first when ↑ is above 0, then create a ready pull request into the base with `gh` (PR-01)
2. The PR's title and body SHALL be drafted by the session's agent from the commits since the base, in a request that never shows in the transcript (PR-02)
3. IF the title and body draft fails or takes more than 60 s THEN wai SHALL create the PR with `gh`'s title and body from the commits (PR-03)
4. WHILE the PR is being created the primary button SHALL read "Creating PR…", disabled (PR-04)
5. IF `gh` reports that the branch already has a PR THEN wai SHALL link that PR to the session (PR-05)
6. IF `gh` is not installed THEN Create PR SHALL be disabled with the hint "Install gh to create a pull request" (PR-06)
7. WHILE the branch is the default branch the menu's "Commit, Push & Create PR" SHALL be disabled (PR-07)
8. WHEN a PR is created or linked THEN the inspector SHALL show the Pull Request section under Source Control, as in `captures/r03-source-control-pr.png`, and wai SHALL start watching it (PR-08)
9. The Pull Request section SHALL show the PR's number and title, then "<head> into <base>" (PR-09)
10. WHILE checks run and none has failed the section SHALL show "<N> checks running" with a spinner and the time since the first of them started (PR-10)
11. IF checks failed THEN the section SHALL list each failed check with its name and duration, then "<N> other checks passed" or "<N> other checks running", as in `captures/r03-pr-light.png` (PR-11)
12. WHILE every check passed the section SHALL show "<N> checks passed"; WHILE the PR has no checks it SHALL show "No checks" (PR-12)
13. WHILE reviewers requested changes the section SHALL show "Changes requested by <login>"; WHILE the PR conflicts with its base it SHALL show "Conflicts with <base>" (PR-13)
14. WHEN the PR is merged or closed THEN the section SHALL show "Merged" or "Closed" in place of its checks (PR-14)
15. WHEN the user clicks Open in Browser THEN wai SHALL open the PR's page in the default browser (PR-15)
16. WHEN wai relaunches THEN the session SHALL keep its PR link (PR-16)
17. WHILE the dark theme is on wai SHALL draw the Pull Request section as in `captures/r03-pr-dark.png` (PR-17)

**Independent Test**: With a fake `gh`, click Create PR on a pushed branch and see the Pull Request section with "#<N>", the title and the checks line.

---

### P1: Watch the pull request

**User Story**: As a wai user, I want wai to tell the agent when checks fail, a reviewer comments or the PR conflicts so that I do not relay it by hand.

**Why P1**: The roadmap's watch; it is what makes the PR part of the session.

**Acceptance Criteria**:

1. WHILE a session's PR is watched wai SHALL read it with `gh` within 10 s of the link and then every 2 minutes (PR-18)
2. The first read after a watch starts SHALL wake nothing (PR-19)
3. WHILE a PR is watched the inspector SHALL show the Watching section under Pull Request, with Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive", Stop Watching and Open in Browser, as in `captures/r03-pr-light.png` (AD-015) (PR-20)
4. WHEN a read finds a check that failed on the PR's head commit since the last read THEN wai SHALL wake the agent with the failed checks (PR-21)
5. WHEN a read finds a review that requests changes or has text, or a comment, newer than the last read and by anyone but the signed-in `gh` account, THEN wai SHALL wake the agent with them (PR-22)
6. WHEN a read finds the PR conflicting with its base and the last read did not THEN wai SHALL wake the agent asking it to bring the base in and resolve the conflict (PR-23)
7. WHEN one read finds several of these THEN wai SHALL wake the agent once, with all of them in one message (PR-24)
8. WHEN wai wakes the agent THEN the transcript SHALL show a collapsed event row "Checks failed on #<N>, wai woke <agent>" (or "Conflict on #<N>, wai woke <agent>", or "New review on #<N>, wai woke <agent>", the first that applies) with "<K> failed", "<K> new" or nothing in red, as in `captures/r03-pr-light.png` (PR-25)
9. WHEN the user expands the event row THEN it SHALL list each failed check with its duration, the passed checks as "<N> other checks passed", and each comment's author and first line (PR-26)
10. The wake message SHALL hold the PR's number and URL, each item, and the instruction to fix only what this branch caused, to answer instead when no change is needed, and not to commit or push (PR-27)
11. WHILE the agent works or the session needs the user, a wake SHALL wait and be sent when the turn ends (PR-28)
12. IF the session is not loaded THEN wai SHALL load it, then send the wake (PR-29)
13. WHEN the PR is merged or closed THEN the watch SHALL stop (PR-30)
14. WHEN the session is archived THEN its watch SHALL stop (PR-31)
15. WHEN 10 wakes in a row came only from reviews and comments THEN the watch SHALL stop, reading "Stopped after 10 wakes from comments alone" (PR-32)
16. WHEN a read finds a failed check, a conflict or a new head commit THEN the count of comment-only wakes SHALL return to 0 (PR-33)
17. WHEN 8 reads in a row fail THEN the watch SHALL stop, showing the last error's first line (PR-34)
18. WHEN the user clicks Stop Watching THEN the watch SHALL stop at once and the button SHALL become Start Watching (PR-35)
19. WHEN the user clicks Start Watching THEN the watch SHALL start again with a new baseline (PR-36)
20. WHEN wai relaunches THEN each watch SHALL resume with its baseline, and items that arrived while wai was closed SHALL wake the agent at the first read (PR-37)
21. `gh` reads SHALL run one at a time across all watches (PR-38)

**Independent Test**: With a fake `gh` whose answer the test changes, link a PR, make one check fail, and see one event row and one message to the agent.

---

### P1: The PR on the session row

**User Story**: As a wai user, I want each session row to say where its PR stands so that I see from the sidebar which PR needs me.

**Why P1**: The roadmap's badge; AD-006 moved it here from R-01.

**Acceptance Criteria**:

1. WHILE a session has a PR its row SHALL show a tag with the pull-request icon and "#<N>" in place of the agent's name, as in `captures/r03-source-control-pr.png` (PR-39)
2. WHILE the PR's checks failed, it conflicts or changes are requested the tag SHALL be red, as in `captures/r03-pr-light.png` (PR-40)
3. WHEN the PR is merged THEN the tag SHALL turn green with the merge icon (PR-41)
4. WHILE a session with an open PR is in Active its subtitle SHALL read the first of "Conflict on #<N>", "Checks failed on #<N>", "Changes requested on #<N>", "Checks running on #<N>", "Waiting on review" that applies (PR-42)
5. WHILE the session works or needs the user its subtitle SHALL stay as R-01 sets it (AD-007) (PR-43)
6. WHEN the PR is merged THEN wai SHALL mark the session Done with the subtitle "Merged in #<N>" (PR-44)
7. WHEN the PR is closed without a merge THEN wai SHALL mark the session Done with the subtitle "Closed #<N>" (PR-45)
8. IF the agent is working when the PR is merged or closed THEN wai SHALL mark the session Done when the turn ends (PR-46)

**Independent Test**: With a fake `gh`, link a PR, then answer "merged", and see the row in Done reading "Merged in #<N>" with a green tag.

---

### P2: Snooze until checks finish

**User Story**: As a wai user, I want to snooze a session until its PR's checks finish so that it comes back when there is something to look at.

**Why P2**: The roadmap moved it here (AD-006); the PR flow works without it.

**Acceptance Criteria**:

1. The row menu's Snooze submenu SHALL hold "Until Checks Finish" after the time presets (PR-47)
2. IF the session has no PR THEN "Until Checks Finish" SHALL be disabled with the tooltip "Needs a pull request" (PR-48)
3. IF the PR has no check running THEN "Until Checks Finish" SHALL be disabled with the tooltip "No checks running" (PR-49)
4. WHEN the user picks "Until Checks Finish" THEN the session SHALL move to Snoozed with the subtitle "Until checks finish on #<N>", as in `captures/r03-pr-light.png` (PR-50)
5. WHEN a read finds no check running, or the PR merged or closed, THEN the snooze SHALL end as a timed snooze does at its time (PR-51)
6. WHEN the watch stops THEN a snooze until checks finish SHALL end (PR-52)

**Independent Test**: With a fake `gh` reporting a running check, snooze until checks finish, then report it passed, and see the session back in Active.

---

### P2: Extensions read the PR

**User Story**: As an extension author, I want each session's PR state so that my extension reacts to it without calling `gh` itself.

**Why P2**: The roadmap asks for it; nothing in wai depends on it.

**Acceptance Criteria**:

1. WHILE a session has a PR its `sessions/list` entry SHALL hold `pr` with `number`, `url`, `title`, `state` (`open`, `merged`, `closed`), `checks` (`none`, `running`, `passed`, `failed`), `review` (`none`, `approved`, `changes_requested`), `conflict` and `watching` (PR-53)
2. WHEN any field of a session's `pr` changes THEN wai SHALL send `event/session_pr` with `agent`, `session` and `pr` to extensions holding `sessions.read` (PR-54)
3. The extension API version SHALL be 1.26, and `docs/extensions.md` SHALL document the field and the event (PR-55)

**Independent Test**: A test extension lists sessions after a fake PR link and receives `event/session_pr` when the fake `gh` reports a failed check.

---

### P2: Toolbar without the activity viewer

**User Story**: As a wai user, I want the toolbar free of the activity viewer so that it does not take room for what the sidebar row already says.

**Why P2**: The user asked for it while reviewing the R-03 mockup (AD-013).

**Acceptance Criteria**:

1. The toolbar SHALL show the session title on the left and its buttons on the right, with no project, branch or status words between them, as in `captures/r03-source-control-light.png` (SC-66)

**Independent Test**: Open a session and see no activity viewer in the toolbar.

---

### P3: Design system entries

**User Story**: As a wai contributor, I want the new parts in `docs/design-system.md` so that later screens reuse them.

**Why P3**: The repository's rule for a new component.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL describe the Source Control section, the split primary button, the PR tag on a session row, the Pull Request and Watching sections and the transcript event row, and SHALL drop the activity viewer (SC-67)

**Independent Test**: Read the doc and find each part, and no activity viewer.

---

## Edge Cases

- IF the session's folder is a subfolder of the repository THEN Source Control SHALL list the whole repository with repository-relative paths (SC-06, SC-07)
- IF a commit hook fails THEN the hint SHALL show its first error line and the message SHALL stay (SC-24, SC-47)
- IF Git has no user name or email THEN the commit SHALL fail with Git's error in the hint (SC-24)
- IF a push is rejected because the remote moved THEN the hint SHALL show Git's error and ↓ SHALL update at the next Fetch (SC-24, SC-61)
- IF the remote is not on GitHub THEN Create PR SHALL fail with `gh`'s error in the hint (SC-24)
- IF the user stages a file while a refresh runs THEN the lists SHALL show the staged file after the next run (SC-23)
- IF two reads in a row find the same failed check THEN only the first SHALL wake the agent (PR-21)
- IF the head commit changes and its checks fail again THEN wai SHALL wake the agent again (PR-21)
- IF the session is archived while a wake waits THEN the wake SHALL not be sent (PR-31)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Commit refused with an empty message or nothing staged (SC-37, SC-49); draft input capped at 200,000 characters and 10 MB; 300 files per group (SC-25); wake comments cut at 500 characters, 10 items |
| Failure / partial-failure states | Each Git or `gh` failure shows its first line (SC-24); a menu chain stops at the failed step (SC-54); a failed draft keeps the text (SC-31); a failed PR draft falls back to `gh`'s fill (PR-03) |
| Idempotency / retry / duplicate handling | The primary button is disabled while an action runs (SC-34); a failed check wakes once per head commit (PR-21); one read wakes once (PR-24); an existing PR is linked, not created twice (PR-05) |
| Auth boundaries & rate limits | No terminal prompts, credentials from Git and `gh` (SC-65); `gh` reads one at a time every 2 minutes (PR-18, PR-38); wakes ignore the signed-in account's own comments (PR-22) |
| Concurrency / ordering | One Git run at a time per section with coalesced refreshes (SC-23); wakes wait for the turn to end (PR-28); settle waits for the turn (PR-46) |
| Data lifecycle / expiry | The PR link and watch baseline are saved with the session (PR-16, PR-37); the message box lives while wai runs; a watch ends on merge, close, archive, comment loop, read failures or Stop Watching (PR-30 to PR-35) |
| Observability | The Watching section and the hint show why a watch stopped (PR-32, PR-34); each wake leaves an event row in the transcript (PR-25) |
| External-dependency failure | Git or `gh` missing or failing shows the error (SC-24, PR-06); network calls stop at 120 s (SC-64); 8 failed reads stop the watch (PR-34) |
| State-transition integrity | Watch: linked → baseline → watching → stopped (merge, close, archive, limit, failures, user) → watching again only by Start Watching; session: Active → Done on merge or close; a wake returns Snoozed or Done to Active (R-01) |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| SC-01 | P1: Source Control section | Design | Pending |
| SC-02 | P1: Source Control section | Design | Pending |
| SC-03 | P1: Source Control section | Design | Pending |
| SC-04 | P1: Source Control section | Design | Pending |
| SC-05 | P1: Source Control section | Design | Pending |
| SC-06 | P1: Source Control section | Design | Pending |
| SC-07 | P1: Source Control section | Design | Pending |
| SC-08 | P1: Source Control section | Design | Pending |
| SC-09 | P1: Source Control section | Design | Pending |
| SC-10 | P1: Source Control section | Design | Pending |
| SC-11 | P1: Source Control section | Design | Pending |
| SC-12 | P1: Source Control section | Design | Pending |
| SC-13 | P1: Source Control section | Design | Pending |
| SC-14 | P1: Source Control section | Design | Pending |
| SC-15 | P1: Source Control section | Design | Pending |
| SC-16 | P1: Source Control section | Design | Pending |
| SC-17 | P1: Source Control section | Design | Pending |
| SC-18 | P1: Source Control section | Design | Pending |
| SC-19 | P1: Source Control section | Design | Pending |
| SC-20 | P1: Source Control section | Design | Pending |
| SC-21 | P1: Source Control section | Design | Pending |
| SC-22 | P1: Source Control section | Design | Pending |
| SC-23 | P1: Source Control section | Design | Pending |
| SC-24 | P1: Source Control section | Design | Pending |
| SC-25 | P1: Source Control section | Design | Pending |
| SC-26 | P1: Source Control section | Design | Pending |
| SC-27 | P1: Commit with a drafted message | Design | Pending |
| SC-28 | P1: Commit with a drafted message | Design | Pending |
| SC-29 | P1: Commit with a drafted message | Design | Pending |
| SC-30 | P1: Commit with a drafted message | Design | Pending |
| SC-31 | P1: Commit with a drafted message | Design | Pending |
| SC-32 | P1: Commit with a drafted message | Design | Pending |
| SC-33 | P1: Commit with a drafted message | Design | Pending |
| SC-34 | P1: Commit with a drafted message | Design | Pending |
| SC-35 | P1: Commit with a drafted message | Design | Pending |
| SC-36 | P1: Commit with a drafted message | Design | Pending |
| SC-37 | P1: Commit with a drafted message | Design | Pending |
| SC-38 | P1: Commit with a drafted message | Design | Pending |
| SC-39 | P1: Commit with a drafted message | Design | Pending |
| SC-40 | P1: Commit with a drafted message | Design | Pending |
| SC-41 | P1: Commit with a drafted message | Design | Pending |
| SC-42 | P1: Commit with a drafted message | Design | Pending |
| SC-43 | P1: Commit with a drafted message | Design | Pending |
| SC-44 | P1: Commit with a drafted message | Design | Pending |
| SC-45 | P1: Commit with a drafted message | Design | Pending |
| SC-46 | P1: Commit with a drafted message | Design | Pending |
| SC-47 | P1: Commit with a drafted message | Design | Pending |
| SC-48 | P1: Commit with a drafted message | Design | Pending |
| SC-49 | P1: Commit with a drafted message | Design | Pending |
| SC-50 | P1: Commit with a drafted message | Design | Pending |
| SC-51 | P1: Commit with a drafted message | Design | Pending |
| SC-52 | P1: Commit with a drafted message | Design | Pending |
| SC-53 | P1: Commit with a drafted message | Design | Pending |
| SC-54 | P1: Commit with a drafted message | Design | Pending |
| SC-55 | P1: Commit with a drafted message | Design | Pending |
| SC-56 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-57 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-58 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-59 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-60 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-61 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-62 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-63 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-64 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-65 | P1: Push, pull, fetch and undo | Design | Pending |
| SC-66 | P2: Toolbar without the activity viewer | Design | Pending |
| SC-67 | P3: Design system entries | Design | Pending |
| PR-01 | P1: Create the pull request | Design | Pending |
| PR-02 | P1: Create the pull request | Design | Pending |
| PR-03 | P1: Create the pull request | Design | Pending |
| PR-04 | P1: Create the pull request | Design | Pending |
| PR-05 | P1: Create the pull request | Design | Pending |
| PR-06 | P1: Create the pull request | Design | Pending |
| PR-07 | P1: Create the pull request | Design | Pending |
| PR-08 | P1: Create the pull request | Design | Pending |
| PR-09 | P1: Create the pull request | Design | Pending |
| PR-10 | P1: Create the pull request | Design | Pending |
| PR-11 | P1: Create the pull request | Design | Pending |
| PR-12 | P1: Create the pull request | Design | Pending |
| PR-13 | P1: Create the pull request | Design | Pending |
| PR-14 | P1: Create the pull request | Design | Pending |
| PR-15 | P1: Create the pull request | Design | Pending |
| PR-16 | P1: Create the pull request | Design | Pending |
| PR-17 | P1: Create the pull request | Design | Pending |
| PR-18 | P1: Watch the pull request | Design | Pending |
| PR-19 | P1: Watch the pull request | Design | Pending |
| PR-20 | P1: Watch the pull request | Design | Pending |
| PR-21 | P1: Watch the pull request | Design | Pending |
| PR-22 | P1: Watch the pull request | Design | Pending |
| PR-23 | P1: Watch the pull request | Design | Pending |
| PR-24 | P1: Watch the pull request | Design | Pending |
| PR-25 | P1: Watch the pull request | Design | Pending |
| PR-26 | P1: Watch the pull request | Design | Pending |
| PR-27 | P1: Watch the pull request | Design | Pending |
| PR-28 | P1: Watch the pull request | Design | Pending |
| PR-29 | P1: Watch the pull request | Design | Pending |
| PR-30 | P1: Watch the pull request | Design | Pending |
| PR-31 | P1: Watch the pull request | Design | Pending |
| PR-32 | P1: Watch the pull request | Design | Pending |
| PR-33 | P1: Watch the pull request | Design | Pending |
| PR-34 | P1: Watch the pull request | Design | Pending |
| PR-35 | P1: Watch the pull request | Design | Pending |
| PR-36 | P1: Watch the pull request | Design | Pending |
| PR-37 | P1: Watch the pull request | Design | Pending |
| PR-38 | P1: Watch the pull request | Design | Pending |
| PR-39 | P1: The PR on the session row | Design | Pending |
| PR-40 | P1: The PR on the session row | Design | Pending |
| PR-41 | P1: The PR on the session row | Design | Pending |
| PR-42 | P1: The PR on the session row | Design | Pending |
| PR-43 | P1: The PR on the session row | Design | Pending |
| PR-44 | P1: The PR on the session row | Design | Pending |
| PR-45 | P1: The PR on the session row | Design | Pending |
| PR-46 | P1: The PR on the session row | Design | Pending |
| PR-47 | P2: Snooze until checks finish | Design | Pending |
| PR-48 | P2: Snooze until checks finish | Design | Pending |
| PR-49 | P2: Snooze until checks finish | Design | Pending |
| PR-50 | P2: Snooze until checks finish | Design | Pending |
| PR-51 | P2: Snooze until checks finish | Design | Pending |
| PR-52 | P2: Snooze until checks finish | Design | Pending |
| PR-53 | P2: Extensions read the PR | Design | Pending |
| PR-54 | P2: Extensions read the PR | Design | Pending |
| PR-55 | P2: Extensions read the PR | Design | Pending |

**Coverage:** 122 total, 0 mapped to tasks, 122 unmapped ⚠️

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| Source Control as the inspector's first section, with no Agents section | Agents and Why It Needs You above Source Control, which takes Proposed changes' place | y - AD-014 |
| `r03-pr` inspector with Pull Request and Watching but no Source Control | Source Control above the PR sections | y - AD-012 |
| Working row subtitle "Fixing failed checks on #42" | The agent's current activity; the red `#42` tag says the checks failed | y - AD-007 |
| The selected Active row's title in bold | Bold only while the session needs the user | y - AD-007 |
| `r03-source-control-pr`: Stop Watching and Open in Browser under the checks, no Watching section | The Watching section under Pull Request, holding both buttons, as `r03-pr` draws | y - AD-015 |
| Toolbar capsule without a globe | wai's globe (browser) button stays between terminal and search | y - AD-009 |
| The mockups' chat transcript (messages, Edits card, tool rows, "Esc to stop" footer), composer and bottom bar | wai's existing transcript, composer and bottom bar, which R-03 does not change | y - AD-017 |
| Working and Drafts row subtitles in the mockup's words | The screenshot agent's text ("Thinking...", "New session") | y - AD-017 |
| `r03-source-control-menu` header "↑0" | "↑1": the shot repository holds an unpushed commit so Push and Undo Last Commit are live | y - AD-017 |

## Sources

- `docs/ROADMAP.md` R-03 (branch `docs/roadmap`) - commit with an agent-drafted message, push, PR, the row's PR states, the watch and its stop rules, settle on merge or close, the extension event and field
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/r03-source-control.html` - quoted - the primary button's labels and hints, "No changes", "Draft with Claude", "Discard changes…", "Stage all", "Unstage all", "Discard all…", "More commit and remote actions", "Commits ahead and behind origin", "Claude is drafting from the staged diff…"
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/r01-inbox.html` - quoted - the Snooze item "Until Checks Finish" and its tooltip "Needs a pull request"
- `/tmp/wai-research/orca` - discard copy (`discard-confirmation.ts`), commit draft input and limits (`staged-commit-context.ts`, `commit-message-prompt.ts`), PR creation (`create-github-pull-request.ts`), publish (`remote.ts`)
- `/tmp/wai-research/t3code` `apps/server/src/orchestration-v2/PullRequestWatchReactor.ts`, `pullRequestWatch.ts` - 2-minute sweep, 8 read failures, 10 comment-only wakes, baseline
- ![r03-source-control-light](captures/r03-source-control-light.png) - binding - Source Control with Staged and Changes, empty message, Commit disabled, the toolbar without the activity viewer
- ![r03-source-control-dark](captures/r03-source-control-dark.png) - binding - the same in the dark theme
- ![r03-source-control-menu](captures/r03-source-control-menu.png) - binding - a drafted message, Commit enabled, the menu open
- ![r03-source-control-pr](captures/r03-source-control-pr.png) - binding - after "Commit, Push & Create PR": Stage All, the Pull Request section with checks running, the row's `#42` tag and "Checks running on #42"
- ![r03-pr-light](captures/r03-pr-light.png) - binding - Pull Request with failed checks, Watching, the event row "Checks failed on #42, wai woke Claude", the rows "Waiting on review", "Until checks finish on #44", "Merged in #40"
- ![r03-pr-dark](captures/r03-pr-dark.png) - binding - the same in the dark theme

---

## Success Criteria

- [ ] From a session with staged changes, the user commits with a drafted message, publishes and opens a PR in under a minute, in wai only.
- [ ] A check that fails on the PR reaches the agent within 2 minutes and 10 s with no action from the user.
- [ ] A merged PR moves its session to Done within 2 minutes and 10 s.
- [ ] wai never wakes an agent twice for the same failed check on the same commit.
