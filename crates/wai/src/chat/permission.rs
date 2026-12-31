//! The permission card and the unified diffs it shares with tool rows and the Edits block.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{ChoiceKind, FileDiff, PermissionChoice, PermissionRequest};

use super::edits::{DiffLine, DiffRow, bounded_diff, diff_rows};
use super::render::{code_ranges, log_line, log_row, output_box};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;

/// What a choice button calls.
pub type OnChoose = Rc<dyn Fn(&PermissionChoice, &mut Window, &mut App)>;
/// Opens a file (as the agent named it) at a 1-based line.
pub type OnOpen = Rc<dyn Fn(&(PathBuf, u32), &mut Window, &mut App)>;

/// The keys that answer a card now.
#[derive(Clone, Copy, Default)]
pub struct CardKeys {
    pub esc: bool,
    /// The digits, and Return.
    pub digits: bool,
}

/// What a pager arrow calls with the new page.
pub type OnPage = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The "N of M" pager of a sheet with several files: the page shown and what a click on an
/// arrow calls with the new page.
pub struct Pager {
    pub page: usize,
    pub total: usize,
    pub on_page: OnPage,
}

/// A diff box's corners.
const DIFF_RADIUS: f32 = 10.;

/// A file's unified diff, computed once when its row changes.
pub struct DiffView {
    /// The file and the line its first change is on.
    at: (PathBuf, u32),
    label: SharedString,
    rows: Vec<DiffRow>,
    truncated: bool,
    added: usize,
    removed: usize,
}

impl DiffView {
    /// The path shows relative to `cwd`, the session's folder, when it is inside; `line` is
    /// where Open puts the caret.
    pub fn new(diff: &FileDiff, cwd: &Path, line: u32) -> Self {
        let old = diff.old_text.as_deref().unwrap_or("");
        let mut truncated = false;
        let lines: Vec<SharedString> = bounded_diff(old, &diff.new_text)
            .into_iter()
            .filter_map(|line| match line {
                DiffLine::Text(text) => Some(text.into()),
                DiffLine::Truncated => {
                    truncated = true;
                    None
                }
            })
            .collect();
        let count = |sign: u8| {
            lines
                .iter()
                .filter(|l: &&SharedString| l.as_bytes().first() == Some(&sign))
                .count()
        };
        let (added, removed) = (count(b'+'), count(b'-'));
        Self {
            added,
            removed,
            at: (diff.path.clone(), line),
            label: wai_settings::shown(diff.path.strip_prefix(cwd).unwrap_or(&diff.path)).into(),
            rows: diff_rows(&lines, 1),
            truncated,
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.at.0
    }

    /// Its added and removed lines.
    pub fn counts(&self) -> (usize, usize) {
        (self.added, self.removed)
    }

    /// `id` sets this diff apart from its siblings; its path and "Open file to see all" open the
    /// file at the first change. `pager` adds "N of M" arrows to the file row.
    pub fn render(
        &self,
        id: ElementId,
        on_open: &OnOpen,
        pager: Option<Pager>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let (added, removed) = (aurora::ok(cx), aurora::erro(cx));
        // The box clips to its rectangle, not to its corners: the row on its bottom edge has them.
        let last = (self.rows.len().checked_sub(1)).filter(|_| !self.truncated);
        let rows = self.rows.iter().enumerate().map(|(n, row)| {
            let line = h_flex()
                .h(px(20.))
                .when(last == Some(n), |el| el.rounded_b(px(DIFF_RADIUS)));
            let (number, sign, text) = match row {
                DiffRow::Gap => {
                    let line = line.pl(px(44.)).text_color(aurora::nevoa(cx));
                    return line.child("⋯");
                }
                DiffRow::Line { number, sign, text } => (number, sign, text),
            };
            let (tint, ink) = match sign {
                '+' => (Some(added.alpha(0.16)), added),
                '-' => (Some(removed.alpha(0.14)), removed),
                _ => (None, aurora::tinta_2(cx)),
            };
            let sign_ink = if tint.is_some() {
                ink
            } else {
                aurora::nevoa(cx)
            };
            line.whitespace_nowrap()
                .when_some(tint, |el, tint| el.bg(tint))
                .child(
                    div()
                        .w(px(44.))
                        .flex_none()
                        .pr_2()
                        .text_right()
                        .text_color(aurora::nevoa(cx))
                        .child(number.to_string()),
                )
                .child(
                    div()
                        .w(px(18.))
                        .flex_none()
                        .text_color(sign_ink)
                        .child(sign.to_string()),
                )
                .child(div().text_color(ink).child(text.clone()))
        });
        let link = |id: &'static str| {
            let (on_open, at) = (on_open.clone(), self.at.clone());
            div()
                .id(id)
                .cursor_pointer()
                .on_click(move |_, window, cx| on_open(&at, window, cx))
        };
        let arrow = |id: &'static str, icon: IconName, to: Option<usize>, pager: &Pager| {
            let on_page = pager.on_page.clone();
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .disabled(to.is_none())
                .accessibility_label(id)
                .on_click(move |_, window, cx| {
                    if let Some(to) = to {
                        on_page(to, window, cx)
                    }
                })
        };
        let pager = pager.map(|p| {
            let prev = p.page.checked_sub(1);
            let next = (p.page + 1 < p.total).then_some(p.page + 1);
            h_flex()
                .flex_none()
                .gap_1()
                .text_color(aurora::nevoa(cx))
                .child(arrow("diff-prev", IconName::ChevronLeft, prev, &p))
                .child(format!("{} of {}", p.page + 1, p.total))
                .child(arrow("diff-next", IconName::ChevronRight, next, &p))
        });
        let file = h_flex()
            .gap_2()
            .pl_3()
            .pr_1()
            .py_1()
            .border_b_1()
            .border_color(aurora::borda(cx))
            .text_size(fonts::chat_code(cx, 12.))
            .font_family(fonts::chat_code_family(cx))
            .font_features(fonts::mono_features(cx))
            .child(
                link("diff-path")
                    .min_w_0()
                    .truncate()
                    .text_color(aurora::tinta(cx))
                    .child(self.label.clone()),
            )
            .child(div().text_color(added).child(format!("+{}", self.added)))
            .child(
                div()
                    .text_color(removed)
                    .child(format!("-{}", self.removed)),
            )
            .child(div().flex_1())
            .children(pager);
        v_flex()
            .id(id)
            .rounded(px(DIFF_RADIUS))
            .bg(crate::terminal_view::ground(cx))
            .overflow_hidden()
            .child(file)
            .child(
                v_flex()
                    .font_family(fonts::chat_code_family(cx))
                    .font_features(fonts::mono_features(cx))
                    .text_size(fonts::chat_code(cx, 12.))
                    .children(rows),
            )
            .when(self.truncated, |el| {
                el.child(
                    link("diff-open-all")
                        .px_2()
                        .py_1()
                        .text_size(fonts::chat(cx, 12.))
                        .text_color(aurora::ceu(cx))
                        .child("Open file to see all"),
                )
            })
    }
}

