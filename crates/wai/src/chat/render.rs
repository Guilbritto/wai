//! How a session draws: the header, each row of the message list, the whole view.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::message_scroller::MessageScroller;
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{PermissionChoice, ToolStatus};
use wai_ext::panel::Tone;
use wai_settings::Processing;

use super::agents::{named, state_look, state_tag, sub_line};
use super::model::{
    ChatItem, NoticeKind, Prepare, ScriptAsk, ScriptChoice, StepState, ToolItem, TurnState,
    UsageInfo, show_label,
};
use super::view::{ChatEvent, ChatSession, spin};
use super::{composer, permission, question};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::lifecycle::{self, Lifecycle};
use crate::terminal_view::{self, TerminalView};

/// Chat markdown: a link you click opens in the system browser.
pub(super) fn markdown(state: &Entity<TextViewState>, cx: &Context<ChatSession>) -> TextView {
    TextView::new(state)
        .style(fonts::chat_markdown(cx))
        .on_link_click(|url, _, _, cx| cx.open_url(url))
}

/// The transcript is one centred column, at most this wide, as the message box under it.
pub(super) const COLUMN: f32 = 700.;
/// Under the header, before the first block.
const COLUMN_TOP: f32 = 28.;
/// Between two blocks of the column: a message, a reply, a log, a card.
const BLOCK_GAP: f32 = 20.;
/// Beside a log, whose lines have air of their own.
const LOG_GAP: f32 = 12.;
/// How far the fill of a log's line reaches past the column, so that its icon is on the edge.
const LINE_PAD: f32 = 9.;

/// The room at each side of the column.
pub(super) fn column_pad(narrow: bool) -> f32 {
    if narrow { 12. } else { 24. }
}

/// The balloon of a message you sent (`.you`): `vidro_forte`, no border.
fn user_bubble(cx: &App) -> Div {
    div()
        .max_w(relative(0.84))
        .px(px(15.))
        .py(px(9.))
        .rounded(px(14.))
        .bg(aurora::vidro_forte(cx))
        .text_color(aurora::tinta(cx))
}

/// A message waiting in the pinned stack: a dimmed balloon under a muted `caption`, its text
/// clamped to 3 lines.
pub(super) fn pinned_message(
    id: ElementId,
    caption: &'static str,
    text: &str,
    cx: &App,
) -> Stateful<Div> {
    let caption = div()
        .text_size(fonts::chat(cx, 12.))
        .text_color(cx.theme().muted_foreground)
        .child(caption);
    h_flex().id(id).w_full().justify_end().items_center().child(
        user_bubble(cx)
            .opacity(0.75)
            .child(caption)
            .child(div().line_clamp(3).text_ellipsis().child(text.to_string())),
    )
}

