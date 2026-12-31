//! The sessions' life: start, resume, fork, snooze, archive, close, move to the terminal.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::{StyledExt as _, WindowExt as _, h_flex};
use gpui_kit::*;
use serde_json::json;
use wai_agent::{
    AgentError, AgentHandle, BrokerError, QuestionAnswer, SessionEvent, SessionStarted,
    SessionSummary, StopReason,
};
use wai_ext::{CommandSpec, ExtEvent, ExtId, HostEvent, PanelLocation, Reply};
use wai_project::FsChange;
use wai_settings::{Template, agent_label};

use super::projects::edited;
use super::{
    CHOOSE_AI, Dragged, DraggedSession, Pane, Workspace, seen_models, seen_modes, state_name,
};
use crate::agents::{AgentStatus, RegistryEvent};
use crate::app::{NewSession, ToggleDone};
use crate::appearance::fonts;
use crate::chat::model::ScriptKind;
use crate::chat::{ChatEvent, ChatSession, DraftView, TurnState, signed_out};
use crate::ext_host::ExtStatus;
use crate::ext_sessions;
use crate::git;
use crate::layout::{self, Slot, Zone};
use crate::lifecycle::{self, Lifecycle, unix_now};
use crate::notify::{self, NotifyKind, should_notify};
use crate::settings_view::Section;
use crate::sidebar::{self, canonical};
use crate::tools::Tool;
use crate::{aurora, campo};

/// Events kept per session id that is not open yet (see `Workspace::early`).
const EARLY_EVENTS: usize = 1_000;

/// What the terminal runs to open Claude Code session `id` again, or with no `resume` to start
/// it; the shell may be anywhere. `mcp` is the file `write_mcp_config` wrote: the chat's MCP
/// servers.
pub(crate) fn claude_command(cwd: &Path, id: &str, resume: bool, mcp: Option<&Path>) -> String {
    let flag = if resume { "--resume" } else { "--session-id" };
    let mut command = format!(
        "cd {} && claude {flag} {}",
        wai_agent::quote(cwd),
        wai_agent::quote(id)
    );
    if let Some(mcp) = mcp {
        // Last: `--mcp-config` takes every argument after it.
        command += &format!(" --mcp-config {}", wai_agent::quote(mcp));
    }
    command
}

/// Where `write_mcp_config` writes.
pub(crate) fn mcp_config_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("wai-mcp")
}

/// Writes `servers` into `dir` as Claude Code's `--mcp-config` for session `id`, readable only
/// by the user: the browser's token and the extensions' env stay off the screen and out of the
/// shell's history.
// ponytail: never removed, one small file per session that went to the terminal, rewritten each
// time it does; remove it with the session if the folder ever grows.
pub(crate) fn write_mcp_config(
    dir: &Path,
    id: &str,
    servers: &[wai_agent::McpServer],
) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let servers: serde_json::Map<String, serde_json::Value> = (servers.iter())
        .map(|s| {
            let env: serde_json::Map<String, serde_json::Value> = (s.env.iter())
                .map(|(k, v)| (k.clone(), v.clone().into()))
                .collect();
            let server = serde_json::json!({
                "command": s.command.to_string_lossy(),
                "args": s.args,
                "env": env,
            });
            (s.name.clone(), server)
        })
        .collect();
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(dir)?;
    let name: String = (id.chars())
        .filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c))
        .collect();
    let path = dir.join(format!("{name}.json"));
    let mut file = std::fs::File::options();
    file.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let text = serde_json::json!({ "mcpServers": servers }).to_string();
    file.open(&path)?.write_all(text.as_bytes())?;
    Ok(path)
}

/// `event/session_state` for `s`: its status and lifecycle.
fn session_state_event(s: &ChatSession) -> HostEvent {
    HostEvent::SessionState {
        agent: s.agent.clone(),
        session: s.id.clone(),
        state: state_name(s.status()).into(),
        lifecycle: lifecycle::name(&s.model.lifecycle).into(),
        snoozed_until: match s.model.lifecycle {
            Lifecycle::Snoozed { until, .. } if until != i64::MAX => Some(until),
            _ => None,
        },
    }
}

impl Workspace {
    /// Every other open session with `session`'s agent and id loses the id to it.
    fn claim(&self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        if id.is_empty() {
            return;
        }
        for other in &self.sessions {
            let same = {
                let o = other.read(cx);
                o.agent == agent && o.id == id
            };
            if same && other != session {
                other.update(cx, |o, cx| o.lose_id(cx));
            }
        }
    }

    pub(super) fn route(&mut self, event: &RegistryEvent, cx: &mut Context<Self>) {
        if self.route_hidden(event) {
            return;
        }
        match event {
            RegistryEvent::Session {
                agent,
                session,
                event,
            } => match self.session(agent, session, cx) {
                Some(s) => s.update(cx, |s, cx| s.handle_event(event, cx)),
                None if self.starting.get(agent).is_some_and(|n| *n > 0) => {
                    let early = (self.early)
                        .entry((agent.clone(), session.clone()))
                        .or_default();
                    if early.len() < EARLY_EVENTS {
                        early.push(event.clone());
                    }
                }
                None => {}
            },
            RegistryEvent::Permission { agent, request } => {
                match self.session(agent, &request.session, cx) {
                    Some(s) => s.update(cx, |s, cx| s.handle_permission(request.clone(), cx)),
                    None => self.unrouted(agent, cx, |h| h.answer_permission(request.id, None)),
                }
            }
            RegistryEvent::Question { agent, request } => {
                match self.session(agent, &request.session, cx) {
                    Some(s) => s.update(cx, |s, cx| s.handle_question(request.clone(), cx)),
                    None => self.unrouted(agent, cx, |h| {
                        h.answer_question(request.id, QuestionAnswer::Cancel)
                    }),
                }
            }
            RegistryEvent::TurnEnded {
                agent,
                session,
                reason,
            } => {
                self.ext_host.read(cx).broadcast(HostEvent::TurnEnded {
                    agent: agent.clone(),
                    session: session.clone(),
                    reason: stop_reason(reason),
                });
                if let Some(s) = self.session(agent, session, cx) {
                    s.update(cx, |s, cx| s.handle_turn_ended(reason, cx));
                }
                if !matches!(reason, StopReason::Other(r) if r == "auth_required") {
                    self.registry.update(cx, |r, cx| r.mark_ready(agent, cx));
                }
                self.refresh_history(cx);
            }
            // R7: carries no session id; the agent's sessions ignore ids they do not hold. R41:
            // ids restart at 1 per agent, so other agents' sessions never see it.
            RegistryEvent::PermissionResolved { agent, id } => {
                for s in &self.sessions {
                    if s.read(cx).agent == *agent {
                        s.update(cx, |s, cx| s.handle_permission_resolved(*id, cx));
                    }
                }
            }
            RegistryEvent::QuestionUnsupported { agent, session } => {
                if let Some(s) = self.session(agent, session, cx) {
                    s.update(cx, |s, cx| s.handle_question_unsupported(cx));
                }
            }
            RegistryEvent::QuestionResolved { agent, id } => {
                for s in &self.sessions {
                    if s.read(cx).agent == *agent {
                        s.update(cx, |s, cx| s.handle_question_resolved(*id, cx));
                    }
                }
            }
            RegistryEvent::StatusChanged(agent) => {
                match self.registry.read(cx).status(agent).cloned() {
                    Some(AgentStatus::Failed(error)) => {
                        for s in &self.sessions {
                            if s.read(cx).agent == *agent {
                                s.update(cx, |s, cx| s.handle_agent_exited(&error, cx));
                            }
                        }
                    }
                    Some(AgentStatus::Ready(_)) => self.refresh_history(cx),
                    _ => {}
                }
                // The AI rows show the status; empty panes, the default agent's problem.
                self.sync_settings_view(cx);
                cx.notify();
            }
        }
    }

