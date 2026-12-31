//! Visual selectors rendered from the same artwork and colours as the portrait.
use super::{
    Editor,
    appearance::{Appearance, refraction},
};
use crate::appearance::{
    colors::{BOT_MATERIALS, BOT_TRIMS},
    fonts,
};
use crate::bots::{Bots, avatar::Thumbnails, model::Look};
use crate::{aurora, campo};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, slider::Slider, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

fn swatch(rgb_value: u32) -> Div {
    let tint = Hsla::from(rgb(rgb_value));
    let light = Hsla {
        l: (tint.l + 0.115).min(0.99),
        ..tint
    };
    let dark = Hsla {
        l: tint.l * 0.81,
        ..tint
    };
    div().size(px(30.)).rounded_full().bg(linear_gradient(
        158.,
        linear_color_stop(light, 0.),
        linear_color_stop(dark, 1.),
    ))
}

fn gaze(kind: usize, cx: &App) -> impl IntoElement + use<> {
    let ink = aurora::tinta(cx);
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let center = bounds.center();
            for side in [-1.0_f32, 1.] {
                let point_at = |x: f32, y: f32| center + point(px(x), px(y));
                if kind == 2 {
                    let x = side * 9.;
                    let mut path = PathBuilder::stroke(px(2.8));
                    path.move_to(point_at(x - 5., 3.));
                    path.cubic_bezier_to(
                        point_at(x + 5., 3.),
                        point_at(x - 5., -5.),
                        point_at(x + 5., -5.),
                    );
                    if let Ok(path) = path.build() {
                        w.paint_path(path, ink);
                    }
                } else {
                    let (tilt, dy, half, r) = match kind {
                        0 => (0.30, -2. * side, if side < 0. { 5. } else { 4. }, 3.),
                        1 => (0., 0., 4., 3.5),
                        3 => (0.25 * side, 0., 2.4, 3.),
                        _ => (-0.32, 2. * side, 4., 3.),
                    };
                    let at = |h: f32| point_at(side * 7. + tilt * h, dy + h);
                    let mut path = PathBuilder::stroke(px(r * 2.));
                    path.move_to(at(-half));
                    path.line_to(at(half));
                    if let Ok(path) = path.build() {
                        w.paint_path(path, ink);
                    }
                    for end in [-half, half] {
                        let circle = Bounds::new(
                            at(end) - point(px(r), px(r)),
                            size(px(2. * r), px(2. * r)),
                        );
                        w.paint_quad(fill(circle, ink).corner_radii(px(r)));
                    }
                }
            }
        },
    )
    .w(px(40.))
    .h(px(26.))
}

