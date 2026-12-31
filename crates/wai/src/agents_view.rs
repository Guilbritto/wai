//! The Summary of the session in focus, in its own panel right of the panes, and the words Room's
//! cards share with it.

use std::rc::Rc;
use std::time::Instant;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::PlanEntry;

use crate::appearance::fonts;
use crate::chat::model::Subagent;
use crate::chat::{ChatSession, TurnState, cost_label, state_look};
use crate::lifecycle::{self, Lifecycle};
use crate::sidebar::{
    Detail, Spinning, clock_age, detail, disc_glyph, glyph_box, status_glyph, words,
};
use crate::tools::Tool;
use crate::workspace::{Pane, Workspace};
use crate::{aurora, campo};

/// Plan rows a card shows before folding the rest into `+N more`.
pub const MAX_PLAN_ROWS: usize = 8;

/// The status label of a session. Finished is `done`: the last turn of this run ended with
/// `EndTurn`; an Idle session without that (resumed, cancelled, never ran) has no label.
pub fn status_label(state: &TurnState, done: bool) -> Option<&'static str> {
    match state {
        TurnState::Working => Some("Working"),
        TurnState::NeedsYou => Some("Needs you"),
        TurnState::Error(_) => Some("Error"),
        TurnState::Idle => done.then_some("Finished"),
    }
}

/// A live subagent's state at `now` and its line: its title, its state as the transcript says it,
/// then its tool. None once it finished (or the agent lost it).
pub(crate) fn subagent_line(
    sub: &Subagent,
    tool: Option<&str>,
    now: Instant,
) -> Option<(TurnState, String)> {
    if !sub.live() {
        return None;
    }
    let (state, _, word) = state_look(sub, now);
    let mut line = format!("{}, {word}", sub.title);
    line.extend(tool.map(|t| format!(", {t}")));
    Some((state, line))
}