    /// HOST-02: item `ix` of `session` changed; extensions hear of it within `FLUSH_GAP`.
    fn feed_session(&mut self, session: &Entity<ChatSession>, ix: usize, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        let Some(wait) = self.feed.mark(session.entity_id(), ix, now) else {
            return;
        };
        let session = session.downgrade();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                let id = session.entity_id();
                let changed = this.feed.flush(&id, std::time::Instant::now());
                match session.upgrade().filter(|s| this.sessions.contains(s)) {
                    Some(s) => {
                        let update = ext_sessions::session_update(s.read(cx), changed);
                        this.ext_host.read(cx).broadcast(update);
                    }
                    None => this.feed.forget(&id),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Cancels a request no open session can show, so the agent's turn goes on. A dead agent's
    /// requests died with it (and `handle` would respawn it).
    fn unrouted(
        &mut self,
        agent: &str,
        cx: &mut Context<Self>,
        cancel: impl FnOnce(&AgentHandle) -> Result<(), BrokerError>,
    ) {
        if matches!(
            self.registry.read(cx).status(agent),
            Some(AgentStatus::Failed(_))
        ) {
            return;
        }
        if let Some(handle) = self.registry.update(cx, |r, cx| r.handle(agent, cx)) {
            cancel(&handle).ok();
        }
    }

    /// Joins the open list; the sidebar follows its status and title. While the window is in the
    /// background, the session notifies when it needs the user or finishes a turn.
    fn add_session(
        &mut self,
        session: Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let processing = self.settings.conversation.processing;
        let owner = cx.weak_entity();
        let gh = self.gh.clone();
        session.update(cx, |s, cx| {
            if let Some(sc) = &s.source_control {
                sc.update(cx, |sc, _| {
                    sc.owner = Some(owner.clone());
                    sc.gh = gh.clone();
                });
            }
            s.owner = Some(owner);
            s.gh = gh;
            s.set_processing(processing, cx)
        });
        cx.subscribe_in(&session, window, |this, session, event, window, cx| {
            match event {
                // Its pane keeps the notice; the next launch does not try again.
                ChatEvent::RestoreFailed => {
                    this.sessions.retain(|s| s != session);
                    this.sync_review(cx);
                    this.hidden.remove(&session.entity_id());
                    this.opened.remove(&session.entity_id());
                    this.ungroup(&session.read(cx).id);
                    this.sync_agents(cx);
                    this.save_state(cx);
                }
                ChatEvent::Bound => return this.claim(session, cx),
                ChatEvent::ContinueInChat => return this.continue_in_chat(session, window, cx),
                ChatEvent::Mention { ext, id, text } => {
                    let s = session.read(cx);
                    let bound = (!s.id.is_empty()).then_some(s.id.as_str());
                    let host = this.ext_host.read(cx);
                    return host.mention_message(ext, id, text, Some(&s.agent), bound);
                }
                ChatEvent::Tool(tool) => {
                    // The click may be the one that brings the session to the front.
                    this.show(session.clone(), true, window, cx);
                    return this.toggle_tool(*tool, window, cx);
                }
                ChatEvent::ContextChanged => {
                    let s = session.read(cx);
                    if s.long_context {
                        this.long_context.insert(s.id.clone());
                    } else {
                        this.long_context.remove(&s.id);
                    }
                    return this.save_state(cx);
                }
                ChatEvent::RateLimit(r) => return this.set_rate_limit(r.clone(), cx),
                ChatEvent::OpenFile { path, line } => {
                    return this.open_file(path.clone(), Some(*line), window, cx);
                }
                ChatEvent::TurnEnded(_) => {
                    this.send_held(session, window, cx);
                    this.settle(session, window, cx);
                    let settle =
                        session.read(cx).settle_at_end && Self::can_be_done(session.read(cx));
                    if settle {
                        session.update(cx, |s, _| s.settle_at_end = false);
                        this.mark_done(session, window, cx);
                    }
                    let review = this.review().cloned();
                    let review = review.filter(|r| r.read(cx).session() == Some(session));
                    // Off screen nothing shows it: it is read when it comes back.
                    let shown = this.panes.iter().any(|p| p.session() == Some(session));
                    if (shown || review.is_some())
                        && let Some(sc) = session.read(cx).source_control.clone()
                    {
                        sc.update(cx, |sc, cx| sc.refresh(cx));
                    }
                    if let Some(review) = review {
                        review.update(cx, |review, cx| review.refresh(cx));
                    }
                }
                // The watcher may not see it (a file outside the project): tell the tabs now. A
                // tab the watcher reached first finds its stamp current and does nothing.
                ChatEvent::Reverted(path) => {
                    let changed = [FsChange::Changed(vec![path.clone()])];
                    return this.disk_changed(&changed, window, cx);
                }
                ChatEvent::OpenOutput { tool, text } => {
                    let session = session.read(cx).id.clone();
                    return this.open_output(&session, tool, text.clone(), window, cx);
                }
                ChatEvent::Hide => {
                    let pane = this.panes.iter().position(|p| p.session() == Some(session));
                    if let Some(ix) = pane {
                        this.close_pane(ix, window, cx);
                    }
                    return;
                }
                ChatEvent::Clear => return this.clear_session(session, window, cx),
                ChatEvent::StateChanged => {
                    let event = session_state_event(session.read(cx));
                    this.ext_host.read(cx).broadcast(event);
                }
                ChatEvent::LifecycleChanged => {
                    let event = session_state_event(session.read(cx));
                    this.ext_host.read(cx).broadcast(event);
                    this.save_state(cx);
                    return cx.notify();
                }
                ChatEvent::ItemsChanged(ix) => return this.feed_session(session, *ix, cx),
                // The sidebar's subagent rows follow; a text or tool chunk never gets here.
                ChatEvent::SubagentsChanged => return cx.notify(),
                ChatEvent::PrChanged => {
                    let s = session.read(cx);
                    let (id, now) = (session.entity_id(), s.pr.as_ref().map(crate::pr::ext_json));
                    let before = this.pr_watch.told.get(&id);
                    if now.as_ref() != before {
                        let event = HostEvent::SessionPr {
                            agent: s.agent.clone(),
                            session: s.id.clone(),
                            pr: now.clone().unwrap_or_default(),
                        };
                        this.ext_host.read(cx).broadcast(event);
                        match now {
                            Some(now) => this.pr_watch.told.insert(id, now),
                            None => this.pr_watch.told.remove(&id),
                        };
                    }
                    return this.save_state(cx);
                }
                ChatEvent::CommentsChanged => return this.save_state(cx),
                ChatEvent::TitleChanged => this.save_state(cx),
                ChatEvent::PermissionAsked(_)
                | ChatEvent::PermissionAnswered { .. }
                | ChatEvent::QuestionAsked(_)
                | ChatEvent::QuestionAnswered { .. } => {
                    if let Some(event) = ext_sessions::card_event(event, session.read(cx)) {
                        this.ext_host.read(cx).broadcast(event);
                    }
                    // The list shows what is asked under the session's row.
                    return cx.notify();
                }
                _ => {}
            }
            let model = &session.read(cx).model;
            if !this.is_hidden(session)
                && let Some(kind) = should_notify(event, &model.state, window.is_window_active())
            {
                let (title, body) = notify::message(kind, model);
                notify::notify(&title, &body);
            }
            // Settings covers the list: a session that needs the user says so in a toast.
            if this.settings_view.is_some()
                && !this.is_hidden(session)
                && matches!(event, ChatEvent::StateChanged)
                && model.state == TurnState::NeedsYou
            {
                let (title, body) = notify::message(NotifyKind::NeedsYou, model);
                let (back, asks) = (cx.entity().downgrade(), session.downgrade());
                let notice =
                    campo::toast::needs_you(title, cx)
                        .message(body)
                        .below(move |_, _, cx| {
                            let (back, asks) = (back.clone(), asks.clone());
                            let notice = cx.entity();
                            Button::new("needs-you-open").label("Open").on_click(
                                move |_, window, cx| {
                                    notice.update(cx, |n, cx| n.dismiss(window, cx));
                                    back.update(cx, |w, cx| {
                                        w.close_settings(window, cx);
                                        if let Some(session) = asks.upgrade() {
                                            w.show(session, false, window, cx);
                                        }
                                    })
                                    .ok();
                                },
                            )
                        });
                window.push_notification(notice, cx);
            }
            cx.notify();
        })
        .detach();
        if session.read(cx).head.is_none() {
            let cwd = session.read(cx).cwd.clone();
            let head = cx.background_spawn(async move { git::head(&cwd) });
            let target = session.clone();
            cx.spawn(async move |_, cx| {
                let head = head.await;
                target.update(cx, |s, cx| {
                    s.set_home(head, cx);
                    cx.notify();
                });
            })
            .detach();
        }
        self.claim(&session, cx);
        self.sessions.push(session);
        self.sync_agents(cx);
        self.sync_drafts(cx);
    }

    /// A started session joins the Open list: its early events replay, `model` (else the
    /// settings' model for its agent) applies, and the models its agent reported are kept.
    pub(crate) fn land(
        &mut self,
        session: Entity<ChatSession>,
        early: Vec<SessionEvent>,
        model: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let agent = session.read(cx).agent.clone();
        session.update(cx, |s, cx| early.iter().for_each(|e| s.handle_event(e, cx)));
        let seen = seen_models(&session.read(cx).model.config);
        if !seen.is_empty() {
            self.models_seen.insert(agent.clone(), seen);
            self.sync_settings_view(cx);
        }
        if let Some(seen) = seen_modes(session.read(cx)) {
            self.modes_seen.insert(agent.clone(), seen);
        }
        if let Some(model) = model.or_else(|| self.settings.models.get(&agent).cloned()) {
            session.update(cx, |s, cx| s.apply_default_model(&model, cx));
        }
        self.add_session(session, window, cx);
        self.refresh_history(cx);
    }

    /// A draft row's ×: discards `draft`, after asking when it holds text or files.
    pub(crate) fn close_draft(
        &mut self,
        draft: &Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = draft.read(cx);
        if d.text(cx).is_empty() {
            return self.discard_draft(draft, window, cx);
        }
        let draft = draft.clone();
        self.confirm(
            "Discard this draft?".into(),
            "What you typed is lost.",
            "Discard",
            move |this, window, cx| this.discard_draft(&draft, window, cx),
            window,
            cx,
        );
    }

    pub(crate) fn discard_draft(
        &mut self,
        draft: &Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drafts.retain(|d| d != draft);
        // A send in flight ends: its session is closed in the agent when it answers.
        draft.update(cx, |d, _| d.starting = None);
        self.drop_hidden(|p| p.draft() == Some(draft));
        match self.panes.iter().position(|p| p.draft() == Some(draft)) {
            Some(ix) => self.drop_pane(ix, window, cx),
            None => cx.notify(),
        }
    }

    /// Opens a history row, after asking when a Claude conversation is open elsewhere.
    pub fn resume(
        &mut self,
        summary: &SessionSummary,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = summary.clone();
        self.check_elsewhere(
            summary,
            move |w, window, cx| w.resume_now(&row, side, window, cx),
            window,
            cx,
        );
    }

    /// Opens a history row: the open session with that id, else a new one that loads it.
    pub(crate) fn resume_now(
        &mut self,
        summary: &SessionSummary,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, fresh)) = self.resumed(summary, window, cx) else {
            return;
        };
        self.show(session.clone(), side, window, cx);
        if fresh {
            session.update(cx, |s, cx| s.load(false, window, cx));
        }
    }

