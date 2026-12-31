//! The card beside a row while the pointer rests on it: what the agent last said, where it works,
//! and what is done to the session.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::ConfigCategory;

use super::list::SidebarRow;
use super::{detail, pr_line, session_title, words};
use crate::agents_view::context_fraction;
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::chat::{ChatItem, ChatSession, TurnState, current_choice};
use crate::hover::{Hover, Part, Waits};
use crate::workspace::Workspace;

/// The row or the face, by its slot in the list: a session can have two.
pub(super) type RowKey = SharedString;

/// Whose card shows.
pub(crate) type RowHover = Hover<RowKey>;

pub(crate) const WAITS: Waits = Waits {
    open: 240,
    next: 80,
    close: 220,
};

const WIDTH: f32 = 292.;

/// How much of the last message the card may need: its three lines hold less.
const LAST_WORDS: usize = 240;

/// The end of what the agent said, without its Markdown marks.
fn last_words(s: &ChatSession) -> Option<String> {
    let text = s.model.items.iter().rev().find_map(|item| match item {
        ChatItem::Agent { text } if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    })?;
    // Its last paragraph: a long answer ends with what matters.
    let last = text.rsplit("\n\n").next().unwrap_or(text);
    let plain = last.replace("**", "").replace('`', "");
    let mut words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((at, _)) = words.char_indices().nth(LAST_WORDS) {
        words.truncate(at);
        words.push('…');
    }
    Some(words)
}

/// What the right of a row takes at least, and its chip with subagents.
const ROW_END: f32 = 40.;
const ROW_CHIP: f32 = 48.;

impl Workspace {
    /// Whether the row of `s` cuts its title and its state. A compact row says no state.
    fn cut_in_row(
        &self,
        s: &ChatSession,
        title: &str,
        state: &str,
        window: &Window,
        cx: &App,
    ) -> (bool, bool) {
        let tall = self.tall();
        let chip = match super::list::child_count(&s.model) {
            0 => 0.,
            _ => ROW_CHIP,
        };
        let width = f32::from(Self::list_width(window)) - 2. * super::list::SIDE;
        let room = px(width - tall.title() - ROW_END - chip);
        let face = &cx.theme().font_family;
        let wide = |text: &str, size: f32, weight| {
            let ts = cx.text_system();
            let font = ts.resolve_font(&Font {
                weight,
                ..font(face.clone())
            });
            let size = fonts::ui(cx, size);
            let widths = text.chars().map(|c| ts.layout_width(font, size, c));
            widths.fold(px(0.), |sum, w| sum + w) > room
        };
        (
            wide(title, 13.5, FontWeight::SEMIBOLD),
            tall.compact() || wide(state, 12.5, FontWeight::NORMAL),
        )
    }

