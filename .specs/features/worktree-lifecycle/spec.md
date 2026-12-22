# Worktree Lifecycle Specification

**Approved**: 2026-12-21 - user: "pode seguir"

Roadmap item R-02 (`docs/ROADMAP.md`). Decisions D1 to D6 in `context.md`; departures in AD-013 and AD-019. Defaults follow Orca where the mockups are silent (owner's standing rule, `context.md`); approval by exact command follows T3 Code.

## Problem Statement

wai creates a worktree for a session and then forgets it. Worktrees pile up under `.worktrees/` with their branches and build folders, each new one lacks the project's ignored files (`.env`) and dependencies, and the user removes them by hand in a terminal. R-02 lists a project's worktrees, deletes them safely, prepares each new one with the project's files and setup script, runs a cleanup when its session is archived, and removes worktrees whose pull request merged. Every script from the repository runs only after the user approves that exact command.

## Goals

- [ ] A new worktree has the project's chosen ignored files and its setup done before the agent starts, with no command the user did not approve.
- [ ] The user sees every worktree of the project, where it stands, and deletes one without losing uncommitted work or an unmerged branch.
- [ ] Worktrees of archived sessions and merged pull requests go away with no terminal work, when the project asks for it.

## Out of Scope

| Feature | Reason |
| --- | --- |
| Removing worktrees by age | The owner chose merged pull requests only (D3) |
| Creating a worktree from the Worktrees page | Not drawn; sessions create worktrees |
| Removing, by archive or cleanup, a worktree outside the repository's `.worktrees/` folder | wai removes on its own only the worktrees it creates; the user deletes the others by hand |
| Running the archive script on a manual delete or a cleanup | The mockup ties it to a session's archive |
| A successful setup script's output | Not drawn; only a failure shows its output (D1) |
| Reading Orca's `.worktreeinclude`, `orca.yaml` or T3's `t3.json` | wai has one place, `[worktree]` in `.wai/settings.toml` |
| A user-level `[worktree]` that overrides the project's | The mockup saves to the project file "so everyone on the project gets it" |
| Merged state from forges other than GitHub | `gh` is the forge wai reads (R-03) |
| Locking, moving or repairing worktrees | Not drawn |
| Worktrees of repositories other than the workspace's project on the Worktrees page | The page belongs to "This Project" |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --- | --- | --- | --- |
| A failed setup script | The step shows failed with its output; the agent starts with the first message | D1 | y - user: "Agente começa mesmo assim (Recomendado)" |
| The branch of a deleted worktree | Deleted when the default branch contains it or its pull request merged; kept otherwise | D2 | y - user: "Apaga só se mergeada (Recomendado)" |
| Cleanup policy | Merged pull requests only, after the popup's delay | D3 | y - user: "Só PR mergeado (Recomendado)" |
| Approval key | The repository's main checkout path and the exact command | D4 | y - user: "Esse projeto + esse comando (Recomendado)" |
| Inspector order | Agents, Worktree, Source Control | D5 | y - user: "Agents, Worktree, Source Control (Recomendado)" |
| Existing app parts in the mockups | wai's existing screens | D6 | y - user: "Vale o app atual (Recomendado)" |
| Which project the page shows | The workspace's project folder | Settings already reads `<project>/.wai/settings.toml` | n |
| Settings keys | `[worktree]` in `<repository root>/.wai/settings.toml`: `copy` (list of strings), `setup` (string), `on_archive` (string), `remove_on_archive` (bool, default false), `remove_merged_after_days` (integer; absent means Never, 0 Right Away) | The roadmap's `setup`, `copy`, `on_archive`; the mockup's code block | n |
| Defaults when unset | No copy, no scripts, Remove the worktree off, Clean Up Never | Nothing is removed unless the project asks; the mockup shows a project that set them | n |
| Which file creation and archive read | The `[worktree]` table of the main checkout's `.wai/settings.toml` of the repository the worktree belongs to, read at that moment | The file the Worktrees page edits | n |
| Where approvals live | wai's state file on this Mac, never the repository | A repository must not approve its own scripts | n |
| A command typed on the Worktrees page | Approved for this project when saved | The user wrote it | n |
| "Don't Run" | Skips this run only; the next new worktree asks again | The card's hint speaks only of a changed command | n |
| Copy patterns | Git pathspec globs relative to the repository root, matched against the main checkout's untracked and ignored files; an absolute pattern or one with `..` is skipped; an existing file in the worktree is never overwritten | Orca copies ignored files at creation (`create-timing-vocabulary.ts`) | n |
| Script shell | `<shell> -c "<command>"` with wai's `shell` setting, else `$SHELL`, else `/bin/sh`; `cmd /C` on Windows; the user's shell environment | How a terminal tab starts in wai | n |
| Script variables | `WAI_ROOT_PATH` (the main checkout) and `WAI_WORKTREE_PATH` (the worktree) | Orca's `ORCA_ROOT_PATH` and `ORCA_WORKTREE_PATH` | n |
| Script timeout | 10 minutes | `pnpm install` on a cold cache takes minutes | n |
| Failed output shown | The last 40 lines | Enough for the error, short enough for a transcript | n |
| Step duration format | Under 10 s with one decimal ("0.4s"), else as R-03's check durations ("45s", "2m 3s") | The capture's "0.4s"; `pr::duration` | n |
| Delete dialog | "Delete <name>?" / "Deletes this worktree and its branch (kept if unmerged)." / Cancel / Delete | Orca `delete-worktree-dialog-copy.ts`, with one worktree | n |
| Main checkout | No delete; tooltip "Git does not allow removing the main worktree." | Orca's blocker copy | n |
| A worktree an open session uses | No delete; tooltip "Archive its session first" | Orca refuses removal with running agent sessions | n |
| Removing a worktree | `git worktree remove` without `--force`: ignored files go, uncommitted or untracked files refuse | Git keeps unsaved work | n |
| Missing worktree folders | `git worktree prune` runs before the page lists | Git's own cleanup of records for folders that are gone | n |
| Status line order | Uncommitted files, then merged, then ahead, then "No commits ahead of <default branch>" | The most urgent first | n |
| Merged age | "today", "1 day ago", "<N> days ago" | The capture's "3 days ago" | n |
| Merged state | One `gh pr list --state merged --json number,headRefName,mergedAt --limit 200` per read, matched by branch name | One call per repository, not per worktree | n |
| Cleanup schedule | At launch and every hour, for the workspace's project | The pull request merges outside wai | n |
| Cleanup notice | A toast "Removed merged worktrees" listing their names | wai never deletes without saying so | n |
| Archive script failure notice | A toast "Archive script failed in <name>" with the exit code or the first output line; the worktree is kept | The session is gone, so the transcript cannot show it | n |
| Popup options | Never, Right Away, After 1 Day, After 7 Days, After 30 Days | The capture's "After 7 Days" | n |
| What archives a session | The sidebar's Archive, the session's close button and the extension `sessions/close`; not `/clear` | `/clear` ends a conversation, not the work | n |
| A worktree two open sessions use | Archiving one runs nothing; the last one archived runs the script and the removal | The worktree is still in use | n |
| Stopping the start during setup | Ends the script and returns to the draft, as a stop before start does today; the worktree stays | wai's existing stop | n |
| The record of a worktree wai created | Its base branch, copied file count and setup outcome, kept in wai's state file by worktree path and dropped when the worktree goes | The inspector's From, Copied and Setup survive a relaunch | n |

**Open questions:** none.

---

## User Stories

### P1: Worktrees page ⭐ MVP

**User Story**: As a wai user, I want a page that lists my project's worktrees and where each stands so that I know which ones still hold work.

**Why P1**: Delete and the project's worktree settings live on this page.

**Acceptance Criteria**:

1. WHEN the user opens Settings THEN the nav SHALL show the group "This Project", after the "wai" group and before the agent groups, holding "Worktrees" with the git branch icon, as in `captures/r02-worktrees-light.png` (WT-01)
2. WHEN the user opens Worktrees THEN wai SHALL draw the page as in `captures/r02-worktrees-light.png`: the header "Worktrees", the intro "Each session can work in its own worktree of <project name>, so two agents never edit the same checkout.", the Worktrees card, the "When a Worktree Is Created", "When Its Session Is Archived" and "Clean Up" cards, and the note "Saved in .wai/settings.toml under [worktree], so everyone on the project gets it. Scripts from the repository run only after you approve the exact command." (WT-02)
3. WHILE the dark theme is on wai SHALL draw the Worktrees page as in `captures/r02-worktrees-dark.png` (WT-03)
4. The Worktrees card SHALL list the main checkout first, then each linked worktree in `git worktree list` order, with the number of rows beside its heading (WT-04)
5. The main checkout's row SHALL show its branch name, the tag "Main checkout" and its path with the home folder as `~` (WT-05)
6. A linked worktree's row SHALL show its folder name and the first status line that applies: "<N> uncommitted file(s)" with the alert icon in the warning colour; "Merged in #<N>, <age>" with the merge icon in the success colour, where age is "today", "1 day ago" or "<N> days ago"; "<N> commit(s) ahead of <default branch>" with the commit icon; else "No commits ahead of <default branch>" (WT-06)
7. A row whose status line is "Merged in…" SHALL show a red "Delete" button before its actions button (WT-07)
8. Each row SHALL end with an actions button labelled "Actions for <name>" that opens a menu with "Show in Finder", "Open in Terminal", "Go to Its Session", a separator and "Delete Worktree…" (WT-08)
9. WHEN the user picks "Show in Finder" THEN wai SHALL reveal the worktree's folder in Finder (WT-09)
10. WHEN the user picks "Open in Terminal" THEN wai SHALL open a new tab in its terminal panel in the worktree's folder (WT-10)
11. WHEN the user picks "Go to Its Session" THEN wai SHALL close Settings and show the open session whose folder is in that worktree, the most recently active one if several; IF no open session uses it THEN the item SHALL be disabled (WT-11)
12. WHEN the page opens THEN wai SHALL run `git worktree prune` and then read the list off the UI thread; the list SHALL show within 2 s of the read ending (WT-12)
13. IF `gh` is missing, fails or the remote is not on GitHub THEN rows SHALL show the other status lines and no "Merged in…" line (WT-13)
14. IF the project folder is not in a Git repository THEN the page SHALL show only the header and "This project is not a Git repository." (WT-14)

**Independent Test**: In a repository with one clean worktree, one with an uncommitted file and one whose branch has two commits, open Settings › Worktrees and see three rows plus the main checkout with their status lines.

---

### P1: Delete a worktree

**User Story**: As a wai user, I want to delete a worktree from the list so that I clear finished work without losing anything unsaved.

**Why P1**: The roadmap's "delete and prune, refusing a dirty worktree".

**Acceptance Criteria**:

1. WHEN the user picks "Delete Worktree…" or clicks a row's "Delete" THEN wai SHALL ask "Delete <name>?" with "Deletes this worktree and its branch (kept if unmerged).", Cancel and Delete (WT-15)
2. WHEN the user confirms THEN wai SHALL remove the worktree with `git worktree remove`, without `--force`, and the row SHALL leave the list (WT-16)
3. WHEN wai removes a worktree THEN it SHALL delete the worktree's branch only IF the default branch contains it or its pull request merged; otherwise the branch SHALL stay (WT-17)
4. WHEN the user cancels THEN nothing SHALL change (WT-18)
5. IF the worktree has uncommitted files THEN "Delete Worktree…" SHALL be disabled with the tooltip "Commit or discard its <N> file(s) first", as in `captures/r02-worktrees-light.png` (WT-19)
6. The main checkout's "Delete Worktree…" SHALL be disabled with the tooltip "Git does not allow removing the main worktree." (WT-20)
7. IF an open session's folder is in the worktree THEN "Delete Worktree…" SHALL be disabled with the tooltip "Archive its session first" (WT-21)
8. IF Git refuses the removal THEN wai SHALL show a toast "Could not delete <name>" with the first line of Git's error, and the row SHALL stay (WT-22)

**Independent Test**: Delete a clean worktree whose branch is merged and see the folder and branch gone; delete one whose branch is not merged and see the branch kept; see Delete disabled on a worktree with an uncommitted file.

---

### P1: The project's worktree settings

**User Story**: As a wai user, I want to set the files to copy and the scripts to run from the page so that I do not edit TOML by hand.

**Why P1**: Setup and archive read these settings.

**Acceptance Criteria**:

1. "Copy files" SHALL show the `copy` list joined by ", ", "Setup script" the `setup` command and "Archive script" the `on_archive` command (WT-23)
2. WHEN the user presses Enter in one of those fields or leaves it THEN wai SHALL write its value to the `[worktree]` table of `<project>/.wai/settings.toml`, creating the file and table when missing and keeping the file's other keys and comments; an empty value SHALL remove the key (WT-24)
3. A script field holding a command approved for this project SHALL show "Approved by you" with the check icon in the success colour; one holding a command not approved SHALL show "Not approved yet. wai asks before the first run" with the alert icon in the warning colour; an empty one SHALL show "Not set" (WT-25)
4. WHEN the user saves a command in a script field THEN wai SHALL record it as approved for this project (WT-26)
5. The "Remove the worktree" switch SHALL show and write `remove_on_archive`, off when unset (WT-27)
6. The Clean Up popup SHALL offer Never, Right Away, After 1 Day, After 7 Days and After 30 Days, and SHALL show and write `remove_merged_after_days` (absent, 0, 1, 7, 30); another number in the file SHALL show as "After <N> Days" (WT-28)
7. WHEN `<project>/.wai/settings.toml` changes on disk THEN the page SHALL show the new values within 2 s (WT-29)
8. IF the file cannot be read as TOML or written THEN wai SHALL show a toast with the error, and the file SHALL not change (WT-30)

**Independent Test**: Type `.env, .env.local` and `pnpm install` on the page, open `.wai/settings.toml` and see `copy = [".env", ".env.local"]` and `setup = "pnpm install"` under `[worktree]`, with "Approved by you" beside the script.

---

### P1: Prepare a new worktree

**User Story**: As a wai user, I want each new worktree to get the project's files and setup before the agent starts so that the agent works in a ready checkout.

**Why P1**: The roadmap's setup script and copied files.

**Acceptance Criteria**:

1. WHEN a session starts in a new worktree THEN the transcript SHALL show the group "Preparing worktree <name>" with "<done> of <total> done" and one step per stage, as in `captures/r02-setup-light.png`, in place of today's "Creating worktree" and "Created worktree…" steps (WT-31)
2. WHILE the dark theme is on wai SHALL draw the group and the setup card as in `captures/r02-setup-dark.png` (WT-32)
3. The first step SHALL read `git worktree add .worktrees/<name> -b wai/<name>` and, once done, its duration: under 10 s with one decimal ("0.4s"), else "45s" or "2m 3s" (WT-33)
4. IF `copy` lists patterns THEN wai SHALL copy each untracked or ignored file of the main checkout matching a pattern to the same path in the new worktree, never overwriting a file there, and the step SHALL read "Copied <names>" with up to 3 names in code style joined as "a, b and c", then "and <N> more"; "Copied no files" when none matched (WT-34)
5. IF a `copy` pattern is absolute or holds `..` THEN wai SHALL skip it (WT-35)
6. IF `setup` holds a command approved for this repository THEN wai SHALL run it at once (WT-36)
7. IF `setup` holds a command not approved for this repository THEN its step SHALL read the command with "Waiting for you", and the transcript SHALL show the card "Run this project's setup script?" with "The repository asks wai to run this in every new worktree. <agent> starts once it finishes.", a code block headed ".wai/settings.toml" holding `[worktree]` with its `copy` and `setup` lines, "Don't Run", the hint "Asks again if the command changes", "Always Run This Command" and "Run Once" as the primary button, as in `captures/r02-setup-light.png` (WT-37)
8. WHILE the card waits the session's row SHALL be in Needs You with the subtitle "Waiting to run setup" (WT-38)
9. WHEN the user clicks "Run Once" THEN wai SHALL run the command without recording an approval (WT-39)
10. WHEN the user clicks "Always Run This Command" THEN wai SHALL record the approval for this repository and this exact command and run it; a later worktree of this repository with the same command SHALL run it without asking; a changed command, or the same command in another repository, SHALL ask again (WT-40)
11. WHEN the user clicks "Don't Run" THEN the step SHALL read the command with "Skipped", the agent SHALL start, and the next new worktree SHALL ask again (WT-41)
12. The script SHALL run in the new worktree's folder through the user's shell with `WAI_ROOT_PATH` and `WAI_WORKTREE_PATH` set; its step SHALL spin while it runs and show its duration when it exits with 0 (WT-42)
13. IF the script exits with another code or runs past 10 minutes THEN wai SHALL end it, its step SHALL show as failed with "Exited with code <N>" or "Timed out after 10m" and the last 40 lines of its output, and the agent SHALL start (WT-43)
14. The agent's session SHALL start, and the first message SHALL be sent, only after the setup ends, fails or is skipped; until then the inspector's agent row SHALL read "Starts after setup" (WT-44)
15. WHEN the user stops the start while the card waits or the script runs THEN wai SHALL end the script and return to the draft as a stop before start does today, leaving the worktree (WT-45)
16. IF `[worktree]` sets neither `copy` nor `setup` THEN the group SHALL hold only the `git worktree add` step (WT-46)

**Independent Test**: With `copy = [".env"]` and `setup = "touch ready"` in the repository's `.wai/settings.toml`, start a session in a new worktree, click "Run Once", and see `.env` and `ready` in the worktree before the agent's first reply; start another and see the card again.

---

### P1: Worktree section in the inspector

**User Story**: As a wai user, I want the inspector to say which worktree a session works in and how it was prepared so that I know where its files are.

**Why P1**: The setup's state shows here while the agent waits.

**Acceptance Criteria**:

1. WHEN the inspector shows a session whose folder is in a linked worktree THEN it SHALL draw the "Worktree" section between Agents and Source Control (AD-019), with the rows of `captures/r02-setup-light.png`: Branch, From, Path, Copied and Setup (WT-47)
2. Path SHALL be relative to the main checkout when inside it (".worktrees/dock-dark"), else the full path with the home folder as `~` (WT-48)
3. From, Copied and Setup SHALL show only for a worktree wai created; Copied ("<N> file(s)") only when `copy` was set; Setup only when `setup` was set, reading "Waiting for you", "Running", "Done", "Failed" or "Skipped" (WT-49)
4. WHEN wai relaunches THEN the section SHALL show the same From, Copied and Setup values (WT-50)
5. IF the session's folder is the main checkout or not in Git THEN the inspector SHALL draw no Worktree section (WT-51)

**Independent Test**: Start a session in a new worktree, open the inspector, see Branch, From, Path, Copied and Setup; relaunch wai and see the same values.

---

### P1: Archive a worktree's session

**User Story**: As a wai user, I want archiving a session to run the project's cleanup and remove its worktree when the project asks so that finished work frees its disk.

**Why P1**: The roadmap's archive hook, which R-01's archive enables.

**Acceptance Criteria**:

1. WHEN the user archives a session (the sidebar's Archive, the session's close button, or an extension's `sessions/close`) whose folder is in a linked worktree no other open session uses THEN wai SHALL run `on_archive` in that worktree if set, then remove the worktree if `remove_on_archive` is true (WT-52)
2. WHEN `/clear` ends a session's conversation THEN wai SHALL run no archive script and remove no worktree (WT-53)
3. IF `on_archive` holds a command not approved for this repository THEN wai SHALL ask "Run this project's archive script?" with "The repository asks wai to run this when a session's worktree is archived.", the command, "Don't Run", "Always Run This Command" and "Run Once", with the same effects as the setup card (WT-54)
4. The session SHALL leave the sidebar at once; the script SHALL run in the background, in the worktree's folder, through the user's shell with `WAI_ROOT_PATH` and `WAI_WORKTREE_PATH` set, for at most 10 minutes (WT-55)
5. IF the archive script exits with another code than 0 or times out THEN wai SHALL show a toast "Archive script failed in <name>" with "Exited with code <N>" or "Timed out after 10m", and SHALL keep the worktree (WT-56)
6. wai SHALL remove the worktree only IF it is inside the repository's `.worktrees/` folder and has no uncommitted files, deleting its branch by the rule of WT-17; otherwise the worktree SHALL stay, with no prompt (WT-57)

**Independent Test**: With `on_archive = "touch archived"` approved and `remove_on_archive = true`, archive a session in a clean worktree and see the folder gone; archive one in a worktree with an uncommitted file and see it kept.

---

### P2: Clean up merged worktrees

**User Story**: As a wai user, I want worktrees whose pull request merged to go away after a while so that they stop filling the disk.

**Why P2**: The roadmap's cleanup policy; delete by hand covers the need until then.

**Acceptance Criteria**:

1. WHEN wai launches, and every hour after, IF `remove_merged_after_days` is set THEN wai SHALL remove each worktree inside the project's `.worktrees/` folder whose branch's pull request merged at least that many days ago, has no uncommitted files and is in no open session's folder, deleting its branch (WT-58)
2. wai SHALL read merged pull requests with one `gh pr list --state merged --json number,headRefName,mergedAt --limit 200` per run; IF `gh` is missing or fails THEN wai SHALL remove nothing (WT-59)
3. WHEN a run removes worktrees THEN wai SHALL show a toast "Removed merged worktrees" listing their names (WT-60)
4. IF Clean Up is Never THEN wai SHALL remove no worktree on its own (WT-61)

**Independent Test**: With After 1 Day set and a worktree whose PR merged two days ago, launch wai and see it removed with the toast; set Never and see nothing removed.

---

### P3: Design system entries

**User Story**: As a wai contributor, I want the new parts in `docs/design-system.md` so that later screens reuse them.

**Why P3**: The repository's rule for a new component.

**Acceptance Criteria**:

1. `docs/design-system.md` SHALL describe the settings row with a status line and icon, the script approval card, the "Preparing worktree" step group with durations, and the inspector's Worktree section (WT-62)

**Independent Test**: Read the doc and find each part.

---

## Edge Cases

- IF two sessions start new worktrees at once THEN each SHALL show its own card, and approving one command SHALL run the other only if it is the same command (WT-37, WT-40)
- IF the user archives a session while its setup card waits THEN the script SHALL not run and the worktree SHALL stay (WT-45, WT-52)
- IF a worktree's folder was deleted by hand THEN the page SHALL not list it after the prune (WT-12)
- IF the branch is checked out in another worktree THEN Git refuses to delete it and the branch SHALL stay (WT-17)
- IF the worktree has a detached `HEAD` THEN its row SHALL show no "Merged in…" line (WT-06)
- IF `.wai/settings.toml` does not exist THEN the fields SHALL be empty, the switch off, Clean Up Never, and a new worktree SHALL get only the `git worktree add` step (WT-23, WT-46)
- IF a `copy` pattern names a folder THEN the files under it SHALL be copied (WT-34)
- IF the setup script prints nothing and fails THEN the step SHALL show only "Exited with code <N>" (WT-43)
- IF the branch has a commit newer than its pull request's merge THEN the pull request SHALL not count as merged for it: no "Merged in…" line, no cleanup, and the branch kept unless the default branch contains it (WT-06, WT-17, WT-58)

---

## Implicit-requirement dimensions

| Dimension | Resolution |
| --- | --- |
| Input validation & bounds | Copy patterns stay inside the repository, absolute and `..` skipped (WT-35); files are never overwritten (WT-34); scripts stop at 10 minutes (WT-43, WT-55); 40 output lines shown (WT-43); unreadable TOML is never rewritten (WT-30) |
| Failure / partial-failure states | A failed setup shows its output and the agent starts (WT-43); a failed archive script keeps the worktree and shows a toast (WT-56); a refused removal shows Git's error (WT-22); no `gh` means no merged lines and no cleanup (WT-13, WT-59) |
| Idempotency / retry / duplicate handling | Copy never overwrites (WT-34); an approval is recorded once per repository and command (WT-40); the archive actions run once, for the last session using the worktree (WT-52) |
| Auth boundaries & rate limits | A repository script runs only after the user approves that exact command for that repository, or typed it on the page (WT-26, WT-36, WT-37, WT-54); approvals live outside the repository; one `gh` call per cleanup run, hourly (WT-59) |
| Concurrency / ordering | The agent starts after the setup ends (WT-44); the script runs after the copy; removal runs after the archive script; Git reads run off the UI thread (WT-12) |
| Data lifecycle / expiry | Approvals persist in wai's state file; the creation record lives until the worktree is removed (WT-50); `.wai/settings.toml` is the project's, written only by the page (WT-24) |
| Observability | Every stage is a transcript step with its duration (WT-31, WT-33); failures show output or toasts (WT-43, WT-56); automatic removals show a toast (WT-60) |
| External-dependency failure | Git refusals reach the user (WT-22); `gh` missing or failing skips merged state (WT-13, WT-59); a missing shell or timeout fails the step (WT-43) |
| State-transition integrity | Setup: pending → waiting for approval → running → done, failed or skipped; a stop returns to the draft (WT-45); a worktree: created → in use → archived (script, then removal) or merged (cleanup) → removed |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| --- | --- | --- | --- |
| WT-01 | P1: Worktrees page | Design | Pending |
| WT-02 | P1: Worktrees page | Design | Pending |
| WT-03 | P1: Worktrees page | Design | Pending |
| WT-04 | P1: Worktrees page | Design | Pending |
| WT-05 | P1: Worktrees page | Design | Pending |
| WT-06 | P1: Worktrees page | Design | Pending |
| WT-07 | P1: Worktrees page | Design | Pending |
| WT-08 | P1: Worktrees page | Design | Pending |
| WT-09 | P1: Worktrees page | Design | Pending |
| WT-10 | P1: Worktrees page | Design | Pending |
| WT-11 | P1: Worktrees page | Design | Pending |
| WT-12 | P1: Worktrees page | Design | Pending |
| WT-13 | P1: Worktrees page | Design | Pending |
| WT-14 | P1: Worktrees page | Design | Pending |
| WT-15 | P1: Delete a worktree | Design | Pending |
| WT-16 | P1: Delete a worktree | Design | Pending |
| WT-17 | P1: Delete a worktree | Design | Pending |
| WT-18 | P1: Delete a worktree | Design | Pending |
| WT-19 | P1: Delete a worktree | Design | Pending |
| WT-20 | P1: Delete a worktree | Design | Pending |
| WT-21 | P1: Delete a worktree | Design | Pending |
| WT-22 | P1: Delete a worktree | Design | Pending |
| WT-23 | P1: The project's worktree settings | Design | Pending |
| WT-24 | P1: The project's worktree settings | Design | Pending |
| WT-25 | P1: The project's worktree settings | Design | Pending |
| WT-26 | P1: The project's worktree settings | Design | Pending |
| WT-27 | P1: The project's worktree settings | Design | Pending |
| WT-28 | P1: The project's worktree settings | Design | Pending |
| WT-29 | P1: The project's worktree settings | Design | Pending |
| WT-30 | P1: The project's worktree settings | Design | Pending |
| WT-31 | P1: Prepare a new worktree | Design | Pending |
| WT-32 | P1: Prepare a new worktree | Design | Pending |
| WT-33 | P1: Prepare a new worktree | Design | Pending |
| WT-34 | P1: Prepare a new worktree | Design | Pending |
| WT-35 | P1: Prepare a new worktree | Design | Pending |
| WT-36 | P1: Prepare a new worktree | Design | Pending |
| WT-37 | P1: Prepare a new worktree | Design | Pending |
| WT-38 | P1: Prepare a new worktree | Design | Pending |
| WT-39 | P1: Prepare a new worktree | Design | Pending |
| WT-40 | P1: Prepare a new worktree | Design | Pending |
| WT-41 | P1: Prepare a new worktree | Design | Pending |
| WT-42 | P1: Prepare a new worktree | Design | Pending |
| WT-43 | P1: Prepare a new worktree | Design | Pending |
| WT-44 | P1: Prepare a new worktree | Design | Pending |
| WT-45 | P1: Prepare a new worktree | Design | Pending |
| WT-46 | P1: Prepare a new worktree | Design | Pending |
| WT-47 | P1: Worktree section in the inspector | Design | Pending |
| WT-48 | P1: Worktree section in the inspector | Design | Pending |
| WT-49 | P1: Worktree section in the inspector | Design | Pending |
| WT-50 | P1: Worktree section in the inspector | Design | Pending |
| WT-51 | P1: Worktree section in the inspector | Design | Pending |
| WT-52 | P1: Archive a worktree's session | Design | Pending |
| WT-53 | P1: Archive a worktree's session | Design | Pending |
| WT-54 | P1: Archive a worktree's session | Design | Pending |
| WT-55 | P1: Archive a worktree's session | Design | Pending |
| WT-56 | P1: Archive a worktree's session | Design | Pending |
| WT-57 | P1: Archive a worktree's session | Design | Pending |
| WT-58 | P2: Clean up merged worktrees | Design | Pending |
| WT-59 | P2: Clean up merged worktrees | Design | Pending |
| WT-60 | P2: Clean up merged worktrees | Design | Pending |
| WT-61 | P2: Clean up merged worktrees | Design | Pending |
| WT-62 | P3: Design system entries | Design | Pending |

---

## Differences from the source

| Source shows | Product shows | Confirmed |
| --- | --- | --- |
| `r02-setup`: the Worktree section above Agents at the top of the inspector | Agents, Worktree, then Source Control | y - AD-019 |
| `r02-setup`: the toolbar's activity viewer "wai › wai/dock-dark \| Run this project's setup script? 0:08" | The toolbar's title and buttons, with no activity viewer | y - AD-013 |
| `r02-setup`: the sidebar's other rows (the Working subtitle "wai, worktree theme-import"), the user's message, the status line "Waiting for you 0:08" with "⌘. stops the turn", the composer and the bottom bar | wai's existing ones, which R-02 does not change | y - AD-019 |
| `r02-worktrees`: the Settings nav's entries other than "This Project" › "Worktrees" | wai's existing nav entries | y - AD-019 |
| `r02-worktrees`: the rows in the order main, theme-import, ext-host-flake, lazy-restore | The main checkout first, then `git worktree list` order (WT-04) | y - user, 2026-12-22: "Ordem do git (Recomendado)" |
| `r02-worktrees`: the `After 7 Days` control as plain text with an up/down chevron on the right | wai's existing list button: bordered, a down chevron left of the text | y - user, 2026-12-22: "O do wai (Recomendado)" |
| `r02-worktrees`: the footnote "Saved in `.wai/settings.toml`..." inside the window | The footnote below the fold when the window is shorter than the capture | y - user, 2026-12-22: "Aceitar (Recomendado)" |

## Sources

- `docs/ROADMAP.md` R-02 (branch `docs/roadmap`) - the list with the sessions using each worktree, delete and prune refusing a dirty worktree, setup script and copied ignored files at creation, archive script and optional removal, the merged cleanup policy, `[worktree]` in `.wai/settings.toml`, approval of the exact command
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/r02-worktrees.html` (copied as `captures/r02-worktrees.html`) - quoted - "Each session can work in its own worktree of wai, so two agents never edit the same checkout.", "Main checkout", "4 uncommitted files", "2 commits ahead of main", "Merged in #40, 3 days ago", "Actions for <name>", "Show in Finder", "Open in Terminal", "Go to Its Session", "Delete Worktree…", "Commit or discard its 4 files first", "Untracked files the new worktree needs, such as secrets.", "Approved by you", "Not approved yet. wai asks before the first run", "Only when it has no uncommitted changes.", "Remove worktrees whose pull request merged", "Never while a session still uses it.", "After 7 Days", the footer note
- `.claude/worktrees/roadmap/.superpowers/roadmap-now/r02-setup.html` (copied as `captures/r02-setup.html`) - quoted - "Preparing worktree dock-dark", "2 of 3 done", "Waiting for you", "Run this project's setup script?", "The repository asks wai to run this in every new worktree. Claude starts once it finishes.", "Don't Run", "Asks again if the command changes", "Always Run This Command", "Run Once", "Waiting to run setup", "Starts after setup"
- `/tmp/wai-research/orca` - delete dialog copy (`src/renderer/src/components/sidebar/workspace-actions/deletion/delete-worktree-dialog-copy.ts`), script variables (`src/renderer/src/components/settings/repository/hooks/RepositoryHookScriptSetting.tsx`), copying ignored files at creation (`src/shared/worktree/creation/create-timing-vocabulary.ts`)
- ![r02-worktrees-light](captures/r02-worktrees-light.png) - binding - Settings › This Project › Worktrees with four worktrees, the theme-import menu open with Delete disabled, the three settings cards and the footer note
- ![r02-worktrees-dark](captures/r02-worktrees-dark.png) - binding - the same in the dark theme
- ![r02-setup-light](captures/r02-setup-light.png) - binding - a new worktree's "Preparing worktree" group waiting on the setup card, the row "Waiting to run setup", the inspector's Worktree section and "Starts after setup"
- ![r02-setup-dark](captures/r02-setup-dark.png) - binding - the same in the dark theme

---

## Success Criteria

- [ ] A new worktree of a configured project has its copied files and its setup done before the agent's first reply, and no repository command runs before the user approves it.
- [ ] No worktree with uncommitted files is ever removed, by hand, archive or cleanup.
- [ ] No unmerged branch is ever deleted.
- [ ] With Clean Up set, a worktree whose pull request merged goes away within an hour of its delay passing, with a toast naming it.