    /// A history row's session: the open one with its id, else a new one titled like the row,
    /// which is `fresh`: it loads once its caller has put it in a pane.
    fn resumed(
        &mut self,
        summary: &SessionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Entity<ChatSession>, bool)> {
        let agent = self.default_agent()?;
        if let Some(session) = self.session(&agent, &summary.id, cx) {
            return Some((session, false));
        }
        let (id, cwd) = (summary.id.clone(), summary.cwd.clone());
        let session = self.loading_session(agent, id, cwd, window, cx)?;
        session.update(cx, |s, _| s.model.title = summary.title.clone());
        Some((session, true))
    }

    /// R89–R92: `dragged` lands on pane `ix`'s `zone` (`layout::place`) and its pane takes the
    /// focus. A session it replaces stays open, in no pane; a History row resumes as a click on
    /// it does.
    pub(super) fn drop_session(
        &mut self,
        dragged: &DraggedSession,
        ix: usize,
        zone: Zone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The panes may have changed since the zones drew.
        if ix >= self.panes.len() {
            return;
        }
        let (session, draft, fresh) = match &dragged.source {
            Dragged::Open(open) if self.sessions.contains(open) => {
                (Some(open.clone()), None, false)
            }
            Dragged::Draft(d) if self.drafts.contains(d) => (None, Some(d.clone()), false),
            Dragged::Open(_) | Dragged::Draft(_) => return,
            Dragged::History(row) => match self.resumed(row, window, cx) {
                Some((resumed, fresh)) => (Some(resumed), None, fresh),
                None => return,
            },
        };
        let holds = |p: &Pane| match (&session, &draft) {
            (Some(session), _) => p.session() == Some(session),
            (_, Some(draft)) => p.draft() == Some(draft),
            _ => false,
        };
        let from = self.panes.iter().position(holds);
        // Dragged from another place, the panes only showed for the drop.
        self.enter_project(cx);
        // A row of another project's History: it opens in its own tab, beside what is there.
        if let Some(session) = session.as_ref().filter(|_| from.is_none())
            && !self.in_tab(session, cx)
        {
            self.show(session.clone(), true, window, cx);
            if fresh {
                session.update(cx, |s, cx| s.load(false, window, cx));
            }
            return;
        }
        if draft.is_some() {
            self.drop_hidden(holds);
        }
        let empty = matches!(self.panes[ix], Pane::Empty(_));
        let locked = !edited([&self.panes[ix]], cx).is_empty();
        if let Some(slots) = layout::place(self.panes.len(), from, ix, zone, empty, locked) {
            let mut old: Vec<_> = self.panes.drain(..).map(Some).collect();
            self.panes = (slots.into_iter())
                .map(|slot| match slot {
                    Slot::Old(ix) => old[ix].take().expect("each pane lands once"),
                    Slot::Dropped => match (&session, &draft) {
                        (Some(session), _) => Pane::Session(session.clone()),
                        (_, Some(draft)) => Pane::Draft(draft.clone()),
                        _ => unreachable!("a dropped pane is a session or a draft"),
                    },
                })
                .collect();
            if let Some(session) = &session {
                self.adopt(session, cx);
            }
            self.save_state(cx);
        }
        let shown = self.panes.iter().position(holds);
        if let Some(ix) = shown {
            self.focus_pane(ix, window, cx);
            self.follow_session(window, cx);
        }
        if let (true, Some(session)) = (fresh, &session) {
            session.update(cx, |s, cx| s.load(false, window, cx));
        }
    }

    /// What a drop of `dragged` on pane `ix`'s `zone` gives it (`layout::landing`); nothing over
    /// its own pane, where a drop changes nothing.
    fn landing(&self, dragged: &DraggedSession, ix: usize, zone: Zone, cx: &App) -> Option<Zone> {
        let session = match &dragged.source {
            Dragged::Open(session) => Some(session.clone()),
            Dragged::History(row) => self
                .default_agent()
                .and_then(|agent| self.session(&agent, &row.id, cx)),
            Dragged::Draft(_) => None,
        };
        let from = match &dragged.source {
            Dragged::Draft(draft) => (self.panes.iter()).position(|p| p.draft() == Some(draft)),
            _ => session.and_then(|s| self.panes.iter().position(|p| p.session() == Some(&s))),
        };
        let empty = matches!(self.panes.get(ix)?, Pane::Empty(_));
        let locked = !edited([&self.panes[ix]], cx).is_empty();
        layout::landing(self.panes.len(), from, ix, zone, empty, locked)
    }

    /// R89: while something is dragged, pane `ix`'s left and right quarters and its middle. The
    /// part of the pane the session would take is lit while it is over them.
    pub(super) fn drop_zones(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let lit = self.drop_at.filter(|(at, _)| *at == ix).map(|(_, zone)| {
            let place = div().id("drop-target").absolute().top_0().h_full();
            let place = match zone {
                Zone::Left => place.left_0().w(relative(0.5)),
                Zone::Center => place.left_0().w_full(),
                Zone::Right => place.right_0().w(relative(0.5)),
            };
            place
                .refine_style(&aurora::drop_target(StyleRefinement::default(), cx))
                // Registers the id so tests can find it.
                .test_support()
        });
        let zone = |zone: Zone| {
            div().h_full().on_drop(cx.listener(
                move |this, dragged: &DraggedSession, window, cx| match &dragged.source {
                    Dragged::History(row) => {
                        let dragged = dragged.clone();
                        this.check_elsewhere(
                            row,
                            move |w, window, cx| w.drop_session(&dragged, ix, zone, window, cx),
                            window,
                            cx,
                        )
                    }
                    _ => this.drop_session(dragged, ix, zone, window, cx),
                },
            ))
        };
        h_flex()
            .absolute()
            .inset_0()
            // Every pane hears every move: the one under the pointer lights, the one it left goes
            // out.
            .on_drag_move(
                cx.listener(move |this, e: &DragMoveEvent<DraggedSession>, _, cx| {
                    let zone = match (e.event.position.x - e.bounds.left()) / e.bounds.size.width {
                        ..0.25 => Zone::Left,
                        ..0.75 => Zone::Center,
                        _ => Zone::Right,
                    };
                    let over = e.bounds.contains(&e.event.position);
                    let at = over.then(|| this.landing(e.drag(cx), ix, zone, cx));
                    let at = at.flatten().map(|zone| (ix, zone));
                    let mine = over || this.drop_at.is_some_and(|(at, _)| at == ix);
                    if mine && this.drop_at != at {
                        this.drop_at = at;
                        cx.notify();
                    }
                }),
            )
            .children(lit)
            .child(zone(Zone::Left).w(relative(0.25)))
            .child(zone(Zone::Center).flex_1())
            .child(zone(Zone::Right).w(relative(0.25)))
    }

