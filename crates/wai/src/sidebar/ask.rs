//! What a waiting session asks, answered in the list: its question under its row, with a button
//! per answer when a glance is enough to give one.

use std::time::Duration;

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use wai_agent::{Choice, ChoiceKind, FieldKind, PermissionChoice, QuestionAnswer, QuestionField};

use super::list::NestedRow;
use super::rows::{AGAIN, GROUP_STEP, NEST_STEP, Tall, through_lines};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::chat::{ChatItem, ChatSession, code_ranges};
use crate::lifecycle::Lifecycle;
use crate::workspace::Workspace;

/// The question's lines, and what is around them and the buttons: the gap between the two, the
/// room under the buttons.
const LINE: f32 = 18.;
const AROUND: f32 = 8. + 10.;
const BUTTON: f32 = 28.;
const GAP: f32 = 6.;
/// What a button has besides its words: `campo::button`'s padding and border, and a pixel to spare.
const BUTTON_SIDES: f32 = 25.;

/// Which card of the session a line asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskId {
    Permission(u64),
    Question(u64),
    Script,
}

pub(crate) enum Answer {
    Permission(PermissionChoice),
    Question { field: String, choice: Choice },
}

impl Answer {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Permission(choice) => &choice.name,
            Self::Question { choice, .. } => &choice.label,
        }
    }

    /// What the agent says of it, under its name in the chat's card.
    pub(crate) fn about(&self) -> Option<&str> {
        match self {
            Self::Permission(_) => None,
            Self::Question { choice, .. } => choice.description.as_deref(),
        }
    }

    /// The plain yes.
    pub(crate) fn allows_once(&self) -> bool {
        matches!(self, Self::Permission(choice) if choice.kind == ChoiceKind::AllowOnce)
    }
}

/// The oldest thing a session waits for. `answers` is empty when it takes more than a glance: a
/// diff to read or a form, and in the list more than three choices.
pub(crate) struct Ask {
    pub id: AskId,
    pub text: String,
    pub answers: Vec<Answer>,
    /// Beside its choices it takes words, which only its card does.
    pub words: bool,
}

/// `asks` for the list, which has room for three answers.
pub(super) fn ask_of(s: &ChatSession) -> Option<Ask> {
    let mut ask = asks(s)?;
    if ask.answers.len() > 3 {
        ask.answers.clear();
    }
    Some(ask)
}

/// The choice a question is about. Claude's form has a free text ("Other") after each of its
/// questions, with nothing required: the choice alone answers it.
fn choice_of(fields: &[QuestionField]) -> Option<&QuestionField> {
    let (texts, rest): (Vec<_>, Vec<_>) =
        (fields.iter()).partition(|f| f.kind == FieldKind::Text && !f.required);
    match rest[..] {
        [field] => Some(field),
        [] if texts.len() == 1 => Some(texts[0]),
        _ => None,
    }
}

pub(crate) fn asks(s: &ChatSession) -> Option<Ask> {
    let m = &s.model;
    if !matches!(m.lifecycle, Lifecycle::Active) {
        return None;
    }
    Some(match m.waiting.first()? {
        ChatItem::Permission { request, .. } => {
            let edit = s.asked_edit(request);
            let glance = edit.is_none();
            let mut options = request.options.clone();
            options.retain(|_| glance);
            // No before yes, as on its card.
            options.sort_by_key(|o| match o.kind {
                ChoiceKind::RejectAlways => 0,
                ChoiceKind::RejectOnce => 1,
                ChoiceKind::AllowAlways => 2,
                ChoiceKind::AllowOnce => 3,
            });
            Ask {
                id: AskId::Permission(request.id),
                // An edit's own title ("Edit", "Write notes.md") only repeats the row.
                text: match edit {
                    Some(files) => files,
                    None => request.title.trim().to_string(),
                },
                answers: options.into_iter().map(Answer::Permission).collect(),
                words: false,
            }
        }
        ChatItem::Question { request, .. } => {
            let mut parts = vec![request.message.trim()];
            let mut answers = Vec::new();
            if let Some(field) = choice_of(&request.fields) {
                parts.push(field.title.trim());
                parts.extend(field.description.as_deref().map(str::trim));
                if let FieldKind::SingleChoice(choices) = &field.kind {
                    answers.extend(choices.iter().map(|choice| Answer::Question {
                        field: field.key.clone(),
                        choice: choice.clone(),
                    }));
                }
            }
            parts.retain(|part| !part.is_empty());
            parts.dedup();
            let mut text = String::new();
            for part in parts {
                match text.chars().last() {
                    None => {}
                    Some(end) if end.is_alphanumeric() => text.push_str(": "),
                    Some(_) => text.push(' '),
                }
                text.push_str(part);
            }
            Ask {
                id: AskId::Question(request.id),
                text,
                words: !answers.is_empty() && request.fields.len() > 1,
                answers,
            }
        }
        ChatItem::ScriptAsk(ask) => Ask {
            id: AskId::Script,
            text: ask.kind.title(),
            answers: Vec::new(),
            words: false,
        },
        _ => return None,
    })
}

