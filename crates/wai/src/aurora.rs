//! The wai look: its palette roles, the window's frame and sheet, and the shared card, chip and
//! button helpers.
//! The design system and the rules for new UI: docs/design-system.md.

use std::rc::Rc;

use crate::appearance::colors::Palette;
use crate::appearance::fonts;
use crate::campo::{RADIUS, TAG_RADIUS};
use gpui_kit::base::{ResizeHandleRenderer, ResizeHandleState};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Axis, BoxShadow, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Pixels, StyleRefinement, Styled, canvas, div, point, px,
};

/// The content's sheet.
pub(crate) fn noite(cx: &App) -> Hsla {
    Palette::global(cx).noite
}
/// Popovers, dialogs, menus.
pub(crate) fn noite_2(cx: &App) -> Hsla {
    Palette::global(cx).noite_2
}
/// Primary: the filled button, a drop target.
pub(crate) fn boreal(cx: &App) -> Hsla {
    Palette::global(cx).boreal
}
/// The accent: info, links, "working".
pub(crate) fn ceu(cx: &App) -> Hsla {
    Palette::global(cx).ceu
}
/// What needs the user.
pub(crate) fn brasa(cx: &App) -> Hsla {
    Palette::global(cx).brasa
}
/// Warning.
pub(crate) fn ambar(cx: &App) -> Hsla {
    Palette::global(cx).ambar
}
/// A warning's words.
pub(crate) fn ambar_text(cx: &App) -> Hsla {
    Palette::global(cx).ambar_text
}
/// What a warning's words sit on.
pub(crate) fn ambar_fill(cx: &App) -> Hsla {
    Palette::global(cx).ambar_fill
}
pub(crate) fn erro(cx: &App) -> Hsla {
    Palette::global(cx).erro
}
/// Text.
pub(crate) fn tinta(cx: &App) -> Hsla {
    Palette::global(cx).tinta
}
/// Secondary text.
pub(crate) fn tinta_2(cx: &App) -> Hsla {
    Palette::global(cx).tinta_2
}
/// Muted text.
pub(crate) fn nevoa(cx: &App) -> Hsla {
    Palette::global(cx).nevoa
}
/// Marks beside words: a chevron, a bullet. Never words: a theme may make it too weak to read.
pub(crate) fn nevoa_2(cx: &App) -> Hsla {
    Palette::global(cx).nevoa_2
}
/// A step that finished.
pub(crate) fn ok(cx: &App) -> Hsla {
    Palette::global(cx).ok
}
/// Hover, chips, inputs.
pub(crate) fn vidro(cx: &App) -> Hsla {
    Palette::global(cx).vidro
}
pub(crate) fn vidro_forte(cx: &App) -> Hsla {
    Palette::global(cx).vidro_forte
}
pub(crate) fn borda(cx: &App) -> Hsla {
    Palette::global(cx).borda
}
pub(crate) fn borda_forte(cx: &App) -> Hsla {
    Palette::global(cx).borda_forte
}
/// Text on a filled `boreal` button.
pub(crate) fn on_boreal(cx: &App) -> Hsla {
    Palette::global(cx).on_boreal
}
/// `brasa` as text.
pub(crate) fn brasa_text(cx: &App) -> Hsla {
    Palette::global(cx).brasa_text
}
/// The tile colours, with no meaning of their own: monograms and group swatches.
pub(crate) fn tile_indigo(cx: &App) -> Hsla {
    Palette::global(cx).tile_indigo
}
pub(crate) fn tile_teal(cx: &App) -> Hsla {
    Palette::global(cx).tile_teal
}
pub(crate) fn tile_purple(cx: &App) -> Hsla {
    Palette::global(cx).tile_purple
}
pub(crate) fn tile_pink(cx: &App) -> Hsla {
    Palette::global(cx).tile_pink
}

/// The ink of a drop shadow.
pub(crate) fn shadow(cx: &App) -> Hsla {
    Palette::global(cx).shadow
}

/// The window's frame: one flat ground under the list, the toolbar, the inspector
/// and the status bar. Opaque, also when a theme's `glass` is translucent.
pub(crate) fn frame(cx: &App) -> Hsla {
    noite(cx).blend(Palette::global(cx).glass)
}

