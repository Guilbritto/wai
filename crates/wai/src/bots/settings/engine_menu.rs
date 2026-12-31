//! Shared agent, model, and effort picker menu for bot settings and hiring.
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::Bots;
use super::super::autoui as ui;
use super::EnginePicker;
use crate::{appearance::fonts, aurora as a};

#[derive(Clone, Copy)]
pub(in crate::bots) struct EngineSelection<'a> {
    pub agent: Option<&'a str>,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
}

pub(in crate::bots) fn engine_menu(
    hire: bool,
    kind: EnginePicker,
    agents: &[String],
    catalog: &super::super::AgentCatalog,
    selection: EngineSelection<'_>,
    cx: &Context<Bots>,
) -> Div {
    let EngineSelection {
        agent,
        model,
        effort,
    } = selection;
    let resolved = agent.or(catalog.default_agent.as_deref());
    let mut entries: Vec<(Option<String>, String, Option<String>)> = Vec::new();
    let empty_hint = match kind {
        EnginePicker::Agent => {
            entries.push((None, "Padrão do wai".into(), None));
            for id in agents {
                let label = wai_settings::agent_label(id);
                let note = (label != *id).then(|| id.clone());
                entries.push((Some(id.clone()), label, note));
            }
            agents
                .is_empty()
                .then_some("Nenhum agente configurado nos ajustes do wai.")
        }
        EnginePicker::Model => {
            entries.push((None, "Modelo padrão".into(), None));
            let mut models = resolved
                .and_then(|id| catalog.models.get(id))
                .cloned()
                .unwrap_or_default();
            if let Some(def) = resolved.and_then(|id| catalog.default_models.get(id))
                && !models.iter().any(|m| m.id == *def)
            {
                models.insert(
                    0,
                    wai_settings::SeenModel {
                        id: def.clone(),
                        name: def.clone(),
                    },
                );
            }
            let empty = models.is_empty();
            for m in models {
                let note = (m.name != m.id).then(|| m.id.clone());
                entries.push((Some(m.id), m.name, note));
            }
            empty.then_some("Inicie uma conversa ou teste o agente para listar os modelos.")
        }
        EnginePicker::Effort => {
            entries.push((None, "Esforço padrão".into(), None));
            let efforts = resolved
                .and_then(|id| catalog.efforts.get(id))
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| {
                    [("low", "Baixo"), ("medium", "Médio"), ("high", "Alto")]
                        .into_iter()
                        .map(|(id, name)| wai_settings::SeenModel {
                            id: id.into(),
                            name: name.into(),
                        })
                        .collect()
                });
            for e in efforts {
                let note = (!e.id.eq_ignore_ascii_case(&e.name)).then(|| e.id.clone());
                entries.push((Some(e.id), e.name, note));
            }
            None
        }
    };
    let current = match kind {
        EnginePicker::Agent => agent,
        EnginePicker::Model => model,
        EnginePicker::Effort => effort,
    };
    let mut box_ = v_flex()
        .mt(px(4.))
        .mb(px(6.))
        .p(px(6.))
        .gap(px(2.))
        .rounded(px(10.))
        .border_1()
        .border_color(a::borda_forte(cx))
        .bg(a::noite_2(cx));
    for (i, (val, label, note_text)) in entries.into_iter().enumerate() {
        let selected = match (kind, val.as_deref(), current) {
            (EnginePicker::Effort, Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (_, a, b) => a == b,
        };
        let hover = a::vidro(cx);
        let id_prefix = if hire { "hire-opt" } else { "settings-opt" };
        let next = val.clone();
        box_ = box_.child(
            h_flex()
                .id((id_prefix, i))
                .role(Role::Button)
                .tab_index(0)
                .cursor_pointer()
                .px(px(10.))
                .py(px(7.))
                .gap(px(8.))
                .rounded(px(7.))
                .text_size(fonts::ui(cx, 12.))
                .when(selected, |d| d.bg(a::vidro(cx)))
                .hover(move |s| s.bg(hover))
                .child(ui::glyph(
                    if selected { Icon::Check } else { Icon::Dot },
                    13.,
                    if selected { a::tinta(cx) } else { ui::tx4(cx) },
                ))
                .child(div().flex_1().truncate().child(label))
                .when_some(note_text, |d, n| {
                    d.child(
                        div()
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(ui::tx3(cx))
                            .child(n),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_engine_choice(hire, kind, next.clone(), cx);
                })),
        );
    }
    if let Some(hint) = empty_hint {
        box_ = box_.child(
            div()
                .px(px(10.))
                .py(px(6.))
                .text_size(fonts::ui(cx, 11.))
                .text_color(ui::tx3(cx))
                .child(hint),
        );
    }
    box_
}

impl Bots {
    fn apply_engine_choice(
        &mut self,
        hire: bool,
        kind: EnginePicker,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if hire {
            if let Some(form) = &mut self.hiring {
                match kind {
                    EnginePicker::Agent => {
                        form.agent = value;
                        form.model = None;
                        form.effort = None;
                    }
                    EnginePicker::Model => form.model = value,
                    EnginePicker::Effort => form.effort = value,
                }
                form.picker = None;
                cx.notify();
            }
            return;
        }
        self.adjust(0, cx, |p| match kind {
            EnginePicker::Agent => {
                p.agent = value;
                p.model = None;
                p.effort = None;
            }
            EnginePicker::Model => p.model = value,
            EnginePicker::Effort => p.effort = value,
        });
        if let Some(s) = &mut self.settings {
            s.picker = None;
            cx.notify();
        }
    }
}