/// `43k`, `1M`, `1.5M`.
pub(crate) fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{}k", n / 1_000),
        _ if n.is_multiple_of(1_000_000) => format!("{}M", n / 1_000_000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// `43k / 1M`.
pub(crate) fn usage_label(usage: &UsageInfo) -> String {
    format!("{} / {}", tokens(usage.used), tokens(usage.size))
}

/// `$0.42`: what the conversation has cost.
pub(crate) fn cost_label(usd: f64) -> String {
    format!("${usd:.2}")
}

/// The room under row `ix`, before the next row that `shown` says draws something: none after the
/// last, and none between two lines of a log.
pub(crate) fn gap_after(items: &[ChatItem], ix: usize, shown: impl Fn(usize) -> bool) -> f32 {
    let Some(next) = (ix + 1..items.len()).find(|&j| shown(j)) else {
        return 0.;
    };
    match (items[ix].is_line(), items[next].is_line()) {
        (true, true) => 0.,
        (false, false) => BLOCK_GAP,
        _ => LOG_GAP,
    }
}

/// The room over a line of the log that follows the last row that `shown` says draws something.
pub(super) fn gap_before_line(items: &[ChatItem], shown: impl Fn(usize) -> bool) -> f32 {
    match (0..items.len()).rev().find(|&ix| shown(ix)) {
        Some(ix) if !items[ix].is_line() => LOG_GAP,
        _ => 0.,
    }
}

/// `el` as glass (`.msg.claude`): a `vidro` fill and a `borda` border.
pub(super) fn glass(el: Div, cx: &App) -> Div {
    el.border_1()
        .bg(aurora::vidro(cx))
        .border_color(aurora::borda(cx))
}

/// Work under way: the shared spinner's icon and colour (`Spinning`), turned by the turn clock's
/// ticks. The spinner itself redraws the window every frame, too much for as long as a turn runs.
pub(super) fn working_icon(size: f32, cx: &App) -> Icon {
    Icon::new(IconName::Loader)
        .size(px(size))
        .flex_none()
        .text_color(aurora::ceu(cx))
        .rotate(spin())
}

/// The title in a split pane's header, the grip that drags it: `tinta` in the pane with the
/// focus, `nevoa` in the others.
pub(super) fn pane_title(
    id: &'static str,
    title: String,
    in_front: bool,
    cx: &App,
) -> Stateful<Div> {
    let ink = match in_front {
        true => aurora::tinta(cx),
        false => aurora::nevoa(cx),
    };
    div()
        .id(id)
        .min_w_0()
        .truncate()
        .cursor_grab()
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .aria_label(title.clone())
        .aria_selected(in_front)
        .child(title)
}

/// An icon at the head of a line: 15 px.
fn line_icon(icon: impl Into<Icon>) -> Icon {
    icon.into().size(px(15.)).flex_none()
}

/// A step's status mark.
fn status_icon(status: ToolStatus, cx: &App) -> Icon {
    let (icon, color) = match status {
        ToolStatus::Pending => (IconName::Ellipsis, aurora::nevoa_2(cx)),
        ToolStatus::InProgress => return working_icon(15., cx),
        ToolStatus::Completed => (IconName::Check, aurora::ok(cx)),
        ToolStatus::Failed => (IconName::CircleX, aurora::erro(cx)),
    };
    line_icon(icon).text_color(color)
}

/// The mark of a step that did not run, or not to its end.
fn skipped_icon(cx: &App) -> Icon {
    line_icon(Lucide::Minus).text_color(aurora::nevoa(cx))
}

/// What a finished call shows for its status: what it did, by its kind.
fn kind_icon(kind: &str) -> Lucide {
    match kind {
        "read" | "edit" | "delete" | "move" => Lucide::File,
        "search" => Lucide::Search,
        "execute" => Lucide::SquareTerminal,
        "fetch" => Lucide::Globe,
        "subagent" => Lucide::Bot,
        _ => Lucide::Wrench,
    }
}

/// `title` with its `` `code` `` spans unquoted: the text, then the byte ranges of the code in it.
/// An unclosed backtick stays text.
pub(crate) fn code_ranges(title: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let (mut text, mut ranges) = (String::new(), Vec::new());
    let mut rest = title;
    while let Some(open) = rest.find('`') {
        let Some(len) = rest[open + 1..].find('`') else {
            break;
        };
        text.push_str(&rest[..open]);
        let start = text.len();
        text.push_str(&rest[open + 1..open + 1 + len]);
        ranges.push(start..text.len());
        rest = &rest[open + len + 2..];
    }
    text.push_str(rest);
    (text, ranges)
}

/// A step title as one line of text, its code spans in the code face.
fn step_title(title: &str, cx: &App) -> impl IntoElement + use<> {
    let (text, ranges) = code_ranges(title);
    let style = HighlightStyle {
        color: Some(aurora::tinta_2(cx)),
        background_color: Some(aurora::vidro(cx)),
        ..Default::default()
    };
    let mono = fonts::chat_code_family(cx);
    div()
        .min_w_0()
        .truncate()
        .child(campo::code_text(text, ranges, mono, style))
}

/// A line of the log (`.log button`): 13 px, muted, 29 px high and as wide as its words. Under the
/// pointer its fill reaches `LINE_PAD` past the column (`log_row`).
pub(super) fn step_line(cx: &App) -> Div {
    let (fill, ink) = (aurora::vidro(cx), aurora::tinta(cx));
    log_line(cx)
        .cursor_pointer()
        .hover(move |el| el.bg(fill).text_color(ink))
}

/// A line of the log that opens nothing.
pub(super) fn log_line(cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .h(fonts::chat(cx, 29.))
        .gap(px(9.))
        .px(px(LINE_PAD))
        .rounded(px(8.))
        .text_size(fonts::chat(cx, 13.))
        .text_color(aurora::nevoa(cx))
}

/// Where a line of the log sits: its icon on the edge of the column.
pub(super) fn log_row(line: impl IntoElement) -> Div {
    h_flex().mx(px(-LINE_PAD)).child(line)
}

/// A log line's chevron: whether what it unfolds is open.
fn chevron(open: bool, cx: &App) -> Icon {
    let icon = match open {
        true => IconName::ChevronDown,
        false => IconName::ChevronRight,
    };
    Icon::new(icon)
        .size(px(12.))
        .flex_none()
        .text_color(aurora::nevoa_2(cx))
}

/// The question before a repository's script runs: what it asks and the three answers.
fn script_card(
    k: usize,
    ask: &ScriptAsk,
    room: &permission::Room,
    narrow: bool,
    cx: &mut Context<ChatSession>,
) -> AnyElement {
    let body = format!(
        "The repository asks wai to run this in every new worktree. {} starts once it finishes.",
        ask.agent
    );
    let answer =
        |id: &'static str, label: &'static str, choice, primary, cx: &mut Context<ChatSession>| {
            let button = Button::new(id).accessibility_label(label);
            let button = match primary {
                true => campo::primary(button, cx),
                false => campo::button(button, cx),
            };
            button
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.answer_script(choice, cx)))
        };
    let block = v_flex()
        .rounded(px(10.))
        .bg(aurora::vidro(cx))
        .font_family(fonts::chat_code_family(cx))
        .text_size(fonts::chat(cx, 12.))
        .text_color(aurora::tinta(cx))
        .child(
            tagged("script-block-head".into(), ".wai/settings.toml".into())
                .px(px(12.))
                .py(px(6.))
                .border_b_1()
                .border_color(aurora::borda(cx)),
        )
        .child(
            tagged("script-block".into(), ask.block.clone())
                .px(px(12.))
                .py(px(8.))
                .whitespace_normal(),
        );
    let note = div()
        .text_size(fonts::chat(cx, 12.))
        .text_color(aurora::nevoa(cx))
        .child("Asks again if the command changes");
    // With little room it goes with the words, which scroll: under the buttons it would take
    // their place.
    let (under, beside) = match narrow || room.tight {
        true => (Some(note.into_any_element()), None),
        false => (None, Some(note)),
    };
    let actions = permission::actions()
        .child(answer(
            "script-dont-run",
            "Don't run",
            ScriptChoice::DontRun,
            false,
            cx,
        ))
        .child(answer(
            "script-always",
            "Always run this command",
            ScriptChoice::Always,
            false,
            cx,
        ))
        .child(answer(
            "script-run-once",
            "Run once",
            ScriptChoice::RunOnce,
            true,
            cx,
        ))
        // It wraps beside the buttons; with less room than a few words it goes under them.
        .children(beside.map(|note| {
            note.flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(px(120.))
                .min_w_0()
        }));
    let words = [block.into_any_element()]
        .into_iter()
        .chain(under)
        .collect();
    let (id, title) = (("waiting-script", k), ask.kind.title());
    permission::frame(id, title, Some(body.into()), words, Some(actions), room, cx)
        // Registers the id so tests can find it.
        .test_support()
        .into_any_element()
}

/// A piece of text a test can read back by its id.
fn tagged(id: String, text: String) -> impl Styled + IntoElement {
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .child(text)
}

/// The group of a worktree's preparation: its head and the steps in a recessed box.
fn prepare_group(ix: usize, p: &Prepare, cx: &App) -> AnyElement {
    let done: Vec<bool> = (p.steps.iter())
        .map(|s| matches!(s.state, StepState::Done | StepState::Skipped))
        .collect();
    let (title, count) = crate::worktrees::prepare_head(&p.name, &done);
    let head = log_line(cx)
        .w_full()
        .child(line_icon(Lucide::GitBranch))
        .child(
            tagged(format!("prepare-{ix}-title"), title)
                .flex_1()
                .min_w_0()
                .truncate(),
        )
        .child(
            tagged(format!("prepare-{ix}-count"), count)
                .flex_none()
                .text_size(fonts::chat(cx, 12.)),
        );
    let mono = fonts::chat_code_family(cx);
    let steps = p.steps.iter().enumerate().map(|(k, step)| {
        let mark = match step.state {
            StepState::Running => status_icon(ToolStatus::InProgress, cx),
            StepState::Done => status_icon(ToolStatus::Completed, cx),
            StepState::Failed => status_icon(ToolStatus::Failed, cx),
            StepState::Waiting => line_icon(Lucide::Hand).text_color(aurora::brasa_text(cx)),
            StepState::Skipped => skipped_icon(cx),
        };
        let (text, ranges) = match step.code {
            true => (
                step.title.clone(),
                (0..1).map(|_| 0..step.title.len()).collect(),
            ),
            false => code_ranges(&step.title),
        };
        let title = div()
            .id(format!("prepare-{ix}-step-{k}"))
            .aria_label(text.clone())
            .test_support()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(campo::code_text(
                text,
                ranges,
                mono.clone(),
                Default::default(),
            ));
        let line = h_flex()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .text_size(fonts::chat(cx, 13.))
            .text_color(aurora::tinta(cx))
            .when(k > 0, |el| el.border_t_1().border_color(aurora::borda(cx)))
            .child(mark)
            .child(title)
            .child(
                tagged(format!("prepare-{ix}-meta-{k}"), step.meta.clone())
                    .flex_none()
                    .text_size(fonts::chat(cx, 12.))
                    .text_color(aurora::nevoa(cx)),
            );
        v_flex().child(line).when(!step.output.is_empty(), |el| {
            el.child(
                output_box(cx)
                    .id(format!("prepare-{ix}-out-{k}"))
                    .aria_label(step.output.clone())
                    .test_support()
                    .m(px(8.))
                    .child(step.output.clone()),
            )
        })
    });
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(log_row(head))
        .child(
            v_flex()
                .rounded(px(12.))
                .bg(aurora::vidro(cx))
                .children(steps),
        )
        .into_any_element()
}