/// What the card says, as the screen-reader name of the card: title, status, plan, subagents,
/// tool.
pub(crate) fn summary(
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

/// The done steps of the session's plan, of all its steps; none without a plan.
pub(crate) fn plan_progress(s: &ChatSession) -> Option<(usize, usize)> {
    let done = s.model.plan.iter().filter(|e| e.status == "completed");
    (!s.model.plan.is_empty()).then(|| (done.count(), s.model.plan.len()))
}

/// The lines the session's repository has added and removed since the last commit; outside Git,
/// those its agent did. None before the first read, and with no line changed.
pub(crate) fn line_counts(s: &ChatSession, cx: &App) -> Option<(usize, usize)> {
    let lines = match &s.source_control {
        Some(sc) => sc.read(cx).status.as_ref()?.lines(),
        None => (s.changed_files().iter()).fold((0, 0), |sum, f| (sum.0 + f.1, sum.1 + f.2)),
    };
    (lines != (0, 0)).then_some(lines)
}

/// What the Summary says while no session is in the focused pane, or its session has nothing yet.
const NO_SESSION: &str = "A session's agents and changes appear here.";

impl Workspace {
    /// The session the inspector shows: the focused pane's. Review and the browser show their own
    /// session's; a file or an extension's page has none, so it is the one in a pane beside it,
    /// the last one used. A starting draft shows the chat of its send: its worktree is prepared
    /// there.
    pub(crate) fn inspector_session(&self, cx: &App) -> Option<Entity<ChatSession>> {
        match self.panes.get(self.focused_pane)? {
            Pane::Session(s) => Some(s.clone()),
            Pane::Draft(d) => d.read(cx).starting.clone(),
            Pane::Review(r) => r.read(cx).session().cloned(),
            Pane::Browser(b) => b.read(cx).session.upgrade(),
            Pane::Editor(_) | Pane::Extension(_) => {
                let beside: Vec<_> = self.panes.iter().filter_map(Pane::session).collect();
                (self.focus_history.iter().rev())
                    .filter_map(WeakEntity::upgrade)
                    .find(|s| beside.contains(&s))
                    .or_else(|| beside.first().copied().cloned())
            }
            Pane::Empty(_) | Pane::Preparing { .. } => None,
        }
    }

    /// Whether a session in a pane waits for the user, one still starting included (its setup
    /// script): its card has the window's one filled button, and those of Source control and
    /// Review are plain.
    pub(crate) fn card_waits(&self, cx: &App) -> bool {
        let mut sessions = self.panes.iter().filter_map(|pane| match pane {
            Pane::Draft(draft) => draft.read(cx).starting.as_ref(),
            pane => pane.session(),
        });
        sessions.any(|s| *s.read(cx).status() == TurnState::NeedsYou)
    }

    /// The body of Summary, how the session in focus is going: a section for each thing there is to
    /// say. A snoozed session says only that. Its name is the panel's.
    pub(crate) fn render_agents(&self, cx: &Context<Self>) -> AnyElement {
        let body = v_flex()
            .id("inspector")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .px(px(EDGE))
            .pt(px(4.))
            .pb(px(20.))
            .gap(px(24.));
        let spinning = self.agents.read(cx).spinning.clone();
        let workspace = cx.entity().downgrade();
        let sections = match self.inspector_session(cx) {
            Some(session) => {
                let s = session.read(cx);
                match snoozed_section(s, cx) {
                    Some(snoozed) => vec![Some(snoozed)],
                    None => vec![
                        why_section(s, cx),
                        plan_section(s, cx),
                        agents_section(&session, &workspace, &spinning, cx),
                        changes_section(&session, &workspace, cx),
                        context_section(s, cx),
                        worktree_section(s, &self.worktree_records, cx),
                        watching_section(&session, workspace, cx),
                    ],
                }
            }
            None => Vec::new(),
        };
        let mut sections = sections.into_iter().flatten().peekable();
        if sections.peek().is_none() {
            let none = div()
                .id("inspector-none")
                .aria_label(NO_SESSION)
                .test_support()
                .text_size(fonts::ui(cx, 12.5))
                .text_color(aurora::nevoa(cx))
                .child(NO_SESSION);
            return body.child(none).into_any_element();
        }
        body.children(sections.map(|section| section.flex_none()))
            .into_any_element()
    }
}

/// The clear space at the sides of the Summary and of Review, where their words start.
pub(crate) const EDGE: f32 = 18.;

/// How far the fill of a row that opens something reaches past its words, at both sides.
const REACH: f32 = 8.;

/// A section of the Summary: its name in muted words, what it counts at the right, its body.
fn section(title: &'static str, count: Option<String>, body: impl IntoElement, cx: &App) -> Div {
    let count = count.map(|count| {
        div()
            .id(SharedString::from(format!("{title}-count")))
            .aria_label(count.clone())
            .test_support()
            .flex_none()
            .child(count)
    });
    section_with(title, count, body, cx)
}

/// `section` with `end` at its name's right: a count, or its one action.
fn section_with(
    title: &'static str,
    end: Option<impl IntoElement>,
    body: impl IntoElement,
    cx: &App,
) -> Div {
    let name = div()
        .id(title)
        .aria_label(title)
        .test_support()
        .flex_1()
        .child(title);
    v_flex()
        .child(
            h_flex()
                .mb(px(6.))
                .gap_2()
                .text_size(fonts::ui(cx, 12.5))
                .text_color(aurora::nevoa(cx))
                .child(name)
                .children(end),
        )
        .child(body)
}

/// A row that opens something: 30 px, with the fill of what the pointer is on.
pub(crate) fn link_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let (fill, ink, ring) = (aurora::hover_over(cx), aurora::tinta(cx), cx.theme().ring);
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .min_h(px(30.))
        .mx(px(-REACH))
        // Less its 1 px border, which only the keyboard's focus shows.
        .px(px(REACH - 1.))
        .rounded(px(campo::RADIUS))
        .border_1()
        .border_color(transparent_black())
        .text_size(fonts::ui(cx, 13.))
        .cursor_pointer()
        .hover(move |row| row.bg(fill).text_color(ink))
        .focus_visible(move |row| row.border_color(ring))
}

/// What the open session waits for, as the Summary says it: the row's words as a sentence, then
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

