//! The Agents view: one live card per open session, in the sidebar's Agents tab or in its own
//! panel right of the panes. It repaints from the sessions' notifications (a session notifies on
//! each event), never on a timer.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{PlanEntry, SubagentState};

use crate::app::ToggleAgents;
use crate::appearance::fonts;
use crate::aurora;
use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::{self, Lifecycle};
use crate::sidebar::{
    Detail, SidebarTab, Spinning, clock_age, detail, panel_title, short_age, words,
};
use crate::source_control::SourceControl;
use crate::workspace::{Dragged, DraggedSession, Pane, Workspace};

/// A card was clicked: show this session in the focused pane.
pub struct ShowSession(pub Entity<ChatSession>);

pub struct AgentsView {
    sessions: Vec<Entity<ChatSession>>,
    _watching: Vec<Subscription>,
    /// The cards' working spinner: see `Spinning`.
    spinning: Entity<Spinning>,
    /// The running checks' spinner, grey.
    checks_spinning: Entity<ChecksSpinning>,
}

/// The Pull Request section's spinner while checks run: grey, as the capture draws it. Its own view
/// for the reason of `Spinning`.
struct ChecksSpinning;

impl Render for ChecksSpinning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::component::spinner::Spinner::new()
            .xsmall()
            .color(aurora::nevoa(cx))
    }
}

impl EventEmitter<ShowSession> for AgentsView {}

/// Plan rows a card shows before folding the rest into `+N more`.
pub const MAX_PLAN_ROWS: usize = 8;

/// The status label of a session. `Done` is `done`: the last turn of this run ended with
/// `EndTurn`; an Idle session without that (resumed, cancelled, never ran) has no label.
pub fn status_label(state: &TurnState, done: bool) -> Option<&'static str> {
    match state {
        TurnState::Working => Some("Working"),
        TurnState::NeedsYou => Some("Needs you"),
        TurnState::Error(_) => Some("Error"),
        TurnState::Idle => done.then_some("Done"),
    }
}

/// The colour of a state word: `brasa_text` needs you, `erro` failed, else muted.
fn status_tone(state: &TurnState, cx: &App) -> Hsla {
    match state {
        TurnState::NeedsYou => aurora::brasa_text(cx),
        TurnState::Error(_) => aurora::erro(cx),
        TurnState::Working => aurora::ceu(cx),
        TurnState::Idle => aurora::nevoa(cx),
    }
}

/// A live subagent's line: `{title} · Working` or `{title} · Needs you`, then ` · {tool}`; none
/// once it finished (or the agent lost it).
pub fn subagent_line(title: &str, state: SubagentState, tool: Option<&str>) -> Option<String> {
    let status = match state {
        SubagentState::Running => "Working",
        SubagentState::NeedsYou => "Needs you",
        _ => return None,
    };
    let mut line = format!("{title} · {status}");
    line.extend(tool.map(|t| format!(" · {t}")));
    Some(line)
}

/// What the card says, as the screen-reader name of the card: title, status, plan, subagents,
/// tool.
fn summary(
    title: &str,
    label: Option<&str>,
    plan: &[PlanEntry],
    subagents: &[String],
    tool: Option<&str>,
) -> String {
    let mut text = title.to_string();
    text.extend(label.map(|l| format!(", {l}")));
    for e in plan.iter().take(MAX_PLAN_ROWS) {
        text.push_str(&format!("; {} ({})", e.content, e.status));
    }
    if plan.len() > MAX_PLAN_ROWS {
        text.push_str(&format!("; +{} more", plan.len() - MAX_PLAN_ROWS));
    }
    for line in subagents {
        text.push_str(&format!("; {line}"));
    }
    text.extend(tool.map(|t| format!("; running {t}")));
    text
}

/// `12.3k / 200k (6%)`.
pub fn usage_text(used: u64, size: u64) -> String {
    let k = |n: u64| match n {
        0..1000 => n.to_string(),
        _ if n.is_multiple_of(1000) || n >= 100_000 => format!("{}k", n / 1000),
        _ => format!("{:.1}k", n as f64 / 1000.),
    };
    let pct = (used * 100).checked_div(size).unwrap_or(0);
    format!("{} / {} ({pct}%)", k(used), k(size))
}

/// The share of the context window in use, `0..=1`.
pub fn context_fraction(used: u64, size: u64) -> f32 {
    match size {
        0 => 0.,
        _ => (used as f64 / size as f64).clamp(0., 1.) as f32,
    }
}

impl AgentsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            sessions: Vec::new(),
            _watching: Vec::new(),
            spinning: cx.new(|_| Spinning),
            checks_spinning: cx.new(|_| ChecksSpinning),
        }
    }

    /// Follows exactly these sessions.
    pub fn set(&mut self, sessions: &[Entity<ChatSession>], cx: &mut Context<Self>) {
        self._watching = sessions
            .iter()
            .map(|s| cx.observe(s, |_, _, cx| cx.notify()))
            .collect();
        self.sessions = sessions.to_vec();
        cx.notify();
    }

    fn card(
        &self,
        ix: usize,
        session: &Entity<ChatSession>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let s = session.read(cx);
        let m = &s.model;
        let color = status_tone(&s.model.state, cx);
        let label = status_label(&m.state, m.done);
        let title = m.shown_title().unwrap_or("New session").to_string();
        let open = session.clone();
        // ponytail: no cap; live subagents are as many as the agent runs at once.
        let subagents: Vec<(TurnState, String)> = m
            .subagents
            .iter()
            .filter_map(|s| {
                let line = subagent_line(&s.title, s.state, m.subagent_tool(&s.id))?;
                let state = match s.state {
                    SubagentState::NeedsYou => TurnState::NeedsYou,
                    _ => TurnState::Working,
                };
                Some((state, line))
            })
            .collect();
        let lines: Vec<String> = subagents.iter().map(|(_, l)| l.clone()).collect();
        let summary = summary(&title, label, &m.plan, &lines, m.current_tool());
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Open(session.clone()),
        };
        // A `Button`, not a styled div: only components are reachable by element id in tests.
        let body = v_flex()
            .w_full()
            .gap_1()
            .text_left()
            .child(
                h_flex()
                    .gap_2()
                    .child(crate::sidebar::status_glyph(
                        &m.state,
                        m.done,
                        &self.spinning,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(label.map(|l| div().text_xs().text_color(color).child(l))),
            )
            .children(m.plan.iter().take(MAX_PLAN_ROWS).map(|e| plan_row(e, cx)))
            .children((m.plan.len() > MAX_PLAN_ROWS).then(|| {
                let more = m.plan.len() - MAX_PLAN_ROWS;
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("+{more} more"))
            }))
            .children(subagents.iter().enumerate().map(|(k, (state, line))| {
                // Its own id: the card's spinners must not share a parent (`Spinning`).
                h_flex()
                    .id(("agent-subagent", k))
                    .gap_2()
                    .text_xs()
                    .text_color(theme.foreground)
                    .child(crate::sidebar::status_glyph(
                        state,
                        false,
                        &self.spinning,
                        cx,
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(line.clone()))
            }))
            .children(m.current_tool().map(|t| {
                div()
                    .truncate()
                    .text_xs()
                    .text_color(theme.foreground)
                    .child(t.to_string())
            }))
            .children(m.usage.as_ref().map(|u| {
                div()
                    .id(("agent-context", ix))
                    .w_full()
                    .h(px(3.))
                    .rounded(px(2.))
                    .bg(aurora::vidro_forte(cx))
                    .child(
                        div()
                            .h_full()
                            .w(relative(context_fraction(u.used, u.size)))
                            .rounded(px(2.))
                            .bg(aurora::boreal(cx)),
                    )
            }))
            .child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(wai_settings::agent_label(&s.agent)),
                    )
                    .children(m.usage.as_ref().map(|u| usage_text(u.used, u.size))),
            );
        let button = Button::new(("agent-card", ix))
            .accessibility_label(summary)
            .ghost()
            .w_full()
            .h_auto()
            .p_2()
            .text_size(fonts::ui(cx, 13.))
            .child(body)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ShowSession(open.clone()))));
        // The card drags its session onto a pane, as an Open row does (a `Button` cannot drag).
        div()
            .id(("agent-drag", ix))
            .w_full()
            .cursor_grab()
            .child(button)
            .on_drag(dragged, DraggedSession::preview)
    }
}

impl Workspace {
    /// Moves the view between the sidebar's tab and its own panel on the right, shown. The
    /// sidebar has no Agents tab while it is on the right.
    pub(crate) fn move_agents(&mut self, cx: &mut Context<Self>) {
        self.agents_right = !self.agents_right;
        self.agents_collapsed = false;
        if !self.agents_right {
            self.show_tab(SidebarTab::Agents, cx);
        } else if self.sidebar_tab == SidebarTab::Agents {
            self.sidebar_tab = SidebarTab::Sessions;
        }
        self.refresh_source_control(cx);
        self.save_state(cx);
        cx.notify();
    }

    /// Hides the panel on the right, or shows it again; in the sidebar there is nothing to hide.
    pub(crate) fn toggle_agents(
        &mut self,
        _: &ToggleAgents,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.agents_right {
            return;
        }
        self.agents_collapsed = !self.agents_collapsed;
        self.refresh_source_control(cx);
        self.save_state(cx);
        cx.notify();
    }