    /// Whether `agent` advertised `session/fork` and `session/load` (a fork loads to replay).
    pub(crate) fn can_fork(&self, agent: &str, cx: &App) -> bool {
        matches!(
            self.registry.read(cx).status(agent),
            Some(AgentStatus::Ready(caps)) if caps.fork && caps.load_session
        )
    }

    /// Copies session `id` into a new one that opens in a new pane to the side (the focused
    /// pane at `MAX_PANES`). It is titled like its source plus " (fork)" until the agent sends
    /// one. The fork's history comes from loading it, so it is routed before that load starts.
    pub fn fork(
        &mut self,
        agent: String,
        id: String,
        title: Option<String>,
        cwd: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            return;
        };
        let mut mcp = self.registry.read(cx).mcp_servers();
        let token = crate::browser::token();
        crate::browser::with_browser(&mut mcp, &token, cx);
        crate::agent_tools::with_tools(&mut mcp, &token, cx);
        let title = title.map(|t| format!("{t} (fork)"));
        let long = self.long_context.contains(&id);
        let asked = self.tabs.shown().map(|tab| tab.folder.clone());
        cx.spawn_in(window, async move |this, cx| {
            let meta = crate::chat::context_meta(long);
            let forked = handle.fork_session(id, cwd.clone(), mcp, meta).await;
            this.update_in(cx, |this, window, cx| match forked {
                Ok(started) => {
                    if long {
                        this.long_context.insert(started.id.clone());
                    }
                    let Some(session) = this.loading_session(agent, started.id, cwd, window, cx)
                    else {
                        return;
                    };
                    session.update(cx, |s, _| {
                        s.model.title = title;
                        s.browser_token = token;
                    });
                    // They went to another project meanwhile: it waits in its own.
                    match this.tabs.shown().map(|tab| &tab.folder) == asked.as_ref() {
                        true => this.show(session.clone(), true, window, cx),
                        false => this.give_tab(&session, cx),
                    }
                    session.update(cx, |s, cx| s.load(false, window, cx));
                    this.save_state(cx);
                }
                Err(e) => window.push_notification(
                    campo::toast::fail(fork_failure(&e), cx).autohide(false),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    /// A session about to load, in the open list and in no pane yet. Routed before it loads:
    /// the agent replays the conversation before it answers. `None` when no agent has that name
    /// in the settings.
    pub(crate) fn loading_session(
        &mut self,
        agent: String,
        id: String,
        cwd: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<ChatSession>> {
        let handle = self.registry.update(cx, |r, cx| r.handle(&agent, cx))?;
        let long = self.long_context.contains(&id);
        let started = SessionStarted {
            id,
            modes: Vec::new(),
            current_mode: None,
            config: Vec::new(),
        };
        let registry = self.registry.downgrade();
        let session = cx.new(|cx| {
            let mut s = ChatSession::new(agent, started, cwd, handle, registry, window, cx);
            s.long_context = long;
            s
        });
        self.add_session(session.clone(), window, cx);
        Some(session)
    }

    /// Opens a draft of a session with the default agent in the focused pane (beside the editor
    /// pane, see `session_pane`). Nothing starts until the draft is sent.
    pub(crate) fn new_session(
        &mut self,
        _: &NewSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.default_agent() else {
            return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
        };
        self.close_settings(window, cx);
        self.open_draft(agent, None, window, cx)
    }

    /// The user's and the project's templates, then the enabled extensions'.
    pub(crate) fn all_templates(&self, cx: &App) -> Vec<Template> {
        let extensions = self.ext_host.read(cx).templates().cloned();
        self.templates.iter().cloned().chain(extensions).collect()
    }

    /// `new_session` for template `ix`: its agent (the default one if it names none), its prompt
    /// pre-filled and not sent. An agent the settings do not define is an error in the pane.
    pub(crate) fn start_template(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(template) = self.all_templates(cx).get(ix).cloned() else {
            return;
        };
        let Some(agent) = template.agent.clone().or_else(|| self.default_agent()) else {
            return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
        };
        if !self.registry.read(cx).knows(&agent) {
            let pane = self.session_pane();
            if matches!(self.panes[pane], Pane::Preparing { .. }) {
                return;
            }
            self.enter_project(cx);
            self.panes[pane] = Pane::Empty(Some(format!(
                "Template \"{}\" uses unknown agent \"{agent}\"",
                template.name
            )));
            return cx.notify();
        }
        self.open_draft(agent, Some(template.prompt), window, cx)
    }

    /// A palette command: a prompt-only one starts a session with its prompt pre-filled, the
    /// others go to the extension's process as `command/run`.
    pub(crate) fn run_ext_command(
        &mut self,
        ext: &ExtId,
        command: CommandSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command.prompt {
            Some(prompt) => {
                let Some(agent) = self.default_agent() else {
                    return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
                };
                self.open_draft(agent, Some(prompt), window, cx)
            }
            None => self.ext_host.read(cx).run_command(ext, &command.id),
        }
    }

    /// `sessions/list`: one entry per open session.
    pub(crate) fn listed_sessions(&self, cx: &gpui_kit::App) -> Vec<serde_json::Value> {
        (self.sessions.iter())
            .map(|session| {
                let hidden = self.is_hidden(session);
                let s = session.read(cx);
                let mut entry = json!({
                    "agent": s.agent,
                    "session": s.id,
                    "title": s.model.named_title(),
                    "state": state_name(s.status()),
                    "hidden": hidden,
                    "lifecycle": lifecycle::name(&s.model.lifecycle),
                });
                // Until Checks Finish has no time: `pr.checks` says what it waits on.
                if let Lifecycle::Snoozed { until, .. } = s.model.lifecycle
                    && until != i64::MAX
                {
                    entry["snoozed_until"] = json!(until);
                }
                if let Some(pr) = &s.pr {
                    entry["pr"] = crate::pr::ext_json(pr);
                }
                entry
            })
            .collect()
    }

    /// R51: an extension's session request, already checked against its permissions.
    pub(super) fn session_call(
        &mut self,
        ext: ExtId,
        call: ExtEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match call {
            ExtEvent::ListSessions { reply } => reply.send(Ok(self.listed_sessions(cx).into())),
            ExtEvent::OpenSession {
                agent,
                prompt,
                send,
                background,
                reply,
            } => {
                let Some(agent) = agent.or_else(|| self.default_agent()) else {
                    return reply.send(Err("No default AI is chosen".into()));
                };
                if !self.registry.read(cx).knows(&agent) {
                    return reply.send(Err(format!("No agent named {agent}")));
                }
                self.start_session(
                    agent,
                    prompt,
                    send,
                    Some((ext, Some(reply), background)),
                    window,
                    cx,
                );
            }
            ExtEvent::Prompt {
                agent,
                session,
                text,
            } => {
                let sent = (self.session(&agent, &session, cx))
                    .is_some_and(|s| s.update(cx, |s, cx| s.prompt_text(&text, window, cx)));
                if !sent {
                    eprintln!("wai: an extension's prompt for {agent} {session} was dropped");
                }
            }
            ExtEvent::ReadSession {
                agent,
                session,
                from,
                limit,
                reply,
            } => reply.send(self.read_session(&agent, &session, from, limit, cx)),
            ExtEvent::CancelSession {
                agent,
                session,
                reply,
            } => reply.send(self.cancel_session(&agent, &session, cx)),
            ExtEvent::ShowSession {
                agent,
                session,
                reply,
            } => match self.session(&agent, &session, cx) {
                Some(s) => {
                    if self.hidden.remove(&s.entity_id()).is_some() {
                        self.sync_agents(cx);
                        self.save_state(cx);
                    }
                    self.show(s, false, window, cx);
                    reply.send(Ok(serde_json::Value::Null));
                }
                None => reply.send(Err(format!("No session {agent} {session}"))),
            },
            ExtEvent::CloseSession {
                agent,
                session,
                reply,
            } => reply.send(self.close_hidden(&ext, &agent, &session, window, cx)),
            ExtEvent::HideSession {
                agent,
                session,
                reply,
            } => reply.send(self.hide_session(&ext, &agent, &session, window, cx)),
            ExtEvent::AnswerPermission {
                agent,
                session,
                request,
                option,
                reply,
            } => reply.send(self.answer_permission(&agent, &session, request, &option, cx)),
            ExtEvent::AnswerQuestion {
                agent,
                session,
                request,
                answer,
                values,
                reply,
            } => reply.send(self.answer_question(&agent, &session, request, &answer, values, cx)),
            ExtEvent::OpenPanel {
                ext: owner,
                panel,
                reply,
            } => {
                let owner = match owner.as_deref().map(ExtId::new) {
                    None => Some(ext.clone()),
                    Some(id) => id.ok(),
                };
                let host = self.ext_host.read(cx);
                let Some(p) = owner.and_then(|owner| host.panel_of(&owner, &panel)) else {
                    return reply.send(Err(format!("No panel named {panel}")));
                };
                // A docked panel is always on screen.
                let (view, location) = (p.view.clone(), p.location);
                match location {
                    PanelLocation::Main => self.open_panel(view, false, window, cx),
                    PanelLocation::Sidebar => {
                        self.show_tool(Tool::Ext(view.entity_id()), window, cx)
                    }
                    PanelLocation::Prompt
                    | PanelLocation::PromptSide
                    | PanelLocation::SidebarFoot => {}
                }
                reply.send(Ok(serde_json::Value::Null));
            }
            ExtEvent::ListExtensions { reply } => {
                let installed = self.extensions(window, cx).read(cx).store().list();
                let host = self.ext_host.read(cx);
                let list = installed.iter().map(|i| {
                    let id = &i.manifest.id;
                    let (status, error) = match host.status(id) {
                        None => (None, None),
                        Some(ExtStatus::Starting) => (Some("starting"), None),
                        Some(ExtStatus::Ready) => (Some("ready"), None),
                        Some(ExtStatus::Failed(e)) => (Some("failed"), Some(e)),
                        Some(ExtStatus::Crashed(e)) => (Some("crashed"), Some(e)),
                    };
                    let panels = (host.panels().iter())
                        .filter(|p| p.ext == *id)
                        .map(|p| json!({"id": p.id, "title": p.title}))
                        .collect::<Vec<_>>();
                    json!({
                        "id": id.as_str(),
                        "name": i.manifest.name,
                        "version": i.manifest.version,
                        "enabled": i.enabled,
                        "status": status,
                        "error": error,
                        "panels": panels,
                    })
                });
                reply.send(Ok(list.collect()))
            }
            ExtEvent::ShowExtension { ext: target, reply } => {
                let Ok(id) = ExtId::new(&target) else {
                    return reply.send(Err(format!("No extension {target}")));
                };
                let view = self.show_extensions(window, cx);
                let installed = view.read(cx).store().list();
                let spec = match installed.iter().any(|i| i.manifest.id == id) {
                    true => target,
                    // The user installs it from its listing, through the consent sheet.
                    false => format!("{target}@available"),
                };
                view.update(cx, |view, cx| view.pick(&spec, cx));
                reply.send(Ok(serde_json::Value::Null))
            }
            ExtEvent::EnableExtension {
                ext: target,
                enabled,
                reply,
            } => {
                let Ok(id) = ExtId::new(&target) else {
                    return reply.send(Err(format!("No extension {target}")));
                };
                if id == ext {
                    return reply.send(Err("An extension cannot turn itself on or off".into()));
                }
                let view = self.extensions(window, cx);
                let changed = view.update(cx, |view, cx| view.enable(&id, enabled, cx));
                reply.send(
                    changed
                        .map(|()| serde_json::Value::Null)
                        .map_err(|e| e.to_string()),
                )
            }
            _ => {}
        }
    }

    /// The open session `agent` `session`, else the error an extension gets (HOST-03).
    fn open_session(
        &self,
        agent: &str,
        session: &str,
        cx: &App,
    ) -> Result<Entity<ChatSession>, String> {
        (self.session(agent, session, cx))
            .ok_or_else(|| format!("No open session {agent} {session}"))
    }

    /// `sessions/read`: a page of the session's transcript (HOST-01).
    pub(crate) fn read_session(
        &self,
        agent: &str,
        session: &str,
        from: Option<usize>,
        limit: Option<usize>,
        cx: &App,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?.read(cx);
        // ponytail: no load on read, or a reader of every session (the Familiar's dream) would
        // load them all; it keeps its place on an error.
        if session.unloaded {
            return Err(format!(
                "Session {agent} {} is not loaded yet: it loads when shown or prompted",
                session.id
            ));
        }
        let items = ext_sessions::transcript(&session.model);
        Ok(ext_sessions::page(&items, from, limit))
    }

    /// `sessions/cancel`: as wai's Stop (HOST-08).
    pub(super) fn cancel_session(
        &self,
        agent: &str,
        session: &str,
        cx: &App,
    ) -> Result<serde_json::Value, String> {
        self.open_session(agent, session, cx)?.read(cx).stop();
        Ok(serde_json::Value::Null)
    }

    /// `sessions/close`: ends a hidden, idle session `ext` opened.
    fn close_hidden(
        &mut self,
        ext: &ExtId,
        agent: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let Some(s) = self.session(agent, session, cx) else {
            return Err(format!("No session {agent} {session}"));
        };
        match self.hidden.get(&s.entity_id()) {
            Some(opener) if opener != ext => Err(format!(
                "Session {agent} {session} was not opened by {}",
                ext.as_str()
            )),
            None => Err(format!("Session {agent} {session} is not hidden")),
            Some(_) if s.read(cx).busy() => Err(format!("Session {agent} {session} is busy")),
            Some(_) => {
                self.archive_session(&s, window, cx);
                Ok(serde_json::Value::Null)
            }
        }
    }

    /// `sessions/hide`: hides again a session `ext` opened in the background, as before its
    /// `sessions/show`. It keeps running; its pane and its page's pane close (the page comes back
    /// with the session).
    fn hide_session(
        &mut self,
        ext: &ExtId,
        agent: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let Some(s) = self.session(agent, session, cx) else {
            return Err(format!("No session {agent} {session}"));
        };
        let id = s.entity_id();
        if self.opened.get(&id) != Some(ext) {
            return Err(format!(
                "Session {agent} {session} was not opened by {}",
                ext.as_str()
            ));
        }
        if self.hidden.insert(id, ext.clone()).is_some() {
            return Ok(serde_json::Value::Null);
        }
        self.stacked.remove(&id);
        let browser = self.browsers.get(&id).cloned();
        let page = |p: &Pane| matches!(p, Pane::Browser(b) if Some(b) == browser.as_ref());
        self.drop_hidden(|p| p.session() == Some(&s) || page(p));
        if let Some(ix) = self.panes.iter().position(page) {
            self.drop_pane(ix, window, cx);
        }
        match self.panes.iter().position(|p| p.session() == Some(&s)) {
            Some(ix) => self.close_pane(ix, window, cx),
            None => {
                self.save_state(cx);
                cx.notify();
            }
        }
        self.sync_agents(cx);
        Ok(serde_json::Value::Null)
    }

    /// `permission/answer`, as a click on the option: the first answer wins (HOST-05, HOST-07).
    pub(super) fn answer_permission(
        &mut self,
        agent: &str,
        session: &str,
        request: u64,
        option: &str,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?;
        let pending = ext_sessions::waiting_permission(&session.read(cx).model, request);
        let pending = pending.ok_or_else(|| not_pending(request))?;
        let choice = (pending.options.iter()).find(|o| o.id == option).cloned();
        let choice = choice.ok_or_else(|| format!("No option {option} in request {request}"))?;
        match session.update(cx, |s, cx| s.answer(request, &choice, cx)) {
            true => Ok(serde_json::Value::Null),
            false => Err(not_pending(request)),
        }
    }

    /// `question/answer`, as the card's Submit, Decline or Cancel (QST-02, QST-04, QST-05).
    pub(super) fn answer_question(
        &mut self,
        agent: &str,
        session: &str,
        request: u64,
        answer: &str,
        values: Option<serde_json::Map<String, serde_json::Value>>,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?;
        let pending = session.read(cx).model.waiting_question(request);
        let pending = pending.ok_or_else(|| not_pending(request))?;
        let (answer, summary) = ext_sessions::question_answer(pending, answer, values)?;
        match session.update(cx, |s, cx| s.answer_question(request, answer, summary, cx)) {
            true => Ok(serde_json::Value::Null),
            false => Err(not_pending(request)),
        }
    }

    /// Starts a session of `agent` in the session pane with `prompt` pre-filled, or sent with
    /// `send`. `by`: the extension whose `sessions/open` this is, and its reply, which gets
    /// `{agent, session}` or why not.
    ///
    /// R56: an extension's session never takes the keyboard: the user may be typing elsewhere
    /// (its pane shows it all the same). And it never holds up the user: a start of theirs takes
    /// over the pane where an extension's session prepares, which then opens in no pane. R57:
    /// nor does it take the user's pane (`ext_pane`).
    pub(crate) fn start_session(
        &mut self,
        agent: String,
        prompt: Option<String>,
        send: bool,
        by: Option<(ExtId, Option<Reply>, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (ext, reply, background) = by.map_or((None, None, false), |(ext, reply, bg)| {
            (Some(ext), reply, bg)
        });
        if !background {
            self.need_tab(window, cx);
        }
        let refuse = |reply: Option<Reply>, why: &str| {
            if let Some(reply) = reply {
                reply.send(Err(why.into()));
            }
        };
        let by_extension = ext.is_some();
        let ix = match &ext {
            Some(_) if background => None,
            Some(ext) => self.ext_pane(ext),
            None => Some(self.session_pane()),
        };
        // One that opens in no pane shows nothing.
        if ix.is_some() {
            self.enter_project(cx);
        }
        if let Some(ix) = ix
            && let Pane::Preparing {
                by_extension: theirs,
                ..
            } = &self.panes[ix]
            && (by_extension || theirs.is_none())
        {
            return refuse(reply, "A session is already starting there");
        }
        if let Some(ix) = ix
            && ix != self.focused_pane
            && !by_extension
        {
            self.focus_pane(ix, window, cx);
        }
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            let error = format!("No agent named {agent}");
            refuse(reply, &error);
            if let Some(ix) = ix {
                let error = format!("{error} in the settings or extensions.");
                self.panes[ix] = Pane::Empty(Some(error));
            }
            return cx.notify();
        };
        let mut mcp = self.registry.read(cx).mcp_servers();
        if let Some(ext) = &ext {
            mcp.extend(self.ext_host.read(cx).own_mcp_servers(ext));
        }
        let token = crate::browser::token();
        crate::browser::with_browser(&mut mcp, &token, cx);
        crate::agent_tools::with_tools(&mut mcp, &token, cx);
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        if let Some(ix) = ix {
            self.panes[ix] = Pane::Preparing {
                agent: agent.clone(),
                ticket,
                by_extension: ext.clone(),
            };
        }
        *self.starting.entry(agent.clone()).or_default() += 1;
        cx.notify();
        let cwd = self.start_folder();
        let registry = self.registry.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let started = handle.new_session(cwd.clone(), mcp).await;
            this.update_in(cx, |this, window, cx| {
                let early = this.landed(&agent, started.as_ref().ok().map(|s| s.id.as_str()));
                let mut landed = None;
                let shown = match started {
                    Ok(started) => {
                        // A session that starts proves the agent works (signed in again, say).
                        this.registry.update(cx, |r, cx| r.mark_ready(&agent, cx));
                        let id = started.id.clone();
                        let session = cx.new(|cx| {
                            let mut s = ChatSession::new(
                                agent.clone(),
                                started,
                                cwd,
                                handle,
                                registry,
                                window,
                                cx,
                            );
                            s.browser_token = token;
                            s
                        });
                        // Routed and followed before a sent prompt changes its state.
                        this.land(session.clone(), early, None, window, cx);
                        if let Some(text) = prompt {
                            session.update(cx, |s, cx| {
                                if !(send && s.send_settled(&text, cx)) {
                                    s.prefill(&text, window, cx)
                                }
                            });
                        }
                        if let Some(reply) = reply {
                            reply.send(Ok(json!({"agent": agent, "session": id})));
                        }
                        if let Some(ext) = ext {
                            // API 1.16 hides; an older extension's background session stays visible.
                            let hides = this.ext_host.read(cx).api_at_least(&ext, (1, 16));
                            if background && hides {
                                this.hidden.insert(session.entity_id(), ext.clone());
                                this.opened.insert(session.entity_id(), ext.clone());
                            }
                            this.ext_sessions.insert(ext, session.entity_id());
                        }
                        landed = Some(session);
                        None
                    }
                    // The empty pane shows the sign-in message.
                    Err(AgentError::AuthRequired) => {
                        refuse(reply, &signed_out(&agent));
                        this.registry
                            .update(cx, |r, cx| r.set_status(&agent, AgentStatus::SignedOut, cx));
                        None
                    }
                    Err(e) => {
                        let name = agent_label(&agent);
                        let error = format!("{name} could not start a session: {e}");
                        refuse(reply, &error);
                        Some(error)
                    }
                };
                // In the tab it started in, on screen or not. Replaced or closed meanwhile, the
                // placeholder is gone: the session still opens, in the sidebar.
                let pane = this.fill_pane(
                    |p| matches!(p, Pane::Preparing { ticket: t, .. } if *t == ticket),
                    || match &landed {
                        Some(session) => Pane::Session(session.clone()),
                        None => Pane::Empty(shown.clone()),
                    },
                );
                if let Some(session) = &landed {
                    this.give_tab(session, cx);
                }
                // Only the focused pane takes the caret: elsewhere it would pull focus away
                // from the pane the user is in.
                if let Some(ix) = pane
                    && ix == this.focused_pane
                    && !by_extension
                {
                    this.focus_pane(ix, window, cx);
                }
                this.save_state(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Snoozes `session` until `until`, replacing any snooze it had.
    pub(crate) fn snooze(
        &mut self,
        session: &Entity<ChatSession>,
        until: i64,
        cx: &mut Context<Self>,
    ) {
        let at = unix_now();
        session.update(cx, |s, cx| {
            s.set_lifecycle(Lifecycle::Snoozed { until, at }, cx)
        });
    }

    /// Until Checks Finish: snoozed with no time, ended by the watch's reads (`pr::step`). A
    /// stopped watch starts again, or nothing would end it.
    pub(crate) fn snooze_until_checks(
        &mut self,
        session: &Entity<ChatSession>,
        cx: &mut Context<Self>,
    ) {
        let Some(pr) = session.read(cx).pr.clone() else {
            return;
        };
        let pr = match pr.watching {
            true => pr,
            false => crate::pr::restart(&pr),
        };
        self.snooze(session, i64::MAX, cx);
        let next = wai_settings::PullRequest {
            until_checks: true,
            ..pr
        };
        self.set_pr(session, Some(next), cx);
    }

    /// Custom…: a dialog with one date-and-time field (tomorrow 9:00 to start); Snooze applies
    /// the moment once it is a minute ahead, Cancel and Escape change nothing.
    pub(crate) fn custom_snooze(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = chrono::Local::now();
        let start = lifecycle::preset_until(lifecycle::Preset::Tomorrow, now)
            .unwrap_or(now + chrono::Duration::days(1));
        self.custom_snooze_from(session, start, window, cx);
    }

    /// `custom_snooze` starting the field at `start`.
    pub(super) fn custom_snooze_from(
        &mut self,
        session: &Entity<ChatSession>,
        start: chrono::DateTime<chrono::Local>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::component::Disableable as _;
        use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
        use gpui_kit::component::time_field::TimePrecision;
        let picker =
            cx.new(|cx| DatePickerState::new(window, cx).time_precision(TimePrecision::Minute));
        picker.update(cx, |p, cx| p.set_date_time(start.naive_local(), window, cx));
        // The field changing redraws the dialog, so Snooze follows the moment.
        window
            .observe(&picker, cx, |_, window, _| window.refresh())
            .detach();
        let (this, session) = (cx.entity().downgrade(), session.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let moment = picker
                .read(cx)
                .date_time()
                .start()
                .and_then(|t| t.and_local_timezone(chrono::Local).single());
            let ok = moment.is_some_and(|at| lifecycle::custom_ok(at, chrono::Local::now()));
            let shown = moment.map_or(String::new(), |at| at.format("%Y-%m-%d %H:%M").to_string());
            let field = div()
                .id("custom-snooze-moment")
                .aria_label(shown)
                .test_support()
                .w_full()
                .child(DatePicker::new(&picker));
            let (this, session) = (this.clone(), session.clone());
            let snooze = campo::primary(
                Button::new("custom-snooze-apply")
                    .label("Snooze")
                    .disabled(!ok)
                    .on_click(move |_, window, cx| {
                        let Some(at) = moment else { return };
                        window.close_dialog(cx);
                        this.update(cx, |this, cx| this.snooze(&session, at.timestamp(), cx))
                            .ok();
                    }),
                cx,
            );
            let cancel = campo::button(
                Button::new("custom-snooze-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let heading = div()
                .id("custom-snooze-title")
                .aria_label("Snooze until")
                .test_support()
                .child("Snooze until");
            campo::alert(dialog, Lucide::Clock, heading, field, cx)
                .footer(campo::alert_actions([snooze, cancel], cx))
        });
    }

    /// Makes `session` active again.
    pub(crate) fn wake(&mut self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx));
        let ended = session.read(cx).pr.clone().filter(|p| p.until_checks);
        if let Some(pr) = ended {
            let next = wai_settings::PullRequest {
                until_checks: false,
                ..pr
            };
            self.set_pr(session, Some(next), cx);
        }
    }

    /// Wakes every session whose snooze time has passed.
    pub(super) fn wake_due(&mut self, cx: &mut Context<Self>) {
        let now = unix_now();
        let due: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| {
                matches!(s.read(cx).model.lifecycle, Lifecycle::Snoozed { until, .. } if until <= now)
            })
            .cloned()
            .collect();
        for session in due {
            self.wake(&session, cx);
        }
    }

    /// Done says the session is finished for now: not while it works or waits on an answer.
    pub(crate) fn can_be_done(session: &ChatSession) -> bool {
        !matches!(
            session.model.state,
            TurnState::Working | TurnState::NeedsYou
        )
    }

    /// Puts `session` in Done and offers Undo in a toast, which restores the lifecycle it had
    /// unless that changed again since.
    pub(crate) fn mark_done(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (before, title) = {
            let s = session.read(cx);
            (s.model.lifecycle, sidebar::session_title(s).to_string())
        };
        session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
        let rev = session.read(cx).model.lifecycle_rev;
        let session = session.downgrade();
        let notice = campo::toast::done(format!("Marked as done: {title}"), cx)
            .message("A new message makes it active again.")
            .below(move |_, _, cx| {
                let (session, notice) = (session.clone(), cx.entity());
                Button::new("undo")
                    .label("Undo")
                    .on_click(move |_, window, cx| {
                        session
                            .update(cx, |s, cx| {
                                if s.model.lifecycle_rev == rev {
                                    s.set_lifecycle(before, cx);
                                }
                            })
                            .ok();
                        notice.update(cx, |n, cx| n.dismiss(window, cx));
                    })
            })
            .autohide(true);
        window.push_notification(notice, cx);
    }

    /// ⌘E: the focused pane's session goes to Done, or from Done back to Active; one that works
    /// or waits on the user stays as it is.
    pub(super) fn toggle_done(
        &mut self,
        _: &ToggleDone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Settings covers which session that is.
        if self.settings_view.is_some() {
            return;
        }
        let Some(session) = self.panes[self.focused_pane].session().cloned() else {
            return;
        };
        let (lifecycle, can) = {
            let s = session.read(cx);
            (s.model.lifecycle, Self::can_be_done(s))
        };
        match lifecycle {
            Lifecycle::Done => session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx)),
            _ if can => self.mark_done(&session, window, cx),
            _ => {}
        }
    }

    /// Frees session `id` in its agent, when the agent can.
    pub(crate) fn close_in_agent(&mut self, agent: String, id: String, cx: &mut Context<Self>) {
        let closable = matches!(
            self.registry.read(cx).status(&agent),
            Some(AgentStatus::Ready(caps)) if caps.close
        );
        if closable && let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) {
            cx.background_spawn(async move {
                if let Err(e) = handle.close_session(id).await {
                    eprintln!("could not close the {agent} session: {e}");
                }
            })
            .detach();
        }
    }

    /// An Open row's ×: drops `session` from the open list and from its pane, if one shows it
    /// (the agent keeps it in its history).
    pub(crate) fn end_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        session.update(cx, |s, cx| s.take_terminal(cx));
        session.read(cx).stop();
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        self.ended.insert(id.clone(), std::time::Instant::now());
        self.close_in_agent(agent, id, cx);
        self.sessions.retain(|s| s != session);
        self.sync_review(cx);
        self.hidden.remove(&session.entity_id());
        self.opened.remove(&session.entity_id());
        self.stacked.remove(&session.entity_id());
        self.tools.forget(session.entity_id());
        self.ungroup(&session.read(cx).id);
        self.sync_agents(cx);
        self.tabs.forget(session);
        let browser = self.browsers.remove(&session.entity_id());
        let page = |p: &Pane| matches!(p, Pane::Browser(b) if Some(b) == browser.as_ref());
        self.drop_hidden(|p| p.session() == Some(session) || page(p));
        if let Some(ix) = self.panes.iter().position(page) {
            self.drop_pane(ix, window, cx);
        }
        match self.panes.iter().position(|p| p.session() == Some(session)) {
            Some(ix) => self.drop_pane(ix, window, cx),
            None => {
                self.save_state(cx);
                cx.notify();
            }
        }
    }

    /// Resumes `session` in Claude Code in a terminal in the chat's place, after asking when its
    /// turn is still going.
    pub(crate) fn continue_in_terminal(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let busy = session.read(cx).busy();
        let session = session.clone();
        let run = move |w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            w.switch_to_terminal(&session, window, cx)
        };
        if busy {
            self.confirm(
                "This session is still working".into(),
                "Moving it to the terminal stops its turn. Move it anyway?",
                "Continue in terminal",
                run,
                window,
                cx,
            )
        } else {
            run(self, window, cx)
        }
    }

    /// Closes `session`'s chat in the agent, as `end_session` does, and shows Claude Code on it
    /// in the same pane: the session stays open.
    fn switch_to_terminal(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Already there: a second terminal would kill the running Claude.
        if session.read(cx).in_terminal() {
            return;
        }
        session.read(cx).stop();
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        self.ended.insert(id.clone(), std::time::Instant::now());
        self.close_in_agent(agent, id, cx);
        let shell = self.shell.clone();
        session.update(cx, |s, cx| s.open_terminal(shell, true, cx));
        self.save_state(cx);
        if self.panes.get(self.focused_pane).and_then(Pane::session) == Some(session) {
            self.focus_pane(self.focused_pane, window, cx);
        }
        cx.notify();
    }

    /// Ends `session`'s terminal, which ends its Claude Code (the shell's hangup reaches it), and
    /// loads the conversation in its chat once no `claude` process names it: two writers fork it.
    // ponytail: no question when Claude is mid-turn in the terminal (the pty can't tell idle
    // from working); read its title spinner if a lost turn ever bites.
    pub(crate) fn continue_in_chat(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !session.update(cx, |s, cx| s.take_terminal(cx)) {
            return;
        }
        let id = session.read(cx).id.clone();
        let session = session.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            // Up to 3 s; a Claude that outlives it is left to the chat's own load.
            for _ in 0..30 {
                let id = id.clone();
                let alive = cx
                    .background_spawn(async move {
                        crate::elsewhere::named_by(&crate::elsewhere::processes(), &id)
                    })
                    .await;
                if !alive {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
            }
            this.update_in(cx, |w, window, cx| {
                // Closed, or back in the terminal, while it waited: nothing to load.
                let session = session.upgrade().filter(|s| w.sessions.contains(s));
                if let Some(session) = session.filter(|s| !s.read(cx).in_terminal()) {
                    session.update(cx, |s, cx| s.load(false, window, cx));
                    w.save_state(cx);
                }
            })
            .ok();
        })
        .detach();
        self.save_state(cx);
    }

    /// A `new_session` of `agent` returned (`id`: the session it started): the events that came
    /// for that session before. None are kept once no session of the agent is starting.
    pub(crate) fn landed(&mut self, agent: &str, id: Option<&str>) -> Vec<SessionEvent> {
        let early = id.and_then(|id| self.early.remove(&(agent.into(), id.into())));
        let starting = self.starting.entry(agent.into()).or_default();
        *starting = starting.saturating_sub(1);
        if *starting == 0 {
            self.early.retain(|(a, _), _| a != agent);
        }
        early.unwrap_or_default()
    }

    /// An Open row's ×: ends `session`, after asking when its turn is still going.
    pub(crate) fn close_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !session.read(cx).busy() {
            return self.archive_session(session, window, cx);
        }
        let session = session.clone();
        self.confirm(
            "This session is still working".into(),
            "Archiving it stops its turn. Archive it anyway?",
            "Archive",
            move |this, window, cx| this.archive_session(&session, window, cx),
            window,
            cx,
        );
    }

    /// Ends `session` (it leaves at once); as the last open one in its linked worktree, the
    /// project's `on_archive` runs there in the background, then `remove_on_archive` removes it.
    pub(crate) fn archive_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = session.read(cx).head.clone();
        self.end_session(session, window, cx);
        let Some(head) = head.filter(|h| h.worktree) else {
            return;
        };
        let used = (self.sessions.iter()).any(|s| {
            s.read(cx)
                .head
                .as_ref()
                .is_some_and(|h| h.root == head.root)
        });
        let config = match wai_settings::worktree::read(&head.folder) {
            Ok(config) => config,
            Err(e) => {
                let text = format!("Could not read settings: {e}");
                window.push_notification(campo::toast::warn(text, cx), cx);
                return;
            }
        };
        if used || (config.on_archive.is_none() && !config.remove_on_archive) {
            return;
        }
        let remove = config.remove_on_archive;
        match config.on_archive {
            Some(command) if !self.script_approved(&head.folder, &command) => {
                self.ask_archive(head, command, remove, window, cx)
            }
            script => self.archive_worktree(head, script, remove, window, cx),
        }
    }

