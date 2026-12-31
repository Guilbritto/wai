use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui_kit::component::input::InputContent;
use gpui_kit::*;
use wai_agent::{AgentError, ConfigCategory, SessionStarted};
use wai_settings::{NewSessions, agent_label, shown};

use crate::agent_tools::{Opener, mode_of};
use crate::agents::AgentStatus;
use crate::chat::addressed;
use crate::chat::model::{PrepStep, ScriptAsk, ScriptChoice, ScriptKind, StepState};
use crate::chat::{ChatEvent, ChatSession, DraftData, DraftEvent, DraftView, signed_out};
use crate::git::{self, Repo};
use crate::sidebar::canonical;
use crate::workspace::{Pane, Workspace, started_modes};
use crate::worktrees;

impl Workspace {
    /// The project, then the other open ones, the open sessions' folders (newest first), then
    /// History's.
    pub(crate) fn known_folders(&self, cx: &App) -> Vec<PathBuf> {
        let open = self
            .sessions
            .iter()
            .rev()
            .map(|s| canonical(&s.read(cx).cwd));
        let history = self.history.iter().map(|(cwd, _)| cwd.clone());
        let mut known = vec![canonical(&self.project)];
        let tabs = self.tabs.list.iter().map(|tab| tab.folder.clone());
        for folder in tabs.chain(open).chain(history) {
            if !known.contains(&folder) {
                known.push(folder);
            }
        }
        known
    }

    pub(crate) fn draft_data(&self, cx: &App) -> DraftData {
        let registry = self.registry.read(cx);
        let agents = registry.names();
        let command = |id: &String| Some((id.clone(), registry.command(id)?.to_string()));
        DraftData {
            known: self.known_folders(cx),
            open: self.open_folders(),
            commands: agents.iter().filter_map(command).collect(),
            agents,
            models: self.models_seen.clone(),
            default_models: self.settings.models.clone(),
            modes: self.modes_seen.clone(),
            last_models: self.last_models.clone(),
            last_bases: self.last_bases.clone(),
        }
    }

    /// Pushes fresh menu data into every draft.
    pub(crate) fn sync_drafts(&self, cx: &mut Context<Self>) {
        let data = self.draft_data(cx);
        let home = self.home.as_ref().map(|(home, _)| home);
        for draft in self.drafts.iter().chain(home) {
            draft.update(cx, |d, cx| d.set_data(data.clone(), cx));
        }
    }

    /// Opens a draft of a session of `agent` in the session pane, with `prompt` typed in. It
    /// starts nothing: the agent's process spawns when the draft is sent. A new Claude Code
    /// session with nothing typed opens in the terminal instead when `conversation.new_sessions`
    /// says so.
    pub(crate) fn open_draft(
        &mut self,
        agent: String,
        prompt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.need_tab(window, cx);
        let terminal = self.settings.conversation.new_sessions == NewSessions::Terminal;
        if terminal && agent == "claude" && prompt.is_none() && self.open_in_terminal(window, cx) {
            return;
        }
        let ix = self.session_pane();
        self.open_draft_in(agent, self.start_folder(), prompt, ix, window, cx)
    }

