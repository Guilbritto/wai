//! The star chart of WAI-V4.html (`emptyCross` and `cruzeiro`): the Southern Cross, empty on
//! `#entrada` and with the team on its stars on `#tripulacao`. Lines, grid and stars are drawn on
//! a canvas; names, faces and badges are elements over it.
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::cards::serif;
use super::i18n;
use super::{Bots, Page};
use crate::{appearance::fonts, aurora as a};

/// The prototype's `rng(seed)`: a Park-Miller generator, so the sky is the same as the mock-up's.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        let x = (seed * 9301 + 49297) % 2_147_483_647;
        Self(if x == 0 { 1 } else { x })
    }
    fn next(&mut self) -> f32 {
        self.0 = (self.0 * 16807) % 2_147_483_647;
        self.0 as f32 / 2_147_483_647.
    }
}

/// A star of the cross: J2000 offset in degrees, the disc's size and its names.
struct Slot {
    x: f32,
    y: f32,
    size: f32,
    name: &'static str,
    reference: &'static str,
}

/// Acrux, Mimosa, Pálida, Gacrux, Intrometida: the bots in the order of the roster.
const SLOTS: [Slot; 5] = [
    Slot {
        x: 0.385,
        y: 3.099,
        size: 76.,
        name: "Acrux",
        reference: "Acrux · α Crucis",
    },
    Slot {
        x: -2.236,
        y: -0.311,
        size: 58.,
        name: "Mimosa",
        reference: "Mimosa · β Crucis",
    },
    Slot {
        x: 1.927,
        y: -1.251,
        size: 52.,
        name: "Pálida",
        reference: "Pálida · δ Crucis",
    },
    Slot {
        x: -0.158,
        y: -2.887,
        size: 56.,
        name: "Gacrux",
        reference: "Gacrux · γ Crucis",
    },
    Slot {
        x: 1.067,
        y: 0.401,
        size: 44.,
        name: "Intrometida",
        reference: "Intrometida · ε Crucis",
    },
];

type P2 = (f32, f32);

fn at(origin: Point<Pixels>, p: P2) -> Point<Pixels> {
    origin + point(px(p.0), px(p.1))
}