/// "Why it needs you": first of all, only while the session waits on the user.
fn why_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let text = why_text(s)?;
    let body = div()
        .id("inspector-why-text")
        .aria_label(text.clone())
        .test_support()
        .text_size(fonts::ui(cx, 13.))
        .text_color(aurora::tinta(cx))
        .child(text);
    Some(section("Why it needs you", None, body, cx).id("inspector-why"))
}

/// "Snoozed": when it was snoozed and what wakes it early; only while the session is snoozed.
fn snoozed_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let Lifecycle::Snoozed { at, .. } = s.model.lifecycle else {
        return None;
    };
    let on = lifecycle::snoozed_on(at, chrono::Local::now());
    let early = "Approvals, questions, errors".to_string();
    let facts = v_flex()
        .gap(px(5.))
        .child(
            fact("Since", on.clone(), cx)
                .id("inspector-snoozed-on")
                .aria_label(on)
                .test_support(),
        )
        .child(
            fact("Wakes early on", early.clone(), cx)
                .id("inspector-snoozed-early")
                .aria_label(early)
                .test_support(),
        );
    Some(section("Snoozed", None, facts, cx).id("inspector-snoozed"))
}

/// "Plan": the steps the agent set itself, 28 px each. A check is done, the arrow is the one in
/// hand, a clock is to come.
fn plan_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let (done, all) = plan_progress(s)?;
    let steps = s.model.plan.iter().enumerate().map(|(ix, step)| {
        let (glyph, state) = match step.status.as_str() {
            "completed" => (Lucide::Check, "completed"),
            "in_progress" => (Lucide::ArrowRight, "in progress"),
            _ => (Lucide::Clock, "not started"),
        };
        let now = step.status == "in_progress";
        let words = step.content.replace('\n', " ");
        let (ink, mark) = match now {
            true => (aurora::tinta(cx), aurora::tinta(cx)),
            false => (aurora::tinta_2(cx), aurora::nevoa(cx)),
        };
        h_flex()
            .id(("inspector-step", ix))
            .aria_label(format!("{words}, {state}"))
            .test_support()
            .min_h(px(28.))
            .gap(px(GLYPH_GAP))
            .text_size(fonts::ui(cx, 13.))
            .text_color(ink)
            .when(now, |row| row.font_weight(FontWeight::SEMIBOLD))
            .tooltip(campo::tip(&words))
            .child(icon_glyph(glyph, mark))
            .child(div().flex_1().min_w_0().truncate().child(words))
    });
    let steps = v_flex().children(steps);
    Some(section("Plan", Some(format!("{done} of {all}")), steps, cx).id("inspector-plan"))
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
        .gap(px(5.))
        .children(rows.into_iter().map(|(label, value)| {
            fact(label, value.clone(), cx)
                .id(SharedString::from(format!(
                    "inspector-worktree-{}",
                    label.to_lowercase()
                )))
                .aria_label(format!("{label}, {value}"))
                .test_support()
                .tooltip(campo::tip(&value))
        }));
    Some(section("Worktree", None, facts, cx).id("inspector-worktree"))
}

/// The gap between a row's 18 px glyph and its words: all the rows of the Summary and of Review
/// start their words on one line.
pub(crate) const GLYPH_GAP: f32 = 8.;

/// Where a row's words start, past its glyph.
const WORDS: f32 = 18. + GLYPH_GAP;

/// A row's two lines beside its glyph: the glyph is centred on the first, and the second, if the
/// row has one, starts where the words of the first do.
fn two_lines(glyph: impl IntoElement, first: Div, second: Option<impl IntoElement>) -> Div {
    v_flex()
        .gap(px(2.))
        .child(
            h_flex()
                .gap(px(GLYPH_GAP))
                .child(glyph)
                .child(first.flex_1().min_w_0()),
        )
        .children(second.map(|second| div().pl(px(WORDS)).child(second)))
}

/// What a row is about, as a 14 px icon in the glyphs' column.
pub(crate) fn icon_glyph(icon: Lucide, ink: Hsla) -> Div {
    glyph_box().child(Icon::new(icon).size(px(14.)).text_color(ink))
}