    /// A new Claude Code conversation in a terminal in the project, in the session pane; `false`
    /// when the agent is not there to hold it.
    fn open_in_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = uuid::Uuid::new_v4().to_string();
        let folder = self.start_folder();
        let Some(session) = self.loading_session("claude".into(), id, folder, window, cx) else {
            return false;
        };
        let shell = self.shell.clone();
        session.update(cx, |s, cx| s.open_terminal(shell, false, cx));
        self.enter_project(cx);
        let ix = self.session_pane();
        self.panes[ix] = Pane::Session(session);
        self.focus_pane(ix, window, cx);
        self.save_state(cx);
        cx.notify();
        true
    }

    /// `open_draft` in `folder`, in pane `ix`.
    pub(crate) fn open_draft_in(
        &mut self,
        agent: String,
        folder: PathBuf,
        prompt: Option<String>,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = self.new_draft(agent, folder, prompt, window, cx);
        self.drafts.push(draft.clone());
        self.enter_project(cx);
        self.panes[ix] = Pane::Draft(draft);
        self.focus_pane(ix, window, cx);
        cx.notify();
    }

    /// A draft no pane shows yet.
    pub(crate) fn new_draft(
        &mut self,
        agent: String,
        folder: PathBuf,
        prompt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DraftView> {
        let data = self.draft_data(cx);
        let choices_open = self.draft_choices;
        let draft = cx.new(|cx| DraftView::new(agent, folder, data, prompt, window, cx));
        draft.update(cx, |d, _| d.choices_open = choices_open);
        cx.subscribe_in(
            &draft,
            window,
            |this, draft, event, window, cx| match event {
                DraftEvent::Send => match draft.read(cx).home {
                    true => this.send_from_home(draft.clone(), window, cx),
                    false => this.send_draft(draft.clone(), window, cx),
                },
                DraftEvent::Changed => cx.notify(),
                DraftEvent::Choices(open) => {
                    let open = *open;
                    this.draft_choices = open;
                    let home = this.home.as_ref().map(|(home, _)| home);
                    for other in this.drafts.iter().chain(home) {
                        other.update(cx, |d, cx| {
                            d.choices_open = open;
                            cx.notify();
                        });
                    }
                    this.save_state(cx);
                }
            },
        )
        .detach();
        draft
    }

    /// Sends a draft: its chat shows at once, with the steps of the start, and the session
    /// starts behind it. A failed start, Esc or Stop gives the draft back as it was (what was
    /// typed in the chat goes after its text); a failure also says why above the prompt.
    pub(crate) fn send_draft(
        &mut self,
        draft: Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((ext, id, text)) = Self::draft_mention(&draft, cx) {
            if text.is_empty() {
                return;
            }
            (self.ext_host.read(cx)).mention_message(&ext, &id, &text, None, None);
            draft.update(cx, |d, cx| d.clear(window, cx));
            return;
        }
        let d = draft.read(cx);
        if !d.can_send(cx) {
            return;
        }
        let (agent, folder, model) = (d.agent.clone(), d.folder.clone(), d.model.clone());
        let by = d.by.clone();
        let mode = (by.as_ref().and_then(|b| b.mode.clone())).or_else(|| d.mode.clone());
        let message = d.message(cx);
        let (repo, worktree, branch) = (d.repo.clone(), d.worktree, d.branch.clone());
        if !folder.is_dir() {
            let error = format!("The folder {} no longer exists.", shown(&folder));
            return self.fail_draft(&draft, error, window, cx);
        }
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            let error = format!("No agent named {agent} in the settings or extensions.");
            return self.fail_draft(&draft, error, window, cx);
        };
        let job = match (repo, worktree, branch) {
            (None, true, _) => return,
            (Some(repo), true, base) => {
                let base = base.unwrap_or_else(|| repo.default.clone());
                Some(GitJob::Worktree {
                    slug: git::slug(message.text()),
                    repo,
                    base,
                })
            }
            (Some(repo), false, Some(branch)) if Some(&branch) != repo.current.as_ref() => {
                if let Some(error) = self.shared_folder(&draft, &repo.root, &branch, cx) {
                    return self.fail_draft(&draft, error, window, cx);
                }
                Some(GitJob::Checkout { branch })
            }
            _ => None,
        };
        self.take_draft_home(&draft, window, cx);
        let mut mcp = self.registry.read(cx).mcp_servers();
        let registry = self.registry.downgrade();
        let chat = cx.new(|cx| {
            let (agent, folder, handle) = (agent.clone(), folder.clone(), handle.clone());
            ChatSession::pending(
                agent,
                folder,
                handle,
                registry.clone(),
                message.clone(),
                window,
                cx,
            )
        });
        let token = chat.read(cx).browser_token.clone();
        crate::browser::with_browser(&mut mcp, &token, cx);
        crate::agent_tools::with_tools(&mut mcp, &token, cx);
        let weak = draft.downgrade();
        // Esc or Stop ends a running setup script.
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        cx.subscribe_in(&chat, window, move |this, _, event, window, cx| {
            let Some(draft) = weak.upgrade() else {
                return;
            };
            match event {
                ChatEvent::StopStart => {
                    stop.store(true, Ordering::Relaxed);
                    this.revert_draft(&draft, None, window, cx)
                }
                ChatEvent::Hide => {
                    let pane = this.panes.iter().position(|p| p.draft() == Some(&draft));
                    if let Some(ix) = pane {
                        this.close_pane(ix, window, cx);
                    }
                }
                _ => {}
            }
        })
        .detach();
        draft.update(cx, |d, cx| {
            d.starting = Some(chat.clone());
            d.creating = matches!(job, Some(GitJob::Worktree { .. }));
            d.notice = None;
            cx.emit(DraftEvent::Changed);
            cx.notify();
        });
        if self.panes[self.focused_pane].draft() == Some(&draft) {
            chat.update(cx, |chat, cx| chat.focus(window, cx));
        }
        let label = agent_label(&agent);
        let git_step = job.as_ref().map(|job| {
            chat.update(cx, |chat, cx| match job {
                GitJob::Worktree { slug, .. } => {
                    let group = chat.prepare(slug.clone(), cx);
                    let add = prep(worktrees::add_title(slug), true, StepState::Running);
                    chat.prepare_step(group, add, cx);
                    group
                }
                GitJob::Checkout { branch } => chat.step(format!("Checking out {branch}"), cx),
            })
        });
        let base_root = match &job {
            Some(GitJob::Worktree { repo, .. }) => repo.root.clone(),
            _ => PathBuf::new(),
        };
        let remembered_base = match &job {
            Some(GitJob::Worktree { repo, base, .. }) => Some((repo.root.clone(), base.clone())),
            _ => None,
        };
        let mut start_step = None;
        if job.is_none() {
            start_step =
                Some(chat.update(cx, |chat, cx| chat.step(format!("Starting {label}"), cx)));
            *self.starting.entry(agent.clone()).or_default() += 1;
        }
        cx.spawn_in(window, async move |this, cx| {
            let began = Instant::now();
            let (mut folder, mut step) = (folder, start_step);
            if let Some(job) = job {
                let (base, root) = match &job {
                    GitJob::Worktree { repo, base, .. } => (base.clone(), repo.root.clone()),
                    GitJob::Checkout { branch } => (branch.clone(), PathBuf::new()),
                };
                let run = cx.background_spawn({
                    let folder = folder.clone();
                    async move {
                        match job {
                            GitJob::Worktree { repo, slug, base } => {
                                git::create_worktree(&repo, &slug, &base).map(Some)
                            }
                            GitJob::Checkout { branch } => {
                                git::checkout(&folder, &branch).map(|()| None)
                            }
                        }
                    }
                });
                let done = run.await;
                let next = this
                    .update_in(cx, |this, window, cx| {
                        draft.update(cx, |d, _| d.creating = false);
                        let current = draft.read(cx).starting.as_ref() == Some(&chat);
                        let ix = git_step.unwrap_or_default();
                        let cwd = match done {
                            Err(error) => {
                                if current {
                                    this.revert_draft(&draft, Some(error), window, cx);
                                }
                                return None;
                            }
                            Ok(Some(wt)) => {
                                let sub = canonical(&folder);
                                let sub = sub.strip_prefix(&root).unwrap_or(Path::new(""));
                                let cwd = wt.path.join(sub);
                                // A retry reuses the worktree, even after Esc.
                                draft.update(cx, |d, cx| d.use_worktree(&folder, cwd.clone(), cx));
                                if !current {
                                    return None;
                                }
                                chat.update(cx, |chat, cx| {
                                    if let Some(why) = &wt.fetch_failed {
                                        let note = format!(
                                            "Could not fetch origin/{base} ({why}); started from the local {base}"
                                        );
                                        let note_ix = chat.step(note.clone(), cx);
                                        chat.end_step(note_ix, note, false, cx);
                                    }
                                    let name = (wt.path.file_name())
                                        .map_or_else(String::new, |n| n.to_string_lossy().into());
                                    let mut add = prep(worktrees::add_title(&name), true, StepState::Done);
                                    add.meta = worktrees::step_duration(began.elapsed());
                                    chat.set_prepare_step(ix, 0, add, cx);
                                    chat.cwd = cwd.clone();
                                });
                                return Some(Next::Prepare(cwd, wt, ix));
                            }
                            Ok(None) => {
                                if !current {
                                    return None;
                                }
                                let title = format!("Checked out {base}");
                                chat.update(cx, |chat, cx| chat.end_step(ix, title, false, cx));
                                folder.clone()
                            }
                        };
                        *this.starting.entry(agent.clone()).or_default() += 1;
                        let title = format!("Starting {label}");
                        let step = chat.update(cx, |chat, cx| chat.step(title, cx));
                        Some(Next::Start(cwd, step))
                    })
                    .ok()
                    .flatten();
                let (cwd, next) = match next {
                    None => return,
                    Some(Next::Start(cwd, step)) => (cwd, step),
                    Some(Next::Prepare(cwd, wt, group)) => {
                        let root = base_root.clone();
                        let prepared =
                            prepare_worktree(&this, cx, &chat, root, wt, group, &label, &cancel).await;
                        if prepared.is_none() {
                            return;
                        }
                        let step = this.update(cx, |this, cx| {
                            *this.starting.entry(agent.clone()).or_default() += 1;
                            let title = format!("Starting {label}");
                            chat.update(cx, |chat, cx| chat.step(title, cx))
                        });
                        let Ok(step) = step else {
                            return;
                        };
                        (cwd, step)
                    }
                };
                (folder, step) = (cwd, Some(next));
            }
            let step = step.unwrap_or_default();
            let started = handle.new_session(folder.clone(), mcp).await;
            this.update_in(cx, |this, window, cx| {
                let early = this.landed(&agent, started.as_ref().ok().map(|s| s.id.as_str()));
                // Esc, Stop or a discarded draft ended the send while the agent worked.
                let current = draft.read(cx).starting.as_ref() == Some(&chat);
                let started = match started {
                    Ok(started) if !current => {
                        return this.close_in_agent(agent, started.id, cx);
                    }
                    Err(_) if !current => return,
                    Ok(started) => started,
                    Err(AgentError::AuthRequired) => {
                        this.registry
                            .update(cx, |r, cx| r.set_status(&agent, AgentStatus::SignedOut, cx));
                        let error = Some(signed_out(&agent));
                        return this.revert_draft(&draft, error, window, cx);
                    }
                    Err(e) => {
                        let name = wai_settings::agent_label(&agent);
                        let error = Some(format!("{name} could not start a session: {e}"));
                        return this.revert_draft(&draft, error, window, cx);
                    }
                };
                let title = started_title(
                    &label,
                    &folder,
                    &started,
                    mode.as_deref(),
                    model.as_deref(),
                );
                chat.update(cx, |chat, cx| chat.end_step(step, title, false, cx));
                this.registry.update(cx, |r, cx| r.mark_ready(&agent, cx));
                chat.update(cx, |chat, cx| chat.started(started, cx));
                if let Some(model) = &model {
                    this.last_models.insert(agent.clone(), model.clone());
                }
                if let Some((root, base)) = &remembered_base {
                    this.last_bases.insert(root.clone(), base.clone());
                }
                if let Some(by) = &by {
                    chat.update(cx, |chat, cx| {
                        chat.opened_by = Some(by.session.clone());
                        if let Some(title) = &by.title {
                            chat.rename(Some(title.clone()), cx);
                        }
                    });
                }
                this.land(chat.clone(), early, model, window, cx);
                // A child's first message waits until its agent took the opener's mode.
                let held = by.is_some().then(|| chat.update(cx, |chat, _| chat.hold_first()));
                if let Some(mode) = mode.clone() {
                    chat.update(cx, |chat, cx| {
                        let option = (chat.model.config.iter())
                            .find(|o| o.category == ConfigCategory::Mode)
                            .map(|o| o.id.clone());
                        match option {
                            Some(option) => chat.set_option(&option, mode, cx),
                            None if chat.model.current_mode.as_ref() != Some(&mode) => {
                                chat.set_mode(mode, cx)
                            }
                            None => {}
                        }
                    });
                }
                match (by, held) {
                    (Some(by), Some(held)) => {
                        this.finish_child(chat.clone(), held, mode, by, window, cx)
                    }
                    _ => chat.update(cx, |chat, cx| chat.send_first(cx)),
                }
                this.drafts.retain(|d| *d != draft);
                let pane = this.fill_pane(
                    |p| p.draft() == Some(&draft),
                    || Pane::Session(chat.clone()),
                );
                this.give_tab(&chat, cx);
                // Only the focused pane takes the caret and the workspace's follow.
                if pane == Some(this.focused_pane) {
                    this.focus_pane(this.focused_pane, window, cx);
                    this.follow_session(window, cx);
                }
                this.save_state(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The extension `draft` speaks to, its mention's id and the words for it.
    pub(crate) fn draft_mention(
        draft: &Entity<DraftView>,
        cx: &App,
    ) -> Option<(wai_ext::ExtId, String, String)> {
        let d = draft.read(cx);
        let live = cx
            .try_global::<crate::chat::ExtMentions>()
            .filter(|_| d.by.is_none())?;
        let (m, rest) = addressed(&d.message(cx), &live.0)?;
        Some((m.ext.clone(), m.id.clone(), rest))
    }

    /// Once the child's agent settled the opener's `mode`, sends its first message and answers
    /// the opener the child's id; an agent that refused the mode ends the child unprompted.
    fn finish_child(
        &mut self,
        chat: Entity<ChatSession>,
        held: Option<gpui_kit::component::input::InputContent>,
        mode: Option<String>,
        by: Opener,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            // ponytail: polls every 20 ms; the mode change has no end event of its own.
            while chat.read_with(cx, |chat, _| !chat.mode_settled()) {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(20))
                    .await;
            }
            this.update_in(cx, |this, window, cx| {
                let took = mode.is_none_or(|m| mode_of(chat.read(cx)) == Some(m));
                if !took {
                    this.end_session(&chat, window, cx);
                    let refused = "wai could not start the new session in this session's mode.";
                    by.reply.try_send(Err(refused.into())).ok();
                    return;
                }
                chat.update(cx, |chat, cx| chat.release_first(held, cx));
                let session = chat.read(cx).id.clone();
                by.reply
                    .try_send(Ok(serde_json::json!({ "session": session })))
                    .ok();
            })
            .ok();
        })
        .detach();
    }

    /// Gives `draft` back to editing with `error` above its prompt; a draft an agent opened has
    /// no editor, so it goes and the caller hears the error.
    fn fail_draft(
        &mut self,
        draft: &Entity<DraftView>,
        error: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match draft.read(cx).by.is_some() {
            true => self.drop_draft(draft, error, cx),
            false => draft.update(cx, |d, cx| {
                d.fail(Some(error), InputContent::new(""), window, cx)
            }),
        }
    }

    /// A draft an agent opened ends: its caller is answered the error and nothing stays behind.
    pub(crate) fn drop_draft(
        &mut self,
        draft: &Entity<DraftView>,
        error: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(by) = draft.read(cx).by.clone() {
            by.reply.try_send(Err(error)).ok();
        }
        self.drafts.retain(|d| d != draft);
        cx.notify();
    }

    /// D27: why a Local branch switch is refused, when another session (or a draft that is
    /// starting) already works in `folder`.
    fn shared_folder(
        &self,
        draft: &Entity<DraftView>,
        root: &Path,
        branch: &str,
        cx: &App,
    ) -> Option<String> {
        let folder = canonical(root);
        let worktrees = folder.join(".worktrees");
        let sessions = self.sessions.iter().map(|s| s.read(cx).cwd.clone());
        let starting = (self.drafts.iter())
            .filter(|d| *d != draft)
            .filter_map(|d| d.read(cx).starting.as_ref().map(|c| c.read(cx).cwd.clone()));
        let used = sessions.chain(starting).any(|cwd| {
            let cwd = canonical(&cwd);
            cwd.starts_with(&folder) && !cwd.starts_with(&worktrees)
        });
        let name = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        used.then(|| {
            format!(
                "Can't switch to {branch}: another open session works in {name}. Pick New worktree instead."
            )
        })
    }

    /// Gives a starting draft back to editing; its chat goes away, its typed text stays.
    fn revert_draft(
        &mut self,
        draft: &Entity<DraftView>,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = draft.read(cx).starting.clone() else {
            return;
        };
        if draft.read(cx).by.is_some() {
            let error = error.unwrap_or_else(|| "The new session was stopped.".into());
            return self.drop_draft(draft, error, cx);
        }
        let leftover = chat.read(cx).leftover(cx);
        draft.update(cx, |d, cx| d.fail(error, leftover, window, cx));
        if self.panes[self.focused_pane].draft() == Some(draft) {
            draft.update(cx, |d, cx| d.focus(window, cx));
        }
    }
}

/// What follows the git work of a send.
enum Next {
    /// A checkout or an existing folder: the "Starting" step is already there.
    Start(PathBuf, usize),
    /// A created worktree to prepare, with its group's row.
    Prepare(PathBuf, git::Worktree, usize),
}

fn prep(title: impl Into<String>, code: bool, state: StepState) -> PrepStep {
    PrepStep {
        title: title.into(),
        code,
        state,
        meta: String::new(),
        output: String::new(),
    }
}

/// The steps between the new worktree and its agent: the files copied, the setup script. `None`
/// when a stop ended it.
#[allow(clippy::too_many_arguments)]
async fn prepare_worktree(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncWindowContext,
    chat: &Entity<ChatSession>,
    root: PathBuf,
    wt: git::Worktree,
    group: usize,
    agent: &str,
    cancel: &Arc<AtomicBool>,
) -> Option<()> {
    let config = wai_settings::worktree::read(&root).unwrap_or_default();
    let mut record = wai_settings::WorktreeRecord {
        from: wt.from.clone(),
        copied: None,
        setup: None,
    };
    // The inspector draws the new worktree, and "Starts after setup", while it is prepared.
    let head = cx
        .background_spawn({
            let path = wt.path.clone();
            async move { git::head(&path) }
        })
        .await;
    chat.update(cx, |chat, cx| {
        chat.preparing = config.setup.is_some();
        chat.set_home(head, cx);
    });
    if !config.copy.is_empty() {
        let k = chat.update(cx, |chat, cx| {
            chat.prepare_step(group, prep("Copying files", false, StepState::Running), cx)
        });
        let names = cx
            .background_spawn({
                let (root, to, copy) = (root.clone(), wt.path.clone(), config.copy.clone());
                async move { git::copy_untracked(&root, &to, &copy) }
            })
            .await;
        record.copied = Some(names.len());
        let done = prep(worktrees::copied_title(&names), false, StepState::Done);
        chat.update(cx, |chat, cx| chat.set_prepare_step(group, k, done, cx));
    }
    if let Some(command) = config.setup.clone() {
        let approved = this
            .update(cx, |this, _| this.script_approved(&root, &command))
            .ok()?;
        let mut step = prep(command.clone(), true, StepState::Running);
        let mut asked = None;
        if !approved {
            step.state = StepState::Waiting;
            step.meta = "Waiting for you".into();
            record.setup = Some(wai_settings::SetupState::Waiting);
            let (tx, rx) = smol::channel::bounded(1);
            let ask = ScriptAsk {
                kind: ScriptKind::Setup,
                agent: agent.to_string(),
                command: command.clone(),
                block: worktree_block(&config),
                answered: None,
            };
            asked = Some(chat.update(cx, |chat, cx| {
                let k = chat.prepare_step(group, step.clone(), cx);
                chat.ask_script(ask, tx, cx);
                k
            }));
            this.update(cx, |this, cx| {
                this.record_worktree(wt.path.clone(), record.clone(), cx)
            })
            .ok()?;
            // A stop drops the sender: the task sees a closed channel.
            let Ok(choice) = rx.recv().await else {
                skipped(this, cx, &wt.path, record);
                return None;
            };
            match choice {
                ScriptChoice::DontRun => {
                    step.state = StepState::Skipped;
                    step.meta = "Skipped".into();
                    record.setup = Some(wai_settings::SetupState::Skipped);
                    chat.update(cx, |chat, cx| {
                        chat.preparing = false;
                        chat.set_prepare_step(group, asked.unwrap_or_default(), step, cx)
                    });
                    this.update(cx, |this, cx| {
                        this.record_worktree(wt.path.clone(), record, cx)
                    })
                    .ok()?;
                    return Some(());
                }
                ScriptChoice::RunOnce => {}
                ScriptChoice::Always => {
                    this.update(cx, |this, cx| {
                        this.approve_script(&root, &command, cx);
                        this.answer_waiting_setups(&root, &command, cx);
                    })
                    .ok()?;
                }
            }
            step.state = StepState::Running;
            step.meta = String::new();
        }
        record.setup = Some(wai_settings::SetupState::Running);
        this.update(cx, |this, cx| {
            this.record_worktree(wt.path.clone(), record.clone(), cx)
        })
        .ok()?;
        let k = chat.update(cx, |chat, cx| match asked {
            Some(k) => {
                chat.set_prepare_step(group, k, step.clone(), cx);
                k
            }
            None => chat.prepare_step(group, step.clone(), cx),
        });
        let shell = this.update(cx, |this, _| this.shell.clone()).ok()?;
        // A real thread outside the executor, like the agent's own I/O: the script may
        // run for minutes and a test can watch it run.
        let outcome = smol::unblock({
            let (command, path, root, cancel) = (
                command.clone(),
                wt.path.clone(),
                root.clone(),
                cancel.clone(),
            );
            move || {
                worktrees::run_script(
                    &command,
                    &path,
                    &root,
                    shell.as_deref(),
                    &[],
                    worktrees::SCRIPT_TIMEOUT,
                    &cancel,
                )
            }
        })
        .await;
        use worktrees::ScriptOutcome;
        match outcome {
            ScriptOutcome::Cancelled => {
                skipped(this, cx, &wt.path, record);
                return None;
            }
            ScriptOutcome::Done(took) => {
                step.state = StepState::Done;
                step.meta = worktrees::step_duration(took);
                record.setup = Some(wai_settings::SetupState::Done);
            }
            ScriptOutcome::Failed(text) => {
                step.state = StepState::Failed;
                step.meta = "Failed".into();
                step.output = text;
                record.setup = Some(wai_settings::SetupState::Failed);
            }
        }
        chat.update(cx, |chat, cx| {
            chat.preparing = false;
            chat.set_prepare_step(group, k, step, cx)
        });
    }
    this.update(cx, |this, cx| {
        this.record_worktree(wt.path.clone(), record, cx)
    })
    .ok()?;
    Some(())
}

/// The `[worktree]` lines the card shows under `.wai/settings.toml`.
fn worktree_block(config: &wai_settings::worktree::WorktreeConfig) -> String {
    let mut lines = vec!["[worktree]".to_string()];
    if !config.copy.is_empty() {
        lines.push(format!("copy = {:?}", config.copy));
    }
    if let Some(setup) = &config.setup {
        lines.push(format!("setup = {setup:?}"));
    }
    lines.join("\n")
}

/// A stopped preparation keeps its folder and records the setup as skipped.
fn skipped(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncWindowContext,
    path: &Path,
    mut record: wai_settings::WorktreeRecord,
) {
    record.setup = Some(wai_settings::SetupState::Skipped);
    this.update(cx, |this, cx| {
        this.record_worktree(path.to_path_buf(), record, cx)
    })
    .ok();
}

/// The git work a send does before the agent starts.
enum GitJob {
    Worktree {
        repo: Repo,
        slug: String,
        base: String,
    },
    Checkout {
        branch: String,
    },
}

/// `Started <Label> in <folder>, <mode>, <model>`, without the parts the agent did not name.
fn started_title(
    label: &str,
    folder: &Path,
    started: &SessionStarted,
    mode: Option<&str>,
    model: Option<&str>,
) -> String {
    let seen = started_modes(started);
    let current = seen.as_ref().and_then(|s| s.current.clone());
    let mode = mode.map(str::to_string).or(current);
    let mode = seen.and_then(|s| s.modes.into_iter().find(|m| Some(&m.id) == mode.as_ref()));
    let mode = mode.map(|m| m.name);
    let model = (started.config.iter())
        .find(|o| o.category == ConfigCategory::Model)
        .and_then(|o| {
            let id = model.unwrap_or(&o.current);
            o.values.iter().find(|v| v.id == id)
        })
        .map(|v| v.name.clone());
    let head = format!("Started {label} in {}", shown(folder));
    let parts = std::iter::once(head).chain(mode).chain(model);
    parts.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use wai_settings::Settings;

    use crate::chat::model::{PrepStep, StepState};
    use crate::chat::{ChatItem, ChatSession, DraftView, TurnState, signed_out};
    use crate::git::tests::{cloned, git, repo_with};
    use crate::git::{self, SUBMODULE_HINT};
    use crate::sidebar::canonical;
    use crate::workspace::Workspace;
    #[cfg(unix)]
    use crate::workspace::tests::click;
    use crate::workspace::tests::{
        fake_live, fake_settings, gated, live, open, start_now, wait_until,
    };
    use wai_agent::ToolStatus;

    fn mkdir(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// `fake_settings` with a second agent `b` (also the fake) and `ghost` (not installed).
    fn two_agents(flag: &str) -> Settings {
        let mut settings = fake_settings(flag);
        let fake = settings.agents["fake"].clone();
        settings.agents.insert("b".into(), fake);
        let ghost = wai_settings::AgentConfig {
            command: "wai-no-such-program-7c1e --acp".into(),
        };
        settings.agents.insert("ghost".into(), ghost);
        settings
    }

    fn new_draft(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<DraftView> {
        cx.simulate_keystrokes("secondary-n");
        workspace.read_with(cx, |w, _| w.drafts.last().unwrap().clone())
    }

    /// Stops the project's watcher before its folder goes.
    fn leave(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
        });
    }

    #[gpui_kit::test]
    fn folder_menu_lists_known_folders(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let a = mkdir(dir.path(), "a");
        let flag = format!("--sessions 1 --sessions-cwd {}", wai_agent::quote(&a));
        let (workspace, cx) = open(cx, fake_settings(&flag));
        start_now(&workspace, cx);
        wait_until(cx, "the history", |cx| {
            workspace.read_with(cx, |w, _| !w.history.is_empty())
        });
        let draft = new_draft(&workspace, cx);
        draft.read_with(cx, |d, _| {
            let want = [canonical(&std::env::temp_dir()), canonical(&a)];
            assert_eq!(d.data.known, want);
        });
    }

    #[gpui_kit::test]
    fn picking_a_folder_keeps_the_workspace(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let b = mkdir(dir.path(), "b");
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = new_draft(&workspace, cx);
        let project = workspace.read_with(cx, |w, _| w.project.clone());
        draft.update(cx, |d, cx| d.set_folder(b.clone(), cx));
        draft.read_with(cx, |d, _| assert_eq!(d.folder, canonical(&b)));
        workspace.read_with(cx, |w, _| assert_eq!(w.project, project));
    }

    #[gpui_kit::test]
    fn send_uses_the_drafts_folder_and_agent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let b = mkdir(dir.path(), "b");
        let (workspace, cx) = open(cx, two_agents(""));
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| {
            d.set_agent("b".into(), cx);
            d.set_folder(b.clone(), cx);
        });
        cx.simulate_input("hi");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 1)
        });
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.read_with(cx, |s, _| {
            assert_eq!(s.agent, "b");
            assert_eq!(canonical(&s.cwd), canonical(&b));
        });
        wait_until(cx, "the workspace to follow", |cx| {
            workspace.read_with(cx, |w, _| canonical(&w.project) == canonical(&b))
        });
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn missing_program_shows_the_notice_and_disables_send(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, two_agents(""));
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| d.set_agent("ghost".into(), cx));
        cx.simulate_input("x");
        wait_until(cx, "the installed check", |cx| {
            draft.read_with(cx, |d, _| d.installed() == Some(false))
        });
        let shown = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("draft-notice").is_some()
        });
        assert!(shown);
        draft.read_with(cx, |d, cx| assert!(!d.can_send(cx)));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| {
            assert!(w.sessions.is_empty());
            assert!(w.registry.read(cx).status("ghost").is_none());
        });
    }

    #[gpui_kit::test]
    fn cloned_folder_becomes_the_drafts_folder(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // git is a real process
        let dir = tempfile::tempdir().unwrap();
        let (bare, _) = git::tests::cloned(dir.path());
        let parent = mkdir(dir.path(), "parent");
        let (workspace, cx) = open(cx, two_agents(""));
        let draft = new_draft(&workspace, cx);
        cx.simulate_input("hi");
        draft.update(cx, |d, cx| {
            d.clone_into(bare.to_string_lossy().into_owned(), parent.clone(), cx)
        });
        draft.read_with(cx, |d, cx| assert!(!d.can_send(cx)));
        wait_until(cx, "the clone", |cx| {
            draft.read_with(cx, |d, _| {
                d.folder == canonical(&parent.join("origin")) && d.repo.is_some()
            })
        });
        draft.read_with(cx, |d, _| assert!(d.cloning.is_none()));
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn changing_the_agent_resets_the_model(cx: &mut TestAppContext) {
        let mut settings = two_agents("");
        settings.models = [("b".into(), "fake-large".into())].into();
        let (workspace, cx) = open(cx, settings);
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| d.set_agent("b".into(), cx));
        draft.read_with(cx, |d, _| {
            assert_eq!(d.model.as_deref(), Some("fake-large"))
        });
        draft.update(cx, |d, cx| d.set_agent("fake".into(), cx));
        draft.read_with(cx, |d, _| assert_eq!(d.model, None));
    }

    #[gpui_kit::test]
    fn model_pick_applies_to_the_new_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--models"));
        start_now(&workspace, cx);
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| d.set_model(Some("fake-large".into()), cx));
        cx.simulate_input("hi");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the second session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 2)
        });
        let session = workspace.read_with(cx, |w, _| w.sessions[1].clone());
        wait_until(cx, "the reply", |cx| {
            session.read_with(cx, |s, _| {
                let reply = s.model.items.iter().rev().find_map(|item| match item {
                    ChatItem::Agent { text } => Some(text.clone()),
                    _ => None,
                });
                s.model.state == TurnState::Idle && reply.as_deref() == Some("model:fake-large")
            })
        });
    }

    fn send_and_wait(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        sessions: usize,
    ) -> Entity<ChatSession> {
        type_and_send(cx, "hi");
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == sessions)
        });
        workspace.read_with(cx, |w, _| w.sessions[sessions - 1].clone())
    }

    #[gpui_kit::test]
    fn new_draft_takes_the_last_model_used_for_its_agent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--models"));
        start_now(&workspace, cx);
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| d.set_model(Some("fake-large".into()), cx));
        send_and_wait(&workspace, cx, 2);
        let next = new_draft(&workspace, cx);
        next.read_with(cx, |d, _| {
            assert_eq!(d.model.as_deref(), Some("fake-large"))
        });
        workspace.read_with(cx, |w, _| assert!(w.settings.models.is_empty()));
    }

    #[gpui_kit::test]
    fn new_draft_never_preselects_a_picked_mode(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        start_now(&workspace, cx);
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| d.set_mode(Some("plan".into()), cx));
        let session = send_and_wait(&workspace, cx, 2);
        wait_until(cx, "the mode", |cx| {
            session.read_with(cx, |s, _| s.model.current_mode.as_deref() == Some("plan"))
        });
        let next = new_draft(&workspace, cx);
        next.read_with(cx, |d, _| assert_eq!(d.mode.as_deref(), Some("default")));
    }

    #[gpui_kit::test]
    fn mode_chip_waits_for_the_agent_to_report_modes(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let shown = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find("draft-mode").is_some()
            })
        };
        new_draft(&workspace, cx);
        assert!(!shown(cx));
        start_now(&workspace, cx);
        new_draft(&workspace, cx);
        assert!(shown(cx));
    }

    #[gpui_kit::test]
    fn worktree_base_is_remembered_per_repository(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let one = repo_with(&dir.path().join("one"), &["feature"]);
        git(&one, &["checkout", "main"]);
        let two = repo_with(&dir.path().join("two"), &["other"]);
        git(&two, &["checkout", "main"]);
        let (workspace, cx, _user) = fake_live(cx, "");
        let draft = repo_draft(&workspace, cx, &one);
        draft.update(cx, |d, cx| {
            d.set_worktree(true, cx);
            d.set_branch(Some("feature".into()), cx);
        });
        send_and_wait(&workspace, cx, 1);
        let again = repo_draft(&workspace, cx, &one);
        again.update(cx, |d, cx| d.set_worktree(true, cx));
        again.read_with(cx, |d, _| assert_eq!(d.branch.as_deref(), Some("feature")));
        let other = repo_draft(&workspace, cx, &two);
        other.update(cx, |d, cx| d.set_worktree(true, cx));
        other.read_with(cx, |d, _| assert_eq!(d.branch.as_deref(), Some("main")));
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn picks_never_change_settings(cx: &mut TestAppContext) {
        let fake = fake_settings("--models");
        let file = format!(
            "[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
            fake.agents["fake"].command
        );
        let (workspace, cx, dir) = live(cx, fake, Some(&file));
        let path = dir.path().join("settings.toml");
        let before = std::fs::read(&path).unwrap();
        start_now(&workspace, cx);
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, cx| {
            d.set_model(Some("fake-large".into()), cx);
            d.set_mode(Some("plan".into()), cx);
        });
        send_and_wait(&workspace, cx, 2);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        workspace.read_with(cx, |w, _| assert!(w.settings.models.is_empty()));
    }

    #[gpui_kit::test]
    fn model_chip_waits_for_seen_models(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings("--models"));
        new_draft(&workspace, cx);
        let shown = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("draft-model").is_some()
        });
        assert!(!shown);
    }

    fn send_text(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<DraftView> {
        let draft = new_draft(workspace, cx);
        cx.simulate_input("build it");
        cx.simulate_keystrokes("enter");
        draft
    }

    #[gpui_kit::test]
    fn sending_shows_the_chat_at_once(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        let draft = send_text(&workspace, cx);

        let chat = draft.read_with(cx, |d, _| d.starting.clone().expect("starting"));
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes[0].draft(), Some(&draft));
            assert!(w.sessions.is_empty());
        });
        chat.read_with(cx, |c, _| {
            assert!(matches!(
                c.model.items.as_slice(),
                [
                    ChatItem::User { text },
                    ChatItem::Tool(step),
                ] if text == "build it"
                    && step.title == "Starting fake"
                    && step.status == ToolStatus::InProgress
            ));
            assert_eq!(c.model.activity().as_deref(), Some("Starting fake…"));
        });

        std::fs::write(&gate, "").unwrap();
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 1)
        });
        let session = workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            w.sessions[0].clone()
        });
        session.read_with(cx, |s, _| {
            assert!(matches!(&s.model.items[0], ChatItem::User { text } if text == "build it"));
            let ChatItem::Tool(step) = &s.model.items[1] else {
                panic!("the second row is the step");
            };
            assert_eq!(step.status, ToolStatus::Completed);
            assert!(step.title.starts_with("Started fake in "), "{}", step.title);
        });
        wait_until(cx, "the reply", |cx| {
            session.read_with(cx, |s, _| {
                (s.model.items.iter()).any(
                    |i| matches!(i, ChatItem::Agent { text } if text == "Hello from fake agent"),
                )
            })
        });
    }

    #[gpui_kit::test]
    fn escape_before_the_session_starts_returns_to_the_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (file, flag) = (tmp.path().join("closed"), "--close-file");
        let flag = format!("{flag} {}", wai_agent::quote(&file));
        let (settings, gate) = gated(&flag, tmp.path());
        let (workspace, cx) = open(cx, settings);
        let draft = send_text(&workspace, cx);
        cx.simulate_input("and tests");
        cx.simulate_keystrokes("escape");

        draft.read_with(cx, |d, cx| {
            assert!(d.starting.is_none());
            assert!(d.notice.is_none());
            assert_eq!(d.text(cx), "build it\n\nand tests");
        });
        std::fs::write(&gate, "").unwrap();
        wait_until(cx, "the close", |_| {
            std::fs::read_to_string(&file).is_ok_and(|s| s.contains("fake-1"))
        });
        workspace.read_with(cx, |w, _| assert!(w.sessions.is_empty()));
    }

    #[gpui_kit::test]
    fn starting_draft_counts_as_working(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        send_text(&workspace, cx);
        workspace.read_with(cx, |w, cx| assert_eq!(w.busy_sessions(cx), 1));

        cx.simulate_keystrokes("secondary-q");
        cx.update(|window, _| window.find_by_label("1 session is still working"));
        std::fs::write(&gate, "").unwrap();
    }

    #[gpui_kit::test]
    fn untitled_session_shows_its_first_message(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        send_text(&workspace, cx);
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 1)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            let row = window.try_find(("open", 0usize)).unwrap();
            assert_eq!(row.label(), Some("build it"));
            assert_eq!(window.find("session-title").label(), Some("build it"));
        });
    }

    fn repo_draft(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        folder: &Path,
    ) -> Entity<DraftView> {
        let draft = new_draft(workspace, cx);
        draft.update(cx, |d, cx| d.set_folder(folder.to_path_buf(), cx));
        wait_until(cx, "the repository", |cx| {
            draft.read_with(cx, |d, _| d.repo.is_some())
        });
        draft
    }

    fn type_and_send(cx: &mut VisualTestContext, text: &str) {
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
    }

    /// The step lines of a chat: title and whether the step is complete.
    fn steps(chat: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Vec<(String, bool)> {
        chat.read_with(cx, |c, _| {
            (c.model.items.iter())
                .filter_map(|item| match item {
                    ChatItem::Tool(t) => Some((t.title.clone(), t.status == ToolStatus::Completed)),
                    _ => None,
                })
                .collect()
        })
    }

    /// The steps of the chat's preparation group.
    fn prepared(chat: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Vec<PrepStep> {
        chat.read_with(cx, |c, _| {
            (c.model.items.iter())
                .find_map(|item| match item {
                    ChatItem::Prepare(p) => Some(p.steps.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        })
    }

    /// A repository whose `.wai/settings.toml` holds `worktree`, committed.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn configured(dir: &Path, worktree: &str) -> PathBuf {
        let root = repo_with(&dir.join("r"), &[]);
        mkdir(&root, ".wai");
        std::fs::write(
            root.join(".wai/settings.toml"),
            format!("[worktree]\n{worktree}"),
        )
        .unwrap();
        std::fs::write(root.join("secret.env"), "k=v").unwrap();
        std::fs::write(root.join(".gitignore"), "secret.env\n.worktrees\n.wai\n").unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-m", "config"]);
        root
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn approve(
        workspace: &Entity<Workspace>,
        root: &Path,
        command: &str,
        cx: &mut VisualTestContext,
    ) {
        workspace.update(cx, |w, cx| w.approve_script(root, command, cx));
    }

    fn one_session(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<ChatSession> {
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 1)
        });
        workspace.read_with(cx, |w, _| w.sessions[0].clone())
    }

    fn worktrees(root: &Path) -> usize {
        std::fs::read_dir(root.join(".worktrees")).unwrap().count()
    }

    #[gpui_kit::test]
    fn git_chips_hidden_outside_a_repository(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, _| d.choices_open = true);
        wait_until(cx, "the read", |cx| draft.read_with(cx, |d, _| !d.reading));
        let shown = cx.update(|window, cx| {
            window.render_frame(cx);
            (
                window.try_find("draft-workspace").is_some(),
                window.try_find("draft-branch").is_some(),
            )
        });
        assert_eq!(shown, (false, false));
    }

    #[gpui_kit::test]
    fn git_data_is_read_off_the_ui_thread(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = new_draft(&workspace, cx);
        draft.update(cx, |d, _| d.choices_open = true);
        draft.update(cx, |d, cx| d.set_folder(root.clone(), cx));
        draft.read_with(cx, |d, _| assert!(d.repo.is_none()));
        wait_until(cx, "the repository", |cx| {
            draft.read_with(cx, |d, _| {
                d.repo.as_ref().and_then(|r| r.current.as_deref()) == Some("main")
            })
        });
        let shown = cx.update(|window, cx| {
            window.render_frame(cx);
            (
                window.try_find("draft-workspace").is_some(),
                window.try_find("draft-branch").is_some(),
            )
        });
        assert_eq!(shown, (true, true));
    }

    #[gpui_kit::test]
    fn local_send_on_another_branch_checks_it_out(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &["feature"]);
        git(&root, &["checkout", "main"]);
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_branch(Some("feature".into()), cx));
        type_and_send(cx, "hi");
        let session = one_session(&workspace, cx);
        session.read_with(cx, |s, _| assert_eq!(canonical(&s.cwd), root));
        let current = git::repo(&root).unwrap().current;
        assert_eq!(current.as_deref(), Some("feature"));
        let steps = steps(&session, cx);
        assert!(steps.contains(&("Checked out feature".to_string(), true)));
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn local_switch_refuses_uncommitted_files(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &["feature"]);
        git(&root, &["checkout", "main"]);
        std::fs::write(root.join("wip.txt"), "wip").unwrap();
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_branch(Some("feature".into()), cx));
        type_and_send(cx, "hi");
        wait_until(cx, "the refusal", |cx| {
            draft.read_with(cx, |d, _| d.starting.is_none() && d.notice.is_some())
        });
        draft.read_with(cx, |d, _| {
            let notice = d.notice.as_deref().unwrap();
            assert!(notice.contains("uncommitted files"), "{notice}");
        });
        let current = git::repo(&root).unwrap().current;
        assert_eq!(current.as_deref(), Some("main"));
        workspace.read_with(cx, |w, _| assert!(w.sessions.is_empty()));
    }

    #[gpui_kit::test]
    fn local_switch_refuses_a_folder_another_session_uses(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &["feature"]);
        git(&root, &["checkout", "main"]);
        let (workspace, cx, _user) = fake_live(cx, "");
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project(root.clone(), window, cx))
        });
        start_now(&workspace, cx);
        let draft = new_draft(&workspace, cx);
        wait_until(cx, "the repository", |cx| {
            draft.read_with(cx, |d, _| d.repo.is_some())
        });
        draft.update(cx, |d, cx| d.set_branch(Some("feature".into()), cx));
        type_and_send(cx, "hi");
        let name = root.file_name().unwrap().to_string_lossy().into_owned();
        draft.read_with(cx, |d, _| {
            let want = format!(
                "Can't switch to feature: another open session works in {name}. Pick New worktree instead."
            );
            assert_eq!(d.notice.as_deref(), Some(want.as_str()));
        });
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn new_worktree_send_creates_it_from_the_fetched_base(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let (bare, clone) = cloned(dir.path());
        let src = dir.path().join("src");
        std::fs::write(src.join("b.txt"), "b").unwrap();
        git(&src, &["add", "."]);
        git(&src, &["commit", "-m", "second"]);
        git(&src, &["push", bare.to_str().unwrap(), "main"]);
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &clone);
        draft.update(cx, |d, cx| {
            d.set_worktree(true, cx);
            d.set_branch(Some("main".into()), cx);
        });
        type_and_send(cx, "Add tag filter");
        let session = one_session(&workspace, cx);
        let want = clone.join(".worktrees/add-tag-filter");
        session.read_with(cx, |s, _| assert_eq!(canonical(&s.cwd), want));
        let head = git::head(&want).unwrap();
        assert_eq!(head.branch.as_deref(), Some("wai/add-tag-filter"));
        assert_eq!(
            git(&want, &["rev-parse", "HEAD"]),
            git(&bare, &["rev-parse", "main"])
        );
        assert!(
            prepared(&session, cx)
                .iter()
                .any(|s| s.title.starts_with("git worktree add"))
        );
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn offline_fetch_still_starts_the_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let (_, clone) = cloned(dir.path());
        let missing = dir.path().join("missing.git");
        git(
            &clone,
            &["remote", "set-url", "origin", missing.to_str().unwrap()],
        );
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &clone);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        type_and_send(cx, "Work offline");
        let session = one_session(&workspace, cx);
        let steps = steps(&session, cx);
        let fetch = steps
            .iter()
            .find(|(t, _)| t.starts_with("Could not fetch origin/main"));
        assert_eq!(fetch.map(|(_, done)| *done), Some(true), "{steps:?}");
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn worktree_keeps_the_subfolder(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        let sub = mkdir(&root, "sub");
        std::fs::write(sub.join("f.txt"), "f").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "sub"]);
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &sub);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        type_and_send(cx, "sub work");
        let session = one_session(&workspace, cx);
        let want = root.join(".worktrees/sub-work/sub");
        session.read_with(cx, |s, _| assert_eq!(canonical(&s.cwd), want));
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn retry_after_a_created_worktree_reuses_it(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        let (workspace, cx) = open(cx, fake_settings("--require-auth"));
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        type_and_send(cx, "do it");
        let reverted = |cx: &mut VisualTestContext| {
            draft.read_with(cx, |d, _| d.starting.is_none() && d.notice.is_some())
        };
        wait_until(cx, "the sign-in notice", reverted);
        let wt = root.join(".worktrees/do-it");
        draft.read_with(cx, |d, _| {
            assert_eq!(d.notice.as_deref(), Some(signed_out("fake").as_str()));
            assert!(!d.worktree);
            assert_eq!(d.folder, wt);
        });
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the second refusal", reverted);
        assert_eq!(worktrees(&root), 1);
    }

    #[gpui_kit::test]
    fn escape_after_the_worktree_keeps_it_for_the_retry(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        let gate = tmp.path().join("gate");
        let flag = format!("--new-session-gate {}", wai_agent::quote(&gate));
        // The send goes on in the repository's tab, which reads the settings again.
        let (workspace, cx, _user) = fake_live(cx, &flag);
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        type_and_send(cx, "Fix it");
        wait_until(cx, "the worktree step", |cx| {
            let chat = draft.read_with(cx, |d, _| d.starting.clone());
            chat.is_some_and(|chat| {
                prepared(&chat, cx)
                    .iter()
                    .any(|s| s.title.starts_with("git worktree add") && s.state == StepState::Done)
            })
        });
        cx.simulate_keystrokes("escape");
        let wt = root.join(".worktrees/fix-it");
        draft.read_with(cx, |d, _| {
            assert!(d.starting.is_none());
            assert_eq!(d.folder, wt);
            assert!(!d.worktree);
        });
        std::fs::write(&gate, "").unwrap();
        cx.simulate_keystrokes("enter");
        let session = one_session(&workspace, cx);
        session.read_with(cx, |s, _| assert_eq!(canonical(&s.cwd), wt));
        assert_eq!(worktrees(&root), 1);
        leave(&workspace, cx);
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn worktree_send<'a>(
        cx: &'a mut TestAppContext,
        settings: Settings,
        worktree: &str,
        command: Option<&str>,
        text: &str,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        PathBuf,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = configured(dir.path(), worktree);
        let (workspace, cx) = open(cx, settings);
        if let Some(command) = command {
            approve(&workspace, &canonical(&root), command, cx);
        }
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        type_and_send(cx, text);
        (workspace, cx, root, dir)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_prepare_group_replaces_the_creating_steps(cx: &mut TestAppContext) {
        let (workspace, cx, _root, _dir) =
            worktree_send(cx, fake_settings(""), "", None, "Group it");
        let session = one_session(&workspace, cx);
        session.read_with(cx, |c, _| {
            let groups = (c.model.items.iter())
                .filter(|i| matches!(i, ChatItem::Prepare(_)))
                .count();
            assert_eq!(groups, 1);
            assert!(!(c.model.items.iter()).any(|i| matches!(
                i,
                ChatItem::Tool(t) if t.title.starts_with("Creating worktree") || t.title.starts_with("Created worktree")
            )));
        });
        let ix = session.read_with(cx, |c, _| {
            c.model
                .items
                .iter()
                .position(|i| matches!(i, ChatItem::Prepare(_)))
        });
        let at = |what: &str| format!("prepare-{}-{what}", ix.unwrap());
        let label = |id: String, cx: &mut VisualTestContext| crate::sidebar::tests::label(id, cx);
        assert_eq!(
            label(at("title"), cx).as_deref(),
            Some("Preparing worktree group-it")
        );
        assert_eq!(label(at("count"), cx).as_deref(), Some("1 of 1 done"));
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_add_step_shows_the_command_and_duration(cx: &mut TestAppContext) {
        let (workspace, cx, _root, _dir) =
            worktree_send(cx, fake_settings(""), "", None, "Show add");
        let session = one_session(&workspace, cx);
        let steps = prepared(&session, cx);
        assert_eq!(
            steps[0].title,
            "git worktree add .worktrees/show-add -b wai/show-add"
        );
        assert!(steps[0].code);
        assert_eq!(steps[0].state, StepState::Done);
        assert!(steps[0].meta.ends_with('s'), "{:?}", steps[0].meta);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_copy_step_copies_and_names_the_files(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "copy = [\"secret.env\"]\n",
            None,
            "Copy it",
        );
        let session = one_session(&workspace, cx);
        let steps = prepared(&session, cx);
        assert_eq!(steps[1].title, "Copied `secret.env`");
        assert_eq!(steps[1].state, StepState::Done);
        let copied = root.join(".worktrees/copy-it/secret.env");
        assert_eq!(std::fs::read_to_string(copied).unwrap(), "k=v");
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_approved_setup_runs_at_once(cx: &mut TestAppContext) {
        let command = "touch ready";
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("setup = \"{command}\"\n"),
            Some(command),
            "Run setup",
        );
        let session = one_session(&workspace, cx);
        assert!(root.join(".worktrees/run-setup/ready").exists());
        let steps = prepared(&session, cx);
        assert_eq!(steps[1].title, command);
        assert_eq!(steps[1].state, StepState::Done);
        assert!(!card_shown(cx), "an approved script asks nothing");
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_setup_step_spins_then_shows_its_duration(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let hold = tmp.path().join("hold");
        let command = format!("while [ ! -f {} ]; do sleep 0.05; done", hold.display());
        let (workspace, cx, _root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("setup = '{command}'\n"),
            Some(&command),
            "Spin it",
        );
        wait_until(cx, "the running step", |cx| {
            let chat = workspace.read_with(cx, |w, cx| {
                w.drafts.iter().find_map(|d| d.read(cx).starting.clone())
            });
            chat.is_some_and(|chat| {
                prepared(&chat, cx)
                    .get(1)
                    .is_some_and(|s| s.state == StepState::Running)
            })
        });
        std::fs::write(&hold, "").unwrap();
        let session = one_session(&workspace, cx);
        let step = prepared(&session, cx)[1].clone();
        assert_eq!(step.state, StepState::Done);
        assert!(step.meta.ends_with('s'), "{:?}", step.meta);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_failed_setup_shows_its_output_and_the_agent_starts(cx: &mut TestAppContext) {
        let command = "echo boom; exit 3";
        let (workspace, cx, _root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("setup = \"{command}\"\n"),
            Some(command),
            "Fail it",
        );
        let session = one_session(&workspace, cx);
        let step = prepared(&session, cx)[1].clone();
        assert_eq!(step.state, StepState::Failed);
        assert!(
            step.output.contains("Exited with code 3"),
            "{:?}",
            step.output
        );
        assert!(step.output.contains("boom"));
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_agent_starts_after_the_setup(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let hold = tmp.path().join("hold");
        let command = format!(
            "while [ ! -f {} ]; do sleep 0.05; done; touch ready",
            hold.display()
        );
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("setup = '{command}'\n"),
            Some(&command),
            "Order it",
        );
        let ready = root.join(".worktrees/order-it/ready");
        wait_until(cx, "the worktree", |_| {
            root.join(".worktrees/order-it").exists()
        });
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert!(!ready.exists());
        std::fs::write(&hold, "").unwrap();
        let session = one_session(&workspace, cx);
        assert!(ready.exists(), "the session landed before the setup ended");
        let steps = steps(&session, cx);
        assert!(
            steps.iter().any(|(t, _)| t.starts_with("Started")),
            "{steps:?}"
        );
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_no_config_gives_only_the_add_step(cx: &mut TestAppContext) {
        let (workspace, cx, _root, _dir) =
            worktree_send(cx, fake_settings(""), "", None, "Plain one");
        let session = one_session(&workspace, cx);
        assert_eq!(prepared(&session, cx).len(), 1);
        leave(&workspace, cx);
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn card_shown(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("script-run-once").is_some()
        })
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn wait_card(cx: &mut VisualTestContext) {
        wait_until(cx, "the script card", card_shown);
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn sessions(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, n: usize) {
        wait_until(cx, "the sessions", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == n)
        });
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn send_more(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        root: &Path,
        text: &str,
    ) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                // The watcher on the temp dir may have reloaded the settings from nothing.
                w.apply_settings(fake_settings(""), vec![], window, cx);
                w.open_draft("fake".into(), None, window, cx)
            })
        });
        let draft = workspace.read_with(cx, |w, _| w.drafts.last().unwrap().clone());
        draft.update(cx, |d, cx| d.set_folder(root.to_path_buf(), cx));
        wait_until(cx, "the repository", |cx| {
            draft.read_with(cx, |d, _| d.repo.is_some())
        });
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        cx.update(|window, cx| {
            draft.update(cx, |d, cx| {
                d.fail(None, super::InputContent::new(text), window, cx)
            });
            workspace.update(cx, |w, cx| w.send_draft(draft.clone(), window, cx));
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_unapproved_setup_shows_the_card(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "Ask first",
        );
        wait_card(cx);
        let title = "Run this project's setup script?";
        let label = |id: String, cx: &mut VisualTestContext| crate::sidebar::tests::label(id, cx);
        assert_eq!(
            label(format!("sheet-title-{title}"), cx).as_deref(),
            Some(title)
        );
        assert!(
            label(format!("sheet-body-{title}"), cx)
                .unwrap()
                .starts_with("The repository asks wai to run this in every new worktree.")
        );
        assert_eq!(
            label("script-block-head".into(), cx).as_deref(),
            Some(".wai/settings.toml")
        );
        assert!(
            label("script-block".into(), cx)
                .unwrap()
                .contains("setup = \"touch ready\"")
        );
        for button in ["script-dont-run", "script-always", "script-run-once"] {
            cx.update(|window, _| window.find(button));
        }
        let chat = workspace.read_with(cx, |w, cx| {
            w.drafts.iter().find_map(|d| d.read(cx).starting.clone())
        });
        let steps = prepared(&chat.unwrap(), cx);
        assert_eq!(steps[1].state, StepState::Waiting);
        assert_eq!(steps[1].meta, "Waiting for you");
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert!(!root.join(".worktrees/ask-first/ready").exists());
        let record = workspace.read_with(cx, |w, _| w.worktree_records.values().next().cloned());
        assert_eq!(
            record.unwrap().setup,
            Some(wai_settings::SetupState::Waiting)
        );
        click("script-run-once", cx);
        one_session(&workspace, cx);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_inspector_shows_the_worktree_while_it_is_prepared(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let hold = tmp.path().join("hold");
        let command = format!(
            "while [ ! -f {} ]; do sleep 0.05; done; touch ready",
            hold.display()
        );
        let (workspace, cx, _root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("copy = [\"secret.env\"]\nsetup = '{command}'\n"),
            None,
            "See it",
        );
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
        crate::workspace::tests::summary_beside(&workspace, cx);
        wait_card(cx);
        let said =
            |id: &'static str, cx: &mut VisualTestContext| crate::sidebar::tests::label(id, cx);
        let said_at = |id: (&'static str, usize), cx: &mut VisualTestContext| {
            crate::sidebar::tests::label(id, cx)
        };
        let agent = |cx: &mut VisualTestContext| {
            crate::sidebar::tests::label(("inspector-agent", 0usize), cx)
        };
        let waiting = |cx: &mut VisualTestContext| {
            said("inspector-worktree-setup", cx).as_deref() == Some("Setup, Waiting for you")
        };
        wait_until(cx, "the Worktree section", waiting);
        assert_eq!(
            said("inspector-worktree-branch", cx).as_deref(),
            Some("Branch, wai/see-it")
        );
        assert_eq!(
            said("inspector-worktree-path", cx).as_deref(),
            Some("Path, .worktrees/see-it")
        );
        assert_eq!(
            said("inspector-worktree-copied", cx).as_deref(),
            Some("Copied, 1 file")
        );
        assert_eq!(agent(cx).as_deref(), Some("fake, Starts after setup"));
        let clock = cx.update(|window, _| {
            window
                .find(("inspector-agent-clock", 0usize))
                .description()
                .map(str::to_string)
        });
        assert_eq!(clock.as_deref(), Some("Being prepared"));
        assert_eq!(
            said_at(("inspector-agent-time", 0usize), cx).as_deref(),
            Some("0:00")
        );
        click("script-run-once", cx);
        wait_until(cx, "the script running", |cx| {
            said("inspector-worktree-setup", cx).as_deref() == Some("Setup, Running")
        });
        assert_eq!(agent(cx).as_deref(), Some("fake, Starts after setup"));
        std::fs::write(&hold, "").unwrap();
        one_session(&workspace, cx);
        wait_until(cx, "the setup done", |cx| {
            said("inspector-worktree-setup", cx).as_deref() == Some("Setup, Done")
        });
        assert_ne!(agent(cx).as_deref(), Some("fake, Starts after setup"));
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_run_once_records_no_approval(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "Once only",
        );
        wait_card(cx);
        click("script-run-once", cx);
        one_session(&workspace, cx);
        assert!(root.join(".worktrees/once-only/ready").exists());
        let approved = workspace.read_with(cx, |w, _| {
            w.script_approved(&canonical(&root), "touch ready")
        });
        assert!(!approved);
        send_more(&workspace, cx, &root, "Again");
        wait_card(cx);
        click("script-dont-run", cx);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_always_run_records_and_skips_the_card_next_time(cx: &mut TestAppContext) {
        let (workspace, cx, root, dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "Always one",
        );
        wait_card(cx);
        click("script-always", cx);
        one_session(&workspace, cx);
        let approved = workspace.read_with(cx, |w, _| {
            w.script_approved(&canonical(&root), "touch ready")
        });
        assert!(approved);
        send_more(&workspace, cx, &root, "Always two");
        sessions(&workspace, cx, 2);
        assert!(root.join(".worktrees/always-two/ready").exists());
        // Another repository with the same command asks.
        let other = configured(&dir.path().join("other"), "setup = \"touch ready\"\n");
        send_more(&workspace, cx, &other, "Other repo");
        wait_card(cx);
        click("script-dont-run", cx);
        sessions(&workspace, cx, 3);
        // A changed command asks.
        std::fs::write(
            root.join(".wai/settings.toml"),
            "[worktree]\nsetup = \"touch changed\"\n",
        )
        .unwrap();
        send_more(&workspace, cx, &root, "Changed it");
        wait_card(cx);
        click("script-dont-run", cx);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_always_runs_a_waiting_card_of_the_same_command(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "First wait",
        );
        wait_card(cx);
        send_more(&workspace, cx, &root, "Second wait");
        wait_until(cx, "both worktrees", |_| {
            root.join(".worktrees/second-wait").exists()
        });
        wait_card(cx);
        click("script-always", cx);
        sessions(&workspace, cx, 2);
        for name in ["first-wait", "second-wait"] {
            assert!(root.join(".worktrees").join(name).join("ready").exists());
        }
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_dont_run_skips_and_asks_again(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "Skip it",
        );
        wait_card(cx);
        click("script-dont-run", cx);
        let session = one_session(&workspace, cx);
        assert!(!root.join(".worktrees/skip-it/ready").exists());
        assert_eq!(prepared(&session, cx)[1].state, StepState::Skipped);
        let record = workspace.read_with(cx, |w, _| w.worktree_records.values().next().cloned());
        assert_eq!(
            record.unwrap().setup,
            Some(wai_settings::SetupState::Skipped)
        );
        send_more(&workspace, cx, &root, "Skip again");
        wait_card(cx);
        click("script-dont-run", cx);
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_stop_during_setup_returns_to_the_draft(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let pid = tmp.path().join("pid");
        let command = format!("echo $$ > {}; exec sleep 30", pid.display());
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            &format!("setup = '{command}'\n"),
            Some(&command),
            "Stop it",
        );
        wait_until(cx, "the script", |_| pid.exists());
        let pid = std::fs::read_to_string(&pid).unwrap().trim().to_string();
        let alive = || {
            std::process::Command::new("kill")
                .args(["-0", &pid])
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(alive());
        cx.simulate_keystrokes("escape");
        wait_until(cx, "the script to end", |_| !alive());
        // The record says Running while the script runs, then Skipped.
        wait_until(cx, "the record", |cx| {
            workspace.read_with(cx, |w, _| {
                (w.worktree_records.values().next())
                    .is_some_and(|r| r.setup == Some(wai_settings::SetupState::Skipped))
            })
        });
        assert!(root.join(".worktrees/stop-it").exists());
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        leave(&workspace, cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_stop_while_the_card_waits_returns_to_the_draft(cx: &mut TestAppContext) {
        let (workspace, cx, root, _dir) = worktree_send(
            cx,
            fake_settings(""),
            "setup = \"touch ready\"\n",
            None,
            "Stop card",
        );
        wait_card(cx);
        // Its card has the filled button, so no other view's is.
        assert!(workspace.read_with(cx, |w, cx| w.card_waits(cx)));
        cx.simulate_keystrokes("escape");
        wait_until(cx, "the record", |cx| {
            workspace.read_with(cx, |w, _| {
                (w.worktree_records.values().next())
                    .is_some_and(|r| r.setup == Some(wai_settings::SetupState::Skipped))
            })
        });
        assert!(!workspace.read_with(cx, |w, cx| w.card_waits(cx)));
        let wt = root.join(".worktrees/stop-card");
        assert!(wt.exists() && !wt.join("ready").exists());
        assert!(!card_shown(cx));
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        leave(&workspace, cx);
    }

    /// Nothing typed can go out yet: the box's one button is Stop.
    #[gpui_kit::test]
    fn pending_chat_only_stops_while_starting(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        send_text(&workspace, cx);
        cx.simulate_input("more");
        let buttons = cx.update(|window, cx| {
            window.render_frame(cx);
            ["send", "stop"].map(|id| window.try_find(id).is_some())
        });
        assert_eq!(buttons, [false, true]);
        std::fs::write(&gate, "").unwrap();
        one_session(&workspace, cx);
    }

    #[gpui_kit::test]
    fn files_added_while_starting_go_back_to_the_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (own, added) = (tmp.path().join("draft.txt"), tmp.path().join("chat.txt"));
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        let draft = new_draft(&workspace, cx);
        cx.update(|window, cx| draft.update(cx, |d, cx| d.attach(&[own], window, cx)));
        type_and_send(cx, "build it");
        let chat = draft.read_with(cx, |d, _| d.starting.clone().expect("starting"));
        cx.update(|window, cx| chat.update(cx, |c, cx| c.attach(&[added], window, cx)));
        cx.simulate_keystrokes("escape");
        draft.read_with(cx, |d, cx| {
            assert_eq!(d.text(cx), "@draft.txt build it\n\n@chat.txt");
        });
        std::fs::write(&gate, "").unwrap();
    }

    #[gpui_kit::test]
    fn worktree_send_waits_for_the_repository(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = new_draft(&workspace, cx);
        cx.simulate_input("build it");
        draft.update(cx, |d, _| {
            d.worktree = true;
            d.repo = None;
        });
        draft.read_with(cx, |d, cx| assert!(!d.can_send(cx)));
    }

    #[gpui_kit::test]
    fn send_waits_while_a_worktree_is_created(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &root);
        cx.simulate_input("Fix it");
        draft.read_with(cx, |d, cx| assert!(d.can_send(cx)));
        draft.update(cx, |d, _| d.creating = true);
        draft.read_with(cx, |d, cx| assert!(!d.can_send(cx)));
        draft.update(cx, |d, cx| {
            d.creating = false;
            d.set_worktree(true, cx)
        });
        cx.simulate_keystrokes("enter");
        one_session(&workspace, cx);
        draft.read_with(cx, |d, _| assert!(!d.creating));
        leave(&workspace, cx);
    }

    #[gpui_kit::test]
    fn submodule_repo_disables_new_worktree(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = repo_with(&dir.path().join("r"), &[]);
        std::fs::write(root.join(".gitmodules"), "").unwrap();
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = repo_draft(&workspace, cx, &root);
        draft.update(cx, |d, cx| d.set_worktree(true, cx));
        draft.read_with(cx, |d, _| {
            assert_eq!(d.worktree_blocked(), Some(SUBMODULE_HINT));
            assert!(!d.worktree);
        });
    }

    #[gpui_kit::test]
    fn draft_mention_goes_to_the_extension_without_a_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let draft = new_draft(&workspace, cx);
        let bolota = crate::ext_host::ExtMention {
            ext: wai_ext::ExtId::new("wai-bichinho").unwrap(),
            id: "pet".into(),
            name: "Bolota".into(),
            ext_name: "Bichinho".into(),
            icon: None,
        };
        cx.update(|_, cx| cx.set_global(crate::chat::ExtMentions(vec![bolota])));

        cx.simulate_input("@Bolota oi");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let mentioned =
            workspace.read_with(cx, |w, cx| w.ext_host.read(cx).mentioned.borrow().clone());
        assert_eq!(
            mentioned,
            [(
                wai_ext::ExtId::new("wai-bichinho").unwrap(),
                "pet".to_string(),
                "oi".to_string()
            )]
        );
        draft.read_with(cx, |d, cx| assert_eq!(d.text(cx), ""));
        workspace.read_with(cx, |w, _| assert!(w.sessions.is_empty()));

        cx.simulate_input("@Bolota");
        cx.simulate_keystrokes("escape enter");
        draft.read_with(cx, |d, cx| assert_eq!(d.text(cx), "@Bolota"));
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.ext_host.read(cx).mentioned.borrow().len(), 1);
            assert!(w.sessions.is_empty());
        });
    }
}