/// The element id of a choice's button, e.g. `perm-allow_once`.
fn button_id(kind: ChoiceKind) -> &'static str {
    match kind {
        ChoiceKind::AllowOnce => "perm-allow_once",
        ChoiceKind::AllowAlways => "perm-allow_always",
        ChoiceKind::RejectOnce => "perm-reject_once",
        ChoiceKind::RejectAlways => "perm-reject_always",
    }
}

/// The room a waiting card has: where its words are scrolled to, the tallest it gets (`None`: not
/// measured yet), and whether its pane is so short that its paddings give way too.
pub struct Room {
    pub scroll: ScrollHandle,
    pub most: Option<Pixels>,
    pub tight: bool,
}

/// The card of what waits for you (`.askcard`), a request, a question or a script: `noite_2` in a
/// hairline, what it asks (`title`), an optional line under it and `body`, over its `actions`.
/// Where the pane is too short for it, the words scroll and the actions stay.
pub(super) fn frame(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    body: Vec<AnyElement>,
    actions: Option<Div>,
    room: &Room,
    cx: &App,
) -> Stateful<Div> {
    let title: SharedString = title.into();
    let (x, y, gap) = match room.tight {
        true => (px(12.), px(10.), px(8.)),
        false => (px(17.), px(15.), px(12.)),
    };
    let words = v_flex()
        .gap(px(4.))
        .child(
            div()
                .id(format!("sheet-title-{title}"))
                .aria_label(title.clone())
                .test_support()
                .text_size(fonts::chat(cx, 15.))
                .line_height(relative(1.35))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(title.clone()),
        )
        .children(subtitle.map(|text| {
            div()
                .id(format!("sheet-body-{title}"))
                .aria_label(text.clone())
                .test_support()
                .text_size(fonts::chat(cx, 13.))
                .text_color(aurora::tinta_2(cx))
                .child(text)
        }));
    let line = aurora::borda(cx);
    // Under words that scroll, a hairline: there is more of them. Painted once they are laid out.
    let scroll = room.scroll.clone();
    let more = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if scroll.max_offset().y > px(0.) {
                window.paint_quad(fill(bounds, line));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .w_full()
    .h(px(1.));
    v_flex()
        .id(id)
        .w_full()
        .when_some(room.most, |el, most| el.max_h(most))
        .rounded(px(14.))
        .bg(aurora::noite_2(cx))
        .border_1()
        .border_color(line)
        .child(
            v_flex()
                .id("card-words")
                .min_h_0()
                .gap(gap)
                .px(x)
                .pt(y)
                .when(actions.is_none(), |el| el.pb(y))
                .overflow_y_scroll()
                .track_scroll(&room.scroll)
                .child(words.flex_none())
                .children(body.into_iter().map(|el| div().flex_none().child(el)))
                // Registers the id so tests can find it.
                .test_support(),
        )
        .children(actions.map(|actions| {
            div()
                .relative()
                .flex_none()
                .px(x)
                .pt(gap)
                .pb(y)
                .child(more)
                .child(actions)
        }))
}

/// The row of a card's buttons: at its left edge, the main one last. Those that do not fit wrap.
pub(super) fn actions() -> Div {
    h_flex().flex_wrap().gap(px(8.))
}

/// An action: a capsule, grey; Allow Once is the one filled default. The label is the agent's.
fn action(choice: &PermissionChoice, primary: bool, cx: &App) -> Button {
    // The name is a child, not the label: it is the accessible name only when given as one.
    let button = Button::new(button_id(choice.kind)).accessibility_label(choice.name.clone());
    let button = match primary {
        true => campo::primary(button, cx),
        false => campo::button(button, cx),
    };
    // A name longer than the card is cut inside the button.
    let name = div().min_w_0().truncate().child(choice.name.clone());
    button.max_w_full().child(name)
}

/// The key the `n`-th of `options` shows and its tooltip, of the `keys` that work. The digits follow
/// the agent's order, not the row's.
fn key_of(options: &[PermissionChoice], n: usize, keys: CardKeys) -> Option<(String, String)> {
    let first = |kind| options.iter().position(|c| c.kind == kind) == Some(n);
    let named = if keys.digits && first(ChoiceKind::AllowOnce) {
        Some(("↩", "Return"))
    } else if keys.esc && first(ChoiceKind::RejectOnce) {
        Some(("Esc", "Esc"))
    } else {
        None
    };
    let digit = (keys.digits && n < 9).then(|| (n + 1).to_string());
    Some(match (named, digit) {
        (Some((sign, word)), Some(digit)) => (sign.into(), format!("Press {word} or {digit}")),
        (Some((sign, word)), None) => (sign.into(), format!("Press {word}")),
        (None, Some(digit)) => (digit.clone(), format!("Press {digit}")),
        (None, None) => return None,
    })
}

/// A button's key, after its name and quieter.
pub(super) fn key_mark(id: String, key: &str, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(id)
        .flex_none()
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::NORMAL)
        .opacity(0.7)
        .aria_label(key.to_string())
        .child(key.to_string())
        // Registers the id so tests can find it.
        .test_support()
}