    /// The view under its header: the button that moves it and, on the right, the one that
    /// collapses it. On the right it is the inspector: Context and Proposed changes of the focused
    /// session around the Agents cards.
    pub(crate) fn render_agents(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let icon = match self.agents_right {
            true => IconName::PanelLeftOpen,
            false => IconName::PanelRightOpen,
        };
        let tip = match self.agents_right {
            true => "Move to the sidebar",
            false => "Move to the right",
        };
        let button = |id: &'static str, icon: IconName, tip: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(tip)
                .accessibility_label(tip)
        };
        // A starting draft shows the chat of its send: its worktree is prepared there.
        let session = (self.agents_right)
            .then(|| match self.panes.get(self.focused_pane) {
                Some(Pane::Draft(d)) => d.read(cx).starting.clone(),
                p => p.and_then(Pane::session).cloned(),
            })
            .flatten();
        let session = session.as_ref();
        let snoozed = session.and_then(|s| snoozed_section(s.read(cx), cx));
        let why = session.and_then(|s| why_section(s.read(cx), cx));
        let worktree =
            session.and_then(|s| worktree_section(s.read(cx), &self.worktree_records, cx));
        // Source Control replaces Proposed changes in a repository.
        let changes = session.and_then(|s| match &s.read(cx).source_control {
            Some(sc) => Some(source_control_section(sc, cx)),
            None => changes_section(s.read(cx), cx),
        });
        // On the right it is an inspector section (13 px heading); in the sidebar, the panel's
        // own title.
        let heading = match self.agents_right {
            true => h_flex()
                .px_4()
                .pt_4()
                .pb_2()
                .gap_1()
                .items_center()
                .text_size(fonts::ui(cx, 13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(div().flex_1().child("Agents")),
            false => panel_title("Agents", cx),
        };
        let title = heading
            .flex_1()
            .child(
                button("agents-move", icon, tip)
                    .on_click(cx.listener(|this, _, _, cx| this.move_agents(cx))),
            )
            .children(self.agents_right.then(|| {
                button("agents-collapse", IconName::PanelRightClose, "Collapse").on_click(
                    cx.listener(|this, _, window, cx| {
                        this.toggle_agents(&ToggleAgents, window, cx)
                    }),
                )
            }));
        if !self.agents_right {
            return v_flex()
                .size_full()
                .child(h_flex().items_center().child(title))
                .child(div().flex_1().min_h_0().child(self.agents.clone()))
                .into_any_element();
        }
        let inspector = v_flex().id("inspector").size_full();
        let spinning = self.agents.read(cx).spinning.clone();
        let checks_spinning = self.agents.read(cx).checks_spinning.clone();
        let pull_request =
            session.and_then(|s| pull_request_section(s.read(cx), &checks_spinning, cx));
        let watching = session.and_then(|s| watching_section(s, cx.entity().downgrade(), cx));
        // A snoozed session shows its Snoozed section and nothing else.
        if let Some(snoozed) = snoozed {
            return inspector.child(snoozed.border_t_0()).into_any_element();
        }
        let agents = match session {
            Some(s) => agents_section(
                s.read(cx),
                h_flex().items_center().child(title),
                &spinning,
                cx,
            )
            .into_any_element(),
            None => h_flex().items_center().child(title).into_any_element(),
        };
        inspector
            .child(agents)
            .children(why.map(|c| c.flex_none()))
            .children(worktree.map(|c| c.flex_none()))
            .children(changes.map(|c| c.flex_none()))
            .children(pull_request.map(|c| c.flex_none()))
            .children(watching.map(|c| c.flex_none()))
            .into_any_element()
    }
}

/// A section of the inspector: a semibold title over its body, a hairline above it.
fn section(title: &'static str, body: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_2()
        .p_4()
        .border_t_1()
        .border_color(aurora::borda(cx))
        .child(
            div()
                .text_size(fonts::ui(cx, 13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(title),
        )
        .child(body)
}

/// What the open session waits for, as the inspector says it: the row's words as a sentence, then
/// who waits; the error text for a session in error. `None` when it waits on nothing.
fn why_text(s: &ChatSession) -> Option<String> {
    if s.model.lifecycle != Lifecycle::Active {
        return None;
    }
    if let TurnState::Error(text) = &s.model.state {
        return Some(text.clone());
    }
    let asked = detail(&s.model, 0);
    if !matches!(
        asked,
        Detail::Edit { .. } | Detail::Approval { .. } | Detail::Question { .. }
    ) {
        return None;
    }
    let mut said = words(&asked).replace('\n', " ");
    if !said.ends_with(['.', '?', '!']) {
        said.push('.');
    }
    Some(format!(
        "{said} {} waits for your answer.",
        wai_settings::agent_label(&s.agent)
    ))
}

/// "Why It Needs You": under the Agents cards, only while the session waits on the user.
fn why_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let text = why_text(s)?;
    let body = div()
        .id("inspector-why-text")
        .aria_label(text.clone())
        .test_support()
        .text_size(fonts::ui(cx, 12.))
        .text_color(aurora::nevoa(cx))
        .child(text);
    Some(section("Why It Needs You", body, cx).id("inspector-why"))
}

/// "Snoozed": when it was snoozed and what wakes it early; only while the session is snoozed.
fn snoozed_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let Lifecycle::Snoozed { at, .. } = s.model.lifecycle else {
        return None;
    };
    let on = lifecycle::snoozed_on(at, chrono::Local::now());
    let early = "Approvals, questions, errors".to_string();
    let facts = v_flex()
        .gap_2()
        .child(
            fact("Snoozed", on.clone(), cx)
                .id("inspector-snoozed-on")
                .aria_label(on)
                .test_support(),
        )
        .child(
            fact("Early for", early.clone(), cx)
                .id("inspector-snoozed-early")
                .aria_label(early)
                .test_support(),
        );
    Some(section("Snoozed", facts, cx).id("inspector-snoozed"))
}

/// "Worktree": branch, where it came from, its path and what wai prepared; only for a session in
/// a linked worktree.
fn worktree_section(
    s: &ChatSession,
    records: &std::collections::BTreeMap<std::path::PathBuf, wai_settings::WorktreeRecord>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let record = s.head.as_ref().and_then(|h| records.get(&h.root));
    let home = dirs::home_dir().unwrap_or_default();
    let rows = crate::worktrees::inspector_rows(s.head.as_ref(), record, &home)?;
    let facts = v_flex()
        .gap_2()
        .children(rows.into_iter().map(|(label, value)| {
            fact(label, value.clone(), cx)
                .id(SharedString::from(format!(
                    "inspector-worktree-{}",
                    label.to_lowercase()
                )))
                .aria_label(format!("{label}, {value}"))
                .test_support()
        }));
    Some(section("Worktree", facts, cx).id("inspector-worktree"))
}

/// A `label  value` row, 12 px.
fn fact(label: &'static str, value: String, cx: &App) -> Div {
    h_flex()
        .justify_between()
        .gap_2()
        .text_size(fonts::ui(cx, 12.))
        .child(div().text_color(aurora::nevoa(cx)).child(label))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(aurora::tinta(cx))
                .child(value),
        )
}

/// One line of the inspector's Agents section: the session's agent or one of its subagents.
#[derive(Debug, Clone, PartialEq)]
struct AgentRow {
    name: String,
    state: TurnState,
    done: bool,
    time: Option<String>,
    words: String,
    waiting: bool,
    /// Its worktree is still being prepared: a grey clock and `0:00` instead of the turn's glyph.
    preparing: bool,
}

/// The session's agent first, then its live subagents, each with its status and words: the main
/// agent "Waiting on <subagents>" while any runs, else the row's words.
fn agent_rows(s: &ChatSession) -> Vec<AgentRow> {
    use SubagentState::{NeedsYou, Running};
    let m = &s.model;
    let asked = detail(m, s.changed_files().len());
    let live: Vec<_> = (m.subagents.iter())
        .filter(|a| matches!(a.state, Running | NeedsYou))
        .collect();
    let holds = |d: &Detail| {
        matches!(
            d,
            Detail::Edit { .. } | Detail::Approval { .. } | Detail::Question { .. }
        )
    };
    let time = match s.preparing {
        true => Some("0:00".to_string()),
        false => s.since.map(|since| match s.status() {
            TurnState::Working | TurnState::NeedsYou => {
                clock_age(s.turn_started().unwrap_or(since).elapsed())
            }
            _ => short_age(since.elapsed()),
        }),
    };
    let said = match live.is_empty() {
        true if s.preparing => "Starts after setup".to_string(),
        true => words(&asked),
        false => {
            let names: Vec<_> = live.iter().map(|a| a.title.as_str()).collect();
            format!("Waiting on {}", names.join(", "))
        }
    };
    let mut rows = vec![AgentRow {
        name: wai_settings::agent_label(&s.agent),
        state: s.status().clone(),
        done: m.done,
        time,
        words: said,
        waiting: live.is_empty() && holds(&asked),
        preparing: s.preparing,
    }];
    for a in live {
        let own = match &asked {
            Detail::Edit { who, file } if who.as_deref() == Some(&a.title) => Some(Detail::Edit {
                who: None,
                file: file.clone(),
            }),
            Detail::Approval { who, title } if who.as_deref() == Some(&a.title) => {
                Some(Detail::Approval {
                    who: None,
                    title: title.clone(),
                })
            }
            Detail::Question { who, text } if who.as_deref() == Some(&a.title) => {
                Some(Detail::Question {
                    who: None,
                    text: text.clone(),
                })
            }
            _ => None,
        };
        let (state, words) = match (own, a.state) {
            (Some(d), _) => (TurnState::NeedsYou, words(&d)),
            (None, NeedsYou) => (TurnState::NeedsYou, "Needs you".into()),
            (None, _) => (
                TurnState::Working,
                m.subagent_tool(&a.id).unwrap_or("Working").to_string(),
            ),
        };
        rows.push(AgentRow {
            name: a.title.clone(),
            waiting: state == TurnState::NeedsYou,
            state,
            done: false,
            time: None,
            words,
            preparing: false,
        });
    }
    rows
}

/// "Agents" of the inspector: this session's agent and its subagents, each a glyph, a name, its
/// time and its words.
fn agents_section(
    s: &ChatSession,
    heading: impl IntoElement,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> Stateful<Div> {
    let rows = agent_rows(s).into_iter().enumerate().map(|(k, row)| {
        let said = format!("{}, {}", row.name, row.words);
        v_flex()
            .id(("inspector-agent", k))
            .aria_label(said)
            .test_support()
            .gap(px(2.))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(match row.preparing {
                        true => crate::sidebar::glyph_box()
                            .id(("inspector-agent-clock", k))
                            // ponytail: the tone rides in the description, as the PR badge's id does
                            .aria_description(format!("{:?} grey", Lucide::Clock))
                            .test_support()
                            .child(
                                Icon::new(Lucide::Clock)
                                    .size(px(16.))
                                    .text_color(aurora::nevoa(cx)),
                            )
                            .into_any_element(),
                        false => crate::sidebar::status_glyph(&row.state, row.done, spinning, cx)
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(fonts::ui(cx, 13.))
                            .text_color(aurora::tinta(cx))
                            .child(row.name),
                    )
                    .children(row.time.map(|t| {
                        div()
                            .id(("inspector-agent-time", k))
                            .aria_label(t.clone())
                            .test_support()
                            .flex_none()
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(aurora::nevoa(cx))
                            .child(t)
                    })),
            )
            .child(
                div()
                    .pl(px(28.))
                    .truncate()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(match row.waiting {
                        true => aurora::brasa_text(cx),
                        false => aurora::nevoa(cx),
                    })
                    .child(row.words),
            )
    });
    v_flex()
        .id("inspector-agents")
        .child(heading)
        .child(v_flex().gap_2().px_4().pb_4().children(rows))
}

/// Source Control: the session's repository, under the branch it is on.
fn source_control_section(sc: &Entity<SourceControl>, cx: &App) -> Stateful<Div> {
    section("Source Control", sc.clone(), cx).id("inspector-source-control")
}

/// Pull Request: the session's PR under Source Control, with its checks and the buttons that open
/// it. `None` until the session has a PR.
fn pull_request_section(
    s: &ChatSession,
    spinning: &Entity<ChecksSpinning>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let pr = s.pr.as_ref()?;
    // ponytail: the time reads as of the last repaint; the watch's reads repaint it every 2 min.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let line = crate::pr::checks_line(pr, now);
    let title = format!("#{} {}", pr.number, pr.title);
    let heading = h_flex()
        .gap_2()
        .items_start()
        .child(
            Icon::new(Lucide::GitPullRequest)
                .size(px(14.))
                .text_color(aurora::nevoa(cx)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id("pr-title")
                        .test_support()
                        .aria_label(title.clone())
                        .truncate()
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(aurora::tinta(cx))
                        .child(title),
                )
                .child({
                    let branches = format!("{} into {}", pr.head, pr.base);
                    div()
                        .id("pr-branches")
                        .test_support()
                        .aria_label(branches.clone())
                        .truncate()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(aurora::nevoa_2(cx))
                        .child(branches)
                }),
        );
    let row = |glyph: Option<Div>, text: String, figure: Option<String>, fig: &'static str| {
        h_flex()
            .gap_2()
            .items_center()
            .children(glyph)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(aurora::tinta(cx))
                    .child(text),
            )
            .children(figure.map(|f| {
                div()
                    .id(fig)
                    .test_support()
                    .aria_label(f.clone())
                    .flex_none()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .child(f)
            }))
    };
    let mut rows = vec![heading.into_any_element()];
    for failed in &line.failed {
        let glyph = crate::sidebar::disc_glyph(aurora::erro(cx), Lucide::X, cx);
        let said = format!("{}, failed, {}", failed.name, failed.duration);
        rows.push(
            row(
                Some(glyph),
                failed.name.clone(),
                Some(failed.duration.clone()),
                "pr-failed-time",
            )
            .id(SharedString::from(format!("pr-failed-{}", failed.name)))
            .test_support()
            .aria_label(said)
            .into_any_element(),
        );
    }
    if let Some(summary) = line.summary.clone() {
        let glyph = if line.spinner || summary.ends_with("running") {
            // Its own id: the spinners must not share a parent (`Spinning`).
            Some(
                div().flex_none().size(px(18.)).child(
                    div()
                        .id("pr-spinner")
                        .test_support()
                        .aria_label("Running")
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(spinning.clone()),
                ),
            )
        } else if summary.ends_with("passed") {
            Some(crate::sidebar::disc_glyph(
                aurora::ok(cx),
                Lucide::Check,
                cx,
            ))
        } else {
            None
        };
        // After the failed checks, "passed" goes to the right, as a figure.
        let (text, figure) = match summary.strip_suffix(" other checks passed") {
            Some(n) => (format!("{n} other checks"), Some("passed".to_string())),
            None => (summary.clone(), line.since.clone()),
        };
        rows.push(
            row(glyph, text, figure, "pr-since")
                .id("pr-checks")
                .test_support()
                .aria_label(summary)
                .into_any_element(),
        );
    }
    for note in [&line.review, &line.conflict].into_iter().flatten() {
        rows.push(
            div()
                .text_size(fonts::ui(cx, 12.))
                .text_color(aurora::brasa_text(cx))
                .child(note.clone())
                .into_any_element(),
        );
    }
    // The Watching section holds the button while the PR is open.
    if pr.state != wai_settings::PrState::Open {
        rows.push(
            h_flex()
                .pt_1()
                .child(open_button(&pr.url))
                .into_any_element(),
        );
    }
    Some(
        section(
            "Pull Request",
            v_flex().id("pr-rows").gap_2().children(rows),
            cx,
        )
        .id("inspector-pull-request"),
    )
}

