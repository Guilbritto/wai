//! The agent list under the prompt box (mockup `.agents`): the agent and the session's subagents,
//! by mouse and keyboard; opening one sets `drawer`.

use std::sync::Arc;
use std::time::Instant;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Enter, MoveDown, MoveUp};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::SubagentState;
use wai_ext::panel::Tone;

use super::composer;
use super::model::{ChatItem, IDLE_AFTER, Said, Subagent, TurnState, clock, elapsed};
use super::render::{TIGHT, gap_before_line, log_row, markdown, output_box, step_line, tokens};
use super::view::{ChatEvent, ChatSession, sync_markdown};
use crate::agents_view::{MAX_PLAN_ROWS, plan_row, status_label};
use crate::appearance::fonts;
use crate::sidebar::status_glyph;
use crate::tools::Tool;
use crate::{aurora, campo};

/// A row's height and the gap between rows: the list shows `ROWS` rows and scrolls past them.
/// As high as the sidebar's subagent row, for the same 18 px glyph.
const ROW: f32 = 24.;
const GAP: f32 = 1.;
const ROWS: f32 = 6.;

/// `0:09`, `done in 32s`, `failed after 32s`, then `, ↓ 46k tokens` when the agent reports them.
pub(super) fn sub_stat(sub: &Subagent) -> String {
    let time = match sub.ended {
        Some(end) => {
            let how = match sub.state {
                SubagentState::Failed => "failed after",
                SubagentState::Stopped | SubagentState::Unknown => "stopped after",
                _ => "done in",
            };
            format!("{how} {}", elapsed((end - sub.started).as_secs()))
        }
        None => clock(sub.started.elapsed().as_secs()),
    };
    match sub.used {
        Some(n) => format!("{time}, ↓ {} tokens", tokens(n)),
        None => time,
    }
}

/// A state as the list, the drawer and the card show it: what `status_glyph` takes (the state and
/// whether it ended well) and its word.
pub(crate) type Look = (TurnState, bool, &'static str);

/// A subagent's look at `now`. One silent for `IDLE_AFTER` is idle, as in the sidebar.
pub(crate) fn state_look(sub: &Subagent, now: Instant) -> Look {
    match sub.state {
        _ if sub.idle(now, IDLE_AFTER) => (TurnState::Idle, false, "Idle"),
        SubagentState::Running => (TurnState::Working, false, "Running"),
        SubagentState::NeedsYou => (TurnState::NeedsYou, false, "Needs you"),
        SubagentState::Done | SubagentState::Ended => (TurnState::Idle, true, "Done"),
        SubagentState::Failed => (TurnState::Error(String::new()), false, "Failed"),
        SubagentState::Stopped => (TurnState::Idle, false, "Stopped"),
        // Parked by the agent's exit (`wind_down`).
        SubagentState::Unknown if sub.ended.is_some() => (TurnState::Idle, false, "Stopped"),
        // The ring: a spinner is for one that runs.
        SubagentState::Unknown => (TurnState::Idle, false, "Starting"),
    }
}

/// The state's word as a tag, with the hand when it needs you.
pub(super) fn state_tag((state, done, word): &Look, cx: &App) -> Div {
    let tone = match state {
        // No tone is `brasa`: it is only for what needs the user.
        TurnState::NeedsYou => {
            return campo::tag(Some(Lucide::Hand), *word, Tone::Neutral, cx)
                .bg(aurora::brasa(cx).alpha(0.15))
                .text_color(aurora::brasa_text(cx));
        }
        TurnState::Working => Tone::Info,
        TurnState::Error(_) => Tone::Danger,
        TurnState::Idle if *done => Tone::Success,
        TurnState::Idle => Tone::Neutral,
    };
    campo::tag(None, *word, tone, cx)
}

/// A subagent's name and its task: its kind and its title. Without a kind, or with one that only
/// repeats the title, the title is the name and there is no task.
pub(super) fn named(sub: &Subagent) -> (&str, &str) {
    match sub.kind.as_deref() {
        Some(kind) if kind != sub.title => (kind, &sub.title),
        _ => (&sub.title, ""),
    }
}

/// A subagent's line after its glyph, `h` high: its `name`, its `task`, then the `ends` at the
/// right, the last of them first to drop out when they leave the two too little room.
pub(super) fn sub_line(h: Pixels, name: Div, task: Div, ends: Vec<AnyElement>) -> Div {
    let end = |end| h_flex().flex_none().h(h).pl(px(8.)).child(end);
    campo::dropping(h)
        .flex_1()
        .child(
            campo::filling(h, 120.)
                .gap(px(8.))
                // Registers the id so tests can find it.
                .child(name.truncate().id("sub-name").test_support())
                .child(task.flex_1().min_w_0().truncate()),
        )
        .children(ends.into_iter().map(end))
}

/// The right of a line in the list and the drawer: that it needs you, in words beside the hand,
/// then its time and tokens.
fn line_ends((state, _, word): &Look, stat: String, cx: &App) -> Vec<AnyElement> {
    let needs = (*state == TurnState::NeedsYou).then(|| {
        div()
            .id("sub-needs")
            .text_color(aurora::brasa_text(cx))
            .aria_label(*word)
            .child(*word)
            // Registers the id so tests can find it.
            .test_support()
            .into_any_element()
    });
    let stat = div()
        .id("sub-stat")
        .text_color(aurora::nevoa(cx))
        .child(stat)
        // Registers the id so tests can find it.
        .test_support();
    needs.into_iter().chain([stat.into_any_element()]).collect()
}

/// The non-empty parts, comma-separated: a row's name for assistive tech.
fn join<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(", ")
}

