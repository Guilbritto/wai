//! 02 · Modelos. The search and category belong to the gallery, not the roster.
pub(super) mod catalog;
use super::autoui::{self as ui, Kind, Tone};
use super::cards::serif;
use super::{Bots, Mood, motion};
use crate::{appearance::fonts, aurora as a, campo};
use catalog::{CATEGORIES, FACES, TEMPLATES, Template, look};
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{
    Sizable as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(super) struct Gallery {
    search: Entity<InputState>,
    category: usize,
    selected: usize,
    show_soul: bool,
    _changes: Subscription,
}
impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Bots>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar modelos"));
        let changes = cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            search,
            category: 0,
            selected: 0,
            show_soul: false,
            _changes: changes,
        }
    }
}

pub(super) fn included(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .gap(px(10.))
        .py(px(9.))
        .px(px(11.))
        .rounded(px(10.))
        .bg(a::noite(cx))
        .border_1()
        .border_color(a::borda(cx))
        .text_size(fonts::ui(cx, 12.))
        .line_height(relative(1.5))
}

impl Bots {
    pub(super) fn onboard_width(&self, window: &Window) -> f32 {
        let w = f32::from(window.viewport_size().width);
        w - 52.
            - if w >= 1040. && !self.nav.hidden {
                264.
            } else {
                0.
            }
    }