/// A `label  value` row, 13 px. The values start on one line; one too long for it goes under its
/// label.
fn fact(label: &'static str, value: String, cx: &App) -> Div {
    h_flex()
        .flex_wrap()
        .gap_x_2()
        .text_size(fonts::ui(cx, 13.))
        .child(
            div()
                .flex_none()
                .min_w(px(82.))
                .text_color(aurora::nevoa(cx))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(aurora::tinta(cx))
                .child(value),
        )
}

/// One line of the Summary's Agents: a subagent, or the session's own agent while its worktree is
/// being prepared.
#[derive(Debug, Clone, PartialEq)]
struct AgentRow {
    /// The subagent's; the session's agent has none.
    id: Option<String>,
    name: String,
    state: TurnState,
    time: String,
    words: String,
    waiting: bool,
}

/// The live subagents of the session, each with its status and its time at `now`, and its words:
/// what it asks, else its tool, else its state. Before them the session's agent, while it cannot
/// start yet.
fn agent_rows(s: &ChatSession, now: Instant) -> Vec<AgentRow> {
    let m = &s.model;
    let setup = s.preparing.then(|| AgentRow {
        id: None,
        name: wai_settings::agent_label(&s.agent),
        state: s.status().clone(),
        time: "0:00".to_string(),
        words: "Starts after setup".to_string(),
        waiting: false,
    });
    let asked = detail(m, 0);
    let live = m.subagents.iter().filter(|a| a.live()).map(|a| {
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
        let (state, _, word) = state_look(a, now);
        let (state, words) = match (own, m.subagent_tool(&a.id)) {
            (Some(d), _) => (TurnState::NeedsYou, words(&d)),
            // The spinner says it runs.
            (None, Some(tool)) if state == TurnState::Working => (state, tool.to_string()),
            (None, Some(tool)) => (state, format!("{word}, {tool}")),
            (None, None) => (state, word.to_string()),
        };
        AgentRow {
            id: Some(a.id.clone()),
            name: match (a.title.is_empty(), &a.kind) {
                (true, Some(kind)) => kind.clone(),
                _ => a.title.clone(),
            },
            waiting: state == TurnState::NeedsYou,
            state,
            time: clock_age(now.saturating_duration_since(a.started)),
            words,
        }
    });
    setup.into_iter().chain(live).collect()
}

/// "Agents": the subagents at work, each a glyph, a name over its words, its time and its Stop. A
/// click opens a subagent's drawer in the chat.
fn agents_section(
    session: &Entity<ChatSession>,
    workspace: &WeakEntity<Workspace>,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let s = session.read(cx);
    let rows = agent_rows(s, cx.background_executor().now());
    if rows.is_empty() {
        return None;
    }
    let count = rows.iter().filter(|row| row.id.is_some()).count();
    let can_stop = |row: &AgentRow| (row.id.as_ref()).is_some_and(|id| s.model.stoppable(id));
    // While one row has a Stop, the others keep its room: the times stay in one column.
    let stops = rows.iter().any(can_stop);
    let rows = rows.into_iter().enumerate().map(|(k, row)| {
        let stop = can_stop(&row).then(|| {
            let (session, id) = (session.clone(), row.id.clone().unwrap_or_default());
            Button::new(("inspector-agent-stop", k))
                .ghost()
                .xsmall()
                .icon(Lucide::CircleStop)
                .tooltip("Stop subagent")
                .accessibility_label("Stop subagent")
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    session.read(cx).stop_subagent(&id);
                })
                .into_any_element()
        });
        let no_stop = || stops.then(|| div().flex_none().w_5().into_any_element());
        let glyph = match row.id {
            None => glyph_box()
                .id(("inspector-agent-clock", k))
                // ponytail: the tone rides in the description, as the PR badge's id does
                .aria_description("Being prepared")
                .test_support()
                .child(
                    Icon::new(Lucide::Clock)
                        .size(px(16.))
                        .text_color(aurora::nevoa(cx)),
                )
                .into_any_element(),
            Some(_) => status_glyph(&row.state, false, spinning, cx).into_any_element(),
        };
        let name = div()
            .id(("inspector-agent-name", k))
            .aria_label(row.name.clone())
            .test_support()
            .truncate()
            .text_color(aurora::tinta(cx))
            .child(row.name.clone());
        let words = div()
            .id(("inspector-agent-words", k))
            .aria_label(row.words.clone())
            .test_support()
            .tooltip(campo::tip(&row.words))
            .truncate()
            .text_size(fonts::ui(cx, 12.))
            .text_color(match row.waiting {
                true => aurora::brasa_text(cx),
                false => aurora::nevoa(cx),
            })
            .child(row.words.clone());
        let time = div()
            .id(("inspector-agent-time", k))
            .aria_label(row.time.clone())
            .test_support()
            .flex_none()
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::nevoa(cx))
            .child(row.time);
        let line = h_flex()
            .gap(px(GLYPH_GAP))
            .py(px(4.))
            .text_size(fonts::ui(cx, 13.))
            .child(glyph)
            .child(v_flex().flex_1().min_w_0().child(name).child(words))
            .child(time)
            .children(stop.or_else(no_stop));
        let said = format!("{}, {}", row.name, row.words);
        match row.id {
            None => line
                .id(("inspector-agent", k))
                .aria_label(said)
                .test_support()
                .into_any_element(),
            Some(id) => SubagentRow {
                ix: k,
                open: s.drawer.as_ref() == Some(&id),
                id,
                session: session.clone(),
                workspace: workspace.clone(),
                said,
                line,
            }
            .into_any_element(),
        }
    });
    let rows = v_flex().children(rows);
    let count = (count > 0).then(|| count.to_string());
    Some(section("Agents", count, rows, cx).id("inspector-agents"))
}

