//! Toasts: a tone icon, a semibold title, the detail under it and at most one button under both.
//! `brasa` is only for a session that needs the user. The newest shows alone, with a count of the
//! ones behind it; the pointer over it brings them all out in a column, none over another.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Theme, WindowExt as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::colors::Palette;
use crate::appearance::fonts;
use crate::campo;

/// How many toasts show at rest, and under the pointer.
const AT_REST: usize = 1;
const UNDER_THE_POINTER: usize = 8;

/// The card's padding; its hairline is 1 px more.
const PADDING: f32 = 14.;

type Action = Rc<dyn Fn(&mut Notification, &mut Window, &mut Context<Notification>) -> Button>;

/// A toast to come: `window.push_notification` takes it as it is.
pub(crate) struct Toast {
    icon: Lucide,
    color: Hsla,
    title: SharedString,
    message: Option<SharedString>,
    action: Option<Action>,
    autohide: bool,
}

fn make(icon: Lucide, color: Hsla, title: impl Into<SharedString>) -> Toast {
    Toast {
        icon,
        color,
        title: title.into(),
        message: None,
        action: None,
        autohide: true,
    }
}

/// A session needs the user. It stays until closed.
pub(crate) fn needs_you(title: impl Into<SharedString>, cx: &App) -> Toast {
    make(Lucide::Hand, Palette::global(cx).brasa, title).autohide(false)
}

/// A warning that waits on nothing.
pub(crate) fn warn(title: impl Into<SharedString>, cx: &App) -> Toast {
    make(Lucide::TriangleAlert, Palette::global(cx).ambar, title)
}

/// Something failed. It stays until closed.
pub(crate) fn fail(title: impl Into<SharedString>, cx: &App) -> Toast {
    make(Lucide::CircleX, Palette::global(cx).erro, title).autohide(false)
}

pub(crate) fn done(title: impl Into<SharedString>, cx: &App) -> Toast {
    make(Lucide::CircleCheck, Palette::global(cx).ok, title)
}

pub(crate) fn info(title: impl Into<SharedString>, cx: &App) -> Toast {
    make(Lucide::Info, Palette::global(cx).ceu, title)
}

impl Toast {
    /// The detail under the title.
    pub(crate) fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Whether it closes by itself, 5 s after it appears.
    pub(crate) fn autohide(mut self, autohide: bool) -> Self {
        self.autohide = autohide;
        self
    }

    /// A button under the words, a `campo::button`. The toast then stays until closed.
    pub(crate) fn below(
        mut self,
        button: impl Fn(&mut Notification, &mut Window, &mut Context<Notification>) -> Button + 'static,
    ) -> Self {
        self.action = Some(Rc::new(button));
        self.autohide(false)
    }
}

impl From<Toast> for Notification {
    fn from(toast: Toast) -> Self {
        let Toast {
            icon,
            color,
            title,
            message,
            action,
            autohide,
        } = toast;
        let words: SharedString = match &message {
            Some(message) => format!("{title}. {message}").into(),
            None => title.clone(),
        };
        Notification::new()
            .rounded(px(16.))
            .p(px(PADDING))
            .autohide(autohide)
            .content(move |note, window, cx| {
                let button = action
                    .as_ref()
                    .map(|build| campo::button(build(note, window, cx), cx));
                let more = match cx.theme().notification.max_items {
                    AT_REST => window.notifications(cx).len().saturating_sub(AT_REST),
                    _ => 0,
                };
                let p = Palette::global(cx);
                let heading = div()
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.tinta)
                    // The count, or the close button under the pointer, sits at its right.
                    .pr(px(24.))
                    // Over a detail it is a name, which may be cut; alone it is all there is.
                    .when(message.is_some(), |el| el.line_clamp(2).text_ellipsis())
                    .child(title.clone());
                let detail = message.clone().map(|message| {
                    div()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(p.tinta_2)
                        .child(message)
                });
                let count = (more > 0).then(|| {
                    let said = format!("{more} more");
                    div()
                        .id("toast-more")
                        .absolute()
                        .top_0()
                        .right_0()
                        .h(px(18.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .rounded(px(super::TAG_RADIUS))
                        .bg(p.vidro_forte)
                        .text_size(fonts::ui(cx, 11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.nevoa)
                        .aria_label(said)
                        .test_support()
                        .child(format!("+{more}"))
                });
                h_flex()
                    .id("toast-words")
                    .aria_label(words.clone())
                    .test_support()
                    .relative()
                    .w_full()
                    .items_start()
                    .gap(px(8.))
                    .child(place(cx.entity_id()))
                    .child(
                        Icon::new(icon)
                            .with_size(px(16.))
                            .flex_none()
                            .mt(px(1.))
                            .text_color(color),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(heading)
                            .children(detail)
                            .children(button.map(|b| h_flex().pt(px(8.)).child(b))),
                    )
                    .children(count)
                    .into_any_element()
            })
    }
}

/// One window's toasts: where each was drawn last, and whether the pointer has them all out.
#[derive(Default)]
struct Column {
    drawn: Vec<(EntityId, Bounds<Pixels>)>,
    out: bool,
}

impl Column {
    fn shown(&self) -> usize {
        match self.out {
            true => UNDER_THE_POINTER,
            false => AT_REST,
        }
    }
}

#[derive(Default)]
struct Columns(HashMap<WindowId, Column>);

impl Global for Columns {}

fn column<'a>(window: &Window, cx: &'a mut App) -> &'a mut Column {
    let id = window.window_handle().window_id();
    cx.default_global::<Columns>().0.entry(id).or_default()
}

/// Lays out this window's toasts: their corner, their width and their margins (top, right). Call
/// it in every render of the window's view: the theme holds these for the whole app, so each
/// window sets its own just before its toasts draw. It never goes through `Theme::update`, which
/// redraws every window: two windows laid out differently would redraw each other forever.
pub(crate) fn lay_out(
    corner: Anchor,
    width: Pixels,
    (top, right): (Pixels, Pixels),
    window: &mut Window,
    cx: &mut App,
) {
    if window.notifications(cx).is_empty() {
        // The last one may go under the pointer, with nothing left to see it leave.
        *column(window, cx) = Column::default();
    }
    let shown = column(window, cx).shown();
    let toasts = &mut Theme::global_mut(cx).notification;
    toasts.placement = corner;
    toasts.width = width;
    toasts.margins.top = top;
    toasts.margins.right = right;
    toasts.max_items = shown;
}

/// Under a toast's words: keeps where its card is, and follows the pointer.
fn place(toast: EntityId) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let drawn = &mut column(window, cx).drawn;
            drawn.retain(|(id, _)| *id != toast);
            drawn.push((toast, bounds.dilate(px(PADDING + 1.))));
        },
        |_, _, window, _| {
            window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    spread(e.position, window, cx);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// Every toast shows while the pointer is over them (the list then lays them out in a column),
/// else the newest alone.
fn spread(at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let toasts = window.notifications(cx);
    let column = column(window, cx);
    (column.drawn).retain(|(id, _)| toasts.iter().any(|t| t.entity_id() == *id));
    let over = (toasts.iter().rev().take(column.shown()))
        .filter_map(|t| column.drawn.iter().find(|(id, _)| *id == t.entity_id()))
        .map(|(_, bounds)| *bounds)
        .reduce(|a, b| a.union(&b))
        .is_some_and(|all| all.contains(&at));
    if over != column.out {
        column.out = over;
        window.refresh();
    }
}