    pub(super) fn templates(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self.onboard_width(window);
        let detail_width = (width * 0.4).clamp(300., 400.);
        let compact = width < 700.;
        let list_width = if compact { width } else { width - detail_width };
        let cols = if list_width >= 640. {
            3
        } else if list_width >= 420. {
            2
        } else {
            1
        };
        let query = self.gallery.search.read(cx).value().trim().to_lowercase();
        let category = self.gallery.category;
        let matches: Vec<_> = TEMPLATES
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                (category == 0 || category == t.category)
                    && (query.is_empty()
                        || t.name.to_lowercase().contains(&query)
                        || t.role.to_lowercase().contains(&query))
            })
            .collect();
        let title=v_flex().min_w_0().flex_1()
            .child(div().font_family(serif(cx)).text_size(fonts::ui(cx,32.)).line_height(relative(1.)).child("Escolha uma função"))
            .child(div().mt(px(6.)).text_color(ui::tx2(cx)).child(format!("{} modelos. Cada um traz uma habilidade, automações desligadas e uma primeira tarefa.",TEMPLATES.len())));
        let search = div().w(px(155.)).min_w(px(90.)).child(
            Input::new(&self.gallery.search)
                .small()
                .prefix(ui::glyph(Icon::Search, 15., ui::tx3(cx)))
                .rounded(px(8.))
                .bg(campo::recessed(cx)),
        );
        let controls = h_flex().gap(px(16.)).child(search).child(
            ui::btn(
                "blank",
                Some(Icon::Plus),
                "Bot em branco",
                Kind::Plain,
                false,
                cx,
            )
            .on_click(cx.listener(|this, _, w, cx| this.begin_hire(None, w, cx))),
        );
        let head = if list_width >= 620. {
            h_flex().items_end()
        } else {
            v_flex()
        }
        .gap(px(16.))
        .child(title)
        .child(controls);
        let filters = h_flex()
            .flex_wrap()
            .gap(px(6.))
            .children(CATEGORIES.iter().enumerate().map(|(i, &label)| {
                let count = TEMPLATES
                    .iter()
                    .filter(|t| i == 0 || t.category == i)
                    .count();
                let hover = a::tinta(cx);
                h_flex()
                    .id(("tpl-category", i))
                    .role(Role::Button)
                    .aria_selected(i == category)
                    .tab_index(0)
                    .cursor_pointer()
                    .h(px(30.))
                    .px(px(11.))
                    .gap(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(transparent_black())
                    .text_color(ui::tx3(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .hover(move |s| s.text_color(hover))
                    .when(i == category, |e| {
                        e.bg(a::noite_2(cx))
                            .text_color(a::tinta(cx))
                            .border_color(a::borda_forte(cx))
                    })
                    .child(label)
                    .child(
                        div()
                            .text_color(ui::tx4(cx))
                            .text_size(fonts::ui(cx, 11.))
                            .child(count.to_string()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.gallery.category = i;
                        cx.notify()
                    }))
            }));
        let mut grid = v_flex().gap(px(12.)).when(matches.is_empty(), |e| {
            e.child(
                ui::hint(format!("Nenhum modelo com “{query}”."), cx)
                    .py(px(50.))
                    .text_center(),
            )
        });
        for row in matches.chunks(cols) {
            let mut line = h_flex().items_stretch().gap(px(12.)).flex_none();
            for &(i, t) in row {
                let face = img(self.thumbs.get(look(t.face), window))
                    .size(px(34.))
                    .flex_none();
                let selected = self.gallery.selected == i;
                let hover = a::borda_forte(cx);
                let card = v_flex()
                    .id(("tpl", i))
                    .role(Role::Button)
                    .tab_index(0)
                    .aria_selected(selected)
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .p(px(14.))
                    .gap(px(9.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(a::borda(cx))
                    .when(!selected, |e| e.hover(move |s| s.border_color(hover)))
                    .when(selected, |e| {
                        e.border_color(a::boreal(cx))
                            .bg(a::boreal(cx).opacity(0.08))
                    })
                    .child(face)
                    .child(
                        v_flex()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(t.name))
                            .child(
                                div()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(ui::tx3(cx))
                                    .child(CATEGORIES[t.category]),
                            ),
                    )
                    .child(
                        div()
                            .flex_grow(1.)
                            .text_color(ui::tx2(cx))
                            .text_size(fonts::ui(cx, 12.))
                            .child(t.role),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x(px(10.))
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(ui::tx3(cx))
                            .child("1 habilidade")
                            .child(t.count()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.gallery.selected = i;
                        this.gallery.show_soul = false;
                        cx.notify()
                    }));
                line = line.child(motion::rise(("tpl-rise", i), i.min(8), card));
            }
            grid = grid.child(line.children((row.len()..cols).map(|_| div().flex_1().min_w_0())));
        }
        let list = v_flex()
            .id("template-list")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .flex_none()
                    .px(px(28.))
                    .pt(px(26.))
                    .pb(px(40.))
                    .gap(px(18.))
                    .child(head)
                    .child(filters)
                    .child(grid),
            );
        let detail = v_flex()
            .id(("template-detail", self.gallery.selected))
            .min_h_0()
            .when(!compact, |d| d.w(px(detail_width)).border_l_1())
            .when(compact, |d| d.flex_1().border_t_1())
            .border_color(a::borda(cx))
            .bg(a::glass(cx))
            .overflow_y_scroll()
            .child(self.template_detail(&TEMPLATES[self.gallery.selected], cx));
        (if compact {
            v_flex()
        } else {
            h_flex().items_stretch()
        })
        .flex_1()
        .min_h_0()
        .line_height(relative(1.5))
        .child(list)
        .child(detail)
        .into_any_element()
    }

    fn template_detail(&self, t: &'static Template, cx: &mut Context<Self>) -> Div {
        let i = self.gallery.selected;
        self.portrait
            .update(cx, |p, cx| p.set(look(t.face), Mood::Idle, cx));
        let label = |s: &'static str| {
            div()
                .mt(px(20.))
                .mb(px(8.))
                .text_size(fonts::ui(cx, 12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::tx3(cx))
                .child(s)
        };
        let mut detail = v_flex()
            .flex_none()
            .py(px(28.))
            .px(px(26.))
            .child(div().size(px(76.)).child(self.portrait.clone()))
            .child(
                div()
                    .mt(px(14.))
                    .mb(px(4.))
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 30.))
                    .line_height(relative(1.05))
                    .child(t.name),
            )
            .child(
                div()
                    .font_family(serif(cx))
                    .italic()
                    .mb(px(8.))
                    .text_color(ui::tx3(cx))
                    .child(FACES[t.face]),
            )
            .child(ui::chip(CATEGORIES[t.category], None, Tone::Plain, cx).self_start())
            .child(
                div()
                    .mt(px(12.))
                    .text_color(ui::tx2(cx))
                    .line_height(relative(1.6))
                    .child(t.role),
            )
            .child(label("Vem com"))
            .child(
                included(cx)
                    .child(ui::glyph(Icon::WandSparkles, 15., ui::tx3(cx)))
                    .child(
                        h_flex().flex_wrap().gap(px(4.)).child("Habilidade").child(
                            div()
                                .font_family(fonts::chat_code_family(cx))
                                .text_size(fonts::ui(cx, 11.))
                                .child(t.skill),
                        ),
                    ),
            );
        for s in t.suggestions {
            detail = detail.child(
                included(cx)
                    .mt(px(6.))
                    .child(ui::glyph(Icon::Zap, 15., ui::tx3(cx)))
                    .child(div().min_w_0().flex_1().child(format!("{} · {}", s.0, s.1)))
                    .child(ui::chip(
                        if s.supported() {
                            "desligada"
                        } else {
                            "indisponível"
                        },
                        None,
                        Tone::Plain,
                        cx,
                    )),
            );
        }
        detail
            .child(ui::hint(
                "As automações chegam desligadas. Você liga cada uma depois de um teste.",
                cx,
            ))
            .child(label("Primeira tarefa"))
            .child(div().text_color(ui::tx2(cx)).child(t.task))
            .child(label("Precisa de"))
            .child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(ui::tx2(cx))
                    .child(ui::glyph(Icon::CircleCheck, 14., a::ok(cx)))
                    .child("gh conectado")
                    .child(ui::glyph(Icon::CircleCheck, 14., a::ok(cx)))
                    .child("pasta do repositório"),
            )
            .child(label("Experimente perguntar"))
            .child(
                div()
                    .font_family(serif(cx))
                    .italic()
                    .text_size(fonts::ui(cx, 19.))
                    .line_height(relative(1.4))
                    .child(format!("“{}”", t.example)),
            )
            .child(
                h_flex()
                    .mt(px(22.))
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        ui::btn(
                            "choose-template",
                            None,
                            "Usar este modelo",
                            Kind::Primary,
                            false,
                            cx,
                        )
                        .h(px(34.))
                        .px(px(15.))
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.begin_hire(Some(i), w, cx)),
                        ),
                    )
                    .child(
                        ui::btn(
                            "preview-soul",
                            None,
                            if self.gallery.show_soul {
                                "Ocultar SOUL.md"
                            } else {
                                "Ver SOUL.md"
                            },
                            Kind::Plain,
                            false,
                            cx,
                        )
                        .h(px(34.))
                        .px(px(15.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.gallery.show_soul = !this.gallery.show_soul;
                            cx.notify()
                        })),
                    ),
            )
            .when(self.gallery.show_soul, |d| {
                d.child(
                    ui::hint(t.soul(), cx)
                        .font_family(fonts::chat_code_family(cx))
                        .mt(px(14.)),
                )
            })
    }
}
