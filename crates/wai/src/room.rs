//! Room: every session of the open projects as a card, in columns by what it is doing, and the
//! one picked in full at the right. It repaints from the sessions' notifications (a session
//! notifies on each event) and when a subagent goes idle, never on a timer of its own.

use std::path::PathBuf;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_settings::{PrState, agent_label};

use crate::agents_view::{
    GLYPH_GAP, MAX_PLAN_ROWS, line_counts, plan_row, status_label, subagent_line, summary,
    usage_text,
};
use crate::app::NewSession;
use crate::appearance::fonts;
use crate::chat::{ChatItem, ChatSession, TurnState, code_ranges, cost_label, state_look};
use crate::faces::{self, Mood};
use crate::pr;
use crate::sidebar::{
    AskId, Bucket, Spinning, asks, detail, give, place, pr_line, session_title, status_glyph, words,
};
use crate::workspace::{Dragged, DraggedSession, Workspace, folder_name};
use crate::{aurora, campo};

/// "Open session": show this session in its project.
pub struct ShowSession(pub Entity<ChatSession>);

/// The narrowest a column gets: with less, it goes under the others.
const COLUMN: f32 = 186.;
/// Between two columns.
const GAP: f32 = 16.;
/// The width of the picked session's panel.
const PREVIEW: f32 = 290.;
/// The most of the agent's last words the panel holds, in letters: the rest is in the session.
const WORDS: usize = 1200;

/// What a session is doing, as the columns say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Working,
    Review,
    Ready,
}

const STATES: [(State, &str); 4] = [
    (State::Waiting, "Waiting for you"),
    (State::Working, "Working"),
    (State::Review, "To review"),
    (State::Ready, "Ready"),
];

impl State {
    fn of(s: &ChatSession, cx: &App) -> Self {
        match place(s) {
            Bucket::Needs => Self::Waiting,
            Bucket::Working => Self::Working,
            Bucket::Active if to_review(s, cx) => Self::Review,
            Bucket::Active | Bucket::Snoozed | Bucket::Done => Self::Ready,
        }
    }
}

/// It finished with changes or a plan, or its pull request is still open.
fn to_review(s: &ChatSession, cx: &App) -> bool {
    match &s.pr {
        Some(pr) => pr.state == PrState::Open,
        None => s.model.plan_written || (s.model.done && line_counts(s, cx).is_some()),
    }
}

pub struct Room {
    workspace: WeakEntity<Workspace>,
    sessions: Vec<Entity<ChatSession>>,
    _watching: Vec<Subscription>,
    /// The spinner of what runs, here and in the Summary: see `Spinning`.
    pub(crate) spinning: Entity<Spinning>,
    /// The session at the right.
    picked: Option<EntityId>,
    /// The project whose sessions show; all without one.
    project: Option<PathBuf>,
    pub(crate) focus: FocusHandle,
    scroll: ScrollHandle,
    /// The picked card's, to bring it into view.
    anchor: ScrollAnchor,
}

impl EventEmitter<ShowSession> for Room {}