/// The box under a step line (`.out`) that holds its output: recessed, in the code face.
pub(super) fn output_box(cx: &App) -> Div {
    v_flex()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(10.))
        .font_family(fonts::chat_code_family(cx))
        .font_features(fonts::mono_features(cx))
        .text_size(fonts::chat(cx, 12.))
        // Over what it lies on: the sheet, or the box of a preparation.
        .bg(aurora::vidro(cx))
        .text_color(aurora::tinta_2(cx))
}

impl ChatSession {
    /// Whether row `ix` draws anything under the processing mode: Step by step, every row;
    /// Hidden, no step; Grouped, a step only when it heads its run or its group is open.
    pub(super) fn shown(&self, ix: usize) -> bool {
        match &self.model.items[ix] {
            item if item.is_subagent_call() => return false,
            item if !item.is_step() => return true,
            _ => {}
        }
        match self.processing {
            Processing::Steps => true,
            Processing::Hidden => false,
            Processing::Grouped => {
                let run = self.model.run(ix, ChatItem::is_step);
                Some(ix) == self.run_head(&run) || self.open_groups.contains(&run.start)
            }
        }
    }

    /// The row that heads `run` in the grouped mode: its first that is no subagent's call
    /// (those show only in the drawer). The run's `start` stays its key in `open_groups`.
    fn run_head(&self, run: &std::ops::Range<usize>) -> Option<usize> {
        run.clone()
            .find(|&j| !self.model.items[j].is_subagent_call())
    }

    /// Row `ix` as the processing mode shows it; none exactly when `!shown(ix)`. Grouped, a run
    /// of steps is headed by `run_head`.
    fn render_item(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shown(ix) {
            return None;
        }
        if !self.model.items[ix].is_step() || self.processing == Processing::Steps {
            return Some(self.render_row(ix, cx));
        }
        let run = self.model.run(ix, ChatItem::is_step);
        let open = self.open_groups.contains(&run.start);
        let row = open.then(|| self.render_row(ix, cx));
        if Some(ix) != self.run_head(&run) {
            return row;
        }
        let head = self.render_group(run, open, cx);
        Some(v_flex().child(head).children(row).into_any_element())
    }

    /// A call's mark and its word: `did`, what it was, once it ended well. One left unfinished (not
    /// `live`) is stopped: a spinner always turns.
    fn step_mark(
        &self,
        id: ElementId,
        status: ToolStatus,
        live: bool,
        did: Lucide,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let word = match status {
            ToolStatus::Pending | ToolStatus::InProgress if !live => "Stopped",
            ToolStatus::Pending => "Pending",
            ToolStatus::InProgress => "Running",
            ToolStatus::Completed => "Done",
            ToolStatus::Failed => "Failed",
        };
        let icon = match word {
            "Stopped" => skipped_icon(cx).into_any_element(),
            "Done" => line_icon(did).into_any_element(),
            // Only a working turn's clock turns `working_icon`: a subagent runs on without it.
            "Running" if self.model.state != TurnState::Working => h_flex()
                .size(px(15.))
                .justify_center()
                .child(self.spinning.clone())
                .id("step-spinner")
                // Registers the id so tests can find it.
                .test_support()
                .into_any_element(),
            _ => status_icon(status, cx).into_any_element(),
        };
        div()
            .id(id)
            .flex_none()
            .aria_label(word)
            .child(icon)
            // Registers the id so tests can find it.
            .test_support()
    }

