//! Agreement summary card, autonomy dial, permissions matrix, and budget controls.
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{
    h_flex,
    slider::{Slider, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

use super::super::Bots;
use super::super::autoui as ui;
use super::super::botpage::{budget_ring, serif};
use super::super::model::{Autonomy, Profile};
use super::super::{motion, runs::usd};
use super::LEVELS;
use crate::{appearance::fonts, aurora as a};

impl Bots {
    pub(super) fn agreement(&self, p: &Profile, flash: Option<usize>, cx: &Context<Self>) -> Div {
        let agent = p
            .agent
            .as_deref()
            .map(wai_settings::agent_label)
            .unwrap_or_else(|| "o agente padrão".into());
        let engine = match (&p.model, &p.effort) {
            (Some(_), Some(_)) => format!(
                "{agent} com {} ({})",
                self.model_label(p.agent.as_deref(), p.model.as_deref()),
                self.effort_label(p.agent.as_deref(), p.effort.as_deref())
                    .to_lowercase()
            ),
            (Some(_), None) => format!(
                "{agent} com {}",
                self.model_label(p.agent.as_deref(), p.model.as_deref())
            ),
            (None, Some(_)) => format!(
                "{agent} ({})",
                self.effort_label(p.agent.as_deref(), p.effort.as_deref())
                    .to_lowercase()
            ),
            (None, None) => agent,
        };
        let (intro, level) = match p.autonomy {
            Autonomy::AskAll => ("pede antes de ", "mudar qualquer coisa"),
            Autonomy::AskBeforeLeaving => (
                "trabalha nas worktrees sem pedir e ",
                "pede antes de qualquer coisa sair do seu Mac",
            ),
            Autonomy::Worktrees => ("", "envia branches e abre PRs em rascunho sem pedir"),
        };
        let budget = p.budget.map_or_else(
            || "não tem limite semanal".into(),
            |v| format!("gasta até US$ {v} por semana"),
        );
        let mut text = String::new();
        let mut ranges = Vec::new();
        let mut marks = Vec::new();
        let sections = [0, 1, 2, 6];
        for (prefix, part) in [
            (format!("{} usa ", p.name), engine),
            (format!(", {intro}"), level.into()),
            (", chama você ".into(), "quando precisa de resposta".into()),
            (" e ".into(), budget),
        ] {
            text.push_str(&prefix);
            let start = text.len();
            text.push_str(&part);
            let range = start..text.len();
            let selected = flash == Some(sections[ranges.len()]);
            marks.push((
                range.clone(),
                HighlightStyle {
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(ui::tx4(cx)),
                        wavy: false,
                    }),
                    background_color: selected.then(|| a::vidro_forte(cx)),
                    ..Default::default()
                },
            ));
            ranges.push(range);
        }
        text.push('.');
        let weak = cx.weak_entity();
        let summary =
            InteractiveText::new("agreement", StyledText::new(text).with_highlights(marks))
                .on_click(ranges, move |i, _, cx| {
                    weak.update(cx, |this, cx| this.jump_settings(sections[i], cx))
                        .ok();
                });
        div()
            .mt(px(10.))
            .font_family(serif(cx))
            .max_w(px(760.))
            .text_size(fonts::ui(cx, 22.))
            .line_height(relative(1.5))
            .child(summary)
    }

    pub(super) fn dial(&self, level: Autonomy, animate: bool, cx: &Context<Self>) -> Div {
        h_flex()
            .items_stretch()
            .mt(px(1.))
            .gap(px(8.))
            .children(
                LEVELS
                    .iter()
                    .enumerate()
                    .map(|(i, &(next, title, subtitle))| {
                        let selected = level == next;
                        let blue = a::boreal(cx);
                        let hover = ui::tx3(cx);
                        let dial = v_flex()
                            .id(("dial", i))
                            .role(Role::Button)
                            .tab_index(0)
                            .cursor_pointer()
                            .flex_1()
                            .min_w_0()
                            .rounded(px(10.))
                            .px(px(14.))
                            .py(px(12.))
                            .border_1()
                            .border_color(if selected { blue } else { a::borda(cx) })
                            .when(selected, |v| v.bg(blue.opacity(0.08)))
                            .when(!selected, |v| v.hover(move |s| s.border_color(hover)))
                            .child(h_flex().gap(px(3.)).mb(px(9.)).children((0..3).map(|k| {
                                div().w(px(18.)).h(px(4.)).rounded(px(2.)).bg(if k <= i {
                                    a::tinta_2(cx)
                                } else {
                                    a::vidro_forte(cx)
                                })
                            })))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(fonts::ui(cx, 13.))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text_size(fonts::ui(cx, 12.))
                                    .line_height(relative(1.45))
                                    .text_color(ui::tx3(cx))
                                    .child(subtitle),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.adjust(1, cx, |p| p.autonomy = next)
                            }));
                        if selected && animate {
                            dial.with_animation(
                                ("level-in", i),
                                Animation::new(Duration::from_millis(150))
                                    .with_easing(motion::ease),
                                move |d, t| {
                                    d.bg(blue.opacity(t * 0.08)).border_color(blue.opacity(t))
                                },
                            )
                            .into_any_element()
                        } else {
                            dial.into_any_element()
                        }
                    }),
            )
    }
}