/// A subagent's line that opens its drawer; its menu opens by a right click and by Shift+F10.
#[derive(IntoElement)]
struct SubagentRow {
    ix: usize,
    id: String,
    /// The drawer shows this one.
    open: bool,
    session: Entity<ChatSession>,
    workspace: WeakEntity<Workspace>,
    said: String,
    line: Div,
}

/// What a subagent's row keeps from one frame to the next: its focus, and its menu while
/// Shift+F10 has it open (a right click's is the context menu's own).
struct RowMenu {
    focus: FocusHandle,
    open: Option<(Entity<PopupMenu>, Subscription)>,
}

impl RowMenu {
    /// Opens `menu` under the row with the focus in it; closed, the row has the focus again.
    fn show(&mut self, menu: Entity<PopupMenu>, window: &mut Window, cx: &mut Context<Self>) {
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.open = None;
            this.focus.focus(window, cx);
            cx.notify();
        });
        self.open = Some((menu, closed));
        cx.notify();
    }
}

impl RenderOnce for SubagentRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!("inspector-agent-menu-{}", self.id));
        let state = window.use_keyed_state(key, cx, |_, cx| RowMenu {
            focus: cx.focus_handle().tab_stop(true),
            open: None,
        });
        let focus = state.read(cx).focus.clone();
        let popup = state.read(cx).open.as_ref().map(|(menu, _)| {
            deferred(
                anchored()
                    .snap_to_window_with_margin(px(8.))
                    .child(menu.clone()),
            )
            // Over every row, as the list's menus.
            .with_priority(100)
        });
        let build = {
            let (workspace, session) = (self.workspace.clone(), self.session.clone());
            let id = self.id.clone();
            Rc::new(
                move |menu: PopupMenu, window: &mut Window, cx: &mut Context<PopupMenu>| {
                    match workspace.upgrade() {
                        Some(w) => Workspace::subagent_menu(menu, &w, &session, &id, window, cx),
                        None => menu,
                    }
                },
            )
        };
        let keyed = build.clone();
        let (workspace, session, id) = (self.workspace, self.session, self.id);
        let selected = aurora::hover_over(cx);
        link_row(("inspector-agent", self.ix), cx)
            .aria_label(self.said)
            .aria_selected(self.open)
            .test_support()
            .track_focus(&focus)
            .when(self.open, |row| row.bg(selected))
            .child(self.line.flex_1().min_w_0())
            .children(popup)
            .on_click(move |_, window, cx| {
                let open = |w: &mut Workspace, cx: &mut Context<Workspace>| {
                    w.open_subagent(&session, &id, window, cx)
                };
                workspace.update(cx, open).ok();
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "f10" && event.keystroke.modifiers.shift {
                    cx.stop_propagation();
                    let build = keyed.clone();
                    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                        build(menu, window, cx)
                    });
                    state.update(cx, |state, cx| state.show(menu, window, cx));
                }
            })
            .context_menu(move |menu, window, cx| build(menu, window, cx))
    }
}