/// A question's line as it was planned: which one, how many lines its text takes, how many rows its
/// buttons, and whether they show it whole. One cut short, in its text or an answer, is answered in
/// its chat, where all of it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AskLine {
    pub id: AskId,
    lines: usize,
    rows: usize,
    whole: bool,
}

impl AskLine {
    pub(super) fn height(self) -> f32 {
        let rows = self.rows as f32;
        self.lines as f32 * LINE + AROUND + rows * BUTTON + (rows - 1.) * GAP
    }

    /// Measured for a list `width` px wide.
    pub(super) fn plan(
        ask: &Ask,
        row: &NestedRow,
        grouped: bool,
        tall: Tall,
        width: f32,
        cx: &App,
    ) -> Self {
        let (text, code) = code_ranges(&ask.text);
        // The code face is the wider one: with any code, the lines are counted in it.
        let (family, size) = match code.is_empty() {
            true => (cx.theme().font_family.clone(), fonts::ui(cx, 12.5)),
            false => (fonts::editor_family(cx), fonts::ui(cx, 12.5)),
        };
        let room = width - 2. * super::list::SIDE - left(row, grouped, tall) - RIGHT;
        let breaks = |line: &str| {
            let mut wrapper = cx.text_system().line_wrapper(font(family.clone()), size);
            let fragments = [LineFragment::text(line)];
            let breaks = wrapper.wrap_line(&fragments, px(room), IndentAdjustment::default());
            breaks.count()
        };
        let lines: usize = text.lines().map(|line| 1 + breaks(line)).sum();
        let ts = cx.text_system();
        let face = ts.resolve_font(&Font {
            weight: FontWeight::MEDIUM,
            ..font(cx.theme().font_family.clone())
        });
        let size = fonts::ui(cx, 13.);
        let widths = ask.answers.iter().map(|answer| {
            let words = answer.name().chars();
            let words: f32 = words.map(|c| ts.layout_width(face, size, c).as_f32()).sum();
            words + BUTTON_SIDES
        });
        let rows = button_rows(widths, room).filter(|_| (1..=2).contains(&lines));
        Self {
            id: ask.id,
            lines: lines.clamp(1, 2),
            rows: rows.unwrap_or(1),
            whole: rows.is_some(),
        }
    }
}

/// How many rows buttons `widths` px wide take in `room` px; `None` when one alone does not fit.
fn button_rows(widths: impl Iterator<Item = f32>, room: f32) -> Option<usize> {
    let (mut rows, mut end) = (1, 0.);
    for width in widths {
        if width > room {
            return None;
        }
        if end > 0. && end + GAP + width > room {
            (rows, end) = (rows + 1, width);
        } else {
            end += width + if end > 0. { GAP } else { 0. };
        }
    }
    Some(rows)
}

const RIGHT: f32 = 11.;

/// Where a row's title starts: its question starts there too.
fn left(row: &NestedRow, grouped: bool, tall: Tall) -> f32 {
    let group = if grouped { GROUP_STEP } else { 0. };
    group + tall.title() + NEST_STEP * row.depth as f32
}

/// How long the second click of a double click may come after the first.
const DOUBLE_CLICK: Duration = Duration::from_millis(600);