    /// The head of a run of steps: `3 steps: <each tool's title once>`, with the run's status. A
    /// click unfolds the run into its step lines.
    fn render_group(
        &self,
        run: std::ops::Range<usize>,
        open: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let head = run.start;
        let has = |status: ToolStatus| {
            let mut tools = self.model.items[run.clone()].iter();
            tools.any(|item| {
                matches!(item, ChatItem::Tool(t) if t.subagent.is_none() && t.status == status)
            })
        };
        let status = if has(ToolStatus::Failed) {
            ToolStatus::Failed
        } else if has(ToolStatus::Pending) || has(ToolStatus::InProgress) {
            ToolStatus::InProgress
        } else {
            ToolStatus::Completed
        };
        let live = (run.clone())
            .any(|ix| !self.model.items[ix].is_subagent_call() && self.model.is_live(ix));
        let mark = ("group-mark", head).into();
        let line = step_line(cx)
            .id(("group", head))
            .child(self.step_mark(mark, status, live, Lucide::ListChecks, cx))
            .child(div().min_w_0().truncate().child(self.model.run_label(run)))
            .child(chevron(open, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open_groups.remove(&head) {
                    this.open_groups.insert(head);
                }
                this.remeasure(this.model.run(head, ChatItem::is_step), cx);
                cx.notify();
            }))
            // Registers the id so tests can find and click it.
            .test_support();
        log_row(line)
    }

    fn render_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let muted = aurora::nevoa(cx);
        // wai's wake of the agent for a pull request: an event row, not the user's bubble.
        if let ChatItem::User { text } = &self.model.items[ix]
            && let Some(row) = crate::pr::parse_wake(text)
        {
            return self.render_wake(ix, row, cx);
        }
        match &self.model.items[ix] {
            // `.me`
            ChatItem::User { text } | ChatItem::Steered { text } => h_flex()
                .w_full()
                .justify_end()
                .child(
                    user_bubble(cx)
                        .id(("user-message", ix))
                        .child(base::SelectableText::new(("user-text", ix), text.clone()))
                        .test_support(),
                )
                .into_any_element(),
            // `.say`, inside its turn's card.
            ChatItem::Agent { .. } => {
                // Read at click time, so a frame copies no text.
                let session = cx.weak_entity();
                let copy = Clipboard::new(("copy-message", ix))
                    .tooltip("Copy message")
                    .accessibility_label("Copy message")
                    .xsmall()
                    .value_fn(move |_, cx| {
                        let text =
                            session.read_with(cx, |this, _| match this.model.items.get(ix) {
                                Some(ChatItem::Agent { text }) => text.clone(),
                                _ => String::new(),
                            });
                        text.unwrap_or_default().into()
                    });
                let text = self.texts.get(&ix).map(|md| {
                    markdown(&md.state, cx).code_block_actions(move |block, _, cx| {
                        h_flex()
                            .gap_1()
                            .children(block.lang().map(|lang| {
                                div()
                                    .text_size(fonts::chat(cx, 12.))
                                    .text_color(muted)
                                    .child(lang.clone())
                            }))
                            .child(
                                Clipboard::new("copy-code")
                                    .value(block.code())
                                    .tooltip("Copy code")
                                    .accessibility_label("Copy code"),
                            )
                    })
                });
                let say = div()
                    .flex_1()
                    .min_w_0()
                    .text_color(aurora::tinta(cx))
                    .children(text);
                // On the first line's middle: the empty text is as high as a line.
                let copy = h_flex()
                    .flex_none()
                    .child(div().w_0().child(" "))
                    .child(copy);
                // Beside the column where the pane has room for it and the scrollbar, else the text
                // gives way.
                let row = self.prompt_width;
                let beside = px(COLUMN + 2. * column_pad(false));
                let copy = match row > px(0.) && row < beside + px(16.) {
                    true => copy,
                    false => copy.absolute().top_0().left_full().pl(px(2.)),
                };
                h_flex()
                    .id(("agent-message", ix))
                    .relative()
                    .items_start()
                    .gap_2()
                    .aria_label(wai_settings::agent_label(&self.agent))
                    .child(say)
                    .child(copy)
                    // Registers the id so tests can find it.
                    .test_support()
                    .into_any_element()
            }
            ChatItem::Thought { .. } => {
                let open = self.open_thoughts.contains(&ix);
                v_flex()
                    .gap_1()
                    .child(log_row(
                        step_line(cx)
                            .id(("thought", ix))
                            .child(line_icon(IconName::Asterisk))
                            .child("Thought")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.open_thoughts.remove(&ix) {
                                    this.open_thoughts.insert(ix);
                                }
                                this.remeasure(ix..ix + 1, cx);
                                cx.notify();
                            }))
                            // Registers the id so tests can find it.
                            .test_support(),
                    ))
                    .when(open, |el| {
                        el.children(self.texts.get(&ix).map(|md| {
                            output_box(cx)
                                .id(("thought-output", ix))
                                .child(markdown(&md.state, cx))
                                // Registers the id so tests can find it.
                                .test_support()
                        }))
                    })
                    .into_any_element()
            }
            ChatItem::Tool(tool) => match self.subagent_card(ix, tool, cx) {
                Some(card) => card,
                None => self.render_tool(ix, tool, cx).into_any_element(),
            },
            ChatItem::Permission { request, answered } => permission::closed(
                ("permission", ix).into(),
                Lucide::Shield,
                &request.title,
                answered.as_deref().unwrap_or_default(),
                cx,
            )
            .into_any_element(),
            ChatItem::Question { request, answered } => permission::closed(
                ("question", ix).into(),
                Lucide::MessageCircleQuestionMark,
                first_line(&request.message),
                answered.as_deref().unwrap_or_default(),
                cx,
            )
            .into_any_element(),
            ChatItem::Notice { text, kind } => {
                let restart = *kind == NoticeKind::Error
                    && ix + 1 == self.model.items.len()
                    && matches!(self.model.state, TurnState::Error(_));
                // Plain words; a failure's on a red tint, with a cross. A long one wraps.
                let words = h_flex()
                    .id(("notice", ix))
                    .max_w_full()
                    .gap(px(6.))
                    .text_size(fonts::chat(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .when(*kind == NoticeKind::Error, |el| {
                        let (fill, ink, _) = campo::tint(Tone::Danger, cx);
                        let cross = Icon::new(IconName::CircleX).size(px(13.)).flex_none();
                        el.px(px(10.))
                            .py(px(4.))
                            .rounded(px(13.))
                            .bg(fill)
                            .text_color(ink)
                            .child(cross)
                    })
                    .child(div().min_w_0().child(text.clone()))
                    // Registers the id so tests can find it.
                    .test_support();
                h_flex()
                    .w_full()
                    .justify_center()
                    .flex_wrap()
                    .gap_2()
                    .child(words)
                    .when(restart, |el| {
                        el.child(
                            campo::button(Button::new("restart").label("Restart"), cx).on_click(
                                cx.listener(|this, _, window, cx| this.load(false, window, cx)),
                            ),
                        )
                    })
                    .into_any_element()
            }
            ChatItem::Prepare(p) => prepare_group(ix, p, cx),
            ChatItem::ScriptAsk(a) => {
                let title = a.kind.title();
                let answer = a.answered.as_deref().unwrap_or_default();
                let icon = Lucide::SquareTerminal;
                permission::closed(("script", ix).into(), icon, &title, answer, cx)
                    .into_any_element()
            }
            ChatItem::Edits { turn, files } => {
                self.render_edits(ix, *turn, files, cx).into_any_element()
            }
        }
    }

    /// One folded line: the call's title and status; a click unfolds its output and diffs. An
    /// edit that reached the disk reads `Edited <file>`, in every processing mode.
    pub(super) fn render_tool(
        &self,
        ix: usize,
        tool: &ToolItem,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_steps.contains(&ix);
        let edit = self.model.items[ix].is_edit();
        let id = if edit { "edited" } else { "step" };
        let title = match edit {
            true => self.edited_title(ix, tool, cx).into_any_element(),
            false => step_title(&tool.title, cx).into_any_element(),
        };
        let (output, hidden) = tool.visible_text();
        let on_open = Self::on_open(cx);
        let line = step_line(cx)
            .id((id, ix))
            .child(self.step_mark(
                ("step-mark", ix).into(),
                tool.status,
                self.model.is_live(ix),
                kind_icon(&tool.kind),
                cx,
            ))
            .child(title)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open_steps.remove(&ix) {
                    this.open_steps.insert(ix);
                }
                this.remeasure(ix..ix + 1, cx);
                cx.notify();
            }))
            // Registers the id so tests can find and click it.
            .test_support();
        let card = (v_flex().id(("tool", ix)).gap_1())
            .child(log_row(line))
            .test_support();
        if !open {
            return card;
        }
        card.when(!output.is_empty(), |el| {
            el.child(
                output_box(cx)
                    .id(("step-output", ix))
                    .child(output.to_string())
                    .test_support(),
            )
        })
        .children(hidden.map(|n| {
            match tool.expanded {
                false => Button::new(("show-all", ix))
                    .ghost()
                    .small()
                    .label(show_label(n))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ChatItem::Tool(tool)) = this.model.items.get_mut(ix) {
                            tool.expanded = true;
                        }
                        this.sync_rows(Some(ix), cx);
                        cx.notify();
                    })),
                // R21: past what "Show all" draws, the whole output opens in the editor.
                true => Button::new(("open-output", ix))
                    .ghost()
                    .small()
                    .label("Open full output in editor")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ChatItem::Tool(tool)) = this.model.items.get(ix) {
                            let (tool, text) = (tool.id.clone(), tool.text.clone());
                            cx.emit(ChatEvent::OpenOutput { tool, text });
                        }
                    })),
            }
        }))
        .children(
            self.diffs
                .get(&ix)
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(k, d)| d.render(("diff", k).into(), &on_open, None, cx)),
        )
    }

    /// An edit's line: its files, in the code face, then the lines it added and removed.
    fn edited_title(&self, ix: usize, tool: &ToolItem, cx: &App) -> impl IntoElement + use<> {
        let mut files: Vec<String> = Vec::new();
        for diff in &tool.diffs {
            let path = diff.path.strip_prefix(&self.cwd).unwrap_or(&diff.path);
            let name = wai_settings::shown(path);
            if !files.contains(&name) {
                files.push(name);
            }
        }
        let files = files.join(", ");
        let counts = self.diffs.get(&ix).into_iter().flatten();
        let (added, removed) = counts.fold((0, 0), |sum, d| {
            let (added, removed) = d.counts();
            (sum.0 + added, sum.1 + removed)
        });
        let count =
            |sign: char, n: usize| (n > 0).then(|| div().flex_none().child(format!("{sign}{n}")));
        h_flex()
            .id(("edited-files", ix))
            .min_w_0()
            .gap(px(6.))
            .aria_label(format!(
                "Edited {files}, {added} lines added, {removed} removed"
            ))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .mr(px(3.))
                    .font_family(fonts::chat_code_family(cx))
                    .text_size(fonts::chat_code(cx, 12.))
                    .child(files),
            )
            .children(count('+', added))
            .children(count('\u{2212}', removed))
            // Registers the id so tests can find it.
            .test_support()
    }

    /// The event row of a wake (PR-25): a step line with the title and, in red, what it counts;
    /// a click lists the failed checks, the passed ones and the comments (PR-26).
    fn render_wake(&self, ix: usize, row: crate::pr::WakeRow, cx: &Context<Self>) -> AnyElement {
        let open = self.open_steps.contains(&ix);
        let title = format!(
            "{}, wai woke {}",
            row.title,
            wai_settings::agent_label(&self.agent)
        );
        let line = step_line(cx)
            .id(("wake", ix))
            .child(line_icon(IconName::CircleX).text_color(aurora::erro(cx)))
            .child(step_title(&title, cx))
            .children((!row.meta.is_empty()).then(|| {
                div()
                    .id(SharedString::from(format!("wake-meta-{}", row.meta)))
                    .flex_none()
                    .text_color(aurora::erro(cx))
                    .child(row.meta.clone())
                    .test_support()
            }))
            .child(chevron(open, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open_steps.remove(&ix) {
                    this.open_steps.insert(ix);
                }
                this.remeasure(ix..ix + 1, cx);
                cx.notify();
            }))
            // Registers the id so tests can find and click it.
            .test_support()
            .aria_label(title);
        v_flex()
            .id(("wake-row", ix))
            .gap_1()
            .child(log_row(line))
            .when(open, |el| {
                el.child(
                    output_box(cx)
                        .id(("wake-items", ix))
                        .children(row.items.iter().map(|item| {
                            div()
                                .id(SharedString::from(format!("wake-item-{item}")))
                                .child(item.clone())
                                .test_support()
                        }))
                        .test_support(),
                )
            })
            .test_support()
            .into_any_element()
    }

    /// `.sub`: a subagent's card in the transcript, one line; a click opens its drawer. `None`
    /// for any other tool call.
    fn subagent_card(&self, ix: usize, tool: &ToolItem, cx: &Context<Self>) -> Option<AnyElement> {
        if tool.kind != "subagent" {
            return None;
        }
        let sub = self.model.subagents.iter().find(|s| s.id == tool.id)?;
        let look = state_look(sub, cx.background_executor().now());
        let (name, task) = named(sub);
        let name = div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(aurora::tinta(cx))
            .child(name.to_string());
        let id = sub.id.clone();
        let card = h_flex()
            .id(("subagent-card", ix))
            .w_full()
            .gap_2()
            .px(px(8.))
            .py(px(4.))
            .border_1()
            .rounded(px(8.))
            .bg(aurora::vidro(cx))
            .border_color(aurora::borda(cx))
            .text_size(fonts::chat(cx, 12.))
            .cursor_pointer()
            .child(self.state_glyph(("subagent-glyph", ix), &look, cx))
            .child(sub_line(
                fonts::chat(cx, 20.),
                name,
                div().child(task.to_string()),
                vec![
                    state_tag(&look, cx)
                        .id(("subagent-tag", ix))
                        .aria_label(look.2)
                        // Registers the id so tests can find it.
                        .test_support()
                        .into_any_element(),
                ],
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_drawer(Some(id.clone()), cx);
            }))
            // Registers the id so tests can find and click it.
            .test_support();
        // 4 px between two of them.
        Some(div().py(px(2.)).child(card).into_any_element())
    }
}