impl ChatSession {
    fn live_subagent_count(&self) -> usize {
        self.model.subagents.iter().filter(|s| s.live()).count()
    }

    /// The strip shows only while a subagent lives and while Summary is not on screen, and gives
    /// its place to a waiting card in a pane too short for both. A `tiny` pane has no room for its
    /// names: there the transcript's last line opens Summary.
    fn strip_shown(&self) -> bool {
        self.live_subagent_count() > 0
            && !self.summary_open
            && !super::composer::tiny(self.prompt_width)
            && !self.card_needs_room()
    }

    /// Whether a card waits and the strip would leave it less than `TIGHT`.
    fn card_needs_room(&self) -> bool {
        // The header, the status line and the message box with one line in it.
        const REST: f32 = 180.;
        let rows = (self.model.shown_subagents().len() as f32 + 1.).min(ROWS);
        !self.model.waiting.is_empty()
            && self.pane_height > px(0.)
            && self.pane_height < px(REST + TIGHT + rows * (ROW + GAP))
    }

    /// Remeasures the last row when the line under it comes or goes.
    pub(super) fn sync_subagents_line(&mut self, cx: &mut Context<Self>) {
        let line = self.live_subagent_count() > 0;
        if std::mem::replace(&mut self.subagents_line, line) != line {
            let rows = self.model.items.len();
            self.remeasure(rows.saturating_sub(1)..rows, cx);
        }
    }