fn tiles<const N: usize>(
    title: &'static str,
    names: [&'static str; N],
    picked: u8,
    select: fn(&mut Look, u8),
    mut sample: impl FnMut(usize) -> AnyElement,
    cx: &Context<Bots>,
) -> Div {
    let size = match N {
        7 | 4 => 40.,
        _ => 55.,
    };
    let ring = aurora::ceu(cx);
    let normal = aurora::borda_forte(cx);
    let hover = aurora::vidro(cx);
    let row =
        h_flex()
            .gap(px(if N == 7 { 5. } else { 8. }))
            .children(names.into_iter().enumerate().map(|(i, label)| {
                let chosen = i == picked as usize;
                let framed = matches!(title, "Olhar" | "Borda" | "Acabamento");
                h_flex()
                    .id((title, i))
                    .role(Role::Button)
                    .tab_index(0)
                    .aria_label(label)
                    .aria_selected(chosen)
                    .relative()
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .h(px(size))
                    .rounded(px(10.))
                    .justify_center()
                    .border_1()
                    .border_color(if framed { normal } else { transparent_black() })
                    .when(framed, |el| el.bg(aurora::noite(cx)))
                    .when(chosen, |el| el.border_2().border_color(ring))
                    .hover(move |s| s.bg(hover))
                    .focus_visible(move |s| s.border_color(ring))
                    .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
                    .child(sample(i))
                    .when(chosen && title != "Acabamento", |el| {
                        el.child(
                            h_flex()
                                .absolute()
                                .right(px(2.))
                                .top(px(2.))
                                .size(px(13.))
                                .rounded_full()
                                .bg(aurora::noite(cx))
                                .justify_center()
                                .child(Icon::new(Lucide::Check).size(px(11.))),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Editor::Profile { draft, .. }) = &mut this.editor {
                            select(&mut draft.look, i as u8);
                            cx.notify();
                        }
                    }))
            }));
    v_flex()
        .flex_none()
        .gap(px(9.))
        .child(label(title, cx))
        .child(row)
}
fn label(text: &'static str, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 14.))
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}
pub(super) fn appearance_options(
    look: Look,
    style: &Appearance,
    thumbs: &mut Thumbnails,
    window: &mut Window,
    cx: &Context<Bots>,
) -> Div {
    let shapes = if look.satin {
        ["Capuz", "Leque", "Laço", "Pétala", "Sino"]
    } else {
        ["Gota", "Ondas", "Delta", "Almofada", "Diamante"]
    };
    let palette = if look.satin {
        [
            "Marfim",
            "Sálvia",
            "Névoa",
            "Rosa",
            "Lavanda",
            "Prata",
            "Champanhe",
        ]
    } else {
        [
            "Safira", "Violeta", "Jade", "Pêssego", "Prata", "Ciano", "Rosa",
        ]
    };
    let mut fields = v_flex()
        .gap(px(14.))
        .child(tiles(
            "Forma",
            shapes,
            look.shape,
            |l, i| l.shape = i,
            |i| {
                let shape = i as u8;
                let color = if shape == look.shape {
                    look.color
                } else {
                    shape
                };
                let bitmap = thumbs.get(
                    Look {
                        shape,
                        color,
                        ..look
                    },
                    window,
                );
                img(bitmap).size(px(49.)).into_any_element()
            },
            cx,
        ))
        .child(tiles(
            "Cor",
            palette,
            look.color,
            |l, i| l.color = i,
            |i| swatch(BOT_MATERIALS[look.satin as usize][i]).into_any_element(),
            cx,
        ))
        .child(tiles(
            "Olhar",
            ["Curioso", "Atento", "Sereno", "Concentrado", "Inclinado"],
            look.eyes,
            |l, i| l.eyes = i,
            |i| gaze(i, cx).into_any_element(),
            cx,
        ));
    if look.satin {
        let names = ["Fosco", "Cetim", "Perolado"];
        let finish = match look.finish {
            0 => 0,
            1 | 2 => 1,
            _ => 2,
        };
        fields = fields
            .child(tiles(
                "Acabamento",
                names,
                finish,
                |l, i| l.finish = [0, 2, 3][i as usize],
                |i| div().child(names[i]).into_any_element(),
                cx,
            ))
            .child(tiles(
                "Borda",
                ["Dourada", "Prateada", "Grafite", "Sem borda"],
                look.trim,
                |l, i| l.trim = i,
                |i| {
                    if i == 3 {
                        return div().child("Sem").into_any_element();
                    }
                    div()
                        .w(px(39.))
                        .h(px(13.))
                        .rounded_full()
                        .border_t(px(3.))
                        .border_color(rgb(BOT_TRIMS[i]))
                        .into_any_element()
                },
                cx,
            ));
    } else {
        fields = fields.child(
            v_flex()
                .gap_2()
                .border_t_1()
                .border_color(aurora::borda_forte(cx))
                .pt(px(15.))
                .child(label("Refração", cx))
                .child(
                    h_flex()
                        .gap_2()
                        .h(px(34.))
                        .child(
                            div()
                                .flex_1()
                                .child(Slider::new(&style.slider).accessibility_label("Refração")),
                        )
                        .child(
                            div()
                                .w(px(42.))
                                .text_right()
                                .text_color(aurora::tinta_2(cx))
                                .child(format!("{}%", refraction(look))),
                        ),
                ),
        );
    }
    fields
}

pub(super) fn material(satin: bool, cx: &Context<Bots>) -> Div {
    let hover = aurora::vidro(cx);
    h_flex()
        .flex_none()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(9.))
        .border_1()
        .border_color(aurora::borda(cx))
        .bg(campo::glass(cx))
        .children(["Vidro", "Cetim"].into_iter().enumerate().map(|(i, text)| {
            let selected = (i == 1) == satin;
            h_flex()
                .id(("material", i))
                .role(Role::Button)
                .tab_index(0)
                .aria_label(text)
                .aria_selected(selected)
                .cursor_pointer()
                .justify_center()
                .h(px(27.))
                .w(px(64.))
                .rounded(px(6.))
                .font_weight(FontWeight::MEDIUM)
                .when(selected, |el| el.bg(aurora::vidro_forte(cx)))
                .when(!selected, |el| {
                    el.text_color(aurora::nevoa(cx)).hover(move |s| s.bg(hover))
                })
                .child(text)
                .on_click(cx.listener(move |this, _, w, cx| this.choose_material(i == 1, w, cx)))
        }))
}
