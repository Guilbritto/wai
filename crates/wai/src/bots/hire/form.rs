//! The editable half of the hiring sheet.
use super::super::{
    Bots, Page,
    autoui::{self as ui, Kind, Tone},
    avatar::Thumbnails,
    cards::serif,
    settings::{EnginePicker, EngineSelection, LEVELS, engine_menu},
    templates::{
        catalog::{FACES, look},
        included,
    },
};
use super::{Hire, slug};
use crate::{appearance::fonts, aurora as a, campo};
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{
    h_flex,
    input::{Input, Textarea},
    slider::Slider,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

fn field(title: &'static str, description: &'static str, cx: &App) -> Div {
    v_flex().mb(px(20.)).child(
        h_flex()
            .gap(px(8.))
            .mb(px(7.))
            .text_size(fonts::ui(cx, 12.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_color(ui::tx3(cx)).child(description)),
    )
}

impl Hire {
    pub(super) fn controls(
        &self,
        width: f32,
        agents: &[String],
        catalog: &super::super::AgentCatalog,
        thumbs: &mut Thumbnails,
        window: &mut Window,
        cx: &Context<Bots>,
    ) -> Div {
        let narrow = width < 530.;
        let mut selected = included(cx);
        if let Some(t) = self.template {
            selected = selected
                .child(img(thumbs.get(look(t.face), window)).size(px(22.)))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_x(px(5.))
                        .child(t.name)
                        .child(
                            div()
                                .text_color(ui::tx3(cx))
                                .child(format!("· 1 habilidade · {}", t.count())),
                        ),
                );
        } else {
            selected = selected.child(div().flex_1().child("Bot em branco"));
        }
        let change = ui::btn("change-template", None, "Trocar", Kind::Ghost, true, cx)
            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Templates, cx)));
        let name = field("Nome", "", cx)
            .min_w_0()
            .flex_1()
            .child(campo::field(Input::new(&self.name), false, cx))
            .child(ui::hint(
                format!(
                    "O endereço é @{}. Use em qualquer campo de mensagem.",
                    slug(&self.name.read(cx).value())
                ),
                cx,
            ));
        let mut looks = field("Aparência inicial", "", cx).min_w(px(200.));
        for row in 0..2 {
            let mut line = h_flex().gap(px(4.)).mb(px(2.));
            for (offset, label) in FACES[row * 6..(row + 1) * 6].iter().enumerate() {
                let i = row * 6 + offset;
                let chosen = self.face == i;
                let hover = a::vidro(cx);
                line = line.child(
                    h_flex()
                        .id(("hire-look", i))
                        .size(px(30.))
                        .justify_center()
                        .role(Role::Button)
                        .tab_index(0)
                        .cursor_pointer()
                        .aria_label(*label)
                        .aria_selected(chosen)
                        .rounded_full()
                        .border_1()
                        .border_color(if chosen {
                            ui::tx2(cx)
                        } else {
                            transparent_black()
                        })
                        .hover(move |s| s.bg(hover))
                        .child(img(thumbs.get(look(i), window)).size(px(26.)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(f) = &mut this.hiring {
                                f.face = i;
                                cx.notify()
                            }
                        })),
                );
            }
            looks = looks.child(line);
        }
        let looks = looks.child(ui::hint(
            "Você pode personalizar a aparência depois da contratação.",
            cx,
        ));
        let pair = if narrow {
            v_flex().child(name.flex_none()).child(looks)
        } else {
            h_flex()
                .items_start()
                .gap(px(16.))
                .child(name)
                .child(looks.flex_1())
        };
        let mut projects = h_flex().gap(px(8.)).flex_wrap();
        for (i, path) in self.projects.iter().enumerate() {
            let path = std::env::home_dir()
                .and_then(|h| path.strip_prefix(h).ok())
                .map_or_else(
                    || path.display().to_string(),
                    |p| format!("~/{}", p.display()),
                );
            projects = projects.child(
                ui::chip(format!("{path}  ×"), Some(Icon::Folder), Tone::Plain, cx)
                    .id(("hire-project", i))
                    .h(px(30.))
                    .cursor_pointer()
                    .aria_label("Remover pasta")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = &mut this.hiring {
                            f.projects.remove(i);
                            cx.notify()
                        }
                    })),
            );
        }
        projects = projects.child(
            ui::btn(
                "add-project",
                Some(Icon::Plus),
                "Adicionar pasta",
                Kind::Ghost,
                true,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.pick_hire_projects(cx))),
        );
        let resolved_agent = self.agent.as_deref().or(catalog.default_agent.as_deref());
        let agent_name = self
            .agent
            .as_deref()
            .map(wai_settings::agent_label)
            .unwrap_or_else(|| "Agente padrão".into());
        let model_name = self.model.as_deref().map_or_else(
            || "Modelo padrão".into(),
            |id| {
                resolved_agent
                    .and_then(|a| catalog.models.get(a))
                    .and_then(|list| list.iter().find(|m| m.id == id))
                    .map_or_else(|| id.to_owned(), |m| m.name.clone())
            },
        );
        let effort_name = self.effort.as_deref().map_or_else(
            || "Esforço padrão".into(),
            |id| {
                let name = resolved_agent
                    .and_then(|a| catalog.efforts.get(a))
                    .and_then(|list| list.iter().find(|e| e.id.eq_ignore_ascii_case(id)))
                    .map_or_else(
                        || match id {
                            "low" => "Baixo".to_owned(),
                            "medium" => "Médio".to_owned(),
                            "high" => "Alto".to_owned(),
                            _ => id.to_owned(),
                        },
                        |e| e.name.clone(),
                    );
                format!("Esforço {name}")
            },
        );
        let picker = |id: &'static str,
                      kind: EnginePicker,
                      icon: Option<Icon>,
                      label: String,
                      muted: bool,
                      flex: bool| {
            let active = self.picker == Some(kind);
            campo::field(h_flex(), active, cx)
                .id(id)
                .gap(px(8.))
                .when(flex && !narrow, |d| d.flex_1().min_w_0())
                .when(!flex && !narrow, |d| d.flex_1())
                .px(px(10.))
                .cursor_pointer()
                .text_color(if muted { ui::tx3(cx) } else { a::tinta_2(cx) })
                .when_some(icon, |d, ic| d.child(ui::glyph(ic, 14., ui::tx3(cx))))
                .child(div().flex_1().truncate().child(label))
                .child(ui::glyph(
                    if active {
                        Icon::ChevronUp
                    } else {
                        Icon::ChevronDown
                    },
                    14.,
                    ui::tx3(cx),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = &mut this.hiring {
                        f.picker = if f.picker == Some(kind) {
                            None
                        } else {
                            Some(kind)
                        };
                        cx.notify();
                    }
                }))
        };
        let agent = picker(
            "hire-agent",
            EnginePicker::Agent,
            Some(Icon::Cpu),
            agent_name,
            self.agent.is_none(),
            false,
        );
        let model = picker(
            "hire-model",
            EnginePicker::Model,
            None,
            model_name,
            self.model.is_none(),
            true,
        );
        let effort = picker(
            "hire-effort",
            EnginePicker::Effort,
            None,
            effort_name,
            self.effort.is_none(),
            true,
        );
        let agent_row = if narrow {
            v_flex().child(agent.flex_none()).child(model).child(effort)
        } else {
            h_flex().child(agent).child(model).child(effort)
        }
        .gap(px(8.));
        let open_menu = self.picker.map(|kind| {
            engine_menu(
                true,
                kind,
                agents,
                catalog,
                EngineSelection {
                    agent: self.agent.as_deref(),
                    model: self.model.as_deref(),
                    effort: self.effort.as_deref(),
                },
                cx,
            )
        });
        let mut levels = if narrow {
            v_flex()
        } else {
            h_flex().items_stretch()
        }
        .gap(px(8.));
        for (i, (level, _, description)) in LEVELS.into_iter().enumerate() {
            let active = level == self.autonomy;
            let hover = a::noite_2(cx);
            let meter = h_flex().gap(px(3.)).children((0..3).map(|j| {
                div().w(px(14.)).h(px(4.)).rounded_full().bg(if j <= i {
                    a::tinta_2(cx)
                } else {
                    a::vidro_forte(cx)
                })
            }));
            levels = levels.child(
                v_flex()
                    .id(("hire-autonomy", i))
                    .role(Role::Button)
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .when(!narrow, |d| d.flex_1().min_w_0())
                    .p(px(12.))
                    .gap(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(a::borda_forte(cx))
                    .when(active, |d| {
                        d.bg(a::boreal(cx).opacity(0.08))
                            .border_color(a::boreal(cx))
                    })
                    .when(!active, |d| d.hover(move |s| s.bg(hover)))
                    .child(meter)
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .when(width < 690., |d| d.flex_wrap())
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(fonts::ui(cx, 12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(level.label()),
                            )
                            .when(i == 1, |d| {
                                d.child(ui::chip("recomendado", None, Tone::Plain, cx).h(px(18.)))
                            }),
                    )
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 11.))
                            .line_height(relative(1.45))
                            .text_color(ui::tx3(cx))
                            .child(description),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = &mut this.hiring {
                            f.autonomy = level;
                            cx.notify()
                        }
                    })),
            );
        }
        let budget = h_flex().gap(px(20.)).children(
            [
                ("Por semana", &self.week, self.budget(cx)),
                ("Por execução", &self.run, self.cost(cx)),
            ]
            .into_iter()
            .map(|(label, state, value)| {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.))
                    .child(
                        h_flex()
                            .justify_between()
                            .text_size(fonts::ui(cx, 12.))
                            .child(div().text_color(ui::tx2(cx)).child(label))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("US$ {value}")),
                            ),
                    )
                    .child(Slider::new(state).accessibility_label(label))
            }),
        );
        v_flex()
            .flex_none()
            .pt(px(26.))
            .pb(px(30.))
            .pl(px(32.))
            .pr(px(36.))
            .child(
                div()
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 30.))
                    .line_height(relative(1.))
                    .mb(px(6.))
                    .child("Contratar um bot"),
            )
            .child(
                div()
                    .text_color(ui::tx2(cx))
                    .mb(px(24.))
                    .child("Comece pelo essencial. O resto o bot pergunta na primeira conversa."),
            )
            .child(field("Modelo inicial", "", cx).child(selected.child(change)))
            .child(pair)
            .child(
                field("Identidade", "começo do SOUL.md", cx)
                    .child(
                        Textarea::new(&self.identity)
                            .rounded(px(8.))
                            .bg(campo::recessed(cx))
                            .h(px(57.)),
                    )
                    .child(ui::hint("A primeira frase aparece embaixo do nome.", cx)),
            )
            .child(field("Projetos", "", cx).child(projects))
            .child(
                field("Agente", "", cx)
                    .child(agent_row)
                    .when_some(open_menu, |f, menu| f.child(menu)),
            )
            .child(field("O que pode fazer sem pedir", "", cx).child(levels))
            .child(field("Orçamento", "", cx).child(budget).child(ui::hint(
                "Ao chegar no limite, o bot pausa e avisa você.",
                cx,
            )))
            .child(
                h_flex()
                    .border_t_1()
                    .border_color(a::borda(cx))
                    .pt(px(18.))
                    .justify_between()
                    .flex_wrap()
                    .child(
                        ui::btn("cancel-hire", None, "Cancelar", Kind::Ghost, false, cx)
                            .h(px(34.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.hiring = None;
                                this.go(Page::Templates, cx)
                            })),
                    )
                    .child(
                        ui::btn(
                            "hire",
                            Some(Icon::Sparkles),
                            &format!("Contratar {}", self.name(cx)),
                            Kind::Primary,
                            false,
                            cx,
                        )
                        .h(px(34.))
                        .px(px(15.))
                        .on_click(cx.listener(|this, _, w, cx| this.confirm_hire(w, cx))),
                    ),
            )
    }
}

impl Bots {
    fn pick_hire_projects(&self, cx: &mut Context<Self>) {
        let Some(form) = &self.hiring else { return };
        let draft = form.name.entity_id();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Adicionar pasta".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picker.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.hiring
                    && form.name.entity_id() == draft
                {
                    for path in paths {
                        if !form.projects.contains(&path) {
                            form.projects.push(path)
                        }
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }
}