/// How many files the Summary names.
const FILES: usize = 4;

/// "Changes": the first files the session has not committed (outside Git, those its agent
/// changed), and the way to all of them in Review.
fn changes_section(
    session: &Entity<ChatSession>,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let s = session.read(cx);
    let (count, files) = match &s.source_control {
        Some(sc) => {
            let files = &sc.read(cx).status.as_ref()?.files;
            let first = files.iter().take(FILES);
            let first = first.map(|f| (f.path.clone(), f.lines));
            (files.len(), first.collect::<Vec<_>>())
        }
        None => {
            let files = s.changed_files();
            let first = files.iter().take(FILES).map(|(path, added, removed)| {
                let path = path.strip_prefix(&s.cwd).unwrap_or(path);
                (wai_settings::shown(path), (*added, *removed))
            });
            (files.len(), first.collect())
        }
    };
    if count == 0 {
        return None;
    }
    let rows = files.into_iter().enumerate().map(|(ix, (path, lines))| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let ids = [
            ("inspector-change-name", ix).into(),
            ("inspector-change-folder", ix).into(),
        ];
        let (h, small) = (fonts::ui(cx, 20.), fonts::ui(cx, 12.));
        let line = campo::file_line(ids, name, folder, h, small, cx);
        let (workspace, tip) = (workspace.clone(), campo::tip(&path));
        let said = format!("{path}, {} added, {} removed", lines.0, lines.1);
        link_row(("inspector-change", ix), cx)
            .aria_label(said)
            .test_support()
            .gap(px(GLYPH_GAP))
            .text_color(aurora::tinta_2(cx))
            .tooltip(tip)
            .child(icon_glyph(Lucide::File, aurora::nevoa(cx)))
            .child(line)
            .child(plus_minus(lines, cx))
            .on_click(move |_, window, cx| {
                let open = |w: &mut Workspace, cx: &mut Context<Workspace>| {
                    w.open_review_at(&path, window, cx)
                };
                workspace.update(cx, open).ok();
            })
    });
    let all = (count > FILES).then(|| {
        let (label, workspace) = (format!("See all {count} files"), workspace.clone());
        link_row("inspector-changes-all", cx)
            .aria_label(label.clone())
            .test_support()
            .text_color(aurora::nevoa(cx))
            .child(label)
            .on_click(move |_, window, cx| {
                let open = |w: &mut Workspace, cx: &mut Context<Workspace>| {
                    w.open_tool(Tool::Review, window, cx)
                };
                workspace.update(cx, open).ok();
            })
    });
    let body = v_flex()
        .id("inspector-changes-rows")
        .test_support()
        .children(rows)
        .children(all);
    let words = match count {
        1 => "1 file".to_string(),
        n => format!("{n} files"),
    };
    let lines = line_counts(s, cx).unwrap_or_default();
    let count = div()
        .id("inspector-changes-count")
        .aria_label(words.clone())
        .test_support()
        .tooltip(campo::tip(&format!(
            "{} lines added, {} removed",
            lines.0, lines.1
        )))
        .flex_none()
        .child(words);
    Some(section_with("Changes", Some(count), body, cx).id("inspector-changes"))
}

/// `+18 −14` at the end of a file's row; a count of none is left out.
pub(crate) fn plus_minus((added, removed): (usize, usize), cx: &App) -> Div {
    let part = |n: usize, sign: &str, ink| {
        (n > 0).then(|| div().text_color(ink).child(format!("{sign}{n}")))
    };
    h_flex()
        .flex_none()
        .gap_1()
        .text_size(fonts::ui(cx, 12.))
        .children(part(added, "+", aurora::ok(cx)))
        .children(part(removed, "\u{2212}", aurora::erro(cx)))
}