/// What a request is for: `who` asks, the agent or its subagent, and the agent's own `title` for
/// it; whether that is a command.
pub struct Ask<'a> {
    pub who: &'a str,
    pub title: &'a str,
    pub command: bool,
}

/// A waiting request: what `ask` says, one file's diff preview (the `pager` flips between files)
/// and the actions, each with its key while that is one of `keys`.
#[allow(clippy::too_many_arguments)]
pub fn card(
    ask: Ask,
    request: &PermissionRequest,
    diffs: &[DiffView],
    pager: Pager,
    on_choose: OnChoose,
    on_open: &OnOpen,
    keys: CardKeys,
    room: &Room,
    cx: &App,
) -> impl IntoElement + use<> {
    let allow = (request.options.iter()).position(|c| c.kind == ChoiceKind::AllowOnce);
    let page = pager.page.min(diffs.len().saturating_sub(1));
    let button = |n: usize, c: &PermissionChoice| {
        let on_choose = on_choose.clone();
        let choice = c.clone();
        action(c, allow == Some(n), cx)
            .when_some(key_of(&request.options, n, keys), |b, (key, tip)| {
                b.child(key_mark(format!("perm-key-{}", n + 1), &key, cx))
                    .tooltip(tip)
            })
            .on_click(move |_, window, cx| on_choose(&choice, window, cx))
    };
    let mut options: Vec<_> = request.options.iter().enumerate().collect();
    options.sort_by_key(|(_, c)| match c.kind {
        ChoiceKind::RejectAlways => 0,
        ChoiceKind::RejectOnce => 1,
        ChoiceKind::AllowAlways => 2,
        ChoiceKind::AllowOnce => 3,
    });
    let actions = (!options.is_empty())
        .then(|| actions().children(options.into_iter().map(|(n, c)| button(n, c))));
    let total = diffs.len();
    let who = ask.who;
    let title = match total {
        0 if ask.command => format!("{who} wants to run a command"),
        0 => format!("{who} wants your approval"),
        1 => format!("{who} wants to edit 1 file"),
        n => format!("{who} wants to edit {n} files"),
    };
    // Over a diff the agent's words are a line of their own; alone, they are what is asked.
    let (subtitle, about) = match total {
        _ if ask.title.is_empty() => (None, None),
        0 => (None, Some(code_ranges(ask.title).0)),
        _ => (Some(ask.title.to_string().into()), None),
    };
    let about = about.map(|text| {
        output_box(cx)
            .id("card-about")
            .aria_label(text.clone())
            .text_color(aurora::tinta(cx))
            .child(text)
            // Registers the id so tests can find it.
            .test_support()
            .into_any_element()
    });
    let diff = diffs.get(page).map(|diff| {
        let pager = (total > 1).then_some(Pager {
            page,
            total,
            on_page: pager.on_page,
        });
        // A hairline: the box's fill is close to the card's.
        div()
            .rounded(px(DIFF_RADIUS + 1.))
            .border_1()
            .border_color(aurora::borda(cx))
            .child(diff.render(("diff", page).into(), on_open, pager, cx))
            .into_any_element()
    });
    let body = about.into_iter().chain(diff).collect();
    let id = ("waiting-permission", request.id);
    // Registers the id so tests can find it.
    frame(id, title, subtitle, body, actions, room, cx).test_support()
}

