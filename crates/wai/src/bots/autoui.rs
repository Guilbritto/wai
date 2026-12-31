//! Small pieces of the automation screens after WAI-V4.html: `.chip`, `.btn`, `.tg`, `.seg`,
//! `.tok`, `.hint` and the sub-header `.ih`. Prototype tokens map to palette roles: `--tx2`
//! is `nevoa`, `--tx3` is `nevoa_2`, `--tx4` is `nevoa_2` dimmed.
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::motion;
use crate::{appearance::fonts, aurora as a};

/// `--tx2`: secondary text.
pub(super) fn tx2(cx: &App) -> Hsla {
    a::nevoa(cx)
}
/// `--tx3`: dim text.
pub(super) fn tx3(cx: &App) -> Hsla {
    a::nevoa_2(cx)
}
/// `--tx4`: the faintest text and the arrows between the parts of a sentence.
pub(super) fn tx4(cx: &App) -> Hsla {
    a::nevoa_2(cx).opacity(0.62)
}

/// The colour of a chip.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Plain,
    Ok,
    Err,
    Info,
    Ghost,
}

/// `.chip`: 20 px, 6 px corners, 11 px semibold.
pub(super) fn chip(
    text: impl Into<SharedString>,
    icon: Option<Lucide>,
    tone: Tone,
    cx: &App,
) -> Div {
    let (fg, bg, glyph) = match tone {
        Tone::Plain => (tx2(cx), a::vidro(cx), tx2(cx)),
        Tone::Ok => (tx2(cx), a::vidro(cx), a::ok(cx)),
        Tone::Err => (a::erro(cx), a::erro(cx).opacity(0.14), a::erro(cx)),
        Tone::Info => (a::ceu(cx), a::boreal(cx).opacity(0.14), a::ceu(cx)),
        Tone::Ghost => (tx2(cx), transparent_black(), tx2(cx)),
    };
    h_flex()
        .flex_none()
        .h(px(20.))
        .px(px(7.))
        .gap(px(5.))
        .rounded(px(6.))
        .bg(bg)
        .when(tone == Tone::Ghost, |d| {
            d.border_1().border_color(a::borda_forte(cx))
        })
        .text_size(fonts::ui(cx, 11.))
        .font_weight(if tone == Tone::Ghost {
            FontWeight::NORMAL
        } else {
            FontWeight::SEMIBOLD
        })
        .text_color(fg)
        .whitespace_nowrap()
        .when_some(icon, |d, i| {
            let el = Icon::new(i).size(px(12.)).text_color(glyph);
            if i == Lucide::LoaderCircle && !motion::reduced() {
                d.child(el.with_animation(
                    "chip-spin",
                    Animation::new(Duration::from_millis(900)).repeat(),
                    |icon, t| icon.transform(Transformation::rotate(percentage(t))),
                ))
            } else {
                d.child(el)
            }
        })
        .child(text.into())
}

/// The kinds of `.btn`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    Primary,
    Ghost,
    Danger,
}

/// `.btn` (28 px) and `.btn.sm` (26 px): icon, label.
pub(super) fn btn(
    id: impl Into<ElementId>,
    icon: Option<Lucide>,
    label: &str,
    kind: Kind,
    small: bool,
    cx: &App,
) -> Stateful<Div> {
    let (fg, bg, hover, border) = match kind {
        Kind::Plain => (
            a::tinta(cx),
            a::vidro(cx),
            a::vidro_forte(cx),
            a::borda_forte(cx),
        ),
        Kind::Primary => (
            a::on_boreal(cx),
            a::boreal(cx),
            a::boreal(cx).opacity(0.88),
            transparent_black(),
        ),
        Kind::Ghost => (
            tx2(cx),
            transparent_black(),
            a::vidro(cx),
            transparent_black(),
        ),
        Kind::Danger => (
            a::erro(cx),
            transparent_black(),
            a::vidro(cx),
            transparent_black(),
        ),
    };
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .justify_center()
        .h(px(if small { 26. } else { 28. }))
        .px(px(if small { 9. } else { 11. }))
        .gap(px(6.))
        .rounded(px(if small { 7. } else { 8. }))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_size(fonts::ui(cx, if small { 12. } else { 13. }))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .when_some(icon, |d, i| {
            d.child(
                Icon::new(i)
                    .size(px(if small { 13. } else { 14. }))
                    .text_color(fg),
            )
        })
        .child(label.to_owned())
}

fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let hue = if (from.h - to.h).abs() > 0.5 {
        // The shorter way round the hue circle.
        let (a, b) = if from.h < to.h {
            (from.h + 1., to.h)
        } else {
            (from.h, to.h + 1.)
        };
        lerp(a, b).rem_euclid(1.)
    } else {
        lerp(from.h, to.h)
    };
    hsla(
        hue,
        lerp(from.s, to.s),
        lerp(from.l, to.l),
        lerp(from.a, to.a),
    )
}