/// The share of the context window over which its bar is red.
const FULL: f32 = 0.8;

/// "Context": how much of the agent's window is in use, as a share, a bar and numbers, and what
/// the session has cost.
fn context_section(s: &ChatSession, cx: &App) -> Option<Stateful<Div>> {
    let usage = s.model.usage.as_ref()?;
    let share = context_fraction(usage.used, usage.size);
    // `12.3k / 200k (6%)`: the share goes to the heading.
    let words = usage_text(usage.used, usage.size);
    let (tokens, percent) = words.split_once(" (").unwrap_or((&words, ""));
    let percent = percent.trim_end_matches(')').to_string();
    let bar = div()
        .id("inspector-context-bar")
        .aria_label(percent.clone())
        .test_support()
        .h(px(4.))
        .rounded(px(2.))
        .overflow_hidden()
        .bg(aurora::vidro_forte(cx))
        .child(
            div()
                .id("inspector-context-used")
                .test_support()
                .h_full()
                .w(relative(share))
                .rounded(px(2.))
                .bg(match share > FULL {
                    true => aurora::erro(cx),
                    false => aurora::tinta_2(cx),
                }),
        );
    let part = |id: &'static str, text: String| {
        div()
            .id(id)
            .aria_label(text.clone())
            .test_support()
            .child(text)
    };
    let cost = (usage.cost_usd).map(|usd| format!("{} so far", cost_label(usd)));
    let numbers = h_flex()
        .mt(px(6.))
        .flex_wrap()
        .justify_between()
        .gap_x_2()
        .text_size(fonts::ui(cx, 12.))
        .text_color(aurora::nevoa(cx))
        .child(part("inspector-tokens", format!("{tokens} tokens")))
        .children(cost.map(|cost| part("inspector-cost", cost)));
    let body = v_flex().child(bar).child(numbers);
    Some(section("Context", Some(percent), body, cx).id("inspector-context"))
}