/// The first line with non-blank text, trimmed; `""` when there is none.
pub(super) fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

/// A transcript shorter than this has no room to spare: a waiting card may take all of it, with
/// smaller paddings.
pub(super) const TIGHT: f32 = 240.;
/// The least room each of several waiting cards gets, before their stack scrolls.
const CARD: f32 = 200.;

/// The prompt's empty top: part of the room under the last waiting card.
pub(super) const UNDER_PROMPT: f32 = 12.;

impl ChatSession {
    /// The O1 stack: every waiting card, oldest first, laid over the list's bottom. `None` when
    /// nothing waits.
    fn render_waiting(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.model.waiting.is_empty() && self.model.steering.is_empty() {
            return None;
        }
        let on_open = Self::on_open(cx);
        let keys = self.card_keys(cx);
        let (area, narrow) = (self.transcript_height, self.narrow());
        let tight = area > px(0.) && area < px(TIGHT);
        // One was answered: the others move up, each from its top.
        if self.model.waiting.len() < self.card_scroll.len() {
            self.card_scroll.clear();
        }
        let count = self.model.waiting.len();
        self.card_scroll.resize_with(count, ScrollHandle::new);
        let (over, under) = match tight {
            true => (px(8.), px(0.)),
            false => (px(BLOCK_GAP), px(BLOCK_GAP - UNDER_PROMPT)),
        };
        // The stack's room, and each card's: with several, a share that still says something; past
        // that the stack scrolls, from the top card, which has the keys.
        let stack = (area > px(0.)).then(|| (area * 0.8).max(area.min(px(TIGHT))));
        let most = stack.map(|stack| {
            let all = stack - over - under;
            let share = (all - px(8.) * count.saturating_sub(1) as f32) / count.max(1) as f32;
            share.max(all.min(px(CARD)))
        });
        let agent = wai_settings::agent_label(&self.agent);
        let cards = self
            .model
            .waiting
            .iter()
            .zip(&self.card_scroll)
            .enumerate()
            .map(|(k, (card, scroll))| {
                let room = permission::Room {
                    scroll: scroll.clone(),
                    most,
                    tight,
                };
                (k, card, room)
            })
            .map(|(k, card, room)| match card {
                ChatItem::Permission { request, .. } => {
                    let id = request.id;
                    let on_choose =
                        Rc::new(cx.listener(move |this, choice: &PermissionChoice, _, cx| {
                            this.answer(id, choice, cx);
                        }));
                    let diffs = self.card_diffs.get(&id).map_or(&[][..], Vec::as_slice);
                    let page = self.diff_page.get(&id).copied().unwrap_or(0);
                    let view = cx.weak_entity();
                    let on_page: permission::OnPage = Rc::new(move |to, _, cx| {
                        view.update(cx, |this, cx| {
                            this.diff_page.insert(id, to);
                            cx.notify();
                        })
                        .ok();
                    });
                    let call = self.model.items.iter().rev().find_map(|item| match item {
                        ChatItem::Tool(t) if t.id == request.tool_call_id => Some(t),
                        _ => None,
                    });
                    // The model put a subagent's name before what it asks (`on_permission`).
                    let sub = (self.model.subagents.iter())
                        .find(|s| Some(&s.id) == request.subagent.as_ref());
                    let title = match sub {
                        Some(s) => (request.title.strip_prefix(&format!("{}: ", s.title)))
                            .unwrap_or(&request.title),
                        None => &request.title,
                    };
                    permission::card(
                        permission::Ask {
                            who: sub.map_or(&agent, |s| &s.title),
                            title,
                            command: call.is_some_and(|t| t.kind == "execute"),
                        },
                        request,
                        diffs,
                        permission::Pager {
                            page,
                            total: diffs.len(),
                            on_page,
                        },
                        on_choose,
                        &on_open,
                        if k == 0 { keys } else { Default::default() },
                        &room,
                        cx,
                    )
                    .into_any_element()
                }
                ChatItem::Question { request, .. } => {
                    let esc = k == 0 && keys.esc;
                    question::card(request, &mut self.questions, esc, &room, window, cx)
                }
                ChatItem::ScriptAsk(ask) => script_card(k, ask, &room, narrow, cx),
                _ => div().into_any_element(),
            });
        let cards: Vec<_> = cards.collect();
        let steering: Vec<_> = (self.model.steering.iter().enumerate())
            .map(|(ix, steer)| {
                pinned_message(("steering", ix).into(), "Sent", &steer.text, cx).test_support()
            })
            .collect();
        let view = cx.entity();
        let height = canvas(
            move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    this.set_waiting_height(bounds.size.height, cx)
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        // The cards are opaque, as wide as the message box; the stack itself draws nothing.
        let line = |el: AnyElement| {
            v_flex()
                .flex_none()
                .w_full()
                .max_w(px(composer::WIDTH))
                .mx_auto()
                .child(el)
        };
        let (left, right) = composer::pads(cx.entity_id(), self.prompt_width, cx);
        Some(
            v_flex()
                .id("waiting")
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .pt(over)
                .pb(under)
                .pl(left)
                .pr(right)
                .gap(px(8.))
                .max_h(stack.map_or(relative(0.8).into(), Length::from))
                .overflow_y_scroll()
                .occlude()
                .child(height)
                .children(cards.into_iter().map(line))
                .children(steering.into_iter().map(|el| line(el.into_any_element())))
                .test_support()
                .into_any_element(),
        )
    }
}

impl ChatSession {
    /// The terminal in the chat's place: the chat's keys stay out, so Esc reaches Claude, and
    /// ⌘W hides the pane instead of closing a bottom-panel tab.
    fn render_terminal(&self, terminal: Entity<TerminalView>, cx: &mut Context<Self>) -> Div {
        let fg = aurora::tinta_2(cx);
        let to_chat = h_flex()
            .id("terminal-to-chat")
            .role(Role::Button)
            .aria_label("Continue in chat")
            .flex_none()
            .h(px(24.))
            .px_2()
            .gap_1()
            .rounded_full()
            .cursor_pointer()
            .text_size(fonts::ui(cx, 12.))
            .text_color(fg.alpha(0.8))
            .hover(|el| el.text_color(fg).bg(fg.alpha(0.1)))
            .child(Icon::new(Lucide::MessagesSquare).with_size(px(12.)))
            .child("Continue in chat")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::ContinueInChat)))
            .test_support();
        v_flex()
            .relative()
            .size_full()
            .on_action(
                cx.listener(|_, _: &crate::app::CloseTerminal, _, cx| cx.emit(ChatEvent::Hide)),
            )
            .child(self.render_header(cx))
            .child(
                h_flex()
                    .h(px(32.))
                    .flex_none()
                    .px_2()
                    .justify_end()
                    .items_center()
                    .bg(terminal_view::ground(cx))
                    .child(to_chat),
            )
            .child(div().flex_1().min_h_0().child(terminal))
            .children(self.render_header_card(cx))
    }
}