/// `.tg`: 30×18, the knob slides 180 ms with `--ease` when `slide` is set (it just changed).
pub(super) fn toggle(
    id: impl Into<ElementId>,
    key: u64,
    on: bool,
    slide: bool,
    cx: &App,
) -> Stateful<Div> {
    let (off_bg, on_bg) = (a::vidro_forte(cx), a::boreal(cx));
    let (off_knob, on_knob) = (a::tinta_2(cx), a::on_boreal(cx));
    let span = Duration::from_millis(180);
    let knob = div().absolute().top(px(3.)).size(px(12.)).rounded_full();
    let track = div()
        .relative()
        .size_full()
        .rounded(px(9.))
        .bg(if on { on_bg } else { off_bg });
    let inner: AnyElement = if slide && !motion::reduced() {
        let key = key * 2 + u64::from(on);
        track
            .child(knob.with_animation(
                ElementId::NamedInteger("tg-knob".into(), key),
                Animation::new(span).with_easing(motion::ease),
                move |k, t| {
                    let t = if on { t } else { 1. - t };
                    k.left(px(3. + 12. * t)).bg(mix(off_knob, on_knob, t))
                },
            ))
            .with_animation(
                ElementId::NamedInteger("tg-track".into(), key),
                Animation::new(span).with_easing(motion::ease),
                move |tr, t| {
                    let t = if on { t } else { 1. - t };
                    tr.bg(mix(off_bg, on_bg, t))
                },
            )
            .into_any_element()
    } else {
        track
            .child(
                knob.left(px(if on { 15. } else { 3. }))
                    .bg(if on { on_knob } else { off_knob }),
            )
            .into_any_element()
    };
    div()
        .id(id)
        .role(Role::Switch)
        .cursor_pointer()
        .flex_none()
        .w(px(30.))
        .h(px(18.))
        .child(inner)
}

/// `.seg`: the pill that holds `seg_btn`s.
pub(super) fn seg(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(a::vidro(cx))
}

/// A button of `.seg`: 24 px, 6 px corners, the chosen one raised.
pub(super) fn seg_btn(
    id: impl Into<ElementId>,
    icon: Option<Lucide>,
    label: &str,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let hover = a::tinta(cx);
    h_flex()
        .id(id)
        .role(Role::Button)
        .cursor_pointer()
        .h(px(24.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(6.))
        .border_1()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .when(on, |d| {
            d.bg(a::vidro_forte(cx))
                .text_color(a::tinta(cx))
                .border_color(a::borda_forte(cx))
        })
        .when(!on, |d| {
            d.text_color(tx2(cx))
                .border_color(transparent_black())
                .hover(move |s| s.text_color(hover))
        })
        .when_some(icon, |d, i| {
            d.child(
                Icon::new(i)
                    .size(px(13.))
                    .text_color(if on { a::tinta(cx) } else { tx2(cx) }),
            )
        })
        .child(label.to_owned())
}

/// `.tok`: a clickable piece of a sentence; `chosen` is `.tok.c`.
pub(super) fn tok(id: impl Into<ElementId>, chosen: bool, cx: &App) -> Stateful<Div> {
    let hover = tx3(cx);
    h_flex()
        .id(id)
        .role(Role::Button)
        .cursor_pointer()
        .flex_none()
        .h(px(28.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(a::borda_forte(cx))
        .bg(if chosen {
            a::vidro_forte(cx)
        } else {
            a::vidro(cx)
        })
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(a::tinta(cx))
        .whitespace_nowrap()
        .hover(move |s| s.border_color(hover))
}

/// A small icon in the colour of `tx2`.
pub(super) fn glyph(icon: Lucide, size: f32, color: Hsla) -> Icon {
    Icon::new(icon).size(px(size)).text_color(color)
}

/// `.hint`: 12 px, dim, 1.5 line height.
pub(super) fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .mt(px(6.))
        .text_size(fonts::ui(cx, 12.))
        .line_height(relative(1.5))
        .text_color(tx3(cx))
        .child(text.into())
}

/// `.ih`: the sub-header of the editor and of the runs: 53 px with its hairline.
pub(super) fn sub_header(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(53.))
        .px(px(28.))
        .gap(px(10.))
        .border_b_1()
        .border_color(a::borda(cx))
        .bg(a::noite(cx))
}

/// The leader between a label and its figure in the receipt (`.ln2 .fill`).
pub(super) fn leader(cx: &App) -> Div {
    div()
        .flex_1()
        .h(px(1.))
        .mb(px(7.))
        .self_end()
        .border_b_1()
        .border_dashed()
        .border_color(tx4(cx))
}