    /// Asks before running a command the repository has not approved; the answers act as on
    /// the setup card, and "Don't run" still removes the worktree when `remove`.
    fn ask_archive(
        &mut self,
        head: git::Head,
        command: String,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            // `None` runs nothing, `Some(true)` approves the command first.
            let pick = |id: &'static str, label: &'static str, run: Option<bool>| {
                let (this, head, command) = (this.clone(), head.clone(), command.clone());
                let button = Button::new(id).label(label).on_click(
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        window.close_dialog(cx);
                        let (head, command) = (head.clone(), command.clone());
                        this.update(cx, |this, cx| {
                            if run == Some(true) {
                                this.approve_script(&head.folder, &command, cx);
                            }
                            let script = run.map(|_| command);
                            this.archive_worktree(head, script, remove, window, cx)
                        })
                        .ok();
                    },
                );
                match run {
                    Some(false) => campo::primary(button, cx),
                    _ => campo::button(button, cx),
                }
            };
            let title = ScriptKind::Archive.title();
            let title = div()
                .id("archive-title")
                .aria_label(title.clone())
                .test_support()
                .child(title);
            let block = div()
                .id("archive-command")
                .aria_label(command.clone())
                .test_support()
                .mt_2()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .bg(aurora::vidro(cx))
                .font_family(fonts::chat_code_family(cx))
                .text_size(fonts::chat(cx, 12.))
                .text_color(aurora::tinta(cx))
                .whitespace_normal()
                .child(command.clone());
            let body = div()
                .id("archive-body")
                .aria_label(
                    "The repository asks wai to run this when a session's worktree is archived.",
                )
                .test_support()
                .child("The repository asks wai to run this when a session's worktree is archived.")
                .child(block);
            campo::alert(dialog, Lucide::Terminal, title, body, cx)
                .overlay_closable(false)
                .keyboard(false)
                .footer(campo::alert_actions(
                    [
                        pick("archive-run-once", "Run once", Some(false)),
                        pick("archive-always", "Always run this command", Some(true)),
                        pick("archive-dont-run", "Don't run", None),
                    ],
                    cx,
                ))
        });
    }

    /// Runs `script` in the worktree, then removes it when `remove` and it is clean and inside
    /// `.worktrees/`. A failed script keeps the worktree and says why.
    fn archive_worktree(
        &mut self,
        head: git::Head,
        script: Option<String>,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shell, gh) = (self.shell.clone(), self.gh.clone());
        cx.spawn_in(window, async move |this, cx| {
            let name = head
                .root
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            if let Some(command) = script {
                // A real thread outside the executor: the script may run for minutes.
                let outcome = smol::unblock({
                    let head = head.clone();
                    move || {
                        crate::worktrees::run_script(
                            &command,
                            &head.root,
                            &head.folder,
                            shell.as_deref(),
                            &[],
                            crate::worktrees::SCRIPT_TIMEOUT,
                            &std::sync::atomic::AtomicBool::new(false),
                        )
                    }
                })
                .await;
                if let crate::worktrees::ScriptOutcome::Failed(text) = outcome {
                    let first = text.lines().next().unwrap_or_default().to_string();
                    let title = format!("Archive script failed in {name}");
                    this.update_in(cx, |_, window, cx| {
                        let toast = campo::toast::warn(title, cx).message(first);
                        window.push_notification(toast, cx);
                    })
                    .ok();
                    return;
                }
            }
            if !remove {
                return;
            }
            let root = head.folder.clone();
            let removed = cx
                .background_spawn(async move {
                    let crate::worktrees::Page::Listed { default, rows, .. } =
                        crate::worktrees::read_page(&root, gh.as_deref())
                    else {
                        return None;
                    };
                    let row =
                        (rows.into_iter()).find(|r| canonical(&r.path) == canonical(&head.root))?;
                    let inside =
                        canonical(&row.path).starts_with(canonical(&root.join(".worktrees")));
                    if row.main || row.uncommitted > 0 || !inside {
                        return None;
                    }
                    Some((
                        row.path.clone(),
                        crate::worktrees::remove(&root, &row, &default),
                    ))
                })
                .await;
            let Some((path, result)) = removed else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(()) => this.drop_record(&path, cx),
                    Err(e) => {
                        let first = e.lines().next().unwrap_or_default().to_string();
                        let toast = campo::toast::fail(format!("Could not delete {name}"), cx)
                            .message(first);
                        window.push_notification(toast, cx);
                    }
                }
                this.read_worktrees(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `/clear`: a draft of the same agent and folder takes the session's pane and the session
    /// ends (its agent keeps it in the History), after asking when its turn is still going.
    pub(crate) fn clear_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = session.clone();
        let busy = session.read(cx).busy();
        let clear =
            move |this: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                let (agent, cwd) = {
                    let s = session.read(cx);
                    (s.agent.clone(), s.cwd.clone())
                };
                if !this.in_tab(&session, cx) {
                    this.go_to(&session, window, cx);
                }
                let pane = this
                    .panes
                    .iter()
                    .position(|p| p.session() == Some(&session));
                let ix = pane.unwrap_or_else(|| this.session_pane());
                this.open_draft_in(agent, cwd, None, ix, window, cx);
                this.end_session(&session, window, cx);
            };
        if !busy {
            return clear(self, window, cx);
        }
        self.confirm(
            "This session is still working".into(),
            "Clearing stops its turn. Clear anyway?",
            "Clear",
            clear,
            window,
            cx,
        );
    }
}

pub(super) fn fork_failure(error: &AgentError) -> String {
    format!("Could not fork session: {error}")
}

/// An extension's answer to a request that no longer waits, or never did (HOST-07, QST-04).
fn not_pending(request: u64) -> String {
    format!("Request {request} is already answered or unknown")
}

/// ACP's names: `end_turn`, `cancelled`, `max_tokens`, `refusal`, or the agent's own.
fn stop_reason(reason: &StopReason) -> String {
    match reason {
        StopReason::EndTurn => "end_turn".into(),
        StopReason::Cancelled => "cancelled".into(),
        StopReason::MaxTokens => "max_tokens".into(),
        StopReason::Refusal => "refusal".into(),
        StopReason::Other(other) => other.clone(),
    }
}