    /// The transcript's last line, saying how many subagents work; a click opens Summary.
    pub(super) fn render_subagents_line(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let count = self.live_subagent_count();
        if count == 0 {
            return None;
        }
        let text = match count {
            1 => "1 subagent working".to_string(),
            n => format!("{n} subagents working"),
        };
        let gap = gap_before_line(&self.model.items, |ix| self.shown(ix));
        let ring = cx.theme().ring;
        let line = step_line(cx)
            .id("subagents-working")
            .border_1()
            .border_color(transparent_black())
            .role(Role::Button)
            .tab_index(0)
            .focus_visible(move |el| el.border_color(ring))
            .aria_label(format!("{text}. Open summary"))
            .tooltip(campo::tip("Open summary"))
            .child(Icon::new(Lucide::Users).size(px(15.)).flex_none())
            .child(div().min_w_0().truncate().child(text))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(ChatEvent::Tool(Tool::Summary));
            }))
            // Registers the id so tests can find it.
            .test_support();
        Some(log_row(line).pt(px(gap)).into_any_element())
    }

    /// The strip over the message box, while a subagent lives and Summary is not on screen; `None`
    /// draws nothing.
    pub(super) fn render_agents(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.prune_agents();
        if !self.strip_shown() {
            return None;
        }
        let subs = self.model.shown_subagents();
        if subs.is_empty() {
            return None;
        }
        let (fg, fg2, muted) = (aurora::tinta(cx), aurora::tinta_2(cx), aurora::nevoa(cx));
        let narrow = self.narrow();
        // The cursor's row while the list has the keys, else the open drawer's, else the agent's.
        let cursor = self.agent_cursor.map(|c| c.min(subs.len()));
        let selected = |ix: usize, id: Option<&str>| match cursor {
            Some(c) => c == ix,
            None => self.drawer.as_deref() == id,
        };
        // `.ag`: the state, the name, what it does, then its time and tokens.
        let row = |id: ElementId, on: bool, glyph: AnyElement, name: Div, what: &str, ends| {
            // The tasks start on one line, past the usual name.
            let name = name.min_w(px(if narrow { 0. } else { 116. }));
            aurora::tab(on, cx)
                .id(id)
                .flex_none()
                .h(px(ROW))
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(8.))
                .when(!on, |el| el.text_color(fg2))
                .role(Role::ListItem)
                .aria_selected(on)
                .child(glyph)
                .child(sub_line(
                    px(ROW),
                    name,
                    div().text_color(muted).child(what.to_string()),
                    ends,
                ))
        };
        let turn = (self.turn_started()).map(|at| clock(at.elapsed().as_secs()));
        let used = (self.model.usage.as_ref()).map(|u| format!("↓ {} tokens", tokens(u.used)));
        let stat: Vec<String> = [turn, used].into_iter().flatten().collect();
        let stat = stat.join(", ");
        let on = selected(0, None);
        let agent = wai_settings::agent_label(&self.agent);
        let name = div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(fg)
            .child(agent.clone());
        let (state, done) = (self.model.state.clone(), self.model.done);
        let word = status_label(&state, done).unwrap_or("Idle");
        let look = (state, done, word);
        let glyph = self.state_glyph("agent-main-glyph", &look, cx);
        let ends = line_ends(&look, stat.clone(), cx);
        // While one row has a Stop, the others keep its room: the times stay in one column.
        let stops = subs.iter().any(|sub| self.model.stoppable(&sub.id));
        let no_stop = || stops.then(|| div().flex_none().w_5());
        let main = row("agent-main".into(), on, glyph, name, "", ends)
            .aria_label(join([agent.as_str(), &word.to_lowercase(), &stat]))
            .children(no_stop())
            .on_click(cx.listener(|this, _, _, cx| {
                this.agent_cursor = None;
                this.open_drawer(None, cx);
            }))
            // Registers the id so tests can find and click it.
            .test_support();
        let now = cx.background_executor().now();
        let rows = subs.iter().enumerate().map(|(ix, sub)| {
            let look = state_look(sub, now);
            let glyph = self.state_glyph(("agent-glyph", ix), &look, cx);
            let state = look.2.to_lowercase();
            let (name, task) = named(sub);
            let stat = sub_stat(sub);
            let id = sub.id.clone();
            let on = selected(ix + 1, Some(&sub.id));
            let name_el = div().child(name.to_string());
            let stop = self.model.stoppable(&sub.id).then(|| {
                let target = sub.id.clone();
                Button::new(("agent-stop", ix))
                    .ghost()
                    .xsmall()
                    .icon(Lucide::CircleStop)
                    .tooltip("Stop subagent")
                    .accessibility_label("Stop subagent")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.stop_subagent(&target);
                    }))
            });
            let ends = line_ends(&look, stat.clone(), cx);
            row(("agent-row", ix).into(), on, glyph, name_el, task, ends)
                .aria_label(join([name, task, &state, &stat]))
                .map(|el| match stop {
                    Some(stop) => el.child(stop),
                    None => el.children(no_stop()),
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.agent_cursor = None;
                    let again = this.drawer.as_deref() == Some(id.as_str());
                    this.open_drawer((!again).then(|| id.clone()), cx);
                }))
                // Registers the id so tests can find and click it.
                .test_support()
        });
        let list = v_flex()
            .id("agent-list")
            .mx(px(6.))
            .gap(px(GAP))
            .max_h(px(ROWS * ROW + (ROWS - 1.) * GAP))
            .overflow_y_scroll()
            .track_scroll(&self.agent_scroll)
            .role(Role::List)
            .aria_label("Agents")
            .child(main)
            .children(rows)
            // Registers the id so tests can find it.
            .test_support();
        let hint = self.agent_cursor.is_some().then(|| {
            h_flex()
                .id("agent-hint")
                .gap_4()
                .px(px(14.))
                .pt(px(2.))
                .text_size(fonts::chat(cx, 11.))
                .text_color(muted)
                .child("↑↓ to move")
                .child("Return to open")
                .child("Esc to go back")
                // Registers the id so tests can find it.
                .test_support()
        });
        let el = v_flex()
            .pt(px(6.))
            .pb(px(2.))
            .font_family(fonts::chat_family(cx))
            // Figures of one width: the times and counts line up from row to row.
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .text_size(fonts::chat(cx, 12.))
            .child(list)
            .children(hint);
        let el = composer::column(cx.entity_id(), self.prompt_width, composer::WIDTH, el, cx);
        Some(el.into_any_element())
    }

    /// A state's glyph, the sidebar's: its word is its tooltip and its label.
    pub(super) fn state_glyph(
        &self,
        id: impl Into<ElementId>,
        (state, done, word): &Look,
        cx: &App,
    ) -> AnyElement {
        let word = *word;
        status_glyph(state, *done, &self.spinning, cx)
            .id(id)
            .aria_label(word)
            .tooltip(campo::tip(word))
            // Registers the id so tests can find it.
            .test_support()
            .into_any_element()
    }

    /// Closes a drawer whose subagent is gone from the model, and leaves the list once it does not
    /// show, so Esc and Return are the prompt's again. A subagent of an earlier turn keeps its
    /// drawer: its transcript card opens it.
    pub(super) fn prune_agents(&mut self) {
        if !self.strip_shown() {
            self.agent_cursor = None;
        }
        let known = (self.model.subagents.iter()).any(|s| self.drawer.as_deref() == Some(&s.id));
        if !known {
            self.drawer = None;
        }
    }

    /// Opens the subagent `id`'s drawer; `None` closes it (back to the agent).
    pub(crate) fn open_drawer(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.drawer == id {
            return;
        }
        self.drawer = id;
        cx.notify();
    }

    /// With the prompt box empty, ↓ enters the list at the agent's row and moves down it, ↑ moves
    /// up and from there back to the prompt, Return opens the row (the agent's closes the drawer).
    pub(super) fn agent_keys(&self, el: Div, cx: &Context<Self>) -> Div {
        el.capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
            if !this.strip_shown() {
                return;
            }
            let n = this.model.shown_subagents().len();
            if n == 0 || (this.agent_cursor.is_none() && !this.prompt_empty(cx)) {
                return;
            }
            this.move_agent_cursor(Some(this.agent_cursor.map_or(0, |c| (c + 1).min(n))), cx);
        }))
        .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
            if let Some(c) = this.agent_cursor {
                this.move_agent_cursor(c.checked_sub(1), cx);
            }
        }))
        .capture_action(cx.listener(|this, enter: &Enter, _, cx| {
            let Some(c) = this
                .agent_cursor
                .filter(|_| !enter.shift && !enter.secondary)
            else {
                return;
            };
            let id = c.checked_sub(1).and_then(|k| {
                let subs = this.model.shown_subagents();
                subs.get(k.min(subs.len().saturating_sub(1)))
                    .map(|s| s.id.clone())
            });
            cx.stop_propagation();
            this.open_drawer(id, cx);
        }))
    }

    fn move_agent_cursor(&mut self, cursor: Option<usize>, cx: &mut Context<Self>) {
        self.agent_cursor = cursor;
        if let Some(c) = cursor {
            self.agent_scroll.scroll_to_item(c);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn prompt_empty(&self, cx: &App) -> bool {
        self.input.read(cx).value().is_empty()
    }
}

impl ChatSession {
    /// `.drawer`: the open subagent's calls and answer, as an opaque panel laid over the
    /// transcript's bottom. `render_waiting`'s cards stay clear above the prompt, under it.
    pub(super) fn render_drawer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let si = self
            .drawer
            .as_deref()
            .and_then(|id| (self.model.subagents.iter()).position(|s| s.id == id))?;
        for (k, said) in self.model.subagents[si].said.iter().enumerate() {
            if let Said::Text(t) | Said::Thought(t) = said {
                let key = (self.model.subagents[si].id.clone(), k);
                sync_markdown(&mut self.sub_texts, key, t, cx);
            }
        }
        let sub = &self.model.subagents[si];
        let (fg, fg2, muted) = (aurora::tinta(cx), aurora::tinta_2(cx), aurora::nevoa(cx));
        let look = state_look(sub, cx.background_executor().now());
        let (name, task) = named(sub);
        let stat = sub_stat(sub);
        let mut body_rows: Vec<AnyElement> = Vec::new();
        for (k, said) in sub.said.iter().enumerate() {
            match said {
                Said::Call(ix) => {
                    if let Some(ChatItem::Tool(t)) = self.model.items.get(*ix) {
                        body_rows.push(self.render_tool(*ix, t, cx).into_any_element());
                    }
                }
                Said::Text(_) => {
                    if let Some(md) = self.sub_texts.get(&(sub.id.clone(), k)) {
                        body_rows.push(
                            div()
                                .id(("subagent-text", k))
                                .child(markdown(&md.state, cx))
                                // Registers the id so tests can find it.
                                .test_support()
                                .into_any_element(),
                        );
                    }
                }
                Said::Thought(_) => {
                    if let Some(md) = self.sub_texts.get(&(sub.id.clone(), k)) {
                        body_rows.push(
                            output_box(cx)
                                .id(("subagent-thought", k))
                                .text_color(muted)
                                .child(markdown(&md.state, cx))
                                .test_support()
                                .into_any_element(),
                        );
                    }
                }
            }
        }
        // The card is the `Tool` whose id is the subagent's; its row owns the answer's markdown.
        // A subagent that spoke shows its text instead: Claude sends the answer as both.
        let spoke = sub.said.iter().any(|s| matches!(s, Said::Text(_)));
        let answer = (!spoke)
            .then(|| {
                (self.model.items.iter().enumerate())
                    .find(|(_, item)| matches!(item, ChatItem::Tool(t) if t.id == sub.id))
                    .and_then(|(ix, _)| self.texts.get(&ix))
            })
            .flatten()
            .map(|md| {
                div()
                    .id("subagent-answer")
                    .child(markdown(&md.state, cx))
                    // Registers the id so tests can find it.
                    .test_support()
            });
        // The rules stop short of the drawer's round corners.
        let inset = px(aurora::SHEET_RADIUS);
        let plan = (!sub.plan.is_empty()).then(|| {
            v_flex()
                .id("subagent-plan")
                .flex_none()
                .gap_1()
                .mx(inset)
                .py(px(6.))
                .border_b_1()
                .border_color(aurora::borda(cx))
                .children(sub.plan.iter().take(MAX_PLAN_ROWS).map(|e| plan_row(e, cx)))
                .children((sub.plan.len() > MAX_PLAN_ROWS).then(|| {
                    div()
                        .text_size(fonts::chat(cx, 12.))
                        .text_color(muted)
                        .child(format!("+{} more", sub.plan.len() - MAX_PLAN_ROWS))
                }))
                .test_support()
        });
        let close = Button::new("subagent-drawer-close")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Close")
            .accessibility_label("Close subagent")
            .on_click(cx.listener(|this, _, _, cx| this.open_drawer(None, cx)));
        let stop = self.model.stoppable(&sub.id).then(|| {
            let target = sub.id.clone();
            Button::new("subagent-stop")
                .ghost()
                .xsmall()
                .icon(Lucide::CircleStop)
                .tooltip("Stop subagent")
                .accessibility_label("Stop subagent")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.stop_subagent(&target);
                }))
        });
        let head = h_flex()
            .flex_none()
            .gap_2()
            .px(px(12.))
            .py(px(8.))
            .text_size(fonts::chat(cx, 12.))
            .child(self.state_glyph("subagent-glyph", &look, cx))
            .child(sub_line(
                fonts::chat(cx, 20.),
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(name.to_string()),
                div().text_color(muted).child(task.to_string()),
                line_ends(&look, stat, cx),
            ))
            .children(stop)
            .child(close);
        // Follow the bottom only while it is where the reader is. The offset is last frame's,
        // so the view trails a growing body by a frame.
        let at_bottom = {
            let (max, y) = (
                self.drawer_scroll.max_offset().y,
                self.drawer_scroll.offset().y,
            );
            max <= px(0.) || -y >= max - px(1.)
        };
        if at_bottom {
            self.drawer_scroll.scroll_to_bottom();
        }
        let body = v_flex()
            .id("subagent-body")
            .flex_1()
            .min_h_0()
            .gap_1()
            .px(px(12.))
            .py(px(8.))
            .overflow_y_scroll()
            .track_scroll(&self.drawer_scroll)
            .font_family(fonts::chat_code_family(cx))
            .font_features(fonts::mono_features(cx))
            .text_size(fonts::chat(cx, 12.))
            .text_color(fg2)
            .children(body_rows)
            .children(answer);
        // Cut to the room under the head, so with none its rule goes too.
        let under = v_flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .id("subagent-rule")
                    .flex_none()
                    .h(px(1.))
                    .mx(inset)
                    .bg(aurora::borda(cx))
                    // Registers the id so tests can find it.
                    .test_support(),
            )
            .children(plan)
            .child(body);
        let panel = v_flex()
            .id("subagent-drawer")
            .h(relative(0.46))
            .min_h_0()
            .occlude()
            .rounded(px(aurora::SHEET_RADIUS))
            .border_1()
            .child(head)
            .child(under);
        let panel = panel
            .border_color(aurora::borda_forte(cx))
            .bg(aurora::noite(cx))
            .shadow(vec![
                BoxShadow::new(px(0.), px(-2.), aurora::shadow(cx)).blur_radius(px(8.)),
            ]);
        // 46 % of the transcript above the waiting cards, shrunk to the room left there when a
        // tall card leaves less. The wrapper has no listeners, so clicks pass through it.
        Some(
            v_flex()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(10.))
                .right(px(10.))
                .justify_end()
                .child(div().flex_none().h(px(8.)))
                // Registers the id so tests can find it.
                .child(panel.test_support())
                // The stack's own top room keeps the drawer off the cards.
                .child(div().flex_none().h(self.waiting_height.max(px(16.))))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use wai_agent::SubagentState;

    use super::{named, state_look, sub_stat};
    use crate::chat::model::{IDLE_AFTER, Subagent, TurnState};

    /// A subagent in `state` that started 9 s ago and spoke just now.
    fn sub(state: SubagentState) -> Subagent {
        Subagent {
            id: "a".into(),
            title: "t".into(),
            kind: None,
            state,
            used: None,
            started: Instant::now() - Duration::from_secs(9),
            ended: None,
            turn: 0,
            said: Vec::new(),
            plan: Vec::new(),
            last_event: Instant::now(),
            can_stop: false,
        }
    }

    #[test]
    fn stat_says_time_then_tokens() {
        let mut sub = sub(SubagentState::Running);
        sub.used = Some(46_900);
        assert_eq!(sub_stat(&sub), "0:09, ↓ 46k tokens");
        (sub.ended, sub.used) = (Some(sub.started + Duration::from_secs(32)), None);
        for (state, said) in [
            (SubagentState::Done, "done in 32s"),
            (SubagentState::Ended, "done in 32s"),
            (SubagentState::Failed, "failed after 32s"),
            (SubagentState::Stopped, "stopped after 32s"),
            (SubagentState::Unknown, "stopped after 32s"),
        ] {
            sub.state = state;
            assert_eq!(sub_stat(&sub), said);
        }
    }

    /// Each state has its glyph and its word: one stopped did not fail, and one silent for a
    /// minute is idle.
    #[test]
    fn looks_follow_the_state() {
        let now = Instant::now();
        let look = |state| state_look(&sub(state), now);
        let idle = |word| (TurnState::Idle, false, word);
        let done = (TurnState::Idle, true, "Done");
        assert_eq!(
            look(SubagentState::Running),
            (TurnState::Working, false, "Running")
        );
        assert_eq!(look(SubagentState::Unknown), idle("Starting"));
        assert_eq!(
            look(SubagentState::NeedsYou),
            (TurnState::NeedsYou, false, "Needs you")
        );
        assert_eq!(look(SubagentState::Done), done);
        assert_eq!(look(SubagentState::Ended), done);
        assert_eq!(look(SubagentState::Stopped), idle("Stopped"));
        let failed = look(SubagentState::Failed);
        assert_eq!(failed, (TurnState::Error(String::new()), false, "Failed"));
        // Parked by the agent's exit.
        let mut parked = sub(SubagentState::Unknown);
        parked.ended = Some(now);
        assert_eq!(state_look(&parked, now), idle("Stopped"));
        let silent = sub(SubagentState::Running);
        let later = silent.last_event + IDLE_AFTER;
        assert_eq!(state_look(&silent, later), idle("Idle"));
    }

    #[test]
    fn name_is_the_kind_unless_it_repeats_the_title() {
        let mut sub = sub(SubagentState::Running);
        assert_eq!(named(&sub), ("t", ""));
        sub.kind = Some("Explore".into());
        assert_eq!(named(&sub), ("Explore", "t"));
        sub.title = "Explore".into();
        assert_eq!(named(&sub), ("Explore", ""));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_open_drawer_on_a_subagent_by_id(cx: &mut gpui::TestAppContext) {
        use crate::workspace::tests::{fake_settings, open, start_now};
        use wai_agent::{SessionEvent, SubagentPatch};

        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| {
            for id in ["a", "b"] {
                s.handle_event(
                    &SessionEvent::Subagent(SubagentPatch {
                        id: id.into(),
                        title: Some(id.into()),
                        state: Some(SubagentState::Running),
                        ..Default::default()
                    }),
                    cx,
                );
            }
        });
        let drawer =
            |cx: &mut gpui::VisualTestContext| session.read_with(cx, |s, _| s.drawer.clone());
        assert_eq!(drawer(cx), None);
        session.update(cx, |s, cx| s.open_drawer(Some("b".into()), cx));
        assert_eq!(drawer(cx).as_deref(), Some("b"));
        session.update(cx, |s, cx| s.open_drawer(Some("a".into()), cx));
        assert_eq!(
            drawer(cx).as_deref(),
            Some("a"),
            "moves to the other subagent"
        );
        session.update(cx, |s, cx| s.open_drawer(None, cx));
        assert_eq!(drawer(cx), None);
    }
}