impl ChatSession {
    /// While snoozed: when it wakes, what wakes it early, Change… and Wake Now.
    fn render_snooze_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let Lifecycle::Snoozed { until, .. } = self.model.lifecycle else {
            return None;
        };
        let said = match until {
            i64::MAX => "Snoozed until its checks finish.".to_string(),
            until => lifecycle::banner(until, chrono::Local::now()),
        };
        let bold = 0..said.len();
        let said = format!("{said} Wakes early on an approval, a question or an error.");
        let strong = HighlightStyle {
            color: Some(aurora::tinta(cx)),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let session = cx.entity();
        let owner = self.owner.as_ref().and_then(|o| o.upgrade());
        let change = owner.map(|workspace| {
            Button::new("snooze-change")
                .label("Change…")
                .small()
                .map(|b| campo::button(b, cx))
                .dropdown_menu(move |menu, _, cx| {
                    let now = crate::sidebar::now();
                    crate::sidebar::snooze_menu(menu, &workspace, &session, now, cx)
                })
        });
        Some(
            h_flex()
                .id("snooze-banner")
                .flex_none()
                .mx_3()
                .mb_2()
                .px_3()
                .py_2()
                .gap_2()
                // In a narrow pane the buttons go under the words.
                .flex_wrap()
                .justify_end()
                .rounded(px(10.))
                .bg(aurora::vidro(cx))
                .text_size(fonts::ui(cx, 12.))
                .child(
                    h_flex()
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .flex_basis(px(200.))
                        .min_w_0()
                        .gap_2()
                        .child(
                            Icon::new(Lucide::Clock)
                                .with_size(px(14.))
                                .flex_none()
                                .text_color(aurora::nevoa(cx)),
                        )
                        .child(
                            div()
                                .id("snooze-banner-text")
                                .aria_label(said.clone())
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .text_color(aurora::nevoa(cx))
                                .child(StyledText::new(said).with_highlights([(bold, strong)])),
                        ),
                )
                .children(change)
                .child(
                    campo::button(Button::new("snooze-wake").label("Wake now").small(), cx)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.set_lifecycle(Lifecycle::Active, cx)),
                        ),
                )
                // Registers the id so tests can find it.
                .test_support(),
        )
    }
}