impl Room {
    pub fn new(workspace: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        Self {
            workspace,
            sessions: Vec::new(),
            _watching: Vec::new(),
            spinning: cx.new(|_| Spinning),
            picked: None,
            project: None,
            focus: cx.focus_handle().tab_stop(true),
            anchor: ScrollAnchor::for_handle(scroll.clone()),
            scroll,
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

    /// The open projects' folders.
    fn projects(&self, cx: &App) -> Vec<PathBuf> {
        let workspace = self.workspace.upgrade();
        workspace.map_or_else(Vec::new, |w| w.read(cx).open_folders())
    }

    /// The project `session` belongs to.
    fn project_of(&self, session: &Entity<ChatSession>, cx: &App) -> Option<PathBuf> {
        Some(self.workspace.upgrade()?.read(cx).tab_of(session, cx))
    }

    /// The sessions of each column, by their place in `sessions`.
    fn columns(&self, cx: &App) -> [Vec<usize>; 4] {
        let open = self.projects(cx);
        let only = self.project.as_ref().filter(|p| open.contains(p));
        let mut columns: [Vec<usize>; 4] = Default::default();
        for (ix, session) in self.sessions.iter().enumerate() {
            let Some(project) = self.project_of(session, cx) else {
                continue;
            };
            if open.contains(&project) && only.is_none_or(|only| *only == project) {
                columns[State::of(session.read(cx), cx) as usize].push(ix);
            }
        }
        columns
    }

    fn pick(&mut self, session: Option<EntityId>, cx: &mut Context<Self>) {
        self.picked = session;
        cx.notify();
    }

    fn picked(&self, columns: &[Vec<usize>; 4]) -> Option<usize> {
        let shown = columns.iter().flatten().copied();
        let mut shown = shown.filter(|ix| Some(self.sessions[*ix].entity_id()) == self.picked);
        shown.next()
    }

    /// The arrows go from card to card, Return opens the picked one, Esc lets it go.
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let columns = self.columns(cx);
        let picked = self.picked(&columns);
        let at = picked.and_then(|ix| {
            columns.iter().enumerate().find_map(|(c, column)| {
                let row = column.iter().position(|&card| card == ix)?;
                Some((c, row))
            })
        });
        let step = |from: usize, by: isize| {
            // The next column that has a card.
            let mut to = from as isize + by;
            while let Some(column) = usize::try_from(to).ok().and_then(|to| columns.get(to)) {
                if !column.is_empty() {
                    return Some(to as usize);
                }
                to += by;
            }
            None
        };
        let to = match (event.keystroke.key.as_str(), at) {
            ("enter", Some(_)) => {
                if let Some(ix) = picked {
                    cx.emit(ShowSession(self.sessions[ix].clone()));
                }
                return cx.stop_propagation();
            }
            ("escape", Some(_)) => {
                self.pick(None, cx);
                return cx.stop_propagation();
            }
            ("up" | "down" | "left" | "right", None) => {
                columns.iter().position(|c| !c.is_empty()).map(|c| (c, 0))
            }
            ("up", Some((c, row))) => Some((c, row.saturating_sub(1))),
            ("down", Some((c, row))) => Some((c, row + 1)),
            ("left", Some((c, row))) => step(c, -1).map(|c| (c, row)),
            ("right", Some((c, row))) => step(c, 1).map(|c| (c, row)),
            _ => return,
        };
        cx.stop_propagation();
        if let Some((c, row)) = to {
            let card = columns[c][row.min(columns[c].len() - 1)];
            self.pick(Some(self.sessions[card].entity_id()), cx);
            self.anchor.scroll_to(window, cx);
        }
    }

    /// Its name, and all the projects or one of them.
    fn header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let projects = self.projects(cx);
        let title = div()
            .id("room-title")
            .role(Role::Heading)
            .aria_label("Room")
            .flex_none()
            .text_size(fonts::ui(cx, 20.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Room");
        let only = self.project.clone().filter(|p| projects.contains(p));
        let side = |id: ElementId, label: String, project: Option<PathBuf>| {
            let on = only == project;
            let (hover, ink, ring) = (aurora::hover_over(cx), aurora::tinta(cx), cx.theme().ring);
            campo::side(div().id(id), on, cx)
                .flex_none()
                .max_w(px(180.))
                .px_3()
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_selected(on)
                .tab_index(0)
                .focus_visible(move |el| el.border_color(ring))
                .when(!on, |el| el.hover(move |el| el.bg(hover).text_color(ink)))
                .child(div().truncate().child(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project = project.clone();
                    cx.notify();
                }))
                .test_support()
        };
        // One project alone is all of them.
        let switch = (projects.len() > 1).then(|| {
            let all = side("room-all".into(), "All".into(), None);
            let each = projects.iter().enumerate().map(|(ix, project)| {
                let id = ("room-project", ix).into();
                side(id, folder_name(project), Some(project.clone()))
            });
            h_flex()
                .id("room-projects")
                .min_w_0()
                .overflow_x_scroll()
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(campo::RADIUS + 1.))
                .bg(aurora::vidro(cx))
                .child(all)
                .children(each)
        });
        h_flex()
            .flex_none()
            .h(px(32.))
            .justify_between()
            .gap(px(GAP))
            .child(title)
            .children(switch)
    }