    /// The card of `session`, shown by `row` under `key`. It starts with what the row does not say
    /// whole: the title and the state it cut short, and both beside a face.
    pub(super) fn session_card(
        &self,
        session: &Entity<ChatSession>,
        key: RowKey,
        row: &Entity<SidebarRow>,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let at = (self.sessions.iter()).position(|s| s == session);
        let ix = at.unwrap_or_default();
        let s = session.read(cx);
        let status = pr_line(&detail(&s.model, s.changed_files().len()), s.pr.as_ref());
        let title = session_title(s).to_string();
        let state = words(&status).replace('\n', " ");
        let (title_cut, state_cut) = match self.list_folded {
            true => (true, true),
            false => self.cut_in_row(s, &title, &state, window, cx),
        };
        let heading = (title_cut || state_cut).then(|| {
            v_flex()
                .id("card-title")
                .aria_label(title.clone())
                .children(title_cut.then(|| {
                    div()
                        .line_clamp(2)
                        .text_size(fonts::ui(cx, 13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(aurora::tinta(cx))
                        .child(title.clone())
                }))
                .children(state_cut.then(|| {
                    div()
                        .line_clamp(2)
                        .text_color(aurora::nevoa(cx))
                        .child(state)
                }))
                .test_support()
        });
        let said = last_words(s).map(|text| {
            div()
                .id("card-words")
                .aria_label(text.clone())
                .line_height(px(18.))
                .line_clamp(3)
                .text_color(aurora::tinta(cx))
                .child(text)
                .test_support()
        });
        let facts = s.session_facts();
        let model = current_choice(s, ConfigCategory::Model);
        let files = s.changed_files();
        let agent = match model {
            Some(model) => format!("{}, {model}", facts.agent),
            None => facts.agent,
        };
        let context = (s.model.usage.as_ref().filter(|u| u.size > 0))
            .map(|u| format!("{:.0}%", context_fraction(u.used, u.size) * 100.));
        let line = |id: &'static str, label: &'static str, said: String, value: AnyElement| {
            h_flex()
                .id(id)
                .aria_label(format!("{label}: {said}"))
                .gap(px(12.))
                .child(
                    div()
                        .flex_none()
                        .w(px(62.))
                        .text_color(aurora::nevoa(cx))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(aurora::tinta(cx))
                        .child(value),
                )
                .test_support()
        };
        let plain =
            |id, label, text: String| line(id, label, text.clone(), text.into_any_element());
        let changes = (!files.is_empty()).then(|| {
            let (added, removed) =
                (files.iter()).fold((0, 0), |sum, (_, a, r)| (sum.0 + a, sum.1 + r));
            let count = match files.len() {
                1 => "1 file".to_string(),
                n => format!("{n} files"),
            };
            let value = h_flex()
                .gap(px(6.))
                .child(count.clone())
                .child(crate::agents_view::plus_minus((added, removed), cx));
            let said = format!("{count}, {added} added, {removed} removed");
            line("card-changes", "Changes", said, value.into_any_element())
        });
        let lines = v_flex()
            .gap(px(4.))
            .child(plain("card-agent", "Agent", agent))
            .children(facts.branch.map(|b| plain("card-branch", "Branch", b)))
            .children(changes)
            .children(context.map(|c| plain("card-context", "Context", c)));

        let act = |id: ElementId, icon, label: &'static str| {
            campo::bar_button(id, icon, label, 28., false, cx)
        };
        // What a button does closes the card: the session may be gone from under it.
        let hover = self.row_hover.clone();
        let close = move |cx: &mut App| hover.update(cx, |hover, cx| hover.close(cx));
        let (stop, fork, archive) = (session.clone(), session.clone(), session.clone());
        let (closes_fork, closes_archive, closes_more) = (close.clone(), close.clone(), close);
        let menu = row.downgrade();
        let actions = h_flex()
            .gap(px(2.))
            .when(*s.status() == TurnState::Working, |el| {
                el.child(
                    campo::button(Button::new("card-stop").label("Stop"), cx)
                        .on_click(move |_, _, cx| stop.read(cx).stop()),
                )
            })
            .child(div().flex_1())
            .when(self.can_fork(&s.agent, cx), |el| {
                el.child(
                    act("card-fork".into(), Lucide::GitFork, "Fork")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            closes_fork(cx);
                            let s = fork.read(cx);
                            let title = s.model.shown_title().map(str::to_string);
                            let (agent, id, cwd) = (s.agent.clone(), s.id.clone(), s.cwd.clone());
                            this.fork(agent, id, title, cwd, window, cx)
                        }))
                        .test_support(),
                )
            })
            .child(
                act(("open-close", ix).into(), Lucide::Archive, "Archive")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        closes_archive(cx);
                        this.close_session(&archive, window, cx)
                    }))
                    .test_support(),
            )
            .child(
                act("card-more".into(), Lucide::Ellipsis, "More actions")
                    .on_click(move |_, window, cx| {
                        closes_more(cx);
                        menu.update(cx, |row, cx| row.open_menu(window, cx)).ok();
                    })
                    .test_support(),
            );
        let hover = self.row_hover.clone();
        aurora::float(cx)
            .id("session-card")
            .occlude()
            .w(px(WIDTH))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_size(fonts::ui(cx, 12.5))
            .on_hover(move |over, _, cx| {
                hover.update(cx, |hover, cx| {
                    hover.hovered(key.clone(), Part::Card, *over, cx)
                })
            })
            .children(heading)
            .children(said)
            .child(lines)
            .child(actions)
            .test_support()
    }
}