/// A card that was answered, as a line of the log: what it asked, then the answer.
pub fn closed(id: ElementId, icon: Lucide, title: &str, answer: &str, cx: &App) -> Div {
    let line = log_line(cx)
        .id(id)
        .child(Icon::new(icon).size(px(15.)).flex_none())
        .child(div().min_w_0().truncate().child(title.to_string()))
        .child(
            div()
                .flex_none()
                .max_w(relative(0.5))
                .truncate()
                .text_color(aurora::tinta_2(cx))
                .child(answer.to_string()),
        )
        // Registers the id so tests can find it.
        .test_support();
    log_row(line)
}

#[cfg(test)]
mod tests {
    use wai_agent::{ChoiceKind, PermissionChoice};

    use super::{CardKeys, key_of};

    /// Return and Esc go to the first choice of their kind, a digit to each of the others; what
    /// does not work now shows nothing.
    #[test]
    fn a_choice_shows_the_key_that_answers_it() {
        use ChoiceKind::{AllowAlways, AllowOnce, RejectAlways, RejectOnce};
        let keys = |kinds: &[ChoiceKind], esc, digits| -> Vec<(String, String)> {
            let choice = |&kind| PermissionChoice {
                id: String::new(),
                name: String::new(),
                kind,
            };
            let options: Vec<_> = kinds.iter().map(choice).collect();
            (0..options.len())
                .map(|n| key_of(&options, n, CardKeys { esc, digits }).unwrap_or_default())
                .collect()
        };
        let says = |key: &str, tip: &str| (key.to_string(), tip.to_string());
        let none = says("", "");
        let kinds = [AllowOnce, AllowAlways, RejectOnce, RejectAlways, AllowOnce];
        assert_eq!(
            keys(&kinds, true, true),
            [
                says("↩", "Press Return or 1"),
                says("2", "Press 2"),
                says("Esc", "Press Esc or 3"),
                says("4", "Press 4"),
                says("5", "Press 5"),
            ]
        );
        // Text in the prompt box.
        assert_eq!(
            keys(&kinds[..3], true, false),
            [none.clone(), none.clone(), says("Esc", "Press Esc")]
        );
        assert_eq!(
            keys(&[AllowOnce, RejectOnce], false, false),
            [none.clone(), none.clone()]
        );
        let ten = keys(&[AllowAlways; 10], true, true);
        assert_eq!(ten[8..], [says("9", "Press 9"), none]);
    }
}