pub(in crate::bots) fn budget_control(
    slider: &Entity<SliderState>,
    limit: Option<f64>,
    spent: Option<f64>,
    cx: &Context<Bots>,
) -> Div {
    let weekly = spent.is_some();
    h_flex()
        .gap(px(10.))
        .when_some(spent, |v, total| {
            v.child(budget_ring(
                limit.map_or(0., |cap| (total / cap.max(1.)) as f32),
                30.,
                3.,
                cx,
            ))
        })
        .child(
            div()
                .w(px(200.))
                .child(Slider::new(slider).accessibility_label(if weekly {
                    "Orçamento semanal"
                } else {
                    "Limite por execução"
                })),
        )
        .child(
            div()
                .min_w(px(68.))
                .text_right()
                .text_size(fonts::ui(cx, 12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(limit.map_or_else(|| "Sem limite".into(), usd)),
        )
        .child(
            ui::toggle(
                ("set-limit", weekly as usize),
                10 + u64::from(weekly),
                limit.is_some(),
                false,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(state) = &this.settings else { return };
                let val = state.sliders[usize::from(!weekly)].read(cx).value().start();
                this.adjust(6, cx, |p| {
                    if weekly {
                        p.budget = limit.is_none().then_some(val.round() as u32);
                    } else {
                        p.run_cents = limit.is_none().then_some((val * 100.).round() as u32);
                    }
                });
            })),
        )
}

pub(in crate::bots) fn matrix(level: Autonomy, cx: &App) -> Div {
    let rows = [
        ("Ação", ""),
        ("Ler o código e rodar testes", "yyy"),
        ("Editar arquivos na worktree", "ayy"),
        ("Fazer commit na worktree", "ayy"),
        ("Enviar a branch (push)", "aay"),
        ("Abrir PR em rascunho", "aay"),
        ("Comentar em PRs de outras pessoas", "aaa"),
        ("Merge ou push na main", "nnn"),
    ];
    v_flex()
        .mt(px(12.))
        .flex_none()
        .children(rows.into_iter().map(|(label, values)| {
            let header = values.is_empty();
            h_flex()
                .items_stretch()
                .border_b_1()
                .border_color(a::borda(cx))
                .flex_none()
                .child(
                    h_flex()
                        .flex_1()
                        .px(px(10.))
                        .py(px(8.))
                        .text_size(fonts::ui(cx, if header { 11. } else { 12. }))
                        .when(header, |v| v.text_color(ui::tx3(cx)))
                        .child(label),
                )
                .children(LEVELS.iter().enumerate().map(|(i, &(option, title, _))| {
                    let active = level == option;
                    let cell = h_flex()
                        .w(relative(0.21))
                        .max_w(px(150.))
                        .px(px(12.))
                        .py(px(10.))
                        .gap(px(5.))
                        .justify_center()
                        .when(active, |v| v.bg(a::vidro(cx).opacity(0.45)));
                    if header {
                        return cell
                            .rounded_t(px(10.))
                            .text_center()
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(if active { a::tinta(cx) } else { ui::tx3(cx) })
                            .child(title);
                    }
                    let (icon, word, fg) = match values.as_bytes()[i] {
                        b'y' => (Icon::Check, "sem pedir", ui::tx3(cx)),
                        b'a' => (Icon::Hand, "pede", a::tinta_2(cx)),
                        _ => (Icon::X, "nunca", ui::tx4(cx)),
                    };
                    cell.text_size(fonts::ui(cx, 12.))
                        .text_color(fg)
                        .when(!active, |v| v.opacity(0.5))
                        .child(ui::glyph(icon, 13., fg))
                        .child(word)
                }))
        }))
}