fn stroke(window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, color: Hsla) {
    let mut path = PathBuilder::stroke(px(1.));
    path.move_to(from);
    path.line_to(to);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// A line broken into `dash` and `gap` pieces, as `stroke-dasharray`.
fn dashed(
    window: &mut Window,
    from: P2,
    to: P2,
    dash: f32,
    gap: f32,
    origin: Point<Pixels>,
    color: Hsla,
) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = dx.hypot(dy);
    if len < 1. {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    let mut t = 0.;
    while t < len {
        let e = (t + dash).min(len);
        stroke(
            window,
            at(origin, (from.0 + ux * t, from.1 + uy * t)),
            at(origin, (from.0 + ux * e, from.1 + uy * e)),
            color,
        );
        t += dash + gap;
    }
}

fn dot(window: &mut Window, origin: Point<Pixels>, c: P2, r: f32, color: Hsla) {
    let b = Bounds::new(at(origin, (c.0 - r, c.1 - r)), size(px(r * 2.), px(r * 2.)));
    window.paint_quad(fill(b, color).corner_radii(px(r)));
}

fn polygon(window: &mut Window, origin: Point<Pixels>, c: P2, rx: f32, ry: f32, color: Hsla) {
    let mut path = PathBuilder::fill();
    for i in 0..48 {
        let t = i as f32 / 48. * std::f32::consts::TAU;
        let p = at(origin, (c.0 + rx * t.cos(), c.1 + ry * t.sin()));
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Where a label sits: `left` of the point, anchored at its right edge, or to the right.
fn label(text: impl Into<SharedString>, x: f32, y: f32, left: bool, cx: &App) -> Div {
    let el = div()
        .absolute()
        .top(px(y - 11.))
        .whitespace_nowrap()
        .font_family(serif(cx))
        .italic()
        .text_size(fonts::ui(cx, 12.))
        .text_color(a::nevoa_2(cx))
        .child(text.into());
    if left {
        el.right(px(0.))
            .mr(px(0.))
            .left(px(x - 160.))
            .w(px(160.))
            .text_right()
    } else {
        el.left(px(x))
    }
}

/// The empty Southern Cross of `#entrada`, with the slot of the first bot as a button.
pub(super) fn empty_cross(on_slot: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> Div {
    let (w, h, k) = (300., 250., 30.);
    let xy = |s: &Slot| (150. + (s.x + 0.1545) * k, 125. + (s.y - 0.106) * k);
    let discs = [&SLOTS[0], &SLOTS[3], &SLOTS[1], &SLOTS[2], &SLOTS[4]];
    // Acrux, Gacrux, Mimosa, Pálida, Intrometida with the sizes of the empty chart.
    let sizes = [56., 32., 32., 26., 20.];
    let pts = discs
        .iter()
        .zip(sizes)
        .map(|(s, size)| (xy(s), size / 2., s.name))
        .collect::<Vec<_>>();
    let mut rng = Rng::new(61);
    let mut stars = Vec::new();
    for _ in 0..54 {
        let (x, y, r, op) = (
            rng.next() * w,
            rng.next() * h,
            rng.next() * 0.6 + 0.3,
            rng.next() * 0.3 + 0.1,
        );
        if pts
            .iter()
            .any(|(p, pr, _)| (x - p.0).hypot(y - p.1) < pr + 16.)
        {
            continue;
        }
        stars.push((x, y, r, op));
    }
    let seg = |from: usize, to: usize| {
        let (a, b) = (&pts[from], &pts[to]);
        let (dx, dy) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
        let len = dx.hypot(dy);
        let (ux, uy) = (dx / len, dy / len);
        (
            (a.0.0 + ux * (a.1 + 7.), a.0.1 + uy * (a.1 + 7.)),
            (b.0.0 - ux * (b.1 + 7.), b.0.1 - uy * (b.1 + 7.)),
        )
    };
    let lines = [seg(1, 0), seg(2, 3)];
    let ink = a::tinta(cx);
    let ring = a::nevoa_2(cx);
    let sky = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let o = bounds.origin;
            for &(x, y, r, op) in &stars {
                dot(window, o, (x, y), r, ink.opacity(op));
            }
            for (from, to) in lines {
                dashed(window, from, to, 3., 4., o, ink.opacity(0.22));
            }
        },
    )
    .absolute()
    .size_full();
    let acrux = pts[0].0;
    let mut chart = div().relative().w(px(w)).h(px(h)).flex_none().child(sky);
    for (i, (p, r, name)) in pts.iter().enumerate() {
        if i == 0 {
            chart = chart.child(label(*name, p.0 + r + 10., p.1 + 4. - 4. + 4., false, cx));
            continue;
        }
        let left = *name == "Mimosa";
        chart = chart
            .child(
                div()
                    .absolute()
                    .left(px(p.0 - r))
                    .top(px(p.1 - r))
                    .size(px(r * 2.))
                    .rounded_full()
                    .border_1()
                    .border_dashed()
                    .border_color(ring.opacity(0.7)),
            )
            .child(label(
                *name,
                if left { p.0 - r - 8. } else { p.0 + r + 8. },
                p.1 + 4. - 4. + 4.,
                left,
                cx,
            ));
    }
    let (hover, strong, quiet) = (a::vidro(cx), a::tinta_2(cx), a::nevoa_2(cx));
    chart.child(
        div()
            .id("first-slot")
            .absolute()
            .left(px(acrux.0 - 28.))
            .top(px(acrux.1 - 28.))
            .size(px(56.))
            .rounded_full()
            .border_1()
            .border_dashed()
            .border_color(quiet)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(a::nevoa(cx))
            .hover(move |s| s.border_color(strong).bg(hover).text_color(ink))
            .tooltip(|window, cx| {
                gpui_kit::component::tooltip::Tooltip::new("Contratar o primeiro bot")
                    .build(window, cx)
            })
            .child(Icon::new(Lucide::Plus).size(px(20.)))
            .on_click(move |_, window, cx| on_slot(window, cx)),
    )
}

/// What the chart shows for one bot.
pub(super) struct Crew {
    pub bot: usize,
    pub face: Arc<RenderImage>,
    pub name: String,
    pub line: String,
    pub need: bool,
    pub badge: Option<Badge>,
    pub count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Badge {
    Need,
    Pause,
    Work,
    Wait,
    Fail,
    Done,
}

/// The seal at the corner of a face (`.bb`), `s` px across.
pub(super) fn seal(badge: Badge, s: f32, ring: Hsla, cx: &App) -> Div {
    let kind = match badge {
        Badge::Need => super::avatar::Seal::Need,
        Badge::Fail => super::avatar::Seal::Fail,
        Badge::Done => super::avatar::Seal::Done,
        Badge::Pause => super::avatar::Seal::Paused,
        Badge::Wait => super::avatar::Seal::Wait,
        Badge::Work => super::avatar::Seal::Work,
    };
    super::avatar::seal(kind, s, ring, cx)
}

/// A handoff drawn on the chart: from one bot to another, live while the job runs.
pub(super) struct Link {
    pub from: usize,
    pub to: usize,
    pub live: bool,
    pub label: Option<String>,
}

fn node_xy(index: usize, w: f32, h: f32, k: f32) -> P2 {
    let s = &SLOTS[index];
    (w / 2. + (s.x + 0.155) * k, h / 2. + (s.y - 0.105) * k)
}

impl Bots {
    /// The chart of `#tripulacao`: `crew` on the stars of the cross (by roster order).
    pub(super) fn crew_chart(
        &self,
        crew: &[Crew],
        links: &[Link],
        show_bots: bool,
        cx: &Context<Self>,
    ) -> Div {
        let l = self.language;
        let (w, h, k) = (560_f32, 338_f32, 34_f32);
        let (dx, dy) = (w / 2. - 340., h / 2. - 186.);
        let placed = crew
            .iter()
            .filter(|c| c.bot < SLOTS.len())
            .map(|c| (c, node_xy(c.bot, w, h, k)))
            .collect::<Vec<_>>();
        let sack = (
            w / 2. + (-2.6 + 0.155) * k,
            h / 2. + (2.62 - 0.105) * k,
            92.,
            56.,
        );
        let avoid = [
            (168. + dx, 222. + dy, 348. + dx, 244. + dy),
            (186. + dx, 292. + dy, 300. + dx, 318. + dy),
            (10., 196. + dy, 140., 220. + dy),
        ];
        let near = |x: f32, y: f32| {
            placed.iter().any(|(c, p)| {
                let ns = SLOTS[c.bot].size;
                let r = ns / 2. + 10.;
                if (x - p.0).hypot(y - p.1) < r {
                    return true;
                }
                let left = c.bot == 1;
                let (x0, x1) = if left {
                    (p.0 - r - 176., p.0 - r + 6.)
                } else {
                    (p.0 + r - 6., p.0 + r + 176.)
                };
                x > x0 && x < x1 && (y - p.1).abs() < 24.
            }) || avoid
                .iter()
                .any(|&(a, b, c, d)| x > a && x < c && y > b && y < d)
        };
        let mut rng = Rng::new(9);
        let mut stars = Vec::new();
        for _ in 0..(w * h / 1490.).round() as usize {
            let (x, y, r, op) = (
                rng.next() * w,
                rng.next() * h,
                rng.next() * 0.75 + 0.35,
                rng.next() * 0.42 + 0.12,
            );
            let _tint = rng.next();
            if near(x, y) {
                continue;
            }
            let inside = ((x - sack.0) / sack.2).powi(2) + ((y - sack.1) / sack.3).powi(2) < 1.;
            if inside && rng.next() < 0.85 {
                continue;
            }
            stars.push((x, y, r, op));
        }
        // Parallels and meridians of the chart, as faint curves.
        let y_of = |dec: f32| h / 2. + (-dec - 60. - 0.105) * k;
        let parallels = [-58., -60., -62., -64.].map(|d: f32| (d, y_of(d)));
        let rad = std::f32::consts::PI / 180.;
        let x_of = |ra: f32, dec: f32| w / 2. + (-(ra - 187.5) * (dec * rad).cos() + 0.155) * k;
        let dec_b = -60. - ((h - 16. - h / 2.) / k + 0.105);
        let meridians = [
            (170., ""),
            (175., "11h40m"),
            (180., "12h00m"),
            (185., "12h20m"),
            (190., "12h40m"),
            (195., "13h00m"),
            (200., "13h20m"),
            (205., "13h40m"),
        ];
        let curves = meridians
            .iter()
            .map(|&(ra, name)| {
                let line = (0..=12)
                    .map(|i| {
                        let de = -54.5 - i as f32;
                        (x_of(ra, de), h / 2. + (-de - 60. - 0.105) * k)
                    })
                    .collect::<Vec<_>>();
                (line, x_of(ra, dec_b), name)
            })
            .collect::<Vec<_>>();
        let lines = links
            .iter()
            .filter_map(|l| {
                let a = placed.iter().find(|(c, _)| c.bot == l.from)?;
                let b = placed.iter().find(|(c, _)| c.bot == l.to)?;
                let (pa, pb) = (a.1, b.1);
                let (ra, rb) = (SLOTS[a.0.bot].size / 2. + 9., SLOTS[b.0.bot].size / 2. + 9.);
                let len = (pb.0 - pa.0).hypot(pb.1 - pa.1);
                if len <= f32::EPSILON {
                    return None;
                }
                let (ux, uy) = ((pb.0 - pa.0) / len, (pb.1 - pa.1) / len);
                Some((
                    (pa.0 + ux * ra, pa.1 + uy * ra),
                    (pb.0 - ux * rb, pb.1 - uy * rb),
                    l.live,
                ))
            })
            .collect::<Vec<_>>();
        let ink = a::tinta(cx);
        let shade = a::shadow(cx);
        let moving = !super::motion::reduced();
        let grid = curves.clone();
        let sky = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let o = bounds.origin;
                // The Coal Sack: a soft dark patch, a few nested ellipses standing for the blur.
                for scale in [1.0_f32, 0.78, 0.56, 0.34] {
                    polygon(
                        window,
                        o,
                        (sack.0, sack.1),
                        sack.2 * scale,
                        sack.3 * scale,
                        shade.opacity(0.09),
                    );
                }
                for (_, y) in parallels {
                    stroke(window, at(o, (0., y)), at(o, (w, y)), ink.opacity(0.045));
                }
                for (line, _, _) in &grid {
                    let mut path = PathBuilder::stroke(px(1.));
                    for (i, p) in line.iter().enumerate() {
                        if i == 0 {
                            path.move_to(at(o, *p));
                        } else {
                            path.line_to(at(o, *p));
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink.opacity(0.045));
                    }
                }
                for &(x, y, r, op) in &stars {
                    dot(window, o, (x, y), r, ink.opacity(op));
                }
                let mut live = None;
                for &(from, to, active) in &lines {
                    if active {
                        stroke(window, at(o, from), at(o, to), ink.opacity(0.4));
                        live = Some((from, to));
                    } else {
                        dashed(window, from, to, 3., 4., o, ink.opacity(0.22));
                    }
                }
                if let Some((from, to)) = live
                    && moving
                {
                    // `.pkt`: a point of light runs the line every 3.4 s, fading in and out.
                    let ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() % 3400) as f32;
                    let t = ms / 3400.;
                    let e = super::motion::ease(t);
                    let op = if t < 0.15 {
                        t / 0.15
                    } else if t > 0.85 {
                        (1. - t) / 0.15
                    } else {
                        1.
                    } * 0.95;
                    dot(
                        window,
                        o,
                        (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e),
                        1.9,
                        ink.opacity(op),
                    );
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_full();
        let mono = fonts::chat_code_family(cx);
        let ring = a::noite(cx);
        let mut plate = div()
            .relative()
            .w(px(w))
            .h(px(h))
            .flex_none()
            .child(sky)
            .child(
                div()
                    .absolute()
                    .left(px(sack.0 - 80.))
                    .top(px(sack.1 + 5.))
                    .w(px(160.))
                    .text_center()
                    .font_family(serif(cx))
                    .italic()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(i18n::t(l, i18n::CONST_SACK)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .top(px(h / 2. + (0.6 - 0.105) * k + 34.))
                    .font_family(serif(cx))
                    .italic()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child("← α e β Centauri"),
            );
        for (d, y) in parallels {
            plate = plate.child(
                div()
                    .absolute()
                    .right(px(10.))
                    .top(px(y - 5. - 10.))
                    .font_family(mono.clone())
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(a::nevoa_2(cx).opacity(0.6))
                    .child(format!("{}°", (d as i32).to_string().replace('-', "−"))),
            );
        }
        for (_, x, name) in &curves {
            if name.is_empty() {
                continue;
            }
            plate = plate.child(
                div()
                    .absolute()
                    .left(px(x - 40.))
                    .w(px(80.))
                    .top(px(h - 10. - 10.))
                    .text_center()
                    .font_family(mono.clone())
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(a::nevoa_2(cx).opacity(0.6))
                    .child(*name),
            );
        }
        for l in links {
            if let (Some(a_), Some(b_), Some(text)) = (
                placed.iter().find(|(c, _)| c.bot == l.from),
                placed.iter().find(|(c, _)| c.bot == l.to),
                &l.label,
            ) {
                let mid = ((a_.1.0 + b_.1.0) / 2., (a_.1.1 + b_.1.1) / 2.);
                let link_w = (mid.0 - 18.).clamp(80., 220.);
                plate = plate.child(
                    div()
                        .absolute()
                        .left(px((mid.0 - 8. - link_w).max(10.)))
                        .w(px(link_w))
                        .top(px(mid.1 - 11. + 16.))
                        .text_right()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(a::nevoa_2(cx))
                        .child(text.clone()),
                );
            }
        }
        for (c, p) in &placed {
            let bot = c.bot;
            let s = SLOTS[bot].size;
            let left = bot == 1;
            let go = move |this: &mut Bots, _: &mut Window, cx: &mut Context<Bots>| {
                this.focus = bot;
                this.go(Page::Today, cx);
                if show_bots {
                    cx.emit(super::BotEvent::Show);
                }
            };
            let face = div()
                .id(("star-face", bot))
                .absolute()
                .left(px(p.0 - s / 2.))
                .top(px(p.1 - s / 2.))
                .size(px(s))
                .cursor_pointer()
                .child(img(c.face.clone()).size(px(s)))
                .children(c.badge.map(|b| {
                    let bs = (s * 0.3).clamp(12., 28.);
                    seal(b, bs, ring, cx)
                        .absolute()
                        .right(px(-s * 0.1))
                        .bottom(px(-s * 0.06))
                }))
                .on_click(cx.listener(move |this, _, w, cx| go(this, w, cx)));
            let hover_line = a::borda_forte(cx);
            let _ = hover_line;
            let mut text = v_flex()
                .id(("star-label", bot))
                .absolute()
                .top(px(p.1))
                .gap(px(1.))
                .cursor_pointer()
                .whitespace_nowrap()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_center()
                        .text_size(fonts::ui(cx, 13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(a::tinta(cx))
                        .child(div().min_w_0().truncate().child(c.name.clone()))
                        .when(c.count > 0, |d| {
                            d.child(
                                div()
                                    .min_w(px(18.))
                                    .h(px(18.))
                                    .px(px(5.))
                                    .rounded(px(6.))
                                    .bg(a::brasa(cx).opacity(0.14))
                                    .text_color(a::brasa_text(cx))
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_center()
                                    .line_height(px(18.))
                                    .child(c.count.to_string()),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(if c.need {
                            a::brasa_text(cx)
                        } else {
                            a::nevoa_2(cx)
                        })
                        .child(c.line.clone()),
                )
                .child(
                    div()
                        .font_family(serif(cx))
                        .italic()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(a::nevoa_2(cx).opacity(0.7))
                        .w_full()
                        .truncate()
                        .child(SLOTS[bot].reference),
                )
                .on_click(cx.listener(move |this, _, w, cx| go(this, w, cx)));
            let off = s * 0.66 + 10.;
            let max_label = if left {
                (p.0 - off - 10.).clamp(80., 210.)
            } else {
                (w - (p.0 + off) - 10.).clamp(80., 210.)
            };
            text = if left {
                text.left(px(p.0 - off - max_label))
                    .w(px(max_label))
                    .items_end()
                    .text_right()
            } else {
                text.left(px(p.0 + off)).w(px(max_label)).items_start()
            };
            plate = plate.child(face).child(text.mt(px(-17.)));
        }
        let legend_item = |badge: Option<Badge>, text: &'static str, cx: &App| {
            h_flex()
                .gap(px(7.))
                .items_center()
                .children(badge.map(|b| seal(b, 15., a::noite(cx).opacity(0.), cx)))
                .child(text)
        };
        let header = h_flex()
            .flex_wrap()
            .justify_between()
            .gap_x(px(12.))
            .gap_y(px(2.))
            .px(px(14.))
            .pt(px(11.))
            .pb(px(4.))
            .items_baseline()
            .text_size(fonts::ui(cx, 12.))
            .text_color(a::nevoa_2(cx))
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_baseline()
                    .flex_wrap()
                    .child(
                        div()
                            .text_color(a::tinta_2(cx))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::t(l, i18n::CONST_TITLE)),
                    )
                    .child(i18n::t(l, i18n::CONST_SUB)),
            )
            .child(
                div()
                    .font_family(serif(cx))
                    .italic()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(i18n::t(l, i18n::CONST_HINT)),
            );
        let legend = h_flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y(px(6.))
            .items_center()
            .px(px(14.))
            .pt(px(8.))
            .pb(px(10.))
            .border_t_1()
            .border_color(a::borda(cx))
            .text_size(fonts::ui(cx, 11.))
            .text_color(a::nevoa_2(cx))
            .child(legend_item(
                Some(Badge::Work),
                i18n::t(l, i18n::CONST_LEGEND_WORK),
                cx,
            ))
            .child(legend_item(
                Some(Badge::Need),
                i18n::t(l, i18n::CONST_LEGEND_NEED),
                cx,
            ))
            .child(legend_item(
                Some(Badge::Wait),
                i18n::t(l, i18n::CONST_LEGEND_WAIT),
                cx,
            ))
            .child(legend_item(
                Some(Badge::Pause),
                i18n::t(l, i18n::CONST_LEGEND_PAUSE),
                cx,
            ))
            .child(
                h_flex()
                    .gap(px(7.))
                    .items_center()
                    .child(div().w(px(22.)).h(px(1.)).bg(ink.opacity(0.45)))
                    .child(i18n::t(l, i18n::CONST_LEGEND_HANDOFF)),
            );
        v_flex()
            .overflow_hidden()
            .bg(a::noite(cx))
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda(cx))
            .child(header)
            .child(div().flex().justify_center().overflow_hidden().child(plate))
            .child(legend)
    }
}

pub(super) const HOME_STARS: [(f32, f32, &str); 5] = [
    (0.52, 0.76, "Acrux · α Cru"),
    (0.74, 0.40, "Mimosa · β Cru"),
    (0.5, 0.21, "Gacrux · γ Cru"),
    (0.24, 0.36, "Imai · δ Cru"),
    (0.35, 0.65, "Ginan · ε Cru"),
];