fn open_button(url: &str) -> Button {
    let url = url.to_string();
    Button::new("pr-open")
        .small()
        .label("Open in Browser")
        .accessibility_label("Open in Browser")
        .on_click(move |_, _, cx| cx.open_url(&url))
}

/// Watching: what wai does with the open PR, and the buttons that stop it or open the PR. A stopped
/// watch says why.
fn watching_section(
    session: &Entity<ChatSession>,
    workspace: WeakEntity<Workspace>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let pr = session.read(cx).pr.as_ref()?;
    if pr.state != wai_settings::PrState::Open {
        return None;
    }
    let kv = |key: &'static str, value: &'static str| {
        h_flex()
            .id(key)
            .test_support()
            .aria_label(format!("{key}, {value}"))
            .justify_between()
            .gap_2()
            .text_size(fonts::ui(cx, 12.))
            .child(div().text_color(aurora::nevoa(cx)).child(key))
            .child(div().text_color(aurora::tinta(cx)).child(value))
    };
    let (label, id) = match pr.watching {
        true => ("Stop Watching", "pr-stop-watching"),
        false => ("Start Watching", "pr-start-watching"),
    };
    let target = session.clone();
    let toggle = Button::new(id)
        .small()
        .label(label)
        .accessibility_label(label)
        .on_click(move |_, _, cx| {
            let target = target.clone();
            workspace
                .update(cx, |w, cx| w.toggle_watch(&target, cx))
                .ok();
        });
    let body = v_flex()
        .id("pr-watching")
        .gap_2()
        .when(pr.watching, |body| {
            body.child(
                v_flex()
                    .gap_1()
                    .child(kv("Checks", "Every 2 min"))
                    .child(kv("Wakes", "Failed checks, reviews"))
                    .child(kv("Stops", "Merge, close or archive")),
            )
        })
        .children(pr.stopped.clone().filter(|_| !pr.watching).map(|why| {
            div()
                .id("pr-stopped")
                .test_support()
                .aria_label(why.clone())
                .text_size(fonts::ui(cx, 12.))
                .text_color(aurora::brasa_text(cx))
                .child(why)
        }))
        .child(h_flex().gap_2().child(toggle).child(open_button(&pr.url)));
    Some(section("Watching", body, cx).id("inspector-watching"))
}