    fn card(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = &self.sessions[ix];
        let s = session.read(cx);
        let m = &s.model;
        let title = session_title(s).to_string();
        let now = cx.background_executor().now();
        let subagents: Vec<_> = (m.subagents.iter())
            .filter_map(|sub| subagent_line(sub, m.subagent_tool(&sub.id), now))
            .map(|(_, line)| line)
            .collect();
        let label = status_label(&m.state, m.done);
        let label = summary(&title, label, &m.plan, &subagents, m.current_tool());
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Open(session.clone()),
        };
        let on = self.picked == Some(session.entity_id());
        let (ring, fill) = (cx.theme().ring, aurora::selected(cx));
        let hover = if on { fill } else { aurora::hover_over(cx) };
        let (id, open) = (session.entity_id(), session.clone());
        h_flex()
            .id(("agent-card", ix))
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(on)
            .tab_index(0)
            .w_full()
            .gap(px(12.))
            .p(px(11.))
            .rounded(px(12.))
            .border_1()
            .border_color(transparent_black())
            .bg(if on { fill } else { aurora::vidro(cx) })
            .when(on, |el| el.anchor_scroll(Some(self.anchor.clone())))
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .focus_visible(move |el| el.border_color(ring))
            .child(faces::face(&s.id, Mood::of(s), 32., cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .id(("agent-title", ix))
                            .truncate()
                            .text_size(fonts::ui(cx, 13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title)
                            // Registers the id so tests can find it.
                            .test_support(),
                    )
                    .child(doing(s, ix, cx)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                match event.click_count() {
                    2 => cx.emit(ShowSession(open.clone())),
                    _ => {
                        this.focus.focus(window, cx);
                        this.pick(Some(id), cx)
                    }
                }
            }))
            // As an Open row of the list: its session goes to a pane.
            .on_drag(dragged, DraggedSession::preview)
            .test_support()
    }

    /// The columns side by side as far as `width` has room, the others under them.
    fn board(&self, width: Pixels, cx: &Context<Self>) -> impl IntoElement + use<> {
        let columns = self.columns(cx);
        let fit = ((f32::from(width) + GAP) / (COLUMN + GAP)) as usize;
        let fit = fit.clamp(1, STATES.len());
        let column = |(state, name): (State, &'static str)| {
            let cards = &columns[state as usize];
            let label = format!("{name}, {}", cards.len());
            let heading = h_flex()
                .id(name)
                .role(Role::Heading)
                .aria_label(label)
                .px(px(4.))
                .pb(px(8.))
                .gap(px(8.))
                .text_size(fonts::ui(cx, 13.))
                .text_color(aurora::nevoa(cx))
                .child(name)
                .when(!cards.is_empty(), |el| {
                    el.child(div().child(cards.len().to_string()))
                })
                .test_support();
            let none = cards.is_empty().then(|| {
                div()
                    .px(px(4.))
                    .py(px(8.))
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(aurora::nevoa(cx))
                    .child("None")
            });
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .child(heading.mb(px(-4.)))
                .children(cards.iter().map(|&ix| self.card(ix, cx)))
                .children(none)
        };
        let rows = STATES.chunks(fit).map(|row| {
            h_flex()
                .w_full()
                .items_start()
                .gap(px(GAP))
                .children(row.iter().map(|&state| column(state)))
                // The last row's columns keep the width of those over them.
                .children((row.len()..fit).map(|_| div().flex_1()))
        });
        v_flex()
            .id("room-board")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(px(24.))
            .pb(px(16.))
            .children(rows)
    }

    /// The picked session: who it is, its last words, what it asks with its answers, then what it
    /// has at hand. `Open session` goes to it.
    fn preview(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = &self.sessions[ix];
        let s = session.read(cx);
        let project = self.project_of(session, cx).unwrap_or_default();
        let muted = aurora::nevoa(cx);
        let close = campo::bar_button("room-close", Lucide::X, "Close", 28., false, cx)
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus.focus(window, cx);
                this.pick(None, cx)
            }))
            .test_support();
        let title = v_flex()
            .gap(px(2.))
            .child(
                div()
                    .id("room-preview-title")
                    .aria_label(session_title(s).to_string())
                    .text_size(fonts::ui(cx, 15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_clamp(2)
                    .child(session_title(s).to_string())
                    .test_support(),
            )
            .child(
                div()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(muted)
                    .child(format!(
                        "{}, in {}",
                        agent_label(&s.agent),
                        folder_name(&project)
                    )),
            );
        let said = last_words(s).map(|text| {
            div()
                .id("room-words")
                .aria_label(text.clone())
                .text_size(fonts::ui(cx, 13.))
                .child(
                    TextView::markdown(("room-words", session.entity_id()), text).on_link_click(
                        |url, _, _, cx| {
                            if wai_ext::panel::web_url(url) {
                                cx.open_url(url);
                            }
                        },
                    ),
                )
                .test_support()
        });
        let error = match &s.model.state {
            TurnState::Error(text) => Some(
                div()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(aurora::erro(cx))
                    .child(text.clone()),
            ),
            _ => None,
        };
        let asked = asked(session, cx);
        let answered = asked.as_ref().is_some_and(|(_, buttons)| *buttons);
        let body = v_flex()
            .id("room-preview-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(16.))
            .child(title)
            .children(said)
            .children(error)
            .children(asked.map(|(asked, _)| asked))
            .children(plan(s, cx))
            .children(self.subagents(session, cx))
            .children(usage(s, cx));
        let open = session.clone();
        let button = Button::new("room-open").label("Open session").flex_1();
        // What waits and has no answer here is answered there.
        let button = match State::of(s, cx) == State::Waiting && !answered {
            true => campo::primary(button, cx),
            false => campo::button(button, cx),
        };
        let button = button.on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(ShowSession(open.clone()));
        }));
        let running = matches!(s.model.state, TurnState::Working | TurnState::NeedsYou);
        let stop = running.then(|| {
            let session = session.clone();
            campo::button(Button::new("room-stop"), cx)
                .label("Stop")
                .tooltip("Stop what the session is doing")
                .on_click(move |_, _, cx| session.read(cx).stop())
        });
        v_flex()
            .id("room-preview")
            .flex_none()
            .w(px(PREVIEW))
            .h_full()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(12.))
            .bg(aurora::vidro(cx))
            .child(
                h_flex()
                    .flex_none()
                    .items_start()
                    .justify_between()
                    .child(faces::face(&s.id, Mood::of(s), 52., cx))
                    .child(close),
            )
            .child(body)
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(8.))
                    .children(stop)
                    .child(button),
            )
            .test_support()
    }

    /// The subagents at work, each with its Stop.
    fn subagents(
        &self,
        session: &Entity<ChatSession>,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let m = &session.read(cx).model;
        let now = cx.background_executor().now();
        let live = (m.subagents.iter()).filter_map(|sub| {
            let tool = m.subagent_tool(&sub.id);
            let (state, line) = subagent_line(sub, tool, now)?;
            let (_, _, word) = state_look(sub, now);
            let does = match tool {
                Some(tool) => format!("{word}: {tool}"),
                None => word.to_string(),
            };
            Some((sub, state, line, does))
        });
        let rows: Vec<_> = live
            .enumerate()
            .map(|(k, (sub, state, line, does))| {
                let id = sub.id.clone();
                let ink = match state {
                    TurnState::NeedsYou => aurora::brasa_text(cx),
                    _ => aurora::nevoa(cx),
                };
                let stop = m.stoppable(&id).then(|| {
                    let (session, id) = (session.clone(), id.clone());
                    Button::new(("room-agent-stop", k))
                        .ghost()
                        .xsmall()
                        .icon(Lucide::CircleStop)
                        .tooltip("Stop subagent")
                        .accessibility_label("Stop subagent")
                        .on_click(move |_, _, cx| session.read(cx).stop_subagent(&id))
                });
                // Its own id: the spinners must not share a parent (`Spinning`).
                h_flex()
                    .id(("agent-subagent", k))
                    .aria_label(line.clone())
                    .gap(px(GLYPH_GAP))
                    .text_size(fonts::ui(cx, 12.))
                    .tooltip(campo::tip(&line))
                    .child(status_glyph(&state, false, &self.spinning, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(sub.title.clone()))
                            .child(div().truncate().text_color(ink).child(does)),
                    )
                    .children(stop)
                    // Registers the id so tests can find it.
                    .test_support()
            })
            .collect();
        (!rows.is_empty()).then(|| part("Agents", v_flex().gap(px(8.)).children(rows), cx))
    }
}

