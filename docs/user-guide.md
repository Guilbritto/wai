# wai user guide

This guide describes the latest wai release. On Windows, read **ctrl** where it says **⌘**, except where the shortcut table says otherwise.

## The window

- **Top bar.** At its left are **Home**, **Room** and **History** (see [Home, Room and History](#home-room-and-history)), then a tab for each open project. Click a tab to show its project, drag it to move it, middle-click it or use its **×** to close it (its sessions stay), and right-click it for more. **Close the others** in that menu asks once about their unsaved files, and one **Undo** brings them all back. A tab's number is how many of its sessions wait for you; rest on the tab to see its sessions and open one. **+** opens a project: a folder you used, another folder, or a repository to clone. At the right are **2 waiting for you**, there only while a session waits, which goes to each one that does, the longest first; search (**⌘K**); and your account, whose menu has your sign-in, **Settings**, **Keyboard shortcuts**, **User guide**, **Release notes**, the version and **Check for updates**. On macOS the bar is the title bar: drag it to move the window, double-click it to zoom. Right-click it to hide or show search, which keeps its shortcut.
- **Right bar.** In a project, a narrow column at the window's right edge has an icon for each tool: **Summary** (how the session in focus is going), **Files** (with **Search**), **Review** (its changes), **Terminal** and **Browser**. Under a line, each extension panel has its own icon, or the initials of its title when it brings none (`My cards` is `MC`). **More** opens the list of what the bar shows. A click opens the tool and another click closes it; resting on an icon shows a look at the tool without opening it. A dot on **Browser** says that the agent opened a page you have not seen.
- **Tools.** An open tool stands **over the chat**, on its right side, or **beside** it. The button in its title row moves it from one to the other, the next one makes it wider, and **×** or **Esc** closes it. Browser starts beside the chat and the others over it, or beside it while the window shows more than one pane; wai remembers what you choose. A window under 1080 points has no room for Summary, Files or an extension's panel beside the chat, so there they stand over it.
- **Footer.** A thin bar under the whole window, about your computer and your account. On the left: **MCP** (how many MCP servers are connected, from `claude mcp list`, checked at launch and once you stay 2 seconds in another project), **Extensions**, the items extensions add, and how much of your account's limits is used, once the agent reports it. On the right: an update when there is one (`Update to 0.11.0` or `Restart to update to 0.11.0`), **Interface** and **Settings**. An icon alone means that all is well; what fails or waits says so in words, such as `1 failed` or `Near limit, 75%`. Rest on an item for the rest: each server or extension with its state, or when a limit resets. A click on MCP opens Settings on MCP servers and checks again, one on Extensions opens [Extensions](#extensions), `Update to` opens the release page and `Restart to update to` restarts. Items that do not fit go into a menu, `+3`. Right-click the footer, or press **Shift+F10** on an item, to hide or show each one; an extension's items are listed under its name. Extensions and Settings always show.
- **Session list.** At the left, the sessions of the project on screen. Its first row has the search and a **…** menu for the whole project: **New group**, **New work area**, **Collapse all**, **Message all sessions…**, **Stop all…**, **Archive the ended ones…** (these three ask first), **See in the Room**, **Settings of this project**, **Fold the list** and the rows' size (**Detailed** or **Compact**); at its foot are **New session** and, beside it, the other ways to start one. **⌘B** folds the list to the sessions' faces, with a dot on those that wait for you, and unfolds it.
- **Panes.** Up to four sit side by side. Each holds a chat session, the editor (one editor pane at most) or, beside a chat, its browser page, Review or an extension's panel. **⌘⌥→** moves the focus to the next pane, **⌘⌥←** to the previous one, and **⌘⌥1**…**⌘⌥4** to that pane.
- **Terminal.** **ctrl-`** shows and hides it: over the chat, or in a strip under the panes when it is beside.
- **Browser.** Each session can have a web page of its own, which its agent can use too. **⌘⇧B** shows or hides it; the page stays open while hidden. Its bar has **Back**, **Forward**, **Reload**, the address, **Open in system browser** and **DevTools** (**⌥⌘I**). While the agent uses the page, a strip says `Claude is controlling this page`: **Take control** makes the agent wait, and **Give back to Claude** lets it go on.

**Hiding and reordering.** Right-click the top bar, the footer or the right bar to hide or show what each holds. Drag an icon in the right bar to move it; a line shows where it will land. From the keyboard, **⌥** (**Alt**) with **↑** or **↓** moves the icon in focus. **Shift+F10** on a button of the top bar or the footer opens the same menu, and the right bar has **More**. Hiding a tool's icon closes its panel, and its shortcut still opens it. What you hid and the icons' order are kept across restarts.

**Interface.** The **Interface** button at the right of the footer opens what changes how wai looks: the mode (System, Light or Dark), the rows of the list, whether the list is open, whether tools open over the chat or beside it, how the steps of a turn show, and the themes. A choice applies at once and the menu stays open. From the keyboard, Return on a row takes its next choice.

**The look:** the default theme is Titanium: a cool grey frame around one raised sheet with your sessions. It starts dark; `[theme] mode = "light"` picks the light one and `"system"` follows macOS. The former look, Aurora, is still in the theme lists (see [Appearance](#appearance)).

**On relaunch** wai restores the open projects in their order, each with its panes and editor tabs, the open sessions with their history, the tools that were open and where, and whether the list was folded. A project whose folder is gone gets no tab. Unsaved edits come back as before (see [Unsaved edits after a quit](#unsaved-edits-after-a-quit)). The terminal returns as one fresh shell.

**Opening another folder:** **⌘O** opens it as a project tab, keeping each project's panes, open files and unsaved edits. **⌘1**…**⌘9** switch to a project, **ctrl-tab** and **ctrl-shift-tab** step through them, **⌘⇧W** closes the current one (after asking about its unsaved edits; its sessions keep running), and **⌘⇧T** reopens the last closed one.

**Questions before something is lost.** Quitting, archiving or clearing while a session works, deleting, and discarding changes ask first, and the question opens on **Cancel**.

### Home, Room and History

The three places at the left of the top bar look past the project on screen. A click on the current one goes back to the project.

- **Home** asks `What are we building?`: write the task, pick the project in the box and send, and the session starts in that project's tab. Under it are your **Open projects**, each with the faces of its sessions and how many wait or work, and **Recent folders**. Until you have used wai it welcomes you, and when the agent is missing, signed out or failed it says so, with what to do. Home shows by itself when no project is open.
- **Room** has the sessions of every open project in four columns: **Waiting for you**, **Working**, **To review** and **Ready**. With more than one project open, a switch narrows it to one. A click on a card shows that session at the right: its last words, plan, subagents and context, with **Stop** and **Open session**, and what it asks, with a button for each answer. A change to read, or a form of several questions, is answered in the session. A double click opens the session. From the keyboard, the arrows go from card to card, **Return** opens the picked one and **Esc** lets it go. While you drag a card the panes show, so you can drop it on one.
- **History** has the past sessions (see [History, side by side, and forks](#history-side-by-side-and-forks)).

Left of Home and History are the search, the places, the **Library** (**Skills**, **Agents**, **MCP servers**, **Plugins**, **Hooks** and **Instructions**, which open their page of Settings, and **Templates**, where each starts a session), the recent folders and **Open a project**. **⌘B** folds it to its icons.

## Sessions

### Starting

There are five ways to start a session:
- **⌘N**, **New session** at the foot of the list, or a double click on the list's empty part starts one with the default agent (`default_agent`, which you choose in [Settings](#the-settings-screen); until you do, these open Settings instead).
- The box in **Home** starts one in the project you pick there.
- The arrow beside **New session** has **Resume a session** (History), **New session in a worktree**, your templates and **Manage templates**.
- The palette's **New session with &lt;agent&gt;** picks the agent.
- A row in **History**, or under **Ended** in the list, reopens a past session.

**A new session is a draft** headed `What are we working on?`. Nothing starts until you send the first message. A line under the prompt box says where it will run, such as `wai on main, with Claude`. **Choose it myself** beside it opens the choices, which stay open for the next drafts until **Hide choices**:
- the folder: one you used, **Open folder…** or **Clone repository…**;
- in a git repository, where it works: **Local**, in the folder itself, or **New worktree**, a separate copy made for this session when you send;
- the branch to work on, or the one a new worktree starts from. With **Local**, picking another branch switches the folder to it when the session starts, which wai refuses while another open session works there;
- the agent.

A draft waits in the list under **Drafts**; once you send it, it is under **Working** while its session starts, or under **Waiting for you** when that asks you something. Closing one you never sent discards it, after asking when it holds text. If the start fails, the draft comes back with your text and the reason.

**A new worktree** goes into `.worktrees/` in the repository, on a branch named `wai/…`. The session shows each step as it goes: creating it, copying files, running the project's setup script, starting the agent. The first time, a card asks `Run this project's setup script?` with **Don't run**, **Always run this command** and **Run once**. The agent starts even when the script fails. What the project copies and runs is set on the **Worktrees** page of [Settings](#the-settings-screen).

While the agent reopens a past session, its pane shows `Preparing <agent>…`. **⌘W** there takes the pane off the screen; the session still opens, in the list.

**The default agent** starts with wai, so its history is listed without waiting. With none chosen, no agent starts, **History** says `Choose an agent in Settings to see its history.` and Settings says `Choose an agent to start a session.`

### Chatting

- **Sending:** **Return** sends the prompt and **Shift+Return** adds a new line. While the agent works, **Stop** stands beside **Send** and always stops the turn. **Esc** acts on what is on top: it closes an open `/` or `@` menu, the agent list or a subagent's drawer; else it answers the card on top (it rejects a permission and cancels a question). It stops the turn when no card waits, or when the permission on top has no choice that rejects just once.
- **Sent messages again:** **↑** in an empty prompt box brings back the last message you sent, and again an older one; **↓** goes forward.
- **Sending during a turn:** you can keep typing and sending while the agent works.
  - An agent that can be steered (Claude Code) gets the message inside the running turn. It waits above the prompt box as a `Sent` balloon until the agent reads it, then joins the transcript there. wai takes the agent's next reply, thought or tool call as the sign that it read the message; while a card waits, the one after you answer it. A message still unread when the turn ends joins the transcript then. If the turn ended meanwhile, it goes as a new prompt. If steering fails, the message is queued instead, and the transcript says so.
  - Any other agent (Codex, Copilot) gets it after the turn: it waits as one line at the top of the prompt box (`Queued: ...`, or `2 queued: ...` with the list on hover or click), with a **×** that puts it back in the text. When the turn ends, the queued messages go out together as one prompt. If you stop the turn, or it ends any other way, they go back into the prompt box, before anything typed since, with their attachments, unsent.
- **Commands and skills:** a `/` first in the prompt box lists the agent's slash commands just above it (for Claude Code: the built-ins it supports, your custom commands and your skills), each with its description and, when it takes input, a hint of what to type.
  - What follows the `/` filters the list: names that start with it first, then names or descriptions that contain it. When nothing matches, the list hides.
  - `/clear` is wai's own, for any agent: it opens a new session draft of the same agent and folder in the session's pane and ends the session, which stays in the History. While the session is working it asks first, since ending it stops the turn.
  - **↑**/**↓** move, **Enter**, **Tab** or a click puts `/name ` in the box, and **Esc** closes the list and keeps the text.
  - The list closes once a space follows the name; **Enter** then sends, and the agent runs the command. During a turn, it goes into the turn or the queue like any message.
  - Until the agent sends its commands, the list reads `No commands from <agent> yet`.
- **Mentioning files:** an `@` lists the project's files and folders, and what extensions add to it. What follows filters the list; the same keys as in the `/` list put the choice in the text.
- **The status line:** while a turn runs, a line just above the prompt box says what the agent is doing (`Reading README.md`, `Running git log`, `Thinking` between tool calls, `Waiting for you` while a card waits), with the time beside it. Its text is grey while the agent works and in the accent colour while a card waits for you; a ring turns while the agent works, and a hand takes its place while a card waits. `Esc to stop` sits at its right end only when **Esc** would stop the turn. It goes away when the turn ends.
- **Attaching files:** drop them on the session, pick them with the **+** in the prompt box (files and folders, several at once), or paste them with **⌘V**: an image you copied, such as a screenshot, or files copied in Finder. Text pastes as text. Each attachment sits in the text where the caret was, as a small label (`Image #1`, or the file's name), and is sent in that place; delete it like a character.
  - PNG, JPEG, GIF and WebP files up to 5 MB go as images; any other file, of any kind, goes as a reference to its path, which the agent reads with its own tools.
  - A pasted image is saved in the system's temporary folder as `wai-pasted/<id>.<ext>`. A TIFF, BMP, ICO or PNM image, which agents do not take, is saved as a PNG; an SVG goes as a file.
  - An agent that does not take images gets each image as a reference to its file instead.
- **The header** of a session has its face and title (double-click to rename it, drag it to move the pane in a split) and, at the right, only what has something to say: the plan's steps, the lines changed, its pull request, then **…** with the session's menu and, side by side with others, the close button. Rest the pointer on the title for the session's folder, branch, agent, model, context used and cost so far as the agent reports it (`$0.42`; it starts again after a Restart). The folder and branch follow the agent: when its own reads, edits and searches work in another repository or worktree than the session's folder (a submodule it entered, a worktree it created there), they show that repository's folder and the worktree's branch. They come back when it works in the session's folder again, the branch is read again at the end of each turn and when you switch it in a terminal or another app, and a reopened session shows where it last worked. Files, Search and History stay on the session's folder.
- **Continue in terminal** (Claude Code only, once the session has messages) is in the header's **…** and in the session's right-click menu.
- **The row under the prompt:** inside the box, under the text: **+** to attach files, mention one or run a command, then the agent's permission mode (Claude Code's include default, plan and accept-edits); at the right one button with the model and effort, which opens the lists of both and, for Claude Code, the context size, then one button that sends, queues or stops. An agent with no modes and no model options shows only **+** and that button.
- **Model and mode pickers:** a change applies to that session only, from then on. A new session starts with the model and mode you last used with that agent, else with the model chosen for it in Settings, if you set one; if the agent no longer offers it, the session says `<agent> no longer offers the model <model>; using <current>.` and keeps the agent's own choice. Resumed, forked and restored sessions keep what the agent restores. An agent that offers no such option shows no picker.
- **The transcript:**
  - Replies stream in as Markdown.
  - Each turn of the agent starts with its name, then its steps and its replies in order, straight on the sheet; your prompts are balloons on the right.
  - Each reply has a copy button that copies its Markdown, and each code block one that copies its code.
  - The agent's steps (its tool calls and its thinking) show as the **Processing** setting says:

    | Processing | Steps |
    |---|---|
    | **Step by step** (the default) | Each step is one line: a check when done, a cross when it failed or a turning ring while it runs, then its title, commands in code style. A click opens a tool call's output in a box under the line; thinking shows as a `Thought` line that opens the same way |
    | **Grouped** | The steps between two replies fold into one block, such as `3 steps: Read README.md, git status`; the head names every step. A click lists the step lines, each still folded |
    | **Hidden** | No steps |

  - **Subagents.** Each subagent the agent runs (Claude Code's Agent tool) shows as one line with a state mark, its kind, its task and its state in words, such as `Running`, `Idle`, `Needs you`, `Done` or `Failed`. The line follows the **Processing** setting like any step (**Step by step** shows it, **Grouped** folds it into the step group, **Hidden** does not show it); the agent list under the prompt opens a subagent's drawer in every mode. Its tool calls are not in the transcript: they show in its drawer (see below), which a click on the line opens. Its own text, thinking and checklist show in its drawer.
  - **Always shown,** whatever the setting: your prompts, the replies, permission cards and questions, notices, and file edits. An edit that was written reads `Edited <file>` (a click shows its diff), and the turn still ends with its **Edits** block (see [Reviewing edits](#reviewing-edits)).
  - **The agent list.** While a session has subagents running and Summary is not open, a list sits over its prompt box (in a short pane a card that waits for you takes its place). The first row is the agent itself, by name (`Claude`): the running turn's time and the context used (`↓ 82k tokens`, when the agent reports it). Each subagent has a row: a mark (a turning ring while it runs, a hand while it needs you, a check when done, a cross when it failed; hover it for the word), its kind, its task, then its time (`0:09` while it runs, `done in 32s`) and its tokens when the agent reports them. A subagent that runs or waits on you, when the agent lets wai stop it (Claude Code does), has a stop icon (a square in a circle) at the row's right end: **Stop subagent** stops that subagent only. Its open cards close as `Cancelled`, its row says `stopped after` its time once the agent confirms, and the session's turn goes on. Finished subagents of earlier turns leave the list when a new turn starts. Without subagents the list is not drawn.
    - **Mouse:** click a subagent to open its drawer; click the agent's row, or the same subagent again, to close it.
    - **Keyboard:** with the prompt box empty, **↓** moves into the list; **↑**/**↓** move; **Return** opens the selected row (the agent's row closes the drawer); **Esc** closes the drawer and goes back to the prompt. While the list has focus, `↑↓ to move`, `Return to open` and `Esc to go back` show under it.
  - **The subagent drawer.** Opening a subagent lays a drawer over the bottom of the transcript, just above the prompt box. The header has its mark, kind, task, time and tokens, **Stop subagent** (as on its row) and **×**. Under the header, its checklist (the first 8 items, then `+N more`). The body follows what it does, in order: its tool calls one per line (a click unfolds the output), its thinking in a muted box and its text as Markdown. A subagent that wrote no text of its own shows its answer at the end. The prompt box stays live for the agent itself, and permission cards and questions stay visible above the drawer. The drawer does not close by itself when the subagent finishes; **×**, **Esc**, or switching the pane to another session closes it.
  - An unfolded tool call shows its output, up to 2,000 lines, with **Show all**.
  - A very large output offers **Open full output in editor**. That opens a read-only copy kept under `<config>/scratch/`, which is cleared at each launch.

### Status

Each session has a face: a small character of its own that shows how it is (at rest, at work, asking, done or failed) and moves only while it works. Its row in the list has the face at the left and, at the right, a time: how long it has been in its state (`30s`, `4m`, `1h`, `2d`), or a running clock (`0:42`) while it works or waits for you. A session restored at launch shows no time until its state changes. The row's second line says what it is doing:

| Second line | Meaning |
|---|---|
| The running tool (`Reading Cargo.toml…`) or `Thinking…` | It works |
| `Wants to edit <file>`, `Wants approval: <request>` or `Asks: <question>` | A permission card or a question waits for you. While the question itself shows under the row, the line is `Wants approval` or `Has a question` |
| `Plan written` | The last turn ended with a plan |
| `Finished`, or `Finished, 3 files changed` | The last turn ended normally |
| `Idle` | Idle otherwise |
| `Agent exited, restart to continue` | The agent exited or failed |
| `Until tomorrow, 9:00` | You snoozed it |
| `Marked as done` | You marked it as done, or its pull request was merged or closed |
| `Not started` | A draft, with a pencil in the face's place |

With **Compact** rows there is no second line; rest on the row to read it.

- **With a pull request,** an idle session's second line is about it instead, such as `Checks running on #12`, `Checks failed on #12` or `Merged in #12`, and the row shows its number in the time's place. A globe says it has a browser page, a terminal that it runs in one.
- **What needs you is counted** with a hand and a number wherever sessions are folded away, such as on a folded group.
- **Live subagents** have rows of their own under the session's, with `Running`, `Idle` or `Needs you` as their mark. The small button at the right of the session's row (`+2`) shows and hides them, and a click on one opens its drawer.
- **From the keyboard,** **↑** and **↓** go through the list: rows, subagents, groups, work areas and drafts. **Return** opens the one in focus, **←** and **→** fold and unfold a group or a session's subagents, and **Shift+F10** opens the menu a right-click does, with **Rename** and **Delete** for a group or a work area.
- **When an agent exits,** its sessions show the last lines of its error output and a **Restart** button.
- **When an agent reports that it is not signed in,** wai shows `<agent> is not signed in. Open a terminal and run its login (for Claude: claude /login).` It never shows a login screen of its own.

### Permissions and questions

- **Permission cards.** When an agent asks before acting, the session shows a card with the diff of the edit (when there is one; arrows step through several files) and the agent's own choices, such as **Yes**, **Yes, always** and **No**. The session is under **Waiting for you** in the list until you answer. The card waits just above the prompt box, not in the transcript, and the conversation scrolls on behind it. Several cards stack, the oldest on top. With the prompt box empty, **Return** allows the top card once, **Esc** rejects it, and **1**–**9** pick its choice of that number. Each button of the top card shows its key while that key works: with text in the prompt box only **Esc** does, and in a split only the pane in front shows keys. Once answered, a card joins the transcript as one line with your answer, where the conversation is then.
- **Questions.** When Claude asks a question, wai shows it as a form with **Submit**, **Decline** and **Cancel**. **Decline** skips the question: the agent goes on without an answer. **Cancel**, or **Esc**, closes it and stops the step that asked it. A form wai cannot display is declined, and the transcript says so. They wait above the prompt box the same way.
- **A subagent's card** is titled `<subagent>: <request>` and shows in the session's chat.
  - **Stop** cancels only the session's own cards.
  - A background subagent's card stays open, even after the turn ends, until you answer it; the session stays under **Waiting for you** meanwhile.
  - A subagent the turn was waiting on stops with the turn, and its card closes as `Cancelled`.

### Reviewing edits

At the end of a turn that changed files, an **Edits (N files)** block lists each file:
- **Open** shows it in the editor at the changed line.
- **Revert** restores the file as it was before the agent's edit. It first says what will happen, and waits while a turn runs.

Revert refuses in these cases:
- the file changed after the edit;
- the edited text is no longer found exactly once;
- undoing would delete a file that existed before the edit;
- the file mixes CRLF and LF line endings.

In a tab-indented file, the lines Revert puts back are indented with tabs: Claude reports each tab as two spaces.

**Review** (**⌘⌥R**, or its icon in the right bar) is one page about the focused session's changes: what to commit, its pull request, then the changed files, **This turn**, **Uncommitted** or **Against** the default branch. A click on a file opens and folds its diff, and **Expand all** opens every one. Click a line's number, or drag over several, to write a comment there. The comments wait at the foot, where **Send** gives them all to the agent as one message and **Discard** drops them.

**Source control.** In a git repository, Review starts with what there is to commit in the session's folder:
- Under **Uncommitted**, the changed files are listed under **Conflicts**, **Staged**, **Partly staged** and **Changes**. Hovering one offers **Stage** or **Unstage** and **Discard changes…**, which asks first; each group's name has the same for all of it.
- Write the message, or let the agent draft one from what is staged, and commit with the button or **⌘↩**. The button follows what comes next: **Commit**, **Stage all**, **Pull 3 commits**, **Push 2 commits**, **Publish branch** or **Create PR** (which needs `gh`, GitHub's command line). The arrow beside it has the other actions, such as **Commit & push**, **Fetch** and **Undo last commit**.

**The pull request** you create there shows in Review too, with its branches, checks and reviews; the button beside its heading opens it in your browser. wai looks at it every 2 minutes and sends the agent a message when a check fails, a conflict appears or a review comes in; when it is merged or closed, the session moves to **Ended**. **Stop watching**, under **Watching** in Summary, ends that and **Start watching** begins again; when a watch stopped by itself, the reason is above the button.

### History, side by side, and forks

- **Searching:** **⌘⇧K**, or a click on **Search sessions**, narrows the list to titles containing the text, unfolding every section, and **Esc** clears it. In History, and with no project open, **⌘⇧K** goes to History's own search.
- **The list** shows the sessions of the project on screen (a group or a work area with sessions of two projects shows in both) by what they need from you: **Waiting for you**, **Working**, **Ready**, **Snoozed** and **Drafts**, then **Work areas and groups**, then **Ended**: those marked as done and the newest five of History, with **Show all** for the rest. A section shows only when it has something, folds with a click on its name, and stays folded on relaunch. Inside one, sessions keep the order you set. A session another session opened sits under it.
- **Answering in the list:** a session that waits and is not on screen shows its question under its row, with a button for each answer. When there is more to read (a diff, a form of several questions, more than three choices, a long command) the button is **Open**. Room answers the same way, with any number of choices.
- **Resting the pointer on a row** shows what the agent last said, its model, branch, changes and context, with **Stop**, **Fork**, **Archive** and the row's menu. **Shift+F10** opens that menu from the keyboard.
- **History**, in the top bar, lists the default agent's past sessions for this project, its worktrees' included, by day (**Today**, **Yesterday**, **Last week**, **Earlier**), each with its title, folder and date (`yesterday`, `2d`). **All projects** shows every project's history, as does History with no project open. A click opens a session, and the button that shows on its row, or its menu, opens it to the side. From the keyboard, **Tab** goes from row to row, **Return** opens one and **Shift+F10** opens its menu. Choosing another default agent lists that agent's history instead.
- **Open elsewhere:** a Claude conversation that another process runs (`claude --resume` in a terminal, another wai) or that changed in the last 2 minutes asks first when you open it from History: **Fork** opens a copy beside, **Open anyway** opens it here. Such a row reads `Open elsewhere`; the check runs when History refreshes (when the agent starts, after each turn and each new session).
- **Right-click menus:** an open session's menu has **Stop** while it works, **Snooze**, **Mark as done**, **Archive**, **Open to the side**, **Rename…**, **Fork**, **Continue in terminal** (Claude Code only), **Move to** each other group, **Add to** each other work area, **New group with this session** and, for a session in a group, **Remove from group**. A group header's menu has **Rename group** and **Delete group**, and a **History** row's has **Open**, **Open to the side** and, when the agent can, **Fork**.
- **Snoozing a session** puts it aside for an hour, until this evening, tomorrow or Monday, until its pull request's checks finish, or until a moment you choose (**Custom…**). It comes back to **Ready** then, or earlier when it needs approval, asks a question or fails. **Wake now** in its menu, or a new message, brings it back at once. A session that waits for you cannot be snoozed.
- **Marking a session as done** (**⌘E**, or its menu) moves it to **Ended**, still open; the notice that says so has **Undo**. **⌘E** again, or a new message, makes it active again. A session that works or waits for you cannot be marked.
- **Archiving a session:** **Archive** on the card that shows when you rest on its row, or in its menu, closes it with its pane and its browser page; while it works wai asks first, as this stops its turn. The agent keeps it in its history. When it was the last session of a worktree, what the project set for that moment happens: a script runs, or the worktree is removed (see the **Worktrees** page of [Settings](#the-settings-screen)).
- **Renaming a session:** **Rename…** in its menu, or a double click on the row, turns its title into a text box. **Enter**, or clicking elsewhere, keeps the name; **Esc** does not. The name shows wherever the session's title does, is kept on relaunch and is never sent to the agent, whose own titles no longer replace it. An empty name gives the agent's title back. Archiving the session drops the name.
- **Groups:** **New group** in the **…** menu at the top of the list adds a group, ready for its name. Put a session in a group from its row's menu, or by dragging its row onto the group's header; take it out with **Remove from group**, or by dragging it onto a session outside the groups. A session is in one group at most. The group's row lists its active sessions; one that is snoozed or done shows in that section meanwhile. A group's header has a chevron that folds it, a folder in its colour, its name and how many sessions it holds, and while folded a hand and the number that need you; a double click on the name renames it. **Delete group** deletes the group only: its sessions stay open, in no group. An archived session leaves its group, and an empty group stays until you delete it. Groups are kept on relaunch.
- **Work areas:** a work area keeps a few sessions side by side, the way you arranged them. **New work area** in the same **…** menu adds one, ready for its name. Drag a session's row onto it to add that session as a new pane on the right; an area holds four (`A work area holds up to 4 sessions`). Its row moves under the area's row, which folds like a group and shows how many sessions it holds. A click on the area's row shows its panes as you left them, focus included; a click on any session (one of its own included), or on another area, hides it as it is, and its sessions keep running. A hidden area whose sessions wait for you shows a hand and their number. While an area shows, move panes, close them and open sessions to the side: the area keeps the result. A pane's **×**, dragging the row out or archiving the session takes it out of the area; closing or dragging leaves it open. A file or a draft may take one of its panes for a while: the session there comes back the next time the area shows. A session is in one area or one group, not both. The menu has **Rename work area** and **Delete work area** (its sessions stay open). Areas, and the one showing, are kept on relaunch.
- **Reordering:** drag an open session's row onto another to take its place: dragged down, it lands after that row; dragged up, before it. A row dropped on a row of another group joins that group. Room's cards follow the order, which is kept on relaunch.
- **Opening a row:** a click on a session, a draft or an extension panel shows it alone, filling the screen (an open editor stays beside it), even when it is in a work area or already in a split: panes sit side by side only when you drag them there, use **Open to the side** (which adds a pane while there are fewer than four) or click a work area's row.
- **Following a session:** moving to a session from another folder switches to that session's project tab (opening it if closed), keeping every tab's panes and unsaved edits, and Files, Search, History and templates follow. Sessions in worktrees and subfolders share their repository's tab. Relaunching and sessions opened by extensions never move you; a session whose folder is gone stays in the project on screen.
- **Fork:** for agents that can load and fork sessions, **Fork** in an open or past session's menu opens a copy with the same history beside it.
- **Closing a pane:** **⌘W** in a session pane, or the **×** at the right of its header, takes the pane off the screen. The session keeps running and stays in the list; click it to show it again. In a split, an empty pane has its own **×**, which closes the pane. Closing the only pane leaves an empty one, where you start a session or open History.
- **Arranging panes:** drag a session by its pane's title, or drag a row of the list, of History or a card of Room, onto a pane. Drop it on the pane's left or right quarter to open it in a new pane on that side, or on the middle to show it there; the place it would take is lit while you drag. A session from another pane swaps places; any other takes the pane, and the session it showed stays open in the list. An empty pane is filled wherever you drop. With four panes, a row from the list always takes the pane it is dropped on, while a pane can still be moved to either side. An editor with unsaved edits is never replaced: the session opens beside it. The layout is kept on relaunch.

### Templates

A template names an agent and a first prompt. The prompt is filled in but **not sent**.

`~/.config/wai/templates.toml` (`%APPDATA%\wai\templates.toml` on Windows):

```toml
[[template]]
name = "Fix a failing test"
prompt = "The test below fails. Find the cause and fix it without changing the test:\n"

[[template]]
name = "Review with my-agent"
agent = "my-agent"   # optional; the default agent if left out
prompt = "Review the uncommitted changes in this repository."
```

- **Where templates come from:**
  - A project can add its own in `<project>/.wai/templates.toml`. One with the same name replaces yours.
  - Enabled extensions add theirs after these.
- **Reloading:** templates are read again when you save the file in wai and when another project shows.
- **Unknown agent:** a template naming an agent wai does not know shows `Template "<name>" uses unknown agent "<agent>"`.

## Files and the editor

### Files

- **Files**, in the right bar (**⌘⇧E**), shows the project tree, listed folder by folder, under a header with the project folder's name that folds it. Each file has an icon for its type, from the icon theme you use (see [Appearance](#appearance)), and the file open in the editor's active tab is highlighted. In a git repository a changed file has its git letter at the right (`M` changed, `A` or `U` new). **Collapse all** in the title row folds every folder, and **Search** beside **Files** searches in them.
- Inside a git repository it hides what `.gitignore` (and your global git ignores) exclude.
- It updates when files change on disk.
- A click opens the file in the editor pane, which has tabs.

### Editing

- **⌘S** saves.
- **Highlighting:** syntax is highlighted by file extension.
- **Line endings:** CRLF files keep their line endings.
- **Size limits:**
  - files over 20 MB open read-only, with a banner;
  - files over 200 MB are refused (`Too large to open in wai`);
  - binary files are refused (`Binary file`);
  - text that is not UTF-8 is refused (`Not a UTF-8 text file`).

### Save safety

wai writes a file only when you ask it to: through **Save**, **Revert**, or a permission you give an agent.

- **Changes on disk.** wai never saves over a change on disk that you have not seen.
  - When a file changes on disk and its tab has no edits, the tab reloads.
  - When the tab has edits, it shows **Changed on disk** with **Reload** and **Keep mine**, or **Deleted on disk** with **Close file** and **Keep mine**. Save is refused until you pick one.
- **Atomic saves.** A save writes a new temporary file and renames it over the original. The file's permissions are kept, and a symlinked file is saved through the link.
- **Unsaved edits.** A tab with edits has a dot before its name. Closing it asks **Save**, **Don't save** or **Cancel**. Quitting or closing the window asks **Save all**, **Discard** or **Cancel** about the files of every open project; closing a project tab, about its own. Showing another project asks nothing: each keeps its files.

### Unsaved edits after a quit

wai keeps a backup of every tab with unsaved edits:
- about a second after you stop typing;
- again on every quit macOS reports, including Quit from the Dock, logout and shutdown.

**Where backups go:** each one is `<config>/recovery/<n>.json`. On macOS and Linux its file is private to you (mode 0600), in a private folder (0700); on Windows the folder inherits the permissions of `%APPDATA%`. The original file is never touched.

**On the next launch** each backup reopens as an unsaved tab with the banner **Recovered unsaved changes**.
- **When the file changed on disk meanwhile:** the tab also shows **Changed on disk**, and Save waits for **Reload** or **Keep mine**.
- **When the file is gone:** the tab reopens under its old path.

**When a backup is deleted:** when you save or discard the tab, or reload it.

**Not covered:**
- A force-quit or crash loses at most the last second of typing.
- A buffer over 50 MB is not backed up, and wai says so once (`Too large to back up: <name>`).
- A failed backup also shows a notice once (`Could not back up unsaved changes: <error>`).

## Search

**Search**, beside **Files** in the same tool (**⌘⇧F**), searches file contents across the project:
- **Options:** the two buttons in the field are **Match case** and **Regular expression**. **Files to include**, under it, limits the search to the files you name, as patterns separated by commas.
- **When it runs:** typing pauses briefly before it searches, and a new query cancels the old one.
- **Results:** they arrive in batches, grouped by file, under a summary such as `9 results in 3 files`. Each file's header (chevron, icon, name, its folder, a count) folds its matches; **Collapse all** in the title row folds every file. Matches show their line number, with the matched text highlighted; the last clicked one stays marked. A click opens the file at the line.
- **What it skips:** it skips what `.gitignore` excludes inside a git repository.
- **Limit:** it stops at 10,000 matches (`Showing first 10,000`).

## Summary

**Summary** (**⌘⌥B**, or its icon in the right bar) says how the session in focus is going. It has these sections, each only when it has something to say:
- **Why it needs you:** the approval or the question the session waits on, or the error that stopped it;
- **Plan:** the agent's steps and how many are done;
- **Agents:** its live subagents, with what each is doing, for how long, and **Stop subagent**;
- **Changes:** the first files it changed; a click opens Review at that file;
- **Context:** how much of the agent's context is used, and the cost so far when it is reported;
- **Worktree:** its branch, where it started from, its folder, and what was copied and run when it was created;
- **Watching:** what wai looks at in its pull request (see [Reviewing edits](#reviewing-edits)).

A snoozed session shows only **Snoozed**: since when, and what wakes it early. The tooltip of the icon says how many sessions need you. To see every session at once, use [Room](#home-room-and-history).

## The terminal

**ctrl-`**, or **Terminal** in the right bar, shows or hides the terminal in the project folder.

- **Tabs:** a strip on top of the terminal has one tab per shell, a **+** to add one and a **×** on each tab to close it. Tabs are labelled by the title the shell or program sets, else "Terminal N", and there are at most 8 (with more than one, the strip says how many). Tabs that do not fit scroll. Beside the chat, the arrow at the strip's right end hides the terminal; closing the last tab does too. Closing a tab with a program still running asks first.
- **Keys:** new tab **⌘T** (**ctrl-t**; **ctrl-shift-t** while the terminal has focus on Windows and Linux), close the tab **⌘W** (**ctrl-shift-w**), next and previous tab **⌘⇧]** and **⌘⇧[** (**ctrl-shift-]** and **ctrl-shift-[**).
- **Install in terminal** (an extension's Claude Code plugins) opens a new tab. **Continue in terminal** shows Claude Code in the chat's place instead, and **Continue in chat**, at the top right of the pane, brings the chat back.
- **Mouse wheel:** scrolls inside `less` and `vim`.
- **When a shell ends,** its tab says `[process exited] Click to restart.`
- **Colours** come from the theme. One that would be hard to read on the terminal's background is moved until it reads; a program that asks for an exact RGB colour gets it as asked.
- **Shell:** `terminal.shell` from your settings, else `$SHELL`, else `/bin/sh`. On Windows the fallbacks are `%COMSPEC%`, then `powershell.exe`.
- **Scrollback:** 10,000 lines.
- **Copy and paste:** select with the mouse, then copy with **⌘C** and paste with **⌘V**. On Windows and Linux use **ctrl-shift-c** and **ctrl-shift-v**.
- **Keys on Windows and Linux:** while the terminal has focus, **ctrl-c/v/n/t/w/o/q/k** go to the shell. wai's own actions move to **ctrl-shift-n/t/w/o/q/k**.

## The command palette

**⌘K** or **⌘⇧P** opens the palette, which also finds sessions, projects and files. Type to filter (the best match comes first), **Enter** runs a row, **Esc** closes. Its groups are:

| Group | Rows |
|---|---|
| wai | New session, Toggle terminal, Toggle sidebar, Open folder…, Search (in the project's files), Home, Room, History, Files, Summary, Review, Extensions, Settings, Copy diagnostics |
| Templates | Every template |
| Commands | The enabled extensions' commands |
| New session | `New session with <agent>`, one per agent |
| Sessions | The sessions of every project, with their state |
| Projects | The folders wai knows |
| Files | The project's files that match what you typed |

## Keyboard shortcuts

| Action | macOS | Windows and Linux | Where |
|---|---|---|---|
| Quit | ⌘Q | ctrl-q (ctrl-shift-q in the terminal) | anywhere |
| New session | ⌘N | ctrl-n (ctrl-shift-n in the terminal) | window |
| Close the pane (the session stays open) or the editor's active tab | ⌘W | ctrl-w (ctrl-shift-w in the terminal) | window; in the terminal it closes the active tab |
| Close Settings or Extensions | ⌘W | ctrl-w | Settings, Extensions |
| Mark the focused session as done, or active again | ⌘E | ctrl-e | window, not in Settings |
| Save | ⌘S | ctrl-s | window |
| Open folder | ⌘O | ctrl-o (ctrl-shift-o in the terminal) | window |
| Search and command palette | ⌘K or ⌘⇧P | ctrl-k or ctrl-shift-p | window |
| Settings | ⌘, | ctrl-, | window |
| Close Settings | Esc | Esc | Settings |
| Fold or unfold the list at the left | ⌘B | ctrl-b | window |
| Focus next / previous pane | ⌘⌥→ / ⌘⌥← | ctrl-alt-→ / ctrl-alt-← | window |
| Focus a pane by its place | ⌘⌥1 to ⌘⌥4 | ctrl-alt-1 to ctrl-alt-4 | window |
| Switch to a project tab by its place | ⌘1 to ⌘9 | ctrl-1 to ctrl-9 | window |
| Next / previous project tab | ctrl-tab / ctrl-shift-tab | ctrl-tab / ctrl-shift-tab | window |
| Close the project tab (its sessions keep running) | ⌘⇧W | ctrl-shift-w (closes the terminal tab in the terminal) | window |
| Reopen the last closed project tab | ⌘⇧T | ctrl-shift-t (new terminal tab in the terminal) | window |
| Show or hide Review | ⌘⌥R | ctrl-alt-r | window |
| Show or hide the session's browser page | ⌘⇧B | ctrl-shift-b | window |
| Show or hide the page's DevTools | ⌥⌘I | ctrl-alt-i | window |
| Show or hide the terminal | ctrl-` | ctrl-` | window |
| New terminal tab | ⌘T | ctrl-t (ctrl-shift-t in the terminal) | window |
| Next / previous terminal tab | ⌘⇧] / ⌘⇧[ | ctrl-shift-] / ctrl-shift-[ | terminal |
| Show or hide Summary | ⌘⌥B | ctrl-alt-b | window |
| Show or hide Files | ⌘⇧E | ctrl-shift-e | window |
| Search in the project's files | ⌘⇧F | ctrl-shift-f | window |
| Search the sessions, or History while it shows | ⌘⇧K | ctrl-shift-k | window |
| Open the menu of the row in focus | Shift+F10 | Shift+F10 | list, History, top bar, project tabs, footer |
| In Room: move / open / let go of the card | ← ↑ ↓ → / Return / Esc | ← ↑ ↓ → / Enter / Esc | Room |
| Move from an empty prompt into the agent list | ↓ | ↓ | prompt box |
| In the agent list: move / open / back to the prompt | ↑ ↓ / Return / Esc | ↑ ↓ / Enter / Esc | agent list |
| Close the subagent drawer | Esc | Esc | chat session, drawer open |
| Reject the top permission card, or cancel the top question | Esc | Esc | chat session, no drawer or agent list |
| Stop the turn | Esc | Esc | chat session, no card, drawer or agent list |
| Send the prompt / new line | Enter / Shift+Enter | Enter / Shift+Enter | prompt box |
| Bring back the last sent messages | ↑ | ↑ | prompt box, while empty |
| Allow the top permission card once | Enter | Enter | prompt box, while empty |
| Answer the top permission card | 1–9 | 1–9 | prompt box, while empty |
| In the `/` or `@` menu: move / complete / close | ↑ ↓ / Enter or Tab / Esc | ↑ ↓ / Enter or Tab / Esc | prompt box |
| Commit, in Source control's message, or add a comment, in Review | ⌘↩ | ctrl-enter | text field |
| Copy the selection | ⌘C | ctrl-shift-c | terminal |
| Paste | ⌘V | ctrl-shift-v | terminal |

**In Settings,** a shortcut for something behind it (the terminal, the list, Summary, Files, the browser, Review, a pane, a new terminal) goes back to the panes and shows it. **⌘E** does nothing there.

## Notifications

**System notifications.** wai sends one only while its window is in the background:
- when a session needs you (`<title> needs you`);
- when a turn finishes normally (`<title> finished`).

Extensions with the `notify` permission can send their own, at most one every two seconds each.

**In-app notices** appear at the bottom right of the window, or at the top right while they would cover a prompt box. The newest shows alone with a count of the others (`+2`); move the pointer over it to see them all. Most close by themselves after 5 seconds; failures, and notices that ask you for something, stay until you close them. They carry:
- settings that were ignored;
- a project's extension suggestion;
- a session marked as done, with **Undo**;
- install errors;
- the update notice.

## Updates

Every push to the `main` branch of `Guilbritto/wai` publishes a release on GitHub, and an installed wai updates itself from it.

- **Automatic updates** is on by default. On each launch wai asks GitHub for the latest release, downloads it in the background, checks its SHA-256 against the release's `SHA256SUMS.txt`, and shows `wai <version> is ready` with **Restart now**. If you have unsaved edits, wai asks before restarting.
- On macOS the new `wai.app` replaces the old one in place and the previous version stays next to it as `wai.app.old`. On Windows the installer runs for your user only, with no administrator rights, into `%LOCALAPPDATA%\wai`.
- Downloads are kept in `~/Library/Caches/wai-updates` (macOS) or `%LOCALAPPDATA%\wai-updates` (Windows).
- Only releases of `Guilbritto/wai` are installed. Pointing **Repository** at another repository only notifies you of its newer release, with **Open release page**; nothing is downloaded.
- When wai cannot update itself where it is installed (a folder your account cannot write to, such as `/Applications` for a standard user), it notifies you instead, and Settings → Updates says why and shows **Open release page**. On macOS install wai into `~/Applications`.
- **Copy diagnostics** (the palette, or Settings → Updates) copies a report for an issue: wai and OS versions, agents and their status, settings, extensions and the last 200 log lines. It leaves out environment variables, extension settings and values, custom command arguments, and masks tokens and your home folder.
- Settings → AI shows the version of each agent's adapter and, when `updates.check` is on, says if a newer `claude-agent-acp` exists on npm.
- Failures (offline, rate-limited, a bad answer) go to wai's log and show nothing.

The releases are unsigned. On the first launch macOS refuses to open the app: open it once, then use System Settings → Privacy & Security → **Open anyway** (or run `xattr -dr com.apple.quarantine ~/Applications/wai.app`), and Windows SmartScreen needs **More info** then **Run anyway**. Without a Developer ID, macOS may also ask again for access to folders such as Documents after each update.

```toml
[updates]
check = true
repo = "Guilbritto/wai"
```

Only your own settings file can change these; a project's `.wai/settings.toml` cannot.

## Account and sync

Sign in to wai with your GitHub account to keep your settings, your installed extensions and the data your extensions choose to share the same on every computer. Nothing needs an account: signed out, wai sends nothing to the account server or to GitHub's gists.

**Signing in.** Settings → **Account** → **Sign in with GitHub**.
- wai opens `https://github.com/login/device` in your browser and copies the code GitHub asks for. The page shows `Waiting for GitHub…`, the code and **Cancel**.
- wai asks GitHub only for the `gist` scope. Once you authorize it, the page shows your avatar and login.
- A sign-in not finished within 10 minutes ends with `Sign-in expired. Try again.`; denying it on GitHub shows `GitHub sign-in was cancelled.`
- **Privacy** opens the account server's privacy page (Portuguese and English).
- The session and the GitHub token live in your system's credential store, never in a file under `<config>`. wai stays signed in across restarts.
- **Sign out** ends the session on the server and removes both tokens from the credential store. Your files stay as they are.
- When the server says the session ended (90 days without use), the page shows `Your session ended. Sign in again.`

**What syncs.** One secret gist named `wai-sync` in your GitHub account holds:
- your `settings.toml`, except `terminal.shell`, which stays per computer;
- the list of installed extensions (id, version, where it came from);
- for each extension that declares files to sync (`[sync] files` in its manifest, see [extensions.md](extensions.md)), those files from its data folder, encrypted with your account's key (AES-256-GCM). Nothing else in the data folder leaves the computer, and a file over 512 KB is skipped and named on the Account page.

**When.**
- When wai opens, it downloads the gist and applies each item that is newer there, then shows `Synced` with the time. Extensions with synced files start after their files are written.
- A change here (settings, an install or uninstall, an extension's synced file) goes up within 10 seconds of the last change.
- When the same item changed on two computers, the later change wins.
- Only the first wai window of an install syncs; other windows read what it writes.

**Extensions from your other computers.** The sync never installs or uninstalls an extension. In **Extensions**, **Installed** shows **From your other computers** with each extension you have elsewhere but not here:
- **Install** runs the normal install with its consent dialog, from the index that lists it or the git URL it came from;
- `Loading…` shows until your indexes are read. `Not in your extension indexes` means there is nowhere to install it from here (it came from a folder, or from an index you have not added).
- An extension's synced data waits in the gist until you install it here.

**When something goes wrong.** The Account page says what happened under your login:
- `Can't reach the wai server`: wai keeps your session and keeps syncing with GitHub.
- `Sync pending`: GitHub failed or rate-limited an upload. wai retries, waiting longer each time up to every 5 minutes, and shows `Synced` when it gets through.
- `GitHub access was revoked. Sign in again.`: wai stops syncing until you sign in again.
- `The synced settings could not be read.`: the gist's `settings.toml` does not parse; your file stays as it was.
- `Could not read <extension> data from the sync.`: that extension's files stay as they were.
- A `wai-sync` gist you delete on GitHub is created again on the next upload.

**Deleting your account.** **Delete account** asks `Delete your wai account?` and says `This removes it from the wai server and deletes your synced settings from GitHub. Files on this computer stay.`
- **Delete** removes your account, its key and its sessions from the server, then the `wai-sync` gist, and signs you out.
- If the gist cannot be removed, wai says `Your account was deleted, but the synced copy on GitHub could not be removed. Delete the gist named wai-sync on GitHub.` with **Open your gists**.
- An account unused for 24 months is deleted by the server.

## Settings

| | macOS and Linux | Windows |
|---|---|---|
| Config folder (`<config>`) | `~/.config/wai` | `%APPDATA%\wai` |
| Settings | `<config>/settings.toml` | `<config>\settings.toml` |
| Templates | `<config>/templates.toml` | `<config>\templates.toml` |

- **When they apply:** at once, with no restart. wai watches your `settings.toml` and the project's `.wai/settings.toml`, and changes made in the [Settings screen](#the-settings-screen) are written to your file.
- **A broken settings file:** wai does not stop. It keeps the last good settings (the defaults at launch, so no agent), and the Settings screen turns read-only with `settings.toml has an error: …` and **Open**. An edit that breaks the file while wai runs also shows a notice with the error. Fix the file and it applies again. The screen never writes over a broken file.
- **Unknown keys** are ignored.

### The Settings screen

Settings is a full view of the window: its pages on the left, the chosen page on the right. Your sessions keep running behind it, and the top bar and the footer stay. A session that needs you meanwhile says so in a notice.

- **Opening:** **⌘,** (ctrl-, on Windows and Linux), **Settings** at the right of the footer, or **Settings** in the command palette. It opens on **AI**, or on the page of what you clicked. Opening it while it is open shows that page and refreshes its data.
- **Closing:** **Esc**, **⌘W**, or a click on a place or a project in the top bar. A shortcut for something behind Settings, such as the terminal's, closes it too and shows that. Settings is not restored on relaunch.
- **Pages** (left, scrolls; the button beside the search hides and shows them), in four groups:
  - **wai**: Account, AI, Appearance, Conversation, Terminal, Browser, Updates, Extensions (which opens [Extensions](#extensions), a view of its own), then one page per enabled extension that has settings, with its icon and name;
  - **This project**: Worktrees;
  - **Claude**: Plugins, MCP servers, Skills, Instructions, Subagents, Hooks;
  - **Other agents' settings**: Codex, Copilot, Antigravity, each marked **Soon**.
- **Search:** **Search settings**, above the pages, looks through all of them at once: the name of each setting and what it says it does, the agents, and what the Claude pages list. The results are grouped by page, and only pages with a match stay on the left, with their count. Account, Worktrees, Extensions and the extensions' pages are not searched. Picking a page clears the search.
- **Dialogs** (such as the command approval) open above Settings and close back to it.
- **Open** and **Open settings.toml** show the file in the editor, so they close Settings first.
- **No Save button.** Each change is written at once to your `settings.toml`, keeping its comments and formatting, and applies as the table below says.

**wai pages**

- **AI** (the first run opens it): a list with one row per agent: the four built-ins, those you added and those from extensions. The marked one is the default. Each row has:
  - its status: `CLI not found`, `Not checked`, `Starting…`, `Ready`, `Not signed in. Run <login>` or `Failed: <last error line>`;
  - **Test**, which starts the agent to learn its status and models. The agent keeps running afterwards;
  - the model new sessions start with, a picker once wai has seen the agent's models (`Agent's choice` leaves it to the agent); before that it says `Press Test to list models`;
  - a chevron at the end of the row (**Advanced for &lt;agent&gt;**), which unfolds the **Command**; an extension's agent has none. Changing it asks `Run a new command?` (see [Agent commands](#agent-commands)).
  - Below them, **Tools for agents** has **Let sessions manage other sessions**, off at first. With it on, each new session's agent can list, read, open and prompt your other sessions, start one in a new worktree, link a pull request and mark a session done.
  - An **Advanced** group has `settings.toml` with **Open**, which opens your file in the editor.
- **Appearance:** **Mode** (System, Light or Dark), **Light theme** and **Dark theme** (the themes available for that mode), **Icon theme** (the icons in Files and Search), **Themes folder** (**Open themes folder** creates `~/.config/wai/themes` and shows it), **Colors** (**Open settings.toml**, where `[theme.overrides]` lives) and a **Fonts** group with a family and a size field for Interface, Editor, Terminal, Chat and Code in chat, and the **Ligatures** switch. A family field empty means unset, and its placeholder shows the family in effect; a size field's placeholder shows the size in effect. Enter or leaving a field writes it; emptying it removes the key. Everything applies at once (see [Appearance](#appearance)).
- **Conversation:** **Processing**, how a chat shows the agent's steps: Step by step, Grouped or Hidden (see [Chatting](#chatting)). It applies at once to every open session. Permission cards, questions and file edits always show. **New sessions**, where **New session** opens Claude Code: **Chat** (a draft) or **Terminal** (`claude` itself in the chat's place, in the project folder, with wai's MCP servers). Other agents, templates and commands with a prompt always open a draft.
- **Terminal:** **Shell**, a path; empty is the system default. It applies to terminals opened afterwards, and changing it asks `Run a new command?`.
- **Browser:** **Open agent links in wai**, on at first: links that agents and terminals open show in wai's browser, beside the session. Links you click still open in your own browser.
- **Updates:** **Automatic updates** (switch), **Version** (the installed version, its status and **Check now**, **Restart now** or **Open release page**), then **Copy diagnostics** and **Repository** (see [Updates](#updates)).
- **Worktrees:** the project's git worktrees, each with its branch and where it stands. A worktree's **…** menu has **Show in Finder**, **Open in terminal**, **Go to its session** and **Delete worktree…**, which waits until its files are committed or discarded and its session is archived. Below the list you set what happens for everyone on the project, saved in its `.wai/settings.toml`:
  - when a worktree is created, **Copy files** (such as `.env`, which git leaves out) and a **Setup script**;
  - when its session is archived, an **Archive script**, and **Remove the worktree** when nothing in it is uncommitted;
  - when to **Remove worktrees whose pull request merged**.
  - A script runs only after you approve its exact command.
- **An extension's page** (one per enabled extension that declares settings, such as **1Password**): "What this extension lets you set. Secrets go to the system's credential store, never to settings.toml." One row per setting, with its label and description. Every change reaches the extension at once.
  - **Text:** saved on Enter or when you leave the field; emptying it removes the value.
  - **Choice:** a dropdown. Its list may come from the extension (the vaults a token can see, say), with a note under it such as `Connected`; before the extension sends one, it lists only the saved value and reads `Not available`. A saved value the list no longer has stays listed.
  - **Secret:** never typed or shown on screen. **Paste from clipboard** saves what the clipboard holds, trimmed (an empty clipboard does nothing). Once saved, the row shows `••••••••` with **Replace** (paste again) and **Clear**. Secrets go to the macOS Keychain or the Windows Credential Manager, never to `settings.toml`; on Linux the buttons are disabled and the row says `No credential store on this system`. Uninstalling the extension deletes them.

A broken `settings.toml` shows its error banner on every page and makes the settings read-only.

**Claude pages** show what Claude Code loads from `~/.claude` and the project. They read it in the background: while they load, each says `Reading ~/.claude…`. A file that does not parse is named in a banner on the pages it feeds (`~/.claude/settings.json does not parse: <error>`), and the toggles that would write it are locked. Groups start open; on a page with more than 20 rows only the first group does. A search shows the rows that match, and all of a group whose name matches. A page with nothing to list says how to add the first one.

- **Plugins.** "What Claude loads from `~/.claude/plugins`: commands, skills, agents, hooks and MCP servers. A change applies to new Claude sessions." The **Learn more about Claude Code plugins** link opens the docs in your browser. There is one group per marketplace. A plugin is listed when it is installed for you or for this project. Each row has its name, a `v<version>` badge, its path, a summary (component counts such as `15 skills, 1 hook`, else its description, else `No components`) and a toggle. The toggle writes `enabledPlugins` in `~/.claude/settings.json` and says `Applies to new Claude sessions`. It is locked, with the reason shown, when a project or local settings file sets that plugin, for a managed install (`Managed by your organization`), or while your settings file is broken. Disabled plugins contribute nothing to the MCP, Skills, Subagents and Hooks pages.
- **MCP servers.** "Servers that give Claude more tools. Turning one off applies to this project, in new Claude sessions, and keeps its configuration. Servers from a .mcp.json file and your claude.ai connectors cannot be turned off here yet." With no servers the page says `No MCP servers found`. Groups: **From plugins** (enabled plugins only), **User**, **This project** (local scope and `.mcp.json`), and **claude.ai connectors** (one Coming soon row). Each row has its name, a badge (`plugin: <name>`, `local` or `.mcp.json`; your own servers have none), its transport (`stdio`, `HTTP`, `SSE` or `WebSocket`), its status and a toggle. Plugin, user and local rows have a working toggle. It adds or removes the server in `disabledMcpServers` for this project in `~/.claude.json`, Claude's own state file, and says `Applies to new Claude sessions`. It writes only that list, atomically, and keeps every other key, the file's mode and its formatting; if the file is missing or does not parse, nothing is written. The server's own configuration is untouched. The toggle of `.mcp.json` rows and of the claude.ai connectors row stays Coming soon and disabled: turn those on or off with `/mcp` in Claude.
  - **Check status** runs `claude mcp list` in the project folder, which starts these servers for a moment. wai also runs it at launch and once you stay 2 seconds in another project, for the footer's **MCP**. The button reads `Checking…` meanwhile and the check stops after 60 s. Until then a server's status is `Not checked`. Afterwards it is `Connected`, `Needs sign-in. Run /mcp in Claude`, `Failed to connect: <reason>`, `Pending approval. Start Claude in this project to approve` or `Off for this project`. Without a `claude` command on your PATH it says `Needs the claude CLI`.
- **Skills.** "Instructions Claude loads on its own when a task fits: yours, this project's and those of your plugins. Turn a plugin off to drop its skills." Groups **User**, **Project**, then one per enabled plugin. Each row has its name, its description in one line and **Open** (`SKILL.md`).
- **Instructions.** "Files Claude reads at the start of every session (CLAUDE.md and what it includes)." Groups **User** (`~/.claude/CLAUDE.md` and its imports) and **Project** (each `CLAUDE.md`, `.claude/CLAUDE.md` and `CLAUDE.local.md` from the project folder up, and their imports). Each row has its file name, its path, a summary (its first heading, `Included by <file>`, `This project`, `Parent folder` or `Yours, not shared`) and **Open**.
- **Subagents.** "Subagents Claude can hand work to." Groups **User**, **Project**, then one per enabled plugin. Each row has its name, its path (none for a plugin's: its group names the plugin), a summary and **Open**.
- **Hooks.** "Commands Claude Code runs on its own at set moments. They run with your permissions." Groups **User** (one row per event in `~/.claude/settings.json`), **Project** (the same, from the project's settings files) and **From plugins** (one row per enabled plugin with hooks, listing its events). A row's summary is `1 hook` or `N hooks`. **Open** opens the file that declares them.
- Files under a plugin's install folder open read-only. Your user and project files open in the editor, and can be edited there.

**Other agents' settings.** Codex, Copilot and Antigravity each have a page titled `<X> settings are not in wai yet`, with the text `<X> already runs in wai: pick it in AI. Its plugins, MCP servers and skills stay in its own CLI for now.` Each page says what it will show: the plugins, MCP servers, skills, instructions, subagents and hooks of that agent, like the Claude ones.

**First run.** With no `default_agent`, no agent starts and wai opens Settings on **AI**, saying `Choose an agent to start a session.` Choosing a row writes `default_agent` and starts that agent. wai never picks one for you, even when only one is ready. **⌘N**, **New session**, a template without an agent and an empty pane lead to the same place; the palette's **New session with <agent>** still starts a specific agent. A broken `settings.toml` or a missing default agent opens Settings on **AI** the same way; an approval dialog for an unapproved command opens over it.

| Change | Takes effect |
|---|---|
| Theme, colors, fonts | at once |
| Processing | at once, in every open session |
| New sessions | for the next new session |
| Default agent | for the next sessions; open sessions keep their agent |
| An agent's model | for the next sessions of that agent, until you pick another in a draft |
| An agent's command | for the next start of that agent; running sessions are not killed |
| Shell | for terminals opened afterwards |
| Open agent links in wai | for agents and terminals started afterwards |
| Let sessions manage other sessions | for the next sessions |
| Updates | at the next check |

Every setting and its default:

| Key | Default | Meaning |
|---|---|---|
| `default_agent` | unset | The agent ⌘N starts, whose history wai lists, and that templates without `agent` use. Unset, wai starts no agent and opens Settings |
| `theme.mode` | `"dark"` | `"dark"`, `"light"` or `"system"` (follows the OS live). The old `theme = "light"` still works and means the same |
| `theme.light`, `theme.dark` | unset | The theme name used in that mode; unset means the bundled `wai Titanium Light` / `wai Titanium`; `wai Aurora Light` / `wai Aurora`, the former look, are bundled too |
| `theme.icons` | unset | The id of the extension whose icon theme Files and Search use; unset means the first enabled one that has icons, `"none"` means wai's own |
| `theme.overrides` | unset | Color overrides, see [Appearance](#appearance) |
| `interface.font_family`, `interface.font_size` | unset | The interface font, see [Appearance](#appearance) |
| `editor.*`, `terminal.*`, `conversation.*` font keys | unset | See [Appearance](#appearance) |
| `editor.ligatures` | `true` | Ligatures in the Editor, Terminal and Code in chat fonts |
| `agents.<name>.command` | the built-in's command (see below) | How to start the ACP agent `<name>` (see below) |
| `models.<name>` | unset | The id of the model a new session of agent `<name>` starts with |
| `terminal.shell` | unset | The terminal's program (no arguments); unset means `$SHELL`, then `/bin/sh` |
| `conversation.processing` | `"steps"` | How a chat shows the agent's steps: `"steps"` (one folded line each), `"grouped"` (one folded block per run) or `"hidden"` |
| `conversation.new_sessions` | `"chat"` | Where a new Claude Code session opens: `"chat"` or `"terminal"` |
| `browser.open_links` | `true` | Links agents and terminals open go to the session's page in wai |
| `agent_tools` | `false` | Gives each new session's agent the tools to manage your other sessions |
| `updates.check` | `true` | Looks for a new release at each launch |
| `updates.repo` | `"Guilbritto/wai"` | The `owner/repo` on GitHub that releases come from |

An example:

```toml
default_agent = "claude"
[theme]
mode = "dark"

[agents.claude]
command = "npx -y @agentclientprotocol/claude-agent-acp@0.118.1"

[agents.my-agent]
command = "MY_AGENT_LOG=debug /opt/my-agent/bin/my-agent --acp"

[terminal]
shell = "/bin/zsh"

[conversation]
processing = "grouped"
```

### Agent commands

The `command` is one of two forms:
- **A command line.** It is split like a POSIX shell line on every platform, so quote arguments with spaces. Backslashes are escapes there, so for Windows paths prefer the JSON form. Leading `NAME=value` words set environment variables for the agent.
- **A JSON object, written as a string:** `command = '{"command": "/path/to/agent", "args": ["--acp"], "env": {"NAME": "value"}}'`.

**The built-in agents.** There are four, and none is the default until you choose it. An entry `[agents.<id>]` with a built-in's id replaces its command; any other id adds an agent, shown with its id as its name.

| Id | Name | Command | If the CLI is missing | If signed out |
|---|---|---|---|---|
| `claude` | Claude | `npx -y @agentclientprotocol/claude-agent-acp@0.118.1` | Install Node.js (it provides npx) | `claude /login` |
| `codex` | Codex | `npx -y @agentclientprotocol/codex-acp@2.6.0` | Install Node.js (it provides npx) | `npx @openai/codex login` |
| `antigravity` | Antigravity | `agy acp` | https://antigravity.google/docs/cli | `agy login` |
| `copilot` | Copilot | `copilot --acp --stdio` | `npm install -g @github/copilot` | `copilot`, then `/login` |

Only Claude's command was checked end to end. Codex's command downloads and starts, but was not signed in when tried; Antigravity and Copilot were not tried, and no install or login hint was checked.

**Copilot's ACP mode is a public preview.** Its row carries the warning `Copilot may edit files and run commands without asking.`

**Approving a command.** wai runs an agent command or a terminal shell only after you approve that exact value. The built-in commands are approved from the start. When a value is new or changed (by editing `settings.toml`, by a reload, or in Settings), wai asks `Run a new command?` with the old and new value and **Allow** or **Don't allow**.
- **Allow** adds it to the approved list in wai's own `state.json` and uses it.
- **Don't allow** keeps the last approved value for this run (an agent never approved stays unavailable) and writes nothing to `settings.toml`: a value edited in Settings is asked about before it is written, so the file stays as it was. wai asks again when you pick that agent as the default, when the value changes, and at the next launch; other reloads leave it alone.

Enabled extensions can add agents. They appear as `<extension-id>/<name>`.

Agents start from the config folder, never from inside a project, so a repository's `.npmrc` or similar files cannot change what runs.

### Agents and PATH

wai looks up a bare program name such as `npx` itself.
- It searches only the absolute folders on its own `PATH`: never the current or project folder, and never an empty or relative `PATH` entry.
- The same rule applies to MCP servers and extension programs.
- A command that is not found fails with `<command> is not on PATH`.

**The app launched from Finder, the Dock or Launchpad** gets macOS's default `PATH`, `/usr/bin:/bin:/usr/sbin:/sbin`, which has neither `npx` nor `node`, and none of the variables your shell exports, such as the `JIRA_API_TOKEN` the `jira` CLI needs. So on macOS, when wai was not started from a terminal (no `TERM`), it uses your login shell's environment instead, as VS Code and Zed do:
- It asks `$SHELL -i -l`, or zsh if `SHELL` is not an absolute program. The shell runs from the config folder and starts from macOS's `PATH`. Your `.zprofile` and `.zshrc` apply as in a terminal.
- It imports every variable the shell has, except the shell's own `PWD`, `OLDPWD`, `SHLVL`, `_` and `TERM`. Agents, MCP servers, extensions and terminals inherit them.
- The new `PATH` is the shell's absolute folders, then those of macOS's it lacks. Relative entries are dropped. A shell with no absolute `PATH` folder gives nothing.
- It caches the answer in `~/.config/wai/shell-path`, mode 0600, since it holds the tokens your shell exports. A launch that finds the cache uses it at once, then asks the shell again in the background for the next launch. **So wai sees a change, such as a new Node version or token, one launch late:** the first launch after the change still uses the cache. To pick a change up at once, delete that file or start wai from a terminal.
- wai uses the cache only if it is a regular file of yours, not a symlink, not writable by group or others and at most 64 KB. Otherwise it asks the shell as on a first launch.
- It logs `wai: environment from cache (<n> variables)`, or `wai: environment from login shell (<n> variables, <ms> ms)` on a launch that waited for the shell. Only a launch without a usable cache waits, as long as your `.zshrc` takes. A Finder launch sends these lines nowhere; to see them, run `env -u TERM /Applications/wai.app/Contents/MacOS/wai` in a terminal.
- With no usable cache, if the shell gives no environment within 3 seconds, wai stops it, keeps macOS's and logs `wai: kept the launch environment, none from <shell>: <reason>`.

Started from a terminal (`open /Applications/wai.app`, or `wai` on your `PATH`), wai skips this and uses the terminal's environment.

If an agent is still not found, for example because your shell gave no `PATH` in time:
- start wai from a terminal;
- or give the agent an absolute program and a `PATH` that contains `node`. For Node installed in `/usr/local/bin`:

  ```toml
  [agents.claude]
  command = "PATH=/usr/local/bin:/usr/bin:/bin /usr/local/bin/npx -y @agentclientprotocol/claude-agent-acp@0.118.1"
  ```

  With Homebrew on Apple silicon, use `/opt/homebrew/bin` in both places.
- MCP servers that extensions contribute with a bare `npx` (such as wai-navegador's) have no per-server override, so for those, start wai from a terminal.

### Appearance

```toml
[theme]
mode = "system"          # "dark" (default), "light" or "system"
light = "My Light"       # theme used when the mode is light; unset = wai Titanium Light
dark = "My Dark"         # theme used when the mode is dark; unset = wai Titanium
```

`system` follows the OS appearance live. A bare `theme = "light"` (or `"dark"`, `"system"`) from older versions still sets the mode. A theme name that is not installed falls back to the bundled one with a notice.

**Themes folder.** Every `*.json` file in `~/.config/wai/themes/` (files over 1 MB are skipped) adds the themes it holds; wai reloads the folder as you save. A file is a gpui-kit theme set (a [Zed](https://zed.dev/docs/extensions/themes) theme file works too, such as Dracula's: wai maps its `appearance` and `style` to colors: the content takes the editor's background, the frame around it the panels', and text that would be hard to read is moved towards the theme's own text color; a color it cannot read is left out): `{"name": "...", "themes": [{"name": "...", "mode": "dark" or "light", "colors": {...}, "highlight": {...}, "wai": {...}}]}`. Copy `crates/wai/assets/theme/aurora.json` to start. Its `"wai"` object holds wai's own palette: `noite`, `noite_2`, `boreal`, `ceu`, `brasa`, `ambar`, `ambar_text`, `ambar_fill`, `erro`, `tinta`, `tinta_2`, `nevoa`, `nevoa_2`, `ok`, `vidro`, `vidro_forte`, `borda`, `borda_forte`, `glass`, `shadow`, `control.recessed`, `control.glass`, `control.glass_hover`, `control.chosen`, `control.dim`, `on_boreal`, `brasa_text`, `tile.grey`, `tile.purple`, `tile.teal`, `tile.pink`, `tile.indigo`, `plate.1` to `plate.6` and `plate.ink`; a key you leave out is derived from `colors`, and so is a chip, line or hover color that would not show on the content, a card or the frame because it is the same color. `lilas`, `magenta`, `mark.orange`, `card_fill`, `rim` and `backdrop.*`, from older files, do nothing any more. Font keys inside a theme file are ignored: fonts come from settings. Themes from enabled [extensions](extensions.md) show in the same pickers. Names are unique: a duplicate is skipped with a notice.

**Color overrides.** `[theme.overrides]` lays your colors over the chosen theme:

```toml
[theme.overrides]
"primary.background" = "#ff8800"   # a gpui-kit color key
"wai.boreal" = "#0f0"              # a key of the "wai" object
"syntax.keyword" = "#ff8800"       # a syntax style name

[theme.overrides."wai Titanium"]     # this theme only; applied after the global keys
"primary.background" = "#222"
```

Values are `#rgb`, `#rrggbb` or `#rrggbbaa`. An unknown key or a bad value is skipped with `Ignored color override "<key>": <reason>.`

A table named after a theme applies only while that theme is the one in use. The default is now Titanium, so a `[theme.overrides."wai Aurora"]` from an older file needs `dark = "wai Aurora"` under `[theme]` (and `light = "wai Aurora Light"` for its light one) to apply again.

**Fonts.** Each area has a family and a size, in `[interface]`, `[editor]`, `[terminal]` (`font_family`, `font_size`) and `[conversation]` (`font_family`, `font_size` for the chat text, `code_font_family`, `code_font_size` for code in it):

| Area | Family default | Size default |
|---|---|---|
| Interface | the system UI font | 16 |
| Editor | the monospace font | 12 |
| Terminal | the editor's | the editor's |
| Chat | the interface's | 13 |
| Code in chat | the editor's | the editor's |

A family may be a comma list (`'Fira Code', Menlo, monospace`): the first installed one wins, and `monospace`, `sans-serif` and `system-ui` name the defaults. If none is installed wai uses the default and says `None of the fonts "<list>" is installed; using <family>.` A size is clamped to 6 to 100. Only your user file sets fonts; a project's are ignored with a notice.

**Ligatures.** `[editor] ligatures = false` (Settings → Appearance → **Ligatures**) turns the ligatures off in the Editor, Terminal and Code in chat fonts; they are on by default. Interface and Chat text are not affected.

**Notices.** Problems above (skipped theme files, ignored overrides, missing themes or fonts, ignored `wai` colors) show once as a notice each time they appear and are not repeated until they change.

### What a project's `.wai/` may set

A repository you open can carry a `.wai/` folder. Because opening a cloned repository must never choose what wai runs, it is limited:

| File | Allowed | Not allowed |
|---|---|---|
| `.wai/settings.toml` | `theme` (merged key by key with yours); `default_agent`, when you have already chosen a default and it names that default, an agent with an `[agents.<id>]` entry in your file, or an agent of an installed extension; `[worktree]`, what the **Worktrees** page of [Settings](#the-settings-screen) saves (its scripts wait for your approval) | `agents` and `terminal` (commands, shells, environment); `models`; `updates`; `conversation`; `browser`; `agent_tools`; `extensions` (indexes); font keys (`interface`, `editor`, `terminal.font_*`). These are ignored with a notice |
| `.wai/templates.toml` | Templates, as above | Sending a prompt |
| `.wai/extensions.toml` | Suggesting extensions | Installing anything |

- **File limits:** each file is read only if it is a regular file of at most 1 MB.
- **A broken project file** is skipped with a notice. wai still opens.
- **A project's `default_agent`** never picks a built-in you have not chosen and never skips the first run; otherwise it is ignored with a notice. When it is honoured, the **AI** page says `This project uses <agent>.`, and its list still changes your own choice.
- **Which project:** settings, templates and suggestions are read again when another project shows.

A suggestion looks like this:

```toml
[[suggest]]
id = "wai-waycarbon"
source = "https://github.com/owner/wai-waycarbon"   # or git@host:path, or a folder inside the project
```

wai shows `This project suggests extension <id>` with **Review**. Review opens the same consent dialog as any install; nothing is installed until you approve it.

## Extensions

**Extensions**, at the left of the footer, opens a view of its own in place of the project, with a list on the left and the chosen extension's page on the right. **Search extensions** filters the list. **Esc**, **⌘W** or a click on a place or a project in the top bar goes back.

**Installed** lists your extensions with their state (`Running`, `Enabled`, `Disabled`, `Failed`, `Crashed`). There you can:
- turn each one on or off (**Enable**, **Disable**), or **Uninstall…** it, from its page or its row's **…** menu;
- read its page: **Details** (its README, its Claude Code plugins, what it needs on your computer), **Features** and **Permissions**, and choose if its panel has an icon in the right bar (**Show &lt;name&gt; in the right bar**; when off, the panel is under **More**);
- install from a folder (**Install from folder…**) or a git URL (**Install from git URL…**, `https://` or `git@`), both in the **…** menu above the list.

**Available** lists the extensions that indexes offer, each with its name and description; its page says its version and the index it comes from:
- **Install** downloads its prebuilt package for your platform, checks it against the SHA-256 the index pins and opens the consent dialog. Nothing is compiled on your machine.
- **Update** on a row of **Installed**, or **Update to <version>** on its page, shows when an index lists another version of an extension you have.
- `Not available for this platform` means the index has no package for your system.
- The indexes are read the first time you open the page, never at launch, and again on **Refresh**. An index that does not load shows `Could not load <url or owner/repo>: <error>`; the others still list.

**Indexes.** wai always reads the official index, `extensions/index.toml` in wai's repository, where anyone can list an extension through a reviewed pull request. To add your own (a team's, say), choose **Add index…** in the **…** menu and type a GitHub `owner/repo` (its latest release's `index-entry.toml`) or an `https://` URL. It is saved to your `settings.toml`, where you can also list indexes by hand:

```toml
[extensions]
indexes = ["https://example.com/wai-index.toml"]
```

- Only `https://` URLs load, and only your own settings file can add indexes: a project's `.wai/settings.toml` cannot.
- A private GitHub repo loads with your `gh` login (`GH_TOKEN`, `GITHUB_TOKEN`, or `gh auth token`), sent only to GitHub. The account must have access to the repo; `gh auth switch` changes it.
- The official index is read first, and the first index to list an id keeps it, so your indexes add extensions but never replace an official one.
- A change applies on the next **Refresh**.

**Consent.** Every install shows the extension's name, version and source, and **every permission it asks for**, with the warning `wai cannot restrict files or network access in this version; only install extensions you trust.`

- Nothing is installed until you click **Install**, and consent is all or nothing.
- To update an extension, install the same id again (folder, git URL or **Update to <version>**). You consent again; it stays enabled or disabled as it was and keeps its data folder.
- An extension's data folder, `<config>/extension-data/<id>/`, is kept when you uninstall it or update it.
- **Claude Code plugins** an extension suggests are listed on its page with **Install in terminal**. That types `claude plugin install <name>` into the terminal without pressing Enter: you confirm with Enter. Those it requires are part of the consent, and wai installs them with it.

**When an extension stops.**
- An extension that fails to start shows `Failed`, with the reason on its page.
- One that keeps crashing is restarted up to three times, then shows `Crashed`, with its last error lines on its page.
- **Restart** on its page, or turning it off and on again, gives it three more tries; **Copy log** copies those lines.

First-party extensions live in `extensions/`. Each has its own README:
- `wai-navegador`: a browser for agents through Playwright's MCP server;
- `wai-1password`: your 1Password Environments for agents, through the 1Password app's MCP server (names, never values);
- `wai-rotinas`: scheduled scripts;
- `wai-remoto`: phone access, design only.

To write and publish your own, see [extensions.md](extensions.md#publishing).