/// Gives `session` answer `n` of what it asks as `id`, as its card would. False when it no longer
/// asks that.
pub(crate) fn give(session: &Entity<ChatSession>, id: AskId, n: usize, cx: &mut App) -> bool {
    let ask = asks(session.read(cx)).filter(|ask| ask.id == id);
    let Some(answer) = ask.and_then(|ask| ask.answers.into_iter().nth(n)) else {
        return false;
    };
    session.update(cx, |s, cx| match (id, answer) {
        (AskId::Permission(id), Answer::Permission(choice)) => s.answer(id, &choice, cx),
        (AskId::Question(id), Answer::Question { field, choice }) => {
            let value = serde_json::Map::from_iter([(field, choice.value.into())]);
            let summary = format!("Answered: {}", choice.label);
            s.answer_question(id, QuestionAnswer::Accept(value), summary, cx)
        }
        _ => false,
    });
    true
}

impl Workspace {
    /// The session is in a pane on screen: its card is there to answer.
    pub(super) fn on_screen(&self, session: &Entity<ChatSession>, cx: &App) -> bool {
        self.stage_shown(cx) && self.panes.iter().any(|p| p.session() == Some(session))
    }

    pub(super) fn ask_row(
        &self,
        row: &NestedRow,
        line: AskLine,
        session: &Entity<ChatSession>,
        grouped: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Answered, or gone, since it was planned.
        let Some(ask) = ask_of(session.read(cx)).filter(|ask| ask.id == line.id) else {
            return div().into_any_element();
        };
        let ix = row.ix + if row.again { AGAIN } else { 0 };
        let (text, code) = code_ranges(&ask.text);
        let ink = HighlightStyle {
            color: Some(aurora::tinta(cx)),
            ..Default::default()
        };
        let button = |id: ElementId, name: &str| {
            campo::button(Button::new(id), cx)
                .flex_none()
                .accessibility_label(name.to_string())
                .child(name.to_string())
        };
        let mut buttons: Vec<Button> = Vec::new();
        if line.whole {
            buttons.extend(ask.answers.iter().enumerate().map(|(n, answer)| {
                let session = session.clone();
                button(("ask-choice", ix * 4 + n).into(), answer.name()).on_click(cx.listener(
                    move |this, event: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        if event.click_count() == 1 {
                            this.answer_in_list(&session, line.id, n, cx)
                        }
                    },
                ))
            }));
        }
        if buttons.is_empty() {
            let session = session.clone();
            buttons.push(
                button(("ask-open", ix).into(), "Open").on_click(cx.listener(
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.show(session.clone(), false, window, cx)
                    },
                )),
            );
        }
        let mono = fonts::editor_family(cx);
        div()
            .id(("ask", ix))
            .relative()
            .h(px(line.height()))
            .pl(px(left(row, grouped, self.tall())))
            .pr(px(RIGHT))
            .child(through_lines(ix, row, grouped, self.tall(), cx))
            .child(
                div()
                    .id(("ask-text", ix))
                    .aria_label(text.clone())
                    .h(px(line.lines as f32 * LINE))
                    .text_size(fonts::ui(cx, 12.5))
                    .line_height(px(LINE))
                    .line_clamp(line.lines)
                    .text_ellipsis()
                    .text_color(aurora::tinta_2(cx))
                    .child(campo::code_text(text, code, mono, ink))
                    .test_support(),
            )
            .child(
                h_flex()
                    .mt(px(8.))
                    .flex_wrap()
                    .gap(px(GAP))
                    .children(buttons),
            )
            .test_support()
            .into_any_element()
    }

    /// Gives answer `n` as its card would, which closes it there and here. Nothing when it no
    /// longer waits: it was answered in the chat, or by the click before.
    pub(super) fn answer_in_list(
        &mut self,
        session: &Entity<ChatSession>,
        id: AskId,
        n: usize,
        cx: &mut Context<Self>,
    ) {
        if !give(session, id, n, cx) {
            return;
        }
        self.answered_at = Some(cx.background_executor().now());
        cx.notify();
    }

    /// This click is the second on an answer: its line has closed and another row is under the
    /// pointer.
    pub(super) fn just_answered(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        (self.answered_at).is_some_and(|at| now.saturating_duration_since(at) < DOUBLE_CLICK)
    }
}