/// The selected row or tab: a plain fill. The theme's `sidebar.accent`, because gpui-component
/// cuts `list.active` to 20% alpha, which hides an opaque one.
pub(crate) fn selected(cx: &App) -> Hsla {
    cx.theme().sidebar_accent
}

/// The hover of a control that has a fill of its own (a toolbar button on its capsule): a little
/// ink over it, so it always moves away from the ground. `list_hover` may be opaque and lighter
/// than the control's own fill.
pub(crate) fn hover_over(cx: &App) -> Hsla {
    tinta(cx).opacity(0.08)
}

/// The sheet's corner radius.
pub(crate) const SHEET_RADIUS: f32 = 12.;

/// The content's sheet: the one raised surface on the frame. gpui clips children to a rectangle,
/// so the frame's colour is painted back over the four corners, whatever the content draws there.
/// A theme that paints the frame and the sheet alike gets a hairline between them.
pub(crate) fn sheet(content: impl IntoElement, cx: &App) -> Div {
    let frame = frame(cx);
    let flat = (frame.l - noite(cx).l).abs() < 0.015;
    let corners = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let r = px(SHEET_RADIUS);
            // A quarter circle's Bezier control points, measured from the corner.
            let near = r * (1. - 0.552_284_8);
            for (corner, x, y) in [
                (bounds.origin, 1., 1.),
                (bounds.top_right(), -1., 1.),
                (bounds.bottom_left(), 1., -1.),
                (bounds.bottom_right(), -1., -1.),
            ] {
                let at = |dx: Pixels, dy: Pixels| corner + point(dx * x, dy * y);
                let mut path = PathBuilder::fill();
                path.move_to(corner);
                path.line_to(at(r, px(0.)));
                path.cubic_bezier_to(at(px(0.), r), at(near, px(0.)), at(px(0.), near));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, frame);
                }
            }
        },
    )
    .absolute()
    .inset_0();
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .rounded(px(SHEET_RADIUS))
        .bg(noite(cx))
        .when(flat, |el| el.border_1().border_color(borda(cx)))
        .child(content)
        .child(corners)
}

/// A surface over the sheet: a tool's panel, a session's card. The raised colour, the sheet's
/// corners, a hairline ring and a soft shadow. What it holds keeps clear of the corners: gpui
/// clips children to a rectangle.
pub(crate) fn float(cx: &App) -> Div {
    let ring = BoxShadow::new(px(0.), px(0.), borda(cx)).spread_radius(px(1.));
    let drop = BoxShadow::new(px(0.), px(18.), shadow(cx))
        .blur_radius(px(48.))
        .spread_radius(px(-12.));
    div()
        .rounded(px(SHEET_RADIUS))
        .bg(noite(cx).blend(noite_2(cx)))
        .shadow(vec![ring, drop])
}

/// The header strip of an extension's pane and the browser's, in line with a split session's:
/// 40 px, no rule.
pub(crate) fn pane_bar() -> Div {
    h_flex().flex_none().h(px(40.)).pl_3().pr(px(8.)).gap_2()
}

/// A chip (`.chip`): a control's corners, glass.
pub(crate) fn pill(cx: &App) -> Div {
    h_flex()
        .h(px(26.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(RADIUS))
        .bg(vidro(cx))
        .border_1()
        .border_color(borda(cx))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tinta_2(cx))
}

/// "Coming soon": a grey tag, since it warns of nothing.
pub(crate) fn soon(cx: &App) -> Div {
    div()
        .px(px(8.))
        .py(px(2.))
        .rounded(px(TAG_RADIUS))
        .bg(vidro_forte(cx))
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(nevoa(cx))
        .child("Coming soon")
}

/// A selectable chip for tabs and rows (`.janela-aba`): the selected one is a plain fill. The
/// caller sets size and radius.
pub(crate) fn tab(active: bool, cx: &App) -> Div {
    let base = h_flex()
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .cursor_pointer();
    // The selected row is a plain fill, no border (Apple sidebar selection).
    if active {
        base.bg(selected(cx)).text_color(tinta(cx))
    } else {
        base.text_color(nevoa(cx))
            .hover(|el| el.bg(cx.theme().list_hover))
    }
}