impl Render for ChatSession {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(terminal) = self.terminal_view().cloned() {
            return self.render_terminal(terminal, cx);
        }
        if self.unloaded {
            cx.defer_in(window, |this, window, cx| this.load_restored(window, cx));
        }
        self.sync_unsent(window, cx);
        self.sync_placeholder(window, cx);
        self.prune_agents();
        self.sync_subagents_line(cx);
        let empty = self.model.items.is_empty() && self.model.state == TurnState::Idle;
        let measure = |height: fn(&mut Self) -> &mut Pixels, cx: &Context<Self>| {
            let view = cx.entity().downgrade();
            canvas(
                move |bounds, _, cx| {
                    let set = |this: &mut Self, cx: &mut Context<Self>| {
                        let now = bounds.size.height;
                        if std::mem::replace(height(this), now) != now {
                            cx.notify();
                        }
                    };
                    view.update(cx, set).ok();
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };
        let transcript = measure(|this| &mut this.transcript_height, cx);
        let pane = measure(|this| &mut this.pane_height, cx);
        let messages = div()
            .id("transcript")
            .font_family(fonts::chat_family(cx))
            .text_size(fonts::chat(cx, 14.5))
            .line_height(relative(1.62))
            .relative()
            .flex_1()
            .min_h_0()
            .test_support();
        let waiting = self.render_waiting(window, cx);
        if waiting.is_none() && self.waiting_height != px(0.) {
            self.set_waiting_height(px(0.), cx);
        }
        // The stack's own top room keeps the last row off the cards.
        let inset = self.waiting_height;
        let messages = match empty {
            true => messages.flex().items_center().justify_center().child(
                div()
                    .text_size(fonts::chat(cx, 13.))
                    .text_color(aurora::nevoa(cx))
                    .child("No messages yet."),
            ),
            // The scroller's own gap goes: each row carries the room to the next one that shows.
            false => messages.child({
                let dim = self.drawer.is_some();
                let pad = column_pad(self.narrow());
                let scroller = MessageScroller::new(
                    "messages",
                    self.scroller.clone(),
                    cx.processor(|this, ix, _, cx| {
                        let last = ix + 1 == this.model.items.len();
                        let gap = gap_after(&this.model.items, ix, |j| this.shown(j));
                        let row = this.render_item(ix, cx).map(|row| {
                            (div().id(("row", ix)).child(row))
                                // Registers the id so tests can find it.
                                .test_support()
                        });
                        div()
                            .w_full()
                            .max_w(px(COLUMN))
                            .mx_auto()
                            .when(row.is_some(), |el| el.pb(px(gap)))
                            .children(row)
                            .children(last.then(|| this.render_subagents_line(cx)).flatten())
                    }),
                )
                .with_row_style(StyleRefinement::default().pb_0().px(px(pad)));
                let list = StyleRefinement::default().pt(px(COLUMN_TOP));
                let scroller = match self.waiting_height > px(0.) {
                    true => scroller
                        .with_list_style(list.pb(inset))
                        .with_jump_button_style(StyleRefinement::default().mb(inset)),
                    false => scroller.with_list_style(list.pb(px(14.))),
                };
                // The transcript dims behind the drawer.
                match dim {
                    true => div()
                        .size_full()
                        .opacity(0.35)
                        .child(scroller)
                        .into_any_element(),
                    false => scroller.into_any_element(),
                }
            }),
        };
        let drawer = self.render_drawer(cx);
        v_flex()
            .key_context("ChatSession")
            .relative()
            .on_action(cx.listener(Self::cancel))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.attach(paths.paths(), window, cx)
            }))
            .size_full()
            .child(pane)
            .child(self.render_header(cx))
            .children(self.render_snooze_banner(cx))
            .child(
                messages
                    .child(transcript)
                    .children(drawer)
                    .children(waiting),
            )
            .children(self.render_agents(cx))
            .child(self.render_prompt(window, cx))
            .children(self.render_header_card(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::first_line;

    #[test]
    fn first_line_skips_blank_lines() {
        assert_eq!(first_line("\n\n  Pick one\nmore"), "Pick one");
        assert_eq!(first_line("Pick"), "Pick");
        assert_eq!(first_line(" \n"), "");
    }

    use wai_agent::ToolStatus;

    use super::{code_ranges, cost_label, gap_after, tokens};
    use crate::chat::model::{ChatItem, ToolItem};

    #[test]
    fn token_counts_are_short() {
        assert_eq!(
            [999, 43_000, 1_000_000, 1_500_000].map(tokens),
            ["999", "43k", "1M", "1.5M"]
        );
    }

    #[test]
    fn cost_reads_in_dollars() {
        assert_eq!(
            [0.0, 0.4237, 12.3].map(cost_label),
            ["$0.00", "$0.42", "$12.30"]
        );
    }

    fn u() -> ChatItem {
        ChatItem::User {
            text: String::new(),
        }
    }
    fn s() -> ChatItem {
        ChatItem::Steered {
            text: String::new(),
        }
    }
    fn a() -> ChatItem {
        ChatItem::Agent {
            text: String::new(),
        }
    }
    fn n() -> ChatItem {
        ChatItem::Notice {
            text: String::new(),
            kind: crate::chat::model::NoticeKind::Info,
        }
    }
    fn t() -> ChatItem {
        let text = String::new;
        ChatItem::Tool(ToolItem {
            id: text(),
            title: text(),
            kind: text(),
            status: ToolStatus::Completed,
            text: text(),
            diffs: Vec::new(),
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: None,
        })
    }

    /// A message, a reply and a notice stand 20 px apart; the lines of a log touch, and stand
    /// 12 px from what is beside them. The last row has no room under it.
    #[test]
    fn blocks_stand_apart_and_log_lines_touch() {
        let items = [u(), a(), t(), t(), a(), n(), s()];
        let gaps = |shown: &dyn Fn(usize) -> bool| -> Vec<f32> {
            (0..items.len())
                .map(|ix| gap_after(&items, ix, shown))
                .collect()
        };
        assert_eq!(gaps(&|_| true), [20., 12., 0., 12., 20., 20., 0.]);
    }

    /// What draws nothing leaves no gap: the row before it goes by the next one that shows.
    #[test]
    fn hidden_rows_leave_no_gap() {
        let items = [u(), t(), t(), a(), t()];
        let text = |j: usize| !matches!(items[j], ChatItem::Tool(_));
        assert_eq!(gap_after(&items, 0, text), 20.);
        assert_eq!(gap_after(&items, 3, text), 0., "nothing shows after it");
        assert_eq!(gap_after(&items, 0, |j| j != 1), 12.);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn code_ranges_split_titles() {
        assert_eq!(
            code_ranges("Read README.md"),
            ("Read README.md".into(), vec![])
        );
        assert_eq!(
            code_ranges("`git status`"),
            ("git status".into(), vec![0..10])
        );
        assert_eq!(
            code_ranges("Run `cargo test` now"),
            ("Run cargo test now".into(), vec![4..14])
        );
        assert_eq!(
            code_ranges("a `b"),
            ("a `b".into(), vec![]),
            "an unclosed backtick stays text"
        );
        assert_eq!(code_ranges(""), (String::new(), vec![]));
    }

    /// A session whose transcript holds the wake for two failed checks, five passed and a review;
    /// the row's index.
    fn with_wake(
        workspace: &gpui_kit::Entity<crate::workspace::Workspace>,
        cx: &mut gpui_kit::VisualTestContext,
    ) -> usize {
        use crate::pr::{Item, Wake, wake_message};
        use wai_settings::{Check, PullRequest};
        let check = |name: &str, took: i64| Check {
            name: name.into(),
            started: Some(1000),
            finished: Some(1000 + took),
            ..Check::default()
        };
        let wake = Wake {
            failed: vec![check("clippy", 72), check("test (windows-latest)", 400)],
            passed: 5,
            items: vec![Item {
                id: "r1".into(),
                author: "ana".into(),
                body: "rename it\nand more".into(),
                file: None,
                line: None,
                changes: false,
            }],
            ..Wake::default()
        };
        let pr = PullRequest {
            number: 42,
            url: "https://github.com/o/r/pull/42".into(),
            ..PullRequest::default()
        };
        let text = wake_message(&wake, &pr);
        let session = crate::workspace::tests::start_now(workspace, cx);
        let ix = session.update(cx, |s, cx| {
            let ix = s.update_model(cx, |m| m.push_user(&text));
            s.sync_rows(Some(ix), cx);
            ix
        });
        cx.run_until_parked();
        ix
    }

    fn shows(id: impl Into<gpui_kit::ElementId>, cx: &mut gpui_kit::VisualTestContext) -> bool {
        use gpui_kit::test::TestWindowExt as _;
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    }

    #[gpui_kit::test]
    fn cpr_wake_message_draws_as_a_collapsed_event_row(cx: &mut gpui_kit::TestAppContext) {
        use crate::workspace::tests::{fake_settings, open_at};
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open_at(cx, fake_settings(""), None);
        let ix = with_wake(&workspace, cx);
        assert!(shows(("wake", ix), cx), "an event row");
        assert_eq!(
            crate::sidebar::tests::label(("wake", ix), cx).as_deref(),
            Some("Checks failed on #42, wai woke fake")
        );
        assert!(!shows(("user-message", ix), cx), "not the user's bubble");
        assert!(
            shows("wake-meta-2 failed", cx),
            "red meta counts the checks"
        );
        assert!(!shows(("wake-items", ix), cx), "collapsed");
    }

    #[gpui_kit::test]
    fn cpr_event_row_expands_to_list_items(cx: &mut gpui_kit::TestAppContext) {
        use crate::workspace::tests::{click, fake_settings, open_at};
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open_at(cx, fake_settings(""), None);
        let ix = with_wake(&workspace, cx);
        click(("wake", ix), cx);
        assert!(shows(("wake-items", ix), cx), "expanded");
        for item in [
            "clippy (1m 12s)",
            "test (windows-latest) (6m 40s)",
            "5 other checks passed",
            "ana: rename it",
        ] {
            assert!(shows(format!("wake-item-{item}"), cx), "{item}");
        }
        click(("wake", ix), cx);
        assert!(
            !shows(("wake-items", ix), cx),
            "a second click collapses it"
        );
    }

    fn dock_session(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        gpui_kit::Entity<crate::chat::ChatSession>,
        &mut gpui_kit::VisualTestContext,
    ) {
        use crate::workspace::tests::{fake_settings, open_at, start_now};
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open_at(cx, fake_settings(""), None);
        (start_now(&workspace, cx), cx)
    }

    fn step(
        title: &str,
        code: bool,
        state: crate::chat::model::StepState,
        meta: &str,
        output: &str,
    ) -> crate::chat::model::PrepStep {
        crate::chat::model::PrepStep {
            title: title.into(),
            code,
            state,
            meta: meta.into(),
            output: output.into(),
        }
    }

    #[gpui_kit::test]
    fn wt_prepare_group_draws_head_steps_and_meta(cx: &mut gpui_kit::TestAppContext) {
        use crate::chat::model::StepState::{Done, Waiting};
        use crate::sidebar::tests::label;
        let (session, cx) = dock_session(cx);
        session.update(cx, |s, cx| {
            let ix = s.prepare("dock-dark".into(), cx);
            let add = "git worktree add .worktrees/dock-dark -b wai/dock-dark";
            s.prepare_step(ix, step(add, true, Done, "0.4s", ""), cx);
            s.prepare_step(
                ix,
                step("Copied `.env` and `.env.local`", false, Done, "", ""),
                cx,
            );
            s.prepare_step(
                ix,
                step(
                    "pnpm install && cargo fetch",
                    true,
                    Waiting,
                    "Waiting for you",
                    "",
                ),
                cx,
            );
        });
        let ix = session.read_with(cx, |s, _| s.model.items.len() - 1);
        let at = |what: &str| format!("prepare-{ix}-{what}");
        assert_eq!(
            label(at("title"), cx).as_deref(),
            Some("Preparing worktree dock-dark")
        );
        assert_eq!(label(at("count"), cx).as_deref(), Some("2 of 3 done"));
        assert_eq!(
            label(at("step-0"), cx).as_deref(),
            Some("git worktree add .worktrees/dock-dark -b wai/dock-dark")
        );
        assert_eq!(label(at("meta-0"), cx).as_deref(), Some("0.4s"));
        assert_eq!(
            label(at("step-1"), cx).as_deref(),
            Some("Copied .env and .env.local")
        );
        assert_eq!(
            label(at("step-2"), cx).as_deref(),
            Some("pnpm install && cargo fetch")
        );
        assert_eq!(label(at("meta-2"), cx).as_deref(), Some("Waiting for you"));
    }

    #[gpui_kit::test]
    fn wt_setup_card_draws_its_words_and_buttons(cx: &mut gpui_kit::TestAppContext) {
        use crate::chat::model::{ScriptAsk, ScriptChoice, ScriptKind};
        use crate::sidebar::tests::label;
        use crate::workspace::tests::click;
        let (session, cx) = dock_session(cx);
        let ask = || ScriptAsk {
            kind: ScriptKind::Setup,
            agent: "Claude".into(),
            command: "pnpm install".into(),
            block: "[worktree]\ncopy = [\".env\"]\nsetup = \"pnpm install\"".into(),
            answered: None,
        };
        let title = "Run this project's setup script?";
        for (button, choice) in [
            ("script-dont-run", ScriptChoice::DontRun),
            ("script-always", ScriptChoice::Always),
            ("script-run-once", ScriptChoice::RunOnce),
        ] {
            let (tx, rx) = smol::channel::bounded(1);
            session.update(cx, |s, cx| s.ask_script(ask(), tx, cx));
            assert_eq!(
                label(format!("sheet-title-{title}"), cx).as_deref(),
                Some(title)
            );
            assert_eq!(
                label(format!("sheet-body-{title}"), cx).as_deref(),
                Some(
                    "The repository asks wai to run this in every new worktree. Claude starts once it finishes."
                )
            );
            assert_eq!(
                label("script-block-head", cx).as_deref(),
                Some(".wai/settings.toml")
            );
            assert!(
                label("script-block", cx)
                    .unwrap()
                    .contains("setup = \"pnpm install\"")
            );
            click(button, cx);
            assert_eq!(rx.try_recv().ok(), Some(choice), "{button}");
            assert!(label("script-block", cx).is_none(), "the card closed");
        }
    }

    #[gpui_kit::test]
    fn wt_failed_step_shows_its_output(cx: &mut gpui_kit::TestAppContext) {
        use crate::chat::model::StepState::{Failed, Running};
        use crate::sidebar::tests::label;
        let (session, cx) = dock_session(cx);
        session.update(cx, |s, cx| {
            let ix = s.prepare("dock-dark".into(), cx);
            s.prepare_step(ix, step("npm ci", true, Running, "", ""), cx);
            s.prepare_step(
                ix,
                step("make", true, Failed, "Exit 2", "make: *** boom"),
                cx,
            );
        });
        let ix = session.read_with(cx, |s, _| s.model.items.len() - 1);
        assert_eq!(
            label(format!("prepare-{ix}-out-1"), cx).as_deref(),
            Some("make: *** boom")
        );
        assert!(label(format!("prepare-{ix}-out-0"), cx).is_none());
    }
}