/// Proposed changes: the files this session edited, with their added and removed lines.
fn changes_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let files = s.changed_files();
    if files.is_empty() {
        return None;
    }
    let rows = files.into_iter().map(|(path, add, del)| {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into());
        let dir = path.strip_prefix(&s.cwd).unwrap_or(&path).parent();
        let dir = dir.map(wai_settings::shown).unwrap_or_default();
        h_flex()
            .gap_2()
            .items_start()
            .child(
                Icon::new(IconName::File)
                    .size(px(14.))
                    .text_color(aurora::nevoa(cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(fonts::ui(cx, 13.))
                            .text_color(aurora::tinta(cx))
                            .child(name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(aurora::nevoa_2(cx))
                            .child(dir),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .text_size(fonts::ui(cx, 12.))
                    .child(div().text_color(aurora::ok(cx)).child(format!("+{add}")))
                    .child(div().text_color(aurora::erro(cx)).child(format!("-{del}"))),
            )
    });
    let body = v_flex()
        .id("inspector-changes-rows")
        .test_support()
        .aria_label("Proposed changes")
        .gap_2()
        .children(rows);
    Some(section("Proposed changes", body, cx).id("inspector-changes"))
}

pub(crate) fn plan_row(entry: &PlanEntry, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (icon, color) = match entry.status.as_str() {
        "completed" => (IconName::CircleCheck, theme.success),
        "in_progress" => (IconName::Loader, theme.blue),
        _ => (IconName::Minus, theme.muted_foreground),
    };
    h_flex()
        .gap_1()
        .text_xs()
        .text_color(theme.foreground)
        .child(Icon::new(icon).with_size(px(12.)).text_color(color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(entry.content.clone()),
        )
}

impl Render for AgentsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sessions.is_empty() {
            return div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("No open sessions")
                .into_any_element();
        }
        v_flex()
            .id("agents")
            .size_full()
            .pt_2()
            .overflow_y_scroll()
            .children(
                self.sessions
                    .iter()
                    .enumerate()
                    .map(|(ix, s)| div().px_2().pb_2().child(self.card(ix, s, cx))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
    use wai_settings::{AppState, Settings};

    use super::{PlanEntry, context_fraction, status_label, subagent_line, summary, usage_text};
    use crate::chat::TurnState;
    use crate::sidebar::SidebarTab;
    use wai_agent::SubagentState;

    use crate::workspace::Pane;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{click, fake_settings, open, open_at, start_now, wait_until};

    #[test]
    fn plan_rows_are_capped() {
        let entry = |i: usize| PlanEntry {
            content: format!("step {i}"),
            status: "pending".into(),
        };
        let plan: Vec<_> = (0..11).map(entry).collect();
        let text = summary("t", None, &plan, &[], None);
        assert!(
            text.contains("step 7") && !text.contains("step 8"),
            "{text}"
        );
        assert!(text.ends_with("; +3 more"), "{text}");
        assert!(!summary("t", None, &plan[..8], &[], None).contains("more"));
    }

    /// Only a running subagent, or one that needs the user, has a line.
    #[test]
    fn subagent_lines_show_only_live_ones() {
        use SubagentState as S;
        assert_eq!(
            subagent_line("Explore", S::Running, Some("Read lib.rs")).as_deref(),
            Some("Explore · Working · Read lib.rs")
        );
        assert_eq!(
            subagent_line("Explore", S::NeedsYou, None).as_deref(),
            Some("Explore · Needs you")
        );
        for state in [S::Done, S::Stopped, S::Failed, S::Ended, S::Unknown] {
            assert_eq!(
                subagent_line("Explore", state, Some("Read")),
                None,
                "{state:?}"
            );
        }
        assert_eq!(
            summary("t", None, &[], &["a · Working".into()], None),
            "t; a · Working"
        );
    }

    #[test]
    fn labels_and_usage() {
        let err = TurnState::Error("x".into());
        assert_eq!(status_label(&TurnState::Working, true), Some("Working"));
        assert_eq!(status_label(&TurnState::NeedsYou, true), Some("Needs you"));
        assert_eq!(status_label(&err, false), Some("Error"));
        assert_eq!(status_label(&TurnState::Idle, true), Some("Done"));
        assert_eq!(status_label(&TurnState::Idle, false), None);
        assert_eq!(status_label(&err, true), Some("Error"));
        assert_eq!(usage_text(12_300, 200_000), "12.3k / 200k (6%)");
        assert_eq!(usage_text(0, 0), "0 / 0 (0%)");
    }

    #[test]
    fn context_fraction_clamps() {
        assert_eq!(context_fraction(82_000, 200_000), 0.41);
        assert_eq!(context_fraction(300, 200), 1.0);
        assert_eq!(context_fraction(5, 0), 0.0);
    }

    fn new_session(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) {
        start_now(workspace, cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), n);
    }

    #[gpui_kit::test]
    fn agents_tab_shows_needs_you_and_plan(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission --plan"));
        new_session(&workspace, 1, cx);
        let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        new_session(&workspace, 2, cx);
        let second = workspace.read_with(cx, |w, _| w.sessions[1].clone());

        // The focused pane holds the second session; the first needs the user, with a plan.
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx))
        });
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "needs you", |cx| {
            first.read_with(cx, |s, _| {
                s.model.state == TurnState::NeedsYou && s.model.plan.len() == 3
            })
        });
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(second.clone(), false, window, cx));
            window.render_frame(cx);
            window.click("tab-agents", cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("agent-card", 1usize));
            let card = window.find(("agent-card", 0usize));
            let label = card.label().unwrap_or_default();
            for text in [
                ", Needs you",
                "; Read the code (completed)",
                "; Write the change (in_progress)",
                "; Run the tests (pending)",
            ] {
                assert!(label.contains(text), "{text:?} not in {label:?}");
            }
            window.click(("agent-card", 0usize), cx);
        });
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes[w.focused_pane].session(), Some(&first));
        });
    }

    /// A background subagent waiting on its card, after the turn, has a line under the session's
    /// card; the line goes once it finishes.
    #[gpui_kit::test]
    fn agents_tab_lists_running_subagents(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(
            cx,
            fake_settings("--subagent --background --ask-permission"),
        );
        new_session(&workspace, 1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the subagent to need the user after the turn", |cx| {
            session.read_with(cx, |s, _| {
                s.model.done
                    && s.model
                        .subagents
                        .iter()
                        .any(|a| a.state == SubagentState::NeedsYou)
            })
        });
        let label = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let card = window.find(("agent-card", 0usize));
                card.label().unwrap_or_default().to_string()
            })
        };
        click("tab-agents", cx);
        let text = label(cx);
        assert!(
            text.contains("; Explore the code · Needs you · Write notes.md"),
            "{text:?}"
        );

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("perm-allow_once", cx);
        });
        wait_until(cx, "the subagent to finish", |cx| {
            session.read_with(cx, |s, _| {
                s.model
                    .subagents
                    .iter()
                    .any(|a| a.state == SubagentState::Done)
            })
        });
        let text = label(cx);
        assert!(!text.contains("Explore the code"), "{text:?}");
    }

    fn found(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    }

    /// The header's button moves the view to its own panel right of the panes, without the
    /// sidebar's tab, and back.
    #[gpui_kit::test]
    fn agents_move_to_the_right_and_back(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_resize(size(px(1400.), px(900.)));
        assert!(!found("topbar-agents", cx));
        assert!(cx.debug_bounds("agents-panel").is_none());

        click("tab-agents", cx);
        click("agents-move", cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.agents_right && !w.agents_collapsed);
            assert_eq!(w.sidebar_tab, SidebarTab::Sessions);
        });
        assert!(found("tab-agents", cx), "the item stays on the rail");
        assert!(found("tab-search", cx) && found("topbar-agents", cx));
        let panel = cx.debug_bounds("agents-panel").expect("panel drawn");
        let pane = cx.debug_bounds("pane-0").expect("pane drawn");
        let sidebar = cx.debug_bounds("sidebar").expect("sidebar drawn");
        assert!(panel.left() >= pane.right(), "{panel:?} {pane:?}");
        assert_eq!(panel.size.width, sidebar.size.width);

        click("agents-move", cx);
        workspace.read_with(cx, |w, _| {
            assert!(!w.agents_right);
            assert_eq!(w.sidebar_tab, SidebarTab::Agents);
        });
        assert!(found("tab-agents", cx) && found("agents-move", cx));
        assert!(!found("topbar-agents", cx) && !found("agents-collapse", cx));
        assert!(cx.debug_bounds("agents-panel").is_none());
        // In the sidebar there is nothing to collapse.
        cx.simulate_keystrokes("secondary-alt-b");
        assert!(workspace.read_with(cx, |w, _| !w.agents_collapsed));
    }

    /// Collapsing hides the whole panel; the top bar's button and the shortcut toggle it.
    #[gpui_kit::test]
    fn agents_panel_collapses(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.update(|_, cx| workspace.update(cx, |w, cx| w.move_agents(cx)));
        let shown = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
            let drawn = cx.debug_bounds("agents-panel").is_some();
            assert_eq!(drawn, workspace.read_with(cx, |w, _| !w.agents_collapsed));
            drawn
        };
        assert!(shown(cx));
        click("agents-collapse", cx);
        assert!(!shown(cx));
        assert!(
            found("topbar-agents", cx),
            "the button stays to show it again"
        );
        click("topbar-agents", cx);
        assert!(shown(cx));
        click("topbar-agents", cx);
        assert!(!shown(cx));
        cx.simulate_keystrokes("secondary-alt-b");
        assert!(shown(cx));
        cx.simulate_keystrokes("secondary-alt-b");
        assert!(!shown(cx));
    }

    /// The position and the collapsed state are written on each change and come back at launch.
    #[gpui_kit::test]
    fn agents_position_is_saved_and_restored(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            agents_right: true,
            agents_collapsed: true,
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.agents_right && w.agents_collapsed));
        assert!(cx.debug_bounds("agents-panel").is_none());

        click("topbar-agents", cx);
        let state = AppState::load(&path);
        assert!(state.agents_right && !state.agents_collapsed);
        click("agents-collapse", cx);
        assert!(AppState::load(&path).agents_collapsed);
        click("topbar-agents", cx);
        click("agents-move", cx);
        let state = AppState::load(&path);
        assert!(!state.agents_right && !state.agents_collapsed);
    }

    /// On the right there are no session cards (the inspector lists the open session's agents),
    /// and the top bar's button counts the sessions that need the user.
    #[gpui_kit::test]
    fn right_panel_card_shows_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
        cx.simulate_resize(size(px(1400.), px(900.)));
        new_session(&workspace, 1, cx);
        let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        new_session(&workspace, 2, cx);
        let second = workspace.read_with(cx, |w, _| w.sessions[1].clone());
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.move_agents(cx);
                w.show(first.clone(), false, window, cx)
            })
        });
        let label = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let button = window.find("topbar-agents");
                button.label().unwrap_or_default().to_string()
            })
        };
        assert_eq!(label(cx), "Toggle agents");
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "needs you", |cx| {
            first.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(second.clone(), false, window, cx))
        });
        cx.run_until_parked();
        assert_eq!(label(cx), "Toggle agents · 1 needs you");

        // The inspector lists no other session's card.
        assert!(!found(("agent-card", 0usize), cx));
    }

    /// Opens the workspace with the inspector on the right and a window wide enough to draw it.
    fn open_inspector<'a>(
        cx: &'a mut TestAppContext,
        flag: &str,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(flag));
        cx.simulate_resize(size(px(1400.), px(900.)));
        workspace.update(cx, |w, _| w.agents_right = true);
        (workspace, cx)
    }

    fn why(cx: &mut VisualTestContext) -> Option<String> {
        crate::sidebar::tests::label("inspector-why-text", cx)
    }

    fn ask_a_question(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = open_inspector(cx, "--ask-question");
        let session = start_now(&workspace, cx);
        cx.simulate_input("ask");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the question", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        (workspace, cx)
    }

    #[gpui_kit::test]
    fn inbox_why_it_needs_you_for_a_question(cx: &mut TestAppContext) {
        let (workspace, cx) = ask_a_question(cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            s.agent = "claude".into();
            cx.notify();
        });
        cx.run_until_parked();
        let asked = session.read_with(cx, |s, _| {
            let Some(crate::chat::ChatItem::Question { request, .. }) = s.model.waiting.first()
            else {
                panic!("no question");
            };
            request.message.replace('\n', " ")
        });
        let said = why(cx).expect("the section is shown");
        assert!(said.starts_with(&format!("Asks: {asked}")), "{said}");
        assert!(said.ends_with(" Claude waits for your answer."), "{said}");
    }

    #[gpui_kit::test]
    fn inbox_why_it_needs_you_shows_the_error(cx: &mut TestAppContext) {
        let (workspace, cx) = open_inspector(cx, "");
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| {
            s.model.state = TurnState::Error("the agent exited with status 1".into());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(why(cx).as_deref(), Some("the agent exited with status 1"));
    }

    #[gpui_kit::test]
    fn inbox_no_why_section_without_a_wait(cx: &mut TestAppContext) {
        let (workspace, cx) = ask_a_question(cx);
        assert!(why(cx).is_some());
        // Answering ends the wait; the section goes.
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            s.model.state = TurnState::Idle;
            s.model.waiting.clear();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(why(cx), None);
    }

    #[gpui_kit::test]
    fn inbox_inspector_shows_the_snooze(cx: &mut TestAppContext) {
        let (workspace, cx) = open_inspector(cx, "");
        let session = start_now(&workspace, cx);
        let at = crate::lifecycle::unix_now();
        session.update(cx, |s, cx| {
            let l = crate::lifecycle::Lifecycle::Snoozed {
                until: at + 7200,
                at,
            };
            s.set_lifecycle(l, cx);
        });
        cx.run_until_parked();
        let label =
            |id: &'static str, cx: &mut VisualTestContext| crate::sidebar::tests::label(id, cx);
        let on = crate::lifecycle::snoozed_on(at, chrono::Local::now());
        assert!(on.starts_with("Today, "), "{on}");
        assert_eq!(label("inspector-snoozed-on", cx), Some(on));
        assert_eq!(
            label("inspector-snoozed-early", cx).as_deref(),
            Some("Approvals, questions, errors")
        );
        // A session that is not snoozed has no such section.
        session.update(cx, |s, cx| {
            s.set_lifecycle(crate::lifecycle::Lifecycle::Active, cx)
        });
        cx.run_until_parked();
        assert_eq!(label("inspector-snoozed-on", cx), None);
    }

    #[gpui_kit::test]
    fn inbox_inspector_lists_only_this_sessions_agents(cx: &mut TestAppContext) {
        let (workspace, cx) = open_inspector(cx, "--subagent --ask-permission");
        let first = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the subagent's request", |cx| {
            first.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        first.update(cx, |s, cx| {
            s.agent = "claude".into();
            cx.notify();
        });
        // A second session, idle and in front: its inspector does not list the first one's.
        let _second = start_now(&workspace, cx);
        let agent = |k: usize, cx: &mut VisualTestContext| {
            crate::sidebar::tests::label(("inspector-agent", k), cx)
        };
        assert!(agent(0, cx).is_some());
        assert_eq!(agent(1, cx), None, "only this session's agents");
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx))
        });
        cx.run_until_parked();
        let main = agent(0, cx).expect("the session's agent");
        assert!(
            main.starts_with("Claude, Waiting on Explore the code"),
            "{main}"
        );
        let sub = agent(1, cx).expect("its subagent");
        assert!(sub.starts_with("Explore the code, Wants to edit "), "{sub}");
        assert_eq!(agent(2, cx), None);
        for gone in ["agent-card", "inspector-context-section"] {
            assert!(!found(gone, cx) && !found((gone, 0usize), cx), "{gone}");
        }
    }

    #[gpui_kit::test]
    fn inbox_snoozed_inspector_shows_only_snoozed(cx: &mut TestAppContext) {
        let (workspace, cx) = open_inspector(cx, "");
        let session = start_now(&workspace, cx);
        assert!(crate::sidebar::tests::label(("inspector-agent", 0usize), cx).is_some());
        let at = crate::lifecycle::unix_now();
        session.update(cx, |s, cx| {
            let l = crate::lifecycle::Lifecycle::Snoozed {
                until: at + 7200,
                at,
            };
            s.set_lifecycle(l, cx);
        });
        cx.run_until_parked();
        assert!(found("inspector-snoozed-on", cx));
        for gone in [
            "inspector-agent",
            "inspector-why",
            "inspector-changes",
            "agents-move",
        ] {
            assert!(!found(gone, cx) && !found((gone, 0usize), cx), "{gone}");
        }
    }

    /// A repository with `src/new.rs` staged, `src/lib.rs` modified and `notes.md` untracked.
    fn dirty_repo(dir: &std::path::Path) -> std::path::PathBuf {
        use crate::git::tests::{git, repo_with};
        let repo = repo_with(dir, &[]);
        std::fs::create_dir(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/lib.rs"), "one\ntwo\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-m", "lib"]);
        std::fs::write(repo.join("src/new.rs"), "a\nb\nc\n").unwrap();
        git(&repo, &["add", "src/new.rs"]);
        std::fs::write(repo.join("src/lib.rs"), "one\nthree\n").unwrap();
        std::fs::write(repo.join("notes.md"), "x\n").unwrap();
        repo
    }

    fn sc_label(id: &str, cx: &mut VisualTestContext) -> Option<String> {
        crate::sidebar::tests::label(gpui_kit::SharedString::from(id.to_string()), cx)
    }

    #[gpui_kit::test]
    fn cpr_source_control_sits_under_agents_and_why(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo_with;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, session, _sc, cx) = in_repo_with("--ask-question", &repo, cx);
        cx.simulate_input("ask");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the question", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        wait_until(cx, "the why section", |cx| found("inspector-why-text", cx));
        let top = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().top()
            })
        };
        let (agents, why, sc) = (
            top("agents-move", cx),
            top("inspector-why-text", cx),
            top("sc-branch", cx),
        );
        assert!(agents < why && why < sc, "{agents:?} {why:?} {sc:?}");
        assert!(
            !found("inspector-changes-rows", cx),
            "in place of Proposed changes"
        );
    }

    /// A session in `repo` whose pull request is `pr`.
    fn with_pr(
        cx: &mut TestAppContext,
        edit: impl FnOnce(&mut wai_settings::PullRequest),
    ) -> (tempfile::TempDir, Entity<Workspace>, &mut VisualTestContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (workspace, session, _sc, cx) = in_repo(&repo, cx);
        let mut pr = wai_settings::PullRequest {
            number: 42,
            url: "https://github.com/o/r/pull/42".into(),
            title: "Retry update downloads on 502".into(),
            head: "fix/updater-502".into(),
            base: "main".into(),
            watching: true,
            ..Default::default()
        };
        edit(&mut pr);
        workspace.update(cx, |w, cx| w.set_pr(&session, Some(pr), cx));
        cx.run_until_parked();
        (tmp, workspace, cx)
    }

    #[gpui_kit::test]
    fn cpr_pull_request_section_under_source_control(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (workspace, session, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert!(!found("pr-title", cx), "no section without a pull request");
        let pr = wai_settings::PullRequest {
            number: 42,
            title: "T".into(),
            ..Default::default()
        };
        workspace.update(cx, |w, cx| w.set_pr(&session, Some(pr), cx));
        cx.run_until_parked();
        let top = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().top()
            })
        };
        let (sc, pr) = (top("sc-branch", cx), top("pr-title", cx));
        assert!(sc < pr, "{sc:?} {pr:?}");
    }

    #[gpui_kit::test]
    fn cpr_pull_request_section_shows_number_title_and_branches(cx: &mut TestAppContext) {
        let (_tmp, _w, cx) = with_pr(cx, |_| {});
        assert_eq!(
            sc_label("pr-title", cx).as_deref(),
            Some("#42 Retry update downloads on 502")
        );
        assert_eq!(
            sc_label("pr-branches", cx).as_deref(),
            Some("fix/updater-502 into main")
        );
    }

    #[gpui_kit::test]
    fn cpr_checks_running_shows_spinner_and_time(cx: &mut TestAppContext) {
        use wai_settings::{Check, CheckStatus};
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 40;
        let (_tmp, _w, cx) = with_pr(cx, |pr| {
            pr.checks = (0..7)
                .map(|n| Check {
                    name: format!("c{n}"),
                    status: CheckStatus::Running,
                    started: Some(started),
                    ..Default::default()
                })
                .collect();
        });
        assert_eq!(
            sc_label("pr-checks", cx).as_deref(),
            Some("7 checks running")
        );
        assert!(sc_found("pr-spinner", cx));
        let since = sc_label("pr-since", cx).unwrap();
        let (m, s) = since.split_once(':').unwrap_or_default();
        let secs = m.parse::<i64>().unwrap_or(-1) * 60 + s.parse::<i64>().unwrap_or(0);
        assert!((40..55).contains(&secs), "{since}"); // 0:40, plus a slow runner's lag
    }

    #[gpui_kit::test]
    fn cpr_failed_checks_summarise_the_passed_ones(cx: &mut TestAppContext) {
        use wai_settings::{Check, CheckStatus};
        let (_tmp, _w, cx) = with_pr(cx, |pr| {
            let check = |name: &str, status| Check {
                name: name.into(),
                status,
                ..Default::default()
            };
            pr.checks = vec![check("clippy", CheckStatus::Failed)];
            pr.checks
                .extend((0..5).map(|n| check(&format!("c{n}"), CheckStatus::Passed)));
        });
        assert_eq!(
            sc_label("pr-checks", cx).as_deref(),
            Some("5 other checks passed")
        );
        assert_eq!(sc_label("pr-since", cx).as_deref(), Some("passed"));
    }

    #[gpui_kit::test]
    fn cpr_open_in_browser_opens_the_url(cx: &mut TestAppContext) {
        let (_tmp, _w, cx) = with_pr(cx, |_| {});
        click("pr-open", cx);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/o/r/pull/42")
        );
    }

    fn saved_pr(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> wai_settings::PullRequest {
        w.read_with(cx, |w, cx| {
            let pane = w.panes.get(w.focused_pane).and_then(Pane::session);
            pane.and_then(|s| s.read(cx).pr.clone()).unwrap()
        })
    }

    #[gpui_kit::test]
    fn cpr_watching_section_lists_checks_wakes_stops(cx: &mut TestAppContext) {
        let (_tmp, _w, cx) = with_pr(cx, |_| {});
        for (id, said) in [
            ("Checks", "Checks, Every 2 min"),
            ("Wakes", "Wakes, Failed checks, reviews"),
            ("Stops", "Stops, Merge, close or archive"),
        ] {
            assert_eq!(sc_label(id, cx).as_deref(), Some(said));
        }
        assert_eq!(
            sc_label("pr-stop-watching", cx).as_deref(),
            Some("Stop Watching")
        );
        assert!(sc_found("pr-open", cx));
        let top = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().top()
            })
        };
        assert!(
            top("pr-title", cx) < top("Checks", cx),
            "under Pull Request"
        );
    }

    #[gpui_kit::test]
    fn cpr_stop_watching_stops_at_once(cx: &mut TestAppContext) {
        let (_tmp, w, cx) = with_pr(cx, |_| {});
        click("pr-stop-watching", cx);
        assert!(!saved_pr(&w, cx).watching);
        assert!(!sc_found("pr-stop-watching", cx));
        assert_eq!(
            sc_label("pr-start-watching", cx).as_deref(),
            Some("Start Watching")
        );
    }

    #[gpui_kit::test]
    fn cpr_start_watching_restarts_with_a_baseline(cx: &mut TestAppContext) {
        let (_tmp, w, cx) = with_pr(cx, |pr| {
            pr.watching = false;
            pr.baselined = true;
            pr.failures = 3;
            pr.comment_wakes = 4;
            pr.seen_failed = vec!["abc/clippy".into()];
            pr.stopped = Some("boom".into());
        });
        click("pr-start-watching", cx);
        let pr = saved_pr(&w, cx);
        assert!(pr.watching && !pr.baselined && pr.stopped.is_none());
        assert_eq!((pr.failures, pr.comment_wakes), (0, 0));
        assert!(pr.seen_failed.is_empty());
        assert_eq!(
            sc_label("pr-stop-watching", cx).as_deref(),
            Some("Stop Watching")
        );
    }

    #[gpui_kit::test]
    fn cpr_stopped_watch_shows_why(cx: &mut TestAppContext) {
        let (_tmp, _w, cx) = with_pr(cx, |pr| {
            pr.watching = false;
            pr.stopped = Some("Stopped after 10 wakes from comments alone".into());
        });
        assert_eq!(
            sc_label("pr-stopped", cx).as_deref(),
            Some("Stopped after 10 wakes from comments alone")
        );
        assert!(sc_found("pr-start-watching", cx));
        assert!(!sc_found("Checks", cx), "the list shows while watching");
    }

    #[gpui_kit::test]
    fn cpr_outside_git_shows_proposed_changes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("note.txt");
        let flag = format!("--steps 1 --edit {}", wai_agent::quote(&file));
        let (workspace, cx) = open_inspector(cx, &flag);
        let session = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the permission card", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        click("perm-allow_once", cx);
        wait_until(cx, "the proposed changes", |cx| {
            found("inspector-changes-rows", cx)
        });
        assert!(!found("sc-branch", cx));
    }

    #[gpui_kit::test]
    fn cpr_branch_line_has_the_ahead_behind_tooltip(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        assert_eq!(sc_label("sc-branch", cx).as_deref(), Some("main"));
        let tip = cx.update(|window, cx| {
            window.render_frame(cx);
            let sync = window.find("sc-sync");
            sync.description().map(|d| d.to_string())
        });
        assert_eq!(tip.as_deref(), Some("Commits ahead and behind origin"));
        assert_eq!(
            sc_label("sc-sync", cx).as_deref(),
            Some("2 ahead, 0 behind")
        );
    }

    #[gpui_kit::test]
    fn cpr_rows_show_icon_name_folder_counts_letter(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let row = |group: &str, path: &str, part: &str, cx: &mut VisualTestContext| {
            sc_label(&format!("sc-row-{group}-{path}-{part}"), cx)
        };
        for (group, path, name, folder, counts, letter) in [
            ("Staged", "src/new.rs", "new.rs", Some("src"), "+3 -0", "A"),
            ("Changes", "src/lib.rs", "lib.rs", Some("src"), "+1 -1", "M"),
            ("Changes", "notes.md", "notes.md", None, "+1 -0", "U"),
        ] {
            assert!(row(group, path, "icon", cx).is_some(), "{path} icon");
            assert_eq!(row(group, path, "name", cx).as_deref(), Some(name));
            assert_eq!(row(group, path, "folder", cx).as_deref(), folder);
            assert_eq!(row(group, path, "counts", cx).as_deref(), Some(counts));
            assert_eq!(row(group, path, "letter", cx).as_deref(), Some(letter));
        }
    }

    #[gpui_kit::test]
    fn cpr_row_name_wins_over_a_long_folder(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let deep = "crates/wai/src/updater/".repeat(12);
        std::fs::create_dir_all(repo.join(&deep)).unwrap();
        std::fs::write(repo.join(&deep).join("tests.rs"), "x").unwrap();
        std::fs::write(repo.join("tests.rs"), "x").unwrap();
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let width = |path: &str, cx: &mut VisualTestContext| {
            let id = gpui_kit::SharedString::from(format!("sc-row-Changes-{path}-name"));
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().size.width
            })
        };
        let alone = width("tests.rs", cx);
        let deep_path = format!("{deep}tests.rs");
        assert_eq!(
            width(&deep_path, cx),
            alone,
            "the folder gives way, not the name"
        );
    }

    #[gpui_kit::test]
    fn cpr_group_headings_show_name_and_count(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        for (group, count) in [("Staged", "1"), ("Changes", "2")] {
            let name = sc_label(&format!("sc-group-{group}-name"), cx);
            assert_eq!(name.as_deref(), Some(group));
            let n = sc_label(&format!("sc-group-{group}-count"), cx);
            assert_eq!(n.as_deref(), Some(count));
        }
    }

    #[gpui_kit::test]
    fn cpr_empty_groups_read_their_words(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let staged = sc_label("sc-group-Staged-empty", cx);
        assert_eq!(staged.as_deref(), Some("Nothing staged"));
        let changes = sc_label("sc-group-Changes-empty", cx);
        assert_eq!(changes.as_deref(), Some("No changes"));
    }

    #[gpui_kit::test]
    fn cpr_more_than_300_files_reads_n_more(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        for n in 0..305 {
            std::fs::write(repo.join(format!("f{n:03}.txt")), "x").unwrap();
        }
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let more = sc_label("sc-group-Changes-more", cx);
        assert_eq!(more.as_deref(), Some("5 more files"));
        assert!(sc_label("sc-row-Changes-f299.txt-name", cx).is_some());
        assert!(sc_label("sc-row-Changes-f300.txt-name", cx).is_none());
        assert_eq!(
            sc_label("sc-group-Changes-count", cx).as_deref(),
            Some("305")
        );
    }

    /// The row of `path` in `group`, and whether it is drawn.
    fn sc_row(group: &str, path: &str) -> String {
        format!("sc-row-{group}-{path}")
    }

    fn sc_found(id: &str, cx: &mut VisualTestContext) -> bool {
        found(gpui_kit::SharedString::from(id.to_string()), cx)
    }

    /// A button of the section: drawn, and not transparent.
    fn sc_visible(id: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .try_find(gpui_kit::SharedString::from(id.to_string()))
                .is_some_and(|b| b.visible())
        })
    }

    fn sc_hover(id: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.hover(gpui_kit::SharedString::from(id.to_string()), cx));
    }

    fn sc_unhover(cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(
            gpui_kit::point(px(0.), px(0.)),
            None,
            gpui_kit::Modifiers::none(),
        );
    }

    /// Presses a button of the section with the pointer on it.
    fn sc_press(id: &str, cx: &mut VisualTestContext) {
        let id = gpui_kit::SharedString::from(id.to_string());
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id.clone()).bounds().center()
        });
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        click(id, cx);
    }

    /// Tab until `id` has the focus; whether it did.
    fn sc_tab_to(id: &str, cx: &mut VisualTestContext) -> bool {
        let id = gpui_kit::SharedString::from(id.to_string());
        for _ in 0..300 {
            let focused = cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find(id.clone()).and_then(|b| b.focused())
            });
            if focused == Some(true) {
                return true;
            }
            cx.simulate_keystrokes("tab");
        }
        false
    }

    fn sc_status(repo: &std::path::Path) -> String {
        crate::git::tests::git(repo, &["status", "--porcelain"])
    }

    #[gpui_kit::test]
    fn cpr_changes_row_shows_discard_and_stage_on_hover_and_focus(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let row = sc_row("Changes", "src/lib.rs");
        let (discard, stage) = (format!("{row}-discard"), format!("{row}-stage"));
        assert!(
            !sc_visible(&discard, cx) && !sc_visible(&stage, cx),
            "hidden"
        );
        sc_hover(&row, cx);
        assert!(
            sc_visible(&discard, cx) && sc_visible(&stage, cx),
            "hovered"
        );
        assert_eq!(
            sc_label(&discard, cx).as_deref(),
            Some("Discard changes\u{2026}")
        );
        assert_eq!(sc_label(&stage, cx).as_deref(), Some("Stage"));
        sc_unhover(cx);
        assert!(!sc_visible(&stage, cx));
        assert!(sc_tab_to(&stage, cx), "Tab reaches Stage");
        assert!(sc_visible(&stage, cx), "shown while focused");
    }

    #[gpui_kit::test]
    fn cpr_staged_row_shows_unstage_on_hover_and_focus(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let row = sc_row("Staged", "src/new.rs");
        let unstage = format!("{row}-unstage");
        assert!(!sc_visible(&unstage, cx), "hidden");
        sc_hover(&row, cx);
        assert!(sc_visible(&unstage, cx), "hovered");
        assert_eq!(sc_label(&unstage, cx).as_deref(), Some("Unstage"));
        assert!(!sc_found(&format!("{row}-stage"), cx));
        sc_unhover(cx);
        assert!(sc_tab_to(&unstage, cx), "Tab reaches Unstage");
        assert!(sc_visible(&unstage, cx), "shown while focused");
    }

    #[gpui_kit::test]
    fn cpr_stage_click_moves_the_row(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press(&format!("{}-stage", sc_row("Changes", "src/lib.rs")), cx);
        wait_until(cx, "the row in Staged", |cx| {
            sc_found(&sc_row("Staged", "src/lib.rs"), cx)
        });
        assert!(!sc_found(&sc_row("Changes", "src/lib.rs"), cx));
        assert!(sc_status(&repo).contains("M  src/lib.rs"));
    }

    #[gpui_kit::test]
    fn cpr_unstage_click_moves_the_row(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press(&format!("{}-unstage", sc_row("Staged", "src/new.rs")), cx);
        wait_until(cx, "the row in Changes", |cx| {
            sc_found(&sc_row("Changes", "src/new.rs"), cx)
        });
        assert!(!sc_found(&sc_row("Staged", "src/new.rs"), cx));
        assert_eq!(
            std::fs::read_to_string(repo.join("src/new.rs")).unwrap(),
            "a\nb\nc\n",
            "the changes stay in the file"
        );
    }

    #[gpui_kit::test]
    fn cpr_stage_all_stages_untracked_too(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press("sc-group-Changes-stage-all", cx);
        wait_until(cx, "Changes empty", |cx| {
            sc_found("sc-group-Changes-empty", cx)
        });
        let status = sc_status(&repo);
        assert!(!status.contains("??") && !status.contains(" M"), "{status}");
        assert!(sc_found(&sc_row("Staged", "notes.md"), cx));
        assert!(sc_found(&sc_row("Staged", "src/lib.rs"), cx));
    }

    #[gpui_kit::test]
    fn cpr_unstage_all_keeps_the_changes(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press("sc-group-Staged-unstage-all", cx);
        wait_until(cx, "Staged empty", |cx| {
            sc_found("sc-group-Staged-empty", cx)
        });
        assert!(!sc_status(&repo).contains("A  "));
        assert!(repo.join("src/new.rs").exists());
        assert!(sc_found(&sc_row("Changes", "src/new.rs"), cx));
    }

    #[gpui_kit::test]
    fn cpr_clicking_a_row_opens_review_at_the_file(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (workspace, _s, _sc, cx) = in_repo(&repo, cx);
        click(sc_row("Changes", "src/lib.rs"), cx);
        let reviewing = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| {
                w.panes.iter().any(|p| matches!(p, Pane::Review(_)))
            })
        };
        wait_until(cx, "Review", |cx| reviewing(cx));
        let top = |label: &str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window
                    .try_find_by_label(label)
                    .map(|header| header.bounds().top())
            })
        };
        wait_until(cx, "the file's header", |cx| {
            top("src/lib.rs", cx).is_some()
        });
        let tab = cx.update(|window, _| window.find("review-tab-uncommitted").selected());
        assert_eq!(tab, Some(true), "the Uncommitted tab");
        let tabs = cx.update(|window, _| window.find("review-tab-uncommitted").bounds());
        // At the top of the list, right under the tabs; below them it would be a later card.
        let file = top("src/lib.rs", cx).unwrap();
        assert!(file - tabs.bottom() < px(40.), "{file:?} {tabs:?}");
    }

    #[gpui_kit::test]
    fn cpr_conflicts_group_sits_above_staged_and_staging_resolves(cx: &mut TestAppContext) {
        use crate::git::tests::{git, repo_with};
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        git(&repo, &["checkout", "-b", "other"]);
        std::fs::write(repo.join("a.txt"), "other").unwrap();
        git(&repo, &["commit", "-am", "other"]);
        git(&repo, &["checkout", "main"]);
        std::fs::write(repo.join("a.txt"), "main").unwrap();
        git(&repo, &["commit", "-am", "main"]);
        let merge = std::process::Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=wai",
                "-c",
                "user.email=wai@example.invalid",
            ])
            .args(["merge", "other"])
            .output()
            .unwrap();
        assert!(!merge.status.success());
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        let top = |id: &str, cx: &mut VisualTestContext| {
            let id = gpui_kit::SharedString::from(id.to_string());
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().top()
            })
        };
        let (conflicts, staged) = (
            top("sc-group-Conflicts-name", cx),
            top("sc-group-Staged-name", cx),
        );
        assert!(conflicts < staged, "{conflicts:?} {staged:?}");
        assert_eq!(
            sc_label("sc-row-Conflicts-a.txt-letter", cx).as_deref(),
            Some("C")
        );
        sc_press(&format!("{}-stage", sc_row("Conflicts", "a.txt")), cx);
        wait_until(cx, "the conflict resolved", |cx| {
            !sc_found("sc-group-Conflicts-name", cx)
        });
        assert!(sc_found(&sc_row("Staged", "a.txt"), cx));
    }

    /// The open dialog's title and body.
    fn sc_dialog(cx: &mut VisualTestContext) -> (Option<String>, Option<String>) {
        cx.update(|window, _| {
            let label = |id: &'static str| {
                window
                    .try_find(id)
                    .and_then(|e| e.label().map(String::from))
            };
            (label("confirm-heading"), label("confirm-body"))
        })
    }

    #[gpui_kit::test]
    fn cpr_discard_on_a_tracked_file_asks_discard_changes(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press(&format!("{}-discard", sc_row("Changes", "src/lib.rs")), cx);
        let (title, body) = sc_dialog(cx);
        assert_eq!(title.as_deref(), Some("Discard changes to \"lib.rs\"?"));
        assert_eq!(
            body.as_deref(),
            Some("This will revert the unstaged changes to this file. This cannot be undone.")
        );
        let words = cx.update(|window, _| {
            (
                window.find("confirm").label().map(String::from),
                window.find("cancel").label().map(String::from),
            )
        });
        assert_eq!(words, (Some("Discard".into()), Some("Cancel".into())));
    }

    #[gpui_kit::test]
    fn cpr_discard_on_an_untracked_file_asks_delete(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press(&format!("{}-discard", sc_row("Changes", "notes.md")), cx);
        let (title, body) = sc_dialog(cx);
        assert_eq!(title.as_deref(), Some("Delete \"notes.md\"?"));
        assert_eq!(
            body.as_deref(),
            Some("This will permanently delete this file. This cannot be undone.")
        );
        let confirm = cx.update(|window, _| window.find("confirm").label().map(String::from));
        assert_eq!(confirm.as_deref(), Some("Delete"));
    }

    #[gpui_kit::test]
    fn cpr_discard_all_asks_with_the_count(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press("sc-group-Changes-discard-all", cx);
        let (title, body) = sc_dialog(cx);
        assert_eq!(title.as_deref(), Some("Discard all unstaged changes?"));
        assert_eq!(
            body.as_deref(),
            Some(
                "This will revert unstaged changes and permanently delete any untracked files among these 2 files. This cannot be undone."
            )
        );
        let confirm = cx.update(|window, _| window.find("confirm").label().map(String::from));
        assert_eq!(confirm.as_deref(), Some("Discard All"));
    }

    #[gpui_kit::test]
    fn cpr_confirmed_discard_reverts_and_deletes_keeping_staged(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        // src/new.rs: staged "a b c", then edited again.
        std::fs::write(repo.join("src/new.rs"), "a\nb\nc\nd\n").unwrap();
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        sc_press("sc-group-Changes-discard-all", cx);
        click("confirm", cx);
        wait_until(cx, "Changes empty", |cx| {
            sc_found("sc-group-Changes-empty", cx)
        });
        assert_eq!(
            std::fs::read_to_string(repo.join("src/lib.rs")).unwrap(),
            "one\ntwo\n"
        );
        assert!(
            !repo.join("notes.md").exists(),
            "the untracked file is deleted"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("src/new.rs")).unwrap(),
            "a\nb\nc\n"
        );
        assert_eq!(sc_status(&repo), "A  src/new.rs");
        assert!(sc_found(&sc_row("Staged", "src/new.rs"), cx));
    }

    #[gpui_kit::test]
    fn cpr_cancelled_discard_changes_nothing(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let before = sc_status(&repo);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        sc_press("sc-group-Changes-discard-all", cx);
        click("cancel", cx);
        crate::source_control::tests::settle(400, &sc, cx);
        assert_eq!(sc_status(&repo), before);
        assert_eq!(
            std::fs::read_to_string(repo.join("src/lib.rs")).unwrap(),
            "one\nthree\n"
        );
        assert!(repo.join("notes.md").exists());
        assert_eq!(sc_dialog(cx), (None, None), "the dialog is closed");
    }

    /// The message box's text.
    fn sc_message(
        sc: &Entity<crate::source_control::SourceControl>,
        cx: &mut VisualTestContext,
    ) -> String {
        let input = sc.read_with(cx, |sc, _| sc.message.clone().expect("the box is drawn"));
        input.read_with(cx, |i, _| i.value().to_string())
    }

    fn sc_set_message(
        sc: &Entity<crate::source_control::SourceControl>,
        text: &str,
        cx: &mut VisualTestContext,
    ) {
        let input = sc.read_with(cx, |sc, _| sc.message.clone().expect("the box is drawn"));
        let text = text.to_string();
        cx.update(|window, cx| input.update(cx, |i, cx| i.set_value(text, window, cx)));
    }

    #[gpui_kit::test]
    fn cpr_message_box_has_placeholder_and_sparkles(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        let placeholder = sc.read_with(cx, |sc, cx| {
            sc.message
                .as_ref()
                .unwrap()
                .read(cx)
                .presentation()
                .placeholder()
                .to_string()
        });
        assert_eq!(placeholder, "Message");
        assert_eq!(sc_label("sc-draft", cx).as_deref(), Some("Draft with fake"));
    }

    #[gpui_kit::test]
    fn cpr_sparkles_disabled_without_staged_files(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        crate::git::tests::git(&repo, &["reset", "-q"]);
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        assert_eq!(
            sc_label("sc-draft", cx).as_deref(),
            Some("Stage changes to draft a message")
        );
        assert_eq!(
            cx.update(|window, _| window.find("sc-draft").disabled()),
            Some(true)
        );
    }

    #[gpui_kit::test]
    fn cpr_draft_shows_the_hint_and_stays_out_of_the_transcript(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo_with;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let flags = "--reply 'feat: x' --chunk-delay-ms 600000";
        let (workspace, session, _sc, cx) = in_repo_with(flags, &repo, cx);
        let before = session.read_with(cx, |s, _| s.model.items.len());
        sc_press("sc-draft", cx);
        wait_until(cx, "the drafting hint", |cx| {
            sc_label("sc-hint", cx).as_deref()
                == Some("fake is drafting from the staged diff\u{2026}")
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1, "no session for the draft")
        });
        assert_eq!(session.read_with(cx, |s, _| s.model.items.len()), before);
    }

    #[gpui_kit::test]
    fn cpr_draft_replaces_the_text(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo_with;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, sc, cx) = in_repo_with("--reply 'feat: add new.rs'", &repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "old text", cx);
        sc_press("sc-draft", cx);
        wait_until(cx, "the draft", |cx| {
            sc_message(&sc, cx) == "feat: add new.rs"
        });
        // The drafting line is gone; the primary action's hint is back.
        assert_eq!(
            sc_label("sc-hint", cx).as_deref(),
            Some("Commit the staged files")
        );
    }

    #[gpui_kit::test]
    fn cpr_failed_draft_keeps_the_text(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "mine", cx);
        sc.update(cx, |sc, _| sc.agent = "nobody".into()); // no such agent: the ask fails
        sc_press("sc-draft", cx);
        wait_until(cx, "the failure", |cx| {
            sc_label("sc-hint", cx).as_deref() == Some("Failed to draft the commit message")
        });
        assert_eq!(sc_message(&sc, cx), "mine");
    }

    #[gpui_kit::test]
    fn cpr_draft_past_60s_reads_timed_out(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo_with;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
        let (workspace, _s, sc, cx) = in_repo_with(flags, &repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "mine", cx);
        sc_press("sc-draft", cx);
        wait_until(cx, "the ask to start", |cx| {
            workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(61));
        wait_until(cx, "the timeout", |cx| {
            sc_label("sc-hint", cx).as_deref() == Some("Drafting timed out after 60s")
        });
        assert_eq!(sc_message(&sc, cx), "mine");
    }

    #[gpui_kit::test]
    fn cpr_message_box_grows_to_168px_then_scrolls(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        let height = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                f32::from(window.find("sc-message").bounds().size.height)
            })
        };
        let empty = height(cx);
        assert!(empty >= 56.0, "{empty}");
        sc_set_message(&sc, &"line\n".repeat(4), cx);
        let some = height(cx);
        assert!(some > empty, "{some} > {empty}");
        sc_set_message(&sc, &"line\n".repeat(60), cx);
        let many = height(cx);
        assert!(many <= 168.0, "{many}");
        assert!(many > 150.0, "grew to the cap: {many}");
        sc_set_message(&sc, &"line\n".repeat(120), cx);
        assert_eq!(height(cx), many, "past the cap it scrolls");
    }

    /// A repository with `src/new.rs` staged, a Git identity, and `hook` as its pre-commit hook.
    #[cfg(unix)]
    fn committing_repo(dir: &std::path::Path, hook: &str) -> std::path::PathBuf {
        let repo = dirty_repo(dir);
        crate::git::tests::identity(&repo, true);
        crate::git::tests::hook(&repo, hook);
        repo
    }

    fn sc_ahead(cx: &mut VisualTestContext) -> String {
        sc_label("sc-sync", cx).unwrap_or_default()
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_primary_button_shows_spinner_and_label_while_running(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let go = tmp.path().join("go");
        let hook = format!("while [ ! -f '{}' ]; do sleep 0.05; done", go.display());
        let repo = committing_repo(&tmp.path().join("repo"), &hook);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert!(!sc_found("sc-primary-spinner", cx));
        sc_set_message(&sc, "feat: x", cx);
        struct Release(std::path::PathBuf);
        impl Drop for Release {
            fn drop(&mut self) {
                std::fs::write(&self.0, "").ok();
            }
        }
        let _release = Release(go.clone());
        // A parked executor waits for the hook: click without parking, and look at once.
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("sc-primary").bounds().center()
        });
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.update(|window, cx| window.click("sc-primary", cx));
        assert_eq!(
            sc_label("sc-primary", cx).as_deref(),
            Some("Committing\u{2026}")
        );
        assert!(sc_found("sc-primary-spinner", cx));
        assert_eq!(
            cx.update(|w, _| w.find("sc-primary").disabled()),
            Some(true)
        );
        std::fs::write(&go, "").unwrap();
        wait_until(cx, "the spinner to go", |cx| {
            !sc_found("sc-primary-spinner", cx)
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_create_pr_reads_creating_pr_while_running(cx: &mut TestAppContext) {
        use crate::source_control::tests::{in_repo_gh, pr_repo};
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _bare, _dir, gh) = pr_repo(tmp.path());
        let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
        let (workspace, session, _sc, cx) = in_repo_gh(flags, Some(gh), &repo, cx);
        wait_until(cx, "Create PR", |cx| {
            sc_label("sc-primary", cx).as_deref() == Some("Create PR")
        });
        sc_press("sc-primary", cx);
        wait_until(cx, "the draft to start", |cx| {
            workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
        });
        assert_eq!(
            sc_label("sc-primary", cx).as_deref(),
            Some("Creating PR\u{2026}")
        );
        assert!(sc_found("sc-primary-spinner", cx));
        assert_eq!(
            cx.update(|w, _| w.find("sc-primary").disabled()),
            Some(true)
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(61));
        wait_until(cx, "the pull request", |cx| {
            session.read_with(cx, |s, _| s.pr.is_some())
        });
        wait_until(cx, "the spinner to go", |cx| {
            !sc_found("sc-primary-spinner", cx)
        });
        assert_ne!(
            sc_label("sc-primary", cx).as_deref(),
            Some("Creating PR\u{2026}")
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_commit_click_and_cmd_enter_commit_with_hooks(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let mark = tmp.path().join("ran");
        let hook = format!("echo ran >> '{}'", mark.display());
        let repo = committing_repo(&tmp.path().join("repo"), &hook);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        let ran = || {
            let text = std::fs::read_to_string(&mark).unwrap_or_default();
            text.lines().count()
        };
        sc_set_message(&sc, "feat: first", cx);
        sc_press("sc-primary", cx);
        wait_until(cx, "the click's commit", |_| ran() == 1);
        wait_until(cx, "Staged empty", |cx| {
            sc_found("sc-group-Staged-empty", cx)
        });
        // The second: stage what is left, then Cmd+Enter in the box.
        sc_press("sc-group-Changes-stage-all", cx);
        wait_until(cx, "Changes empty", |cx| {
            sc_found("sc-group-Changes-empty", cx)
        });
        sc_set_message(&sc, "feat: second", cx);
        let input = sc.read_with(cx, |sc, _| sc.message.clone().unwrap());
        cx.update(|window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press("cmd-enter", cx);
        });
        wait_until(cx, "the shortcut's commit", |_| ran() == 2);
        let log = crate::git::tests::git(&repo, &["log", "-2", "--format=%s"]);
        assert_eq!(log, "feat: second\nfeat: first");
    }

    /// Opens the chevron's menu.
    fn sc_open_menu(cx: &mut VisualTestContext) {
        sc_press("popup", cx);
    }

    /// Picks the menu item named `label`.
    fn sc_pick(label: &str, cx: &mut VisualTestContext) {
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .find(gpui_kit::SharedString::from(format!("sc-menu-{label}")))
                .bounds()
                .center()
        });
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        cx.run_until_parked();
    }

    /// `repo` with an empty bare `origin` next to it.
    #[cfg(unix)]
    fn add_origin(repo: &std::path::Path) -> std::path::PathBuf {
        let bare = repo.parent().unwrap().join("origin.git");
        crate::git::tests::git(
            repo.parent().unwrap(),
            &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
        );
        crate::git::tests::git(repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
        bare
    }

    #[gpui_kit::test]
    fn cpr_chevron_opens_the_menu(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "feat: x", cx);
        assert!(!sc_found("sc-menu-Commit", cx), "closed until opened");
        sc_open_menu(cx);
        for label in [
            "Commit",
            "Commit & Push",
            "Commit, Push & Create PR",
            "Push",
            "Pull",
            "Fetch",
            "Undo Last Commit",
        ] {
            assert!(sc_found(&format!("sc-menu-{label}"), cx), "{label}");
        }
        let note = |label: &str, cx: &mut VisualTestContext| {
            sc_label(&format!("sc-menu-{label}-note"), cx)
        };
        assert_eq!(note("Pull", cx).as_deref(), Some("Nothing to pull"));
        assert_eq!(
            note("Push", cx).as_deref(),
            Some("Add a remote named origin to publish")
        );
        assert_eq!(note("Commit", cx), None, "Commit is enabled");
        let named = cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .find_all_by_label("More commit and remote actions")
                .len()
        });
        assert!(named > 0, "the chevron is named");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_commit_and_push_commits_then_publishes(cx: &mut TestAppContext) {
        use crate::git::tests::git;
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
        let bare = add_origin(&repo);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "feat: add new.rs", cx);
        sc_open_menu(cx);
        sc_pick("Commit & Push", cx);
        wait_until(cx, "the publish", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
        let head = git(&repo, &["rev-parse", "HEAD"]);
        assert_eq!(git(&bare, &["rev-parse", "main"]), head);
        assert_eq!(
            git(&repo, &["log", "-1", "--format=%s"]),
            "feat: add new.rs"
        );
        assert_eq!(
            git(&repo, &["rev-parse", "--abbrev-ref", "@{u}"]),
            "origin/main"
        );
        assert_eq!(sc_message(&sc, cx), "");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_failed_chain_step_stops_the_rest(cx: &mut TestAppContext) {
        use crate::git::tests::git;
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = committing_repo(&tmp.path().join("repo"), "echo 'hook says no' >&2; exit 1");
        let bare = add_origin(&repo);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "feat: add new.rs", cx);
        sc_open_menu(cx);
        sc_pick("Commit & Push", cx);
        wait_until(cx, "the failure", |cx| {
            sc_label("sc-hint", cx).as_deref() == Some("hook says no")
        });
        assert_eq!(git(&bare, &["branch", "--list"]), "", "nothing was pushed");
        assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
        assert_eq!(sc_message(&sc, cx), "feat: add new.rs");
    }

    #[gpui_kit::test]
    fn cpr_escape_or_outside_click_closes_the_menu(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = dirty_repo(&tmp.path().join("repo"));
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_open_menu(cx);
        assert!(sc_found("sc-menu-Fetch", cx));
        cx.update(|window, cx| window.press("escape", cx));
        cx.run_until_parked();
        assert!(!sc_found("sc-menu-Fetch", cx), "Escape closes it");
        sc_open_menu(cx);
        assert!(sc_found("sc-menu-Fetch", cx));
        let outside = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("sc-branch").bounds().center()
        });
        cx.simulate_click(outside, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert!(!sc_found("sc-menu-Fetch", cx), "a click outside closes it");
    }

    #[gpui_kit::test]
    fn cpr_push_button_pushes_upstream(cx: &mut TestAppContext) {
        use crate::git::tests::{commit_file, git, with_origin};
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let (repo, bare, _) = with_origin(tmp.path());
        commit_file(&repo, "one.txt", 5);
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert_eq!(sc_label("sc-primary", cx).as_deref(), Some("Push 1"));
        sc_press("sc-primary", cx);
        wait_until(cx, "the push", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
        assert_eq!(
            git(&bare, &["rev-parse", "main"]),
            git(&repo, &["rev-parse", "HEAD"])
        );
    }

    #[gpui_kit::test]
    fn cpr_publish_button_sets_origin_upstream(cx: &mut TestAppContext) {
        use crate::git::tests::{commit_file, git, with_origin};
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let (repo, bare, _) = with_origin(tmp.path());
        git(&repo, &["checkout", "-b", "topic"]);
        commit_file(&repo, "one.txt", 5);
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        let label = sc_label("sc-primary", cx).unwrap_or_default();
        assert!(label.starts_with("Publish Branch"), "{label}");
        sc_press("sc-primary", cx);
        wait_until(cx, "the publish", |cx| {
            sc_label("sc-primary", cx).is_some_and(|l| !l.starts_with("Publish"))
        });
        assert_eq!(
            git(&bare, &["rev-parse", "topic"]),
            git(&repo, &["rev-parse", "HEAD"])
        );
        assert_eq!(
            git(&repo, &["rev-parse", "--abbrev-ref", "@{u}"]),
            "origin/topic"
        );
    }

    #[gpui_kit::test]
    fn cpr_pull_button_fast_forwards(cx: &mut TestAppContext) {
        use crate::git::tests::{commit_file, git, with_origin};
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _, other) = with_origin(tmp.path());
        commit_file(&other, "theirs.txt", 5);
        git(&other, &["push"]);
        git(&repo, &["fetch"]);
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert_eq!(sc_label("sc-primary", cx).as_deref(), Some("Pull 1"));
        sc_press("sc-primary", cx);
        wait_until(cx, "the pull", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
        assert!(repo.join("theirs.txt").exists());
        assert_eq!(
            git(&repo, &["rev-list", "--merges", "--count", "HEAD"]),
            "0"
        );
    }

    #[gpui_kit::test]
    fn cpr_fetch_item_updates_behind(cx: &mut TestAppContext) {
        use crate::git::tests::{commit_file, git, with_origin};
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _, other) = with_origin(tmp.path());
        let (_w, _s, _sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        commit_file(&other, "theirs.txt", 5);
        git(&other, &["push"]);
        assert_eq!(
            sc_ahead(cx),
            "0 ahead, 0 behind",
            "the count moves only on a fetch"
        );
        sc_open_menu(cx);
        sc_pick("Fetch", cx);
        wait_until(cx, "the fetch", |cx| sc_ahead(cx) == "0 ahead, 1 behind");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_undo_puts_the_message_back_and_keeps_files_staged(cx: &mut TestAppContext) {
        use crate::git::tests::git;
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
        git(&repo, &["commit", "-m", "feat: add new.rs\n\nwith a body"]);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert!(!sc_found(&sc_row("Staged", "src/new.rs"), cx));
        sc_open_menu(cx);
        sc_pick("Undo Last Commit", cx);
        wait_until(cx, "the undo", |cx| {
            sc_found(&sc_row("Staged", "src/new.rs"), cx)
        });
        assert_eq!(sc_message(&sc, cx), "feat: add new.rs\n\nwith a body");
        assert!(sc_status(&repo).contains("A  src/new.rs"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_successful_commit_empties_box_and_grows_ahead(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
        sc_set_message(&sc, "feat: add new.rs", cx);
        sc_press("sc-primary", cx);
        wait_until(cx, "the commit", |cx| sc_ahead(cx) == "3 ahead, 0 behind");
        assert_eq!(sc_message(&sc, cx), "");
        let row = sc_row("Staged", "src/new.rs");
        assert!(!sc_found(&row, cx), "it left Staged");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_failed_commit_keeps_the_message(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let hook = "echo 'hook says no' >&2; exit 1";
        let repo = committing_repo(&tmp.path().join("repo"), hook);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "feat: add new.rs", cx);
        sc_press("sc-primary", cx);
        wait_until(cx, "the failure", |cx| {
            sc_label("sc-hint", cx).as_deref() == Some("hook says no")
        });
        assert_eq!(sc_message(&sc, cx), "feat: add new.rs");
        assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_failed_command_shows_its_first_line_until_next_action(cx: &mut TestAppContext) {
        use crate::source_control::tests::in_repo;
        let tmp = tempfile::tempdir().unwrap();
        let hook = "echo 'line one' >&2; echo 'line two' >&2; exit 1";
        let repo = committing_repo(&tmp.path().join("repo"), hook);
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        cx.run_until_parked();
        sc_set_message(&sc, "feat: x", cx);
        sc_press("sc-primary", cx);
        wait_until(cx, "the first line", |cx| {
            sc_label("sc-hint", cx).as_deref() == Some("line one")
        });
        sc_press("sc-group-Changes-stage-all", cx);
        wait_until(cx, "the next action to clear it", |cx| {
            sc_label("sc-hint", cx).as_deref() != Some("line one")
        });
    }

    /// A repository with a linked worktree `.worktrees/dock-dark`: (main checkout, worktree).
    #[cfg(unix)]
    fn linked(dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
        use crate::git::tests::{git, repo_with};
        let main = repo_with(&dir.join("repo"), &[]);
        git(
            &main,
            &[
                "worktree",
                "add",
                ".worktrees/dock-dark",
                "-b",
                "wai/dock-dark",
            ],
        );
        let wt = wai_settings::canonical(&main.join(".worktrees/dock-dark"));
        (main, wt)
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn record() -> wai_settings::WorktreeRecord {
        wai_settings::WorktreeRecord {
            from: "main".into(),
            copied: Some(2),
            setup: Some(wai_settings::SetupState::Done),
        }
    }

    /// `set_project` reloads settings from the user's folder: put the fake agent there.
    #[cfg(unix)]
    fn keep_fake_agent(
        workspace: &Entity<Workspace>,
        user: &std::path::Path,
        cx: &mut VisualTestContext,
    ) {
        let command = fake_settings("").agents["fake"].command.clone();
        let file =
            format!("default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{command}\'\'\'\n");
        std::fs::write(user.join("settings.toml"), file).unwrap();
        workspace.update(cx, |w, _| w.user_dir = user.to_path_buf());
    }

    /// A session in `folder` once its inspector shows: the workspace keeps `records` in `state`.
    #[cfg(unix)]
    fn in_folder<'a>(
        cx: &'a mut TestAppContext,
        folder: &std::path::Path,
        records: &[(&std::path::Path, wai_settings::WorktreeRecord)],
        state: &std::path::Path,
    ) -> (
        Entity<Workspace>,
        Entity<crate::chat::ChatSession>,
        &'a mut VisualTestContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        if !state.exists() {
            AppState {
                worktrees: records
                    .iter()
                    .map(|(p, r)| (p.to_path_buf(), r.clone()))
                    .collect(),
                ..AppState::default()
            }
            .save(state)
            .unwrap();
        }
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.to_path_buf()));
        keep_fake_agent(&workspace, state.parent().unwrap(), cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
        cx.simulate_resize(size(px(1400.), px(900.)));
        workspace.update(cx, |w, _| w.agents_right = true);
        let folder = folder.to_path_buf();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
        let session = start_now(&workspace, cx);
        wait_until(cx, "the session's repository", |cx| {
            session.read_with(cx, |s, _| s.head.is_some())
        });
        (workspace, session, cx)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_worktree_section_between_agents_and_source_control(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (main, wt) = linked(tmp.path());
        let (_w, _s, cx) = in_folder(cx, &wt, &[(&wt, record())], &tmp.path().join("state.json"));
        wait_until(cx, "the section", |cx| {
            found("inspector-worktree-branch", cx)
        });
        wait_until(cx, "Source Control", |cx| found("sc-branch", cx));
        let top = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().top()
            })
        };
        let (agents, section, sc) = (
            top("agents-move", cx),
            top("inspector-worktree-branch", cx),
            top("sc-branch", cx),
        );
        assert!(
            agents < section && section < sc,
            "{agents:?} {section:?} {sc:?}"
        );
        let said = |id: &str, cx: &mut VisualTestContext| sc_label(id, cx).unwrap();
        assert_eq!(
            said("inspector-worktree-branch", cx),
            "Branch, wai/dock-dark"
        );
        assert_eq!(said("inspector-worktree-from", cx), "From, main");
        assert_eq!(
            said("inspector-worktree-path", cx),
            "Path, .worktrees/dock-dark"
        );
        assert_eq!(said("inspector-worktree-copied", cx), "Copied, 2 files");
        assert_eq!(said("inspector-worktree-setup", cx), "Setup, Done");
        drop(main);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_worktree_section_survives_a_relaunch(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (_main, wt) = linked(tmp.path());
        let state = tmp.path().join("state.json");
        // The first run records the worktree and saves its state...
        AppState::default().save(&state).unwrap();
        let (first, first_cx) = open_at(cx, fake_settings(""), Some(state.clone()));
        first.update(first_cx, |w, cx| {
            w.record_worktree(wt.clone(), record(), cx)
        });
        assert_eq!(AppState::load(&state).worktrees[&wt], record());
        first_cx.update(|window, _| window.remove_window());
        // ...and the next run, loading that file, shows the same section.
        let (_w, _s, cx) = in_folder(cx, &wt, &[], &state);
        wait_until(cx, "the section", |cx| {
            found("inspector-worktree-branch", cx)
        });
        let said = |id: &str, cx: &mut VisualTestContext| sc_label(id, cx);
        assert_eq!(
            said("inspector-worktree-from", cx).as_deref(),
            Some("From, main")
        );
        assert_eq!(
            said("inspector-worktree-copied", cx).as_deref(),
            Some("Copied, 2 files")
        );
        assert_eq!(
            said("inspector-worktree-setup", cx).as_deref(),
            Some("Setup, Done")
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_no_worktree_section_for_the_main_checkout(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (main, wt) = linked(tmp.path());
        // A record for the main checkout itself changes nothing: it is not a linked worktree.
        let (workspace, _s, cx) =
            in_folder(cx, &main, &[(&main, record())], &tmp.path().join("s.json"));
        wait_until(cx, "Source Control", |cx| found("sc-branch", cx));
        assert!(!found("inspector-worktree-branch", cx));
        // Nor a folder outside Git.
        let plain = tmp.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(plain, window, cx)));
        let second = start_now(&workspace, cx);
        cx.run_until_parked();
        assert!(second.read_with(cx, |s, _| s.head.is_none()));
        assert!(found("agents-move", cx));
        assert!(!found("inspector-worktree-branch", cx));
        drop(wt);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_agent_row_starts_after_setup(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (_main, wt) = linked(tmp.path());
        let (_w, session, cx) = in_folder(cx, &wt, &[], &tmp.path().join("state.json"));
        session.update(cx, |s, cx| {
            s.preparing = true;
            cx.notify();
        });
        assert_eq!(
            crate::sidebar::tests::label(("inspector-agent", 0usize), cx).as_deref(),
            Some("fake, Starts after setup")
        );
        session.update(cx, |s, cx| {
            s.preparing = false;
            cx.notify();
        });
        assert_ne!(
            crate::sidebar::tests::label(("inspector-agent", 0usize), cx).as_deref(),
            Some("fake, Starts after setup")
        );
    }
}