/// What a session does, as its row in the list says it, in the ink of what it asks for.
fn doing(s: &ChatSession, ix: usize, cx: &App) -> impl IntoElement + use<> {
    let line = pr_line(&detail(&s.model, s.changed_files().len()), s.pr.as_ref());
    let line = words(&line).replace('\n', " ");
    let failed = match &s.model.state {
        TurnState::Error(_) => true,
        TurnState::Idle => (s.pr.as_ref()).is_some_and(|pr| pr::row(pr).tone == pr::Tone::Red),
        _ => false,
    };
    let ink = match place(s) {
        _ if failed => aurora::erro(cx),
        Bucket::Needs => aurora::brasa_text(cx),
        _ => aurora::nevoa(cx),
    };
    div()
        .id(("agent-doing", ix))
        .aria_label(line.clone())
        .truncate()
        .text_size(fonts::ui(cx, 13.))
        .text_color(ink)
        .child(line)
        .test_support()
}

/// The agent's last message, cut at `WORDS` letters.
fn last_words(s: &ChatSession) -> Option<SharedString> {
    let text = s.model.items.iter().rev().find_map(|item| match item {
        ChatItem::Agent { text } if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    })?;
    Some(match text.char_indices().nth(WORDS) {
        Some((end, _)) => format!("{}…", &text[..end]).into(),
        None => text.to_string().into(),
    })
}

