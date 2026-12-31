//! The rows and the headings of what stands left of the sheet where it is not the sessions' list:
//! Home's, Settings' and Extensions'.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::fonts;
use crate::aurora;

/// Its width while it is folded to its icons.
pub(crate) const FOLDED: f32 = 58.;
/// The side of an icon's button in it.
pub(crate) const ICON: f32 = 38.;

/// A row that goes somewhere: `glyph`, then `label`, which gives way when there is no room. The
/// one that is `on` is filled. A caller adds what goes at its end.
pub(crate) fn row(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let (ring, ink) = (cx.theme().ring, aurora::tinta(cx));
    let hover = match on {
        true => aurora::selected(cx),
        false => aurora::hover_over(cx),
    };
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_selected(on)
        .tab_index(0)
        .flex_none()
        .w_full()
        .h(px(34.))
        .px(px(9.))
        .gap(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(transparent_black())
        .text_size(fonts::ui(cx, 13.))
        .text_color(if on { ink } else { aurora::tinta_2(cx) })
        .when(on, |el| {
            el.bg(aurora::selected(cx))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .cursor_pointer()
        .hover(move |el| el.bg(hover).text_color(ink))
        .focus_visible(move |el| el.border_color(ring))
        .child(glyph)
        .child(div().flex_1().min_w_0().truncate().child(label))
}

/// A row's 16 px icon.
pub(crate) fn glyph(icon: Lucide, on: bool, cx: &App) -> Icon {
    paint(Icon::new(icon), on, cx)
}

/// `icon`, of any kind, painted and sized as a row's.
pub(crate) fn paint<E: Styled>(icon: E, on: bool, cx: &App) -> E {
    let ink = match on {
        true => aurora::tinta(cx),
        false => aurora::nevoa(cx),
    };
    icon.flex_none().size(px(16.)).text_color(ink)
}

/// What a row says at its end, in muted ink.
pub(crate) fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::NORMAL)
        .text_color(aurora::nevoa(cx))
        .child(text.into())
}

/// The name of a group of rows, over them.
pub(crate) fn heading(label: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(24.))
        .mt(px(16.))
        .mb(px(2.))
        .px(px(10.))
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::nevoa(cx))
        .child(label.into())
}