/// "Pull request", in Review: the session's PR with its checks and the button that opens it. `None`
/// until the session has one.
pub(crate) fn pull_request_section(
    s: &ChatSession,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let pr = s.pr.as_ref()?;
    // ponytail: the time reads as of the last repaint; the watch's reads repaint it every 2 min.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let line = crate::pr::checks_line(pr, now);
    let title = format!("#{} {}", pr.number, pr.title);
    let branches = format!("{} into {}", pr.head, pr.base);
    let heading = two_lines(
        icon_glyph(Lucide::GitPullRequest, aurora::nevoa(cx))
            .id("pr-icon")
            .test_support(),
        div().child(
            div()
                .id("pr-title")
                .test_support()
                .aria_label(title.clone())
                .tooltip(campo::tip(&title))
                .truncate()
                .text_size(fonts::ui(cx, 13.))
                .text_color(aurora::tinta(cx))
                .child(title),
        ),
        Some(
            div()
                .id("pr-branches")
                .test_support()
                .aria_label(branches.clone())
                .tooltip(campo::tip(&branches))
                .truncate()
                .text_size(fonts::ui(cx, 11.))
                .text_color(aurora::nevoa(cx))
                .child(branches),
        ),
    );
    let row = |glyph: Div, text: String, figure: Option<String>, fig: &'static str| {
        h_flex()
            .gap(px(GLYPH_GAP))
            .child(glyph)
            .child(
                div()
                    .id("pr-row-text")
                    .test_support()
                    .aria_label(text.clone())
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
        let glyph = disc_glyph(aurora::erro(cx), Lucide::X, cx);
        let said = format!("{}, failed, {}", failed.name, failed.duration);
        rows.push(
            row(
                glyph,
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
        let state = |state, done| status_glyph(&state, done, spinning, cx);
        let glyph = match pr.state {
            wai_settings::PrState::Merged => icon_glyph(Lucide::GitMerge, aurora::ok(cx)),
            wai_settings::PrState::Closed => {
                icon_glyph(Lucide::GitPullRequestClosed, aurora::nevoa(cx))
            }
            // Its own id: the spinners must not share a parent (`Spinning`).
            _ if summary.ends_with("running") => div().child(
                div()
                    .id("pr-spinner")
                    .test_support()
                    .aria_label("Running")
                    .child(state(TurnState::Working, false)),
            ),
            _ if summary.ends_with("passed") => state(TurnState::Idle, true),
            _ => state(TurnState::Idle, false),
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
    let notes = [
        ("pr-review", Lucide::MessageSquareWarning, &line.review),
        ("pr-conflict", Lucide::GitMergeConflict, &line.conflict),
    ];
    for (id, icon, note) in notes {
        rows.extend(note.clone().map(|note| {
            let ink = aurora::brasa_text(cx);
            h_flex()
                .id(id)
                .test_support()
                .aria_label(note.clone())
                .items_start()
                .gap(px(GLYPH_GAP))
                .child(icon_glyph(icon, ink))
                .child(
                    div()
                        .id("pr-row-text")
                        .aria_label(note.clone())
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .text_size(fonts::ui(cx, 12.))
                        .line_height(px(18.))
                        .text_color(ink)
                        .child(note),
                )
                .into_any_element()
        }));
    }
    let (url, tip) = (pr.url.clone(), "Open in browser");
    let open = Button::new("pr-open")
        .ghost()
        .xsmall()
        .icon(Lucide::ExternalLink)
        .tooltip(tip)
        .accessibility_label(tip)
        .on_click(move |_, _, cx| cx.open_url(&url));
    Some(
        section_with(
            "Pull request",
            Some(open),
            v_flex().id("pr-rows").gap_2().children(rows),
            cx,
        )
        .id("inspector-pull-request"),
    )
}

/// Watching: what wai does with the open PR, and the button that stops it. A stopped watch says
/// why.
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
        fact(key, value.to_string(), cx)
            .id(key)
            .test_support()
            .aria_label(format!("{key}, {value}"))
    };
    let (label, id) = match pr.watching {
        true => ("Stop watching", "pr-stop-watching"),
        false => ("Start watching", "pr-start-watching"),
    };
    let target = session.clone();
    let toggle = campo::button(Button::new(id), cx)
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
                    .gap(px(5.))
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
        .child(h_flex().child(toggle));
    Some(section("Watching", None, body, cx).id("inspector-watching"))
}

/// A plan's entry: a check when completed, the spinner while in progress, a ring before.
pub(crate) fn plan_row(entry: &PlanEntry, _: &App) -> impl IntoElement + use<> {
    PlanRow(entry.clone())
}

#[derive(IntoElement)]
struct PlanRow(PlanEntry);

/// A row's own spinner. Not the row's state itself: that would redraw the view around it on each
/// frame (`Spinning`).
struct PlanSpinning(Entity<Spinning>);

impl RenderOnce for PlanRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let PlanEntry { content, status } = self.0;
        let id = SharedString::from(format!("plan-{content}"));
        let mark = |icon, ink| {
            let icon = Icon::new(icon).size(px(12.)).text_color(ink);
            icon.into_any_element()
        };
        let (state, glyph) = match status.as_str() {
            "completed" => ("completed", mark(Lucide::CircleCheck, aurora::ok(cx))),
            "in_progress" => {
                let new = |_: &mut Window, cx: &mut Context<PlanSpinning>| {
                    PlanSpinning(cx.new(|_| Spinning))
                };
                let own = window.use_keyed_state(id.clone(), cx, new);
                ("in progress", own.read(cx).0.clone().into_any_element())
            }
            _ => ("not started", mark(Lucide::Circle, aurora::nevoa(cx))),
        };
        h_flex()
            .id(id)
            .aria_label(format!("{content}, {state}"))
            .test_support()
            .gap_1()
            .text_xs()
            .text_color(aurora::tinta(cx))
            .child(
                div()
                    .flex_none()
                    .size(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph),
            )
            .child(div().flex_1().min_w_0().truncate().child(content))
    }
}

#[cfg(test)]
mod tests;