/// A part of the panel, under its name.
fn part(name: &'static str, body: impl IntoElement, cx: &App) -> Div {
    let name = div()
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::nevoa(cx))
        .child(name);
    v_flex().gap(px(6.)).child(name).child(body)
}

fn plan(s: &ChatSession, cx: &App) -> Option<Div> {
    let plan = &s.model.plan;
    let more = plan.len().saturating_sub(MAX_PLAN_ROWS);
    let rows = v_flex()
        .gap(px(4.))
        .children(
            plan.iter()
                .take(MAX_PLAN_ROWS)
                .map(|step| plan_row(step, cx)),
        )
        .children((more > 0).then(|| {
            div()
                .text_size(fonts::ui(cx, 12.))
                .text_color(aurora::nevoa(cx))
                .child(format!("+{more} more"))
        }));
    (!plan.is_empty()).then(|| part("Plan", rows, cx))
}

/// How full the agent's context is, and what the session has cost.
fn usage(s: &ChatSession, cx: &App) -> Option<Div> {
    let usage = s.model.usage.as_ref()?;
    let mut text = usage_text(usage.used, usage.size);
    if let Some(usd) = usage.cost_usd {
        text.push_str(&format!(", {} so far", cost_label(usd)));
    }
    let row = div()
        .id("room-usage")
        .aria_label(text.clone())
        .text_size(fonts::ui(cx, 12.))
        .child(text)
        .test_support();
    Some(part("Context", row, cx))
}