/// A tab of the editor or the terminal: 26 px, `selected` when active, `list_hover` under the
/// pointer. The caller adds padding.
pub(crate) fn capsule_tab(active: bool, cx: &App) -> Div {
    let base = h_flex()
        .h(px(26.))
        .rounded(px(RADIUS))
        .text_size(fonts::ui(cx, 12.))
        .cursor_pointer();
    match active {
        true => base.bg(selected(cx)).text_color(tinta(cx)),
        false => {
            let hover = cx.theme().list_hover;
            base.text_color(nevoa(cx)).hover(move |el| el.bg(hover))
        }
    }
}

/// R89: a pane's drop zone while a session is dragged over it: `boreal` at 16% in a `boreal`
/// 45% border, in the sheet's corners.
pub(crate) fn drop_target(style: StyleRefinement, cx: &App) -> StyleRefinement {
    style
        .bg(boreal(cx).alpha(0.16))
        .border_1()
        .border_color(boreal(cx).alpha(0.45))
        .rounded(px(SHEET_RADIUS))
}

/// `button` filled with `fill`, `hover` under the pointer and pressed, `text` for its label and
/// icon. A gpui-component custom variant draws its color at 20% (`mix_oklab(transparent, 0.2)`),
/// so the fill is also set over it; hover and press keep the variant's.
pub(crate) fn filled(button: Button, fill: Hsla, hover: Hsla, text: Hsla, cx: &App) -> Button {
    let colors = ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(text)
        .hover(hover)
        .active(hover);
    button.custom(colors).bg(fill)
}

/// Resize handles draw nothing at rest (a pane's hairline is the divider) and a
/// `drag_border` line while hovered or dragged. gpui-component's own renderer paints a
/// `theme.border` hairline at rest.
pub(crate) fn handle() -> ResizeHandleRenderer {
    Rc::new(|handle, _, cx| {
        let line = div()
            .flex_none()
            .when(handle.state() != ResizeHandleState::Idle, |el| {
                el.bg(cx.theme().drag_border)
            });
        let line = match handle.axis() {
            Axis::Horizontal => line.w(px(1.)).h_full(),
            Axis::Vertical => line.h(px(1.)).w_full(),
        };
        Some(line.into_any_element())
    })
}

/// `c` as 0xRRGGBBAA, each channel rounded to a byte: a color parsed from the theme file and the
/// same one built here may differ in the last float bits.
#[cfg(test)]
pub(crate) fn hex(c: Hsla) -> u32 {
    let c = gpui_kit::Rgba::from(c);
    [c.r, c.g, c.b, c.a]
        .into_iter()
        .fold(0, |acc, v| acc << 8 | (v * 255.).round() as u32)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use wai_settings::{Settings, ThemeChoice, ThemeSettings};

    use super::*;
    use crate::app;

    #[gpui_kit::test]
    fn titanium_is_the_default_dark_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            app::init(&Settings::default(), cx);
            let theme = cx.theme();
            assert_eq!(theme.theme_name(), "wai Titanium");
            assert_eq!(hex(theme.background), hex(noite(cx)));
            assert_eq!(hex(theme.primary), hex(boreal(cx)));
            assert_eq!(hex(theme.ring), 0xa8cbf5ff);
            // Keys the theme file misspells are skipped silently (Default Dark's own
            // `link.foreground` and `drag_border` are).
            assert_eq!(hex(theme.link), hex(ceu(cx)));
            assert_eq!(hex(theme.drag_border), hex(ceu(cx)));
        });
    }

    #[gpui_kit::test]
    fn light_theme_is_titanium_light(cx: &mut TestAppContext) {
        let settings = Settings {
            theme: ThemeSettings {
                mode: ThemeChoice::Light,
                ..Default::default()
            },
            ..Default::default()
        };
        cx.update(|cx| {
            app::init(&settings, cx);
            assert_eq!(cx.theme().theme_name(), "wai Titanium Light");
            assert_eq!(hex(cx.theme().background), 0xf8fafcff);
        });
    }
}