/// What the session waits for, with its answers, and whether it has any here. A change to read or a
/// form of several questions is answered in the chat, which shows all of it.
fn asked(session: &Entity<ChatSession>, cx: &Context<Room>) -> Option<(Div, bool)> {
    let ask = asks(session.read(cx))?;
    let code = matches!(ask.id, AskId::Permission(_));
    // Its code marks are for a line that mixes faces; here all of it is in one.
    let (text, _) = code_ranges(&ask.text);
    let what = div()
        .id("room-question")
        .aria_label(text.clone())
        .text_size(fonts::ui(cx, if code { 12. } else { 13. }))
        .when(code, |el| {
            el.px(px(10.))
                .py(px(7.))
                .rounded(px(campo::RADIUS))
                .bg(campo::recessed(cx))
                .font_family(fonts::chat_code_family(cx))
        })
        .child(text)
        .test_support();
    let buttons: Vec<_> = (ask.answers.iter().enumerate())
        .map(|(n, answer)| {
            let (session, id) = (session.clone(), ask.id);
            let button = Button::new(("room-answer", n))
                .label(answer.name().to_string())
                .accessibility_label(answer.name().to_string())
                .max_w_full()
                .when_some(answer.about(), |b, about| b.tooltip(about.to_string()));
            let button = match answer.allows_once() {
                true => campo::primary(button, cx),
                false => campo::button(button, cx),
            };
            button.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // The second click of a double click is on what took this one's place.
                if event.click_count() == 1 {
                    give(&session, id, n, cx);
                    this.focus.focus(window, cx);
                }
            }))
        })
        .collect();
    let answered = !buttons.is_empty();
    let note = match (answered, ask.words, ask.id) {
        (true, false, _) => None,
        (true, true, _) => Some("To answer in your own words, open the session."),
        (false, _, AskId::Permission(_)) => Some("Open the session to see the change and answer."),
        (false, ..) => Some("Open the session to answer."),
    };
    let note = note.map(|note| {
        div()
            .id("room-note")
            .aria_label(note)
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::nevoa(cx))
            .child(note)
            .test_support()
    });
    let body = v_flex()
        .gap(px(8.))
        .child(what)
        .when(answered, |el| {
            el.child(h_flex().flex_wrap().gap(px(8.)).children(buttons))
        })
        .children(note);
    Some((body, answered))
}

impl Render for Room {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = self.columns(cx);
        let root = v_flex()
            .id("room")
            .key_context("Room")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .debug_selector(|| "place".into());
        if columns.iter().all(Vec::is_empty) && self.project.is_none() {
            let new = campo::primary(Button::new("room-new-session"), cx)
                .label("New session")
                .on_click(|_, window, cx| window.dispatch_action(Box::new(NewSession), cx));
            let text = "The sessions of your open projects show here, by what they are doing.";
            return root.child(campo::empty(
                Lucide::LayoutGrid,
                "No sessions yet",
                Some(text.into_any_element()),
                vec![new.into_any_element()],
                cx,
            ));
        }
        let picked = self.picked(&columns);
        let room = cx.entity();
        let board = container_query(move |size, _, cx| {
            room.update(cx, |room, cx| room.board(size.width, cx).into_any_element())
        });
        root.px(px(20.))
            .pt(px(16.))
            .pb(px(16.))
            .gap(px(18.))
            .child(self.header(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .gap(px(GAP))
                    .child(div().flex_1().min_w_0().h_full().child(board))
                    .children(picked.map(|ix| self.preview(ix, cx))),
            )
    }
}

#[cfg(test)]
mod tests;
