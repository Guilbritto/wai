//! Hoje's right column. Everything here comes from the focused bot's own receipts and schedule.
use std::time::Duration;

use chrono::{DateTime, Local, Timelike};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::autoui::{Kind, btn, glyph, tx2, tx3, tx4};
use super::super::botpage::{budget_ring, serif};
use super::super::model::Outcome;
use super::super::runs::{RunStatus, local, usd};
use super::super::view::first_line;
use super::super::{Bots, Page, motion};
use super::{card, section};
use crate::{appearance::fonts, aurora as a};

fn position(at: DateTime<Local>) -> f32 {
    at.num_seconds_from_midnight() as f32 / 86_400.
}

fn marker(
    n: usize,
    at: DateTime<Local>,
    text: String,
    status: Option<RunStatus>,
    cx: &App,
) -> Stateful<Div> {
    let skipped = status == Some(RunStatus::Skipped);
    let color = match status {
        Some(RunStatus::Failed) => a::erro(cx),
        Some(RunStatus::Skipped) => tx4(cx),
        Some(_) => tx2(cx),
        None => tx3(cx),
    };
    let title = format!("{} · {text}", at.format("%H:%M"));
    div()
        .id(("day-event", n))
        .absolute()
        .top(px(20.))
        .left(relative(position(at)))
        .ml(px(-7.))
        .size(px(14.))
        .border_2()
        .rounded_full()
        .border_color(color)
        .when(skipped, |d| d.border_dashed())
        .bg(if skipped || status.is_none() {
            a::noite(cx)
        } else {
            color
        })
        .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx))
}

impl Bots {
    pub(super) fn daily_summary(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let profile = &bot.current.profile;
        let now = Local::now();
        let recent = bot.receipts.iter().filter(|r| {
            r.case.is_none()
                && local(r.finished)
                    .is_some_and(|at| at.date_naive() >= now.date_naive() - chrono::Days::new(1))
        });
        let mut summary = recent
            .take(3)
            .map(|r| {
                let answer = first_line(&r.answer);
                if r.outcome == Outcome::Completed && answer.chars().count() > 20 {
                    answer
                } else {
                    format!("{} · {}.", first_line(&r.label), r.outcome.label())
                }
            })
            .collect::<Vec<_>>();
        let pending = self
            .jobs
            .iter()
            .filter(|j| j.bot == self.focus && j.needs_you(cx))
            .count();
        if pending > 0 {
            summary.push(if pending == 1 {
                "Um pedido espera sua resposta.".into()
            } else {
                format!("{pending} pedidos esperam sua resposta.")
            });
        }
        if summary.is_empty() {
            summary.push(
                if bot.paused {
                    "Estou pausado."
                } else {
                    "Nenhuma execução desde ontem."
                }
                .into(),
            );
        }
        let brief = card(cx)
            .px(px(18.))
            .py(px(16.))
            .child(
                h_flex()
                    .mb(px(8.))
                    .gap(px(8.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(tx3(cx))
                    .child(img(self.thumbs.get(profile.look, window)).size(px(18.)))
                    .child(format!("Resumo de {} · desde ontem", profile.name)),
            )
            .child(
                div()
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 17.))
                    .line_height(relative(1.5))
                    .child(summary.join(" ")),
            );
        let spent = self.spent_this_week(self.focus);
        let fraction = profile
            .budget
            .filter(|limit| *limit > 0)
            .map_or(0., |limit| (spent / f64::from(limit)) as f32);
        let count = bot.runs_since_day(super::super::model::today_day() - 6);
        let budget = card(cx).p(px(16.)).child(
            h_flex()
                .gap(px(16.))
                .child(budget_ring(fraction, 58., 6., cx))
                .child(
                    v_flex()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(tx3(cx))
                        .child(
                            div()
                                .text_size(fonts::ui(cx, 24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(a::tinta(cx))
                                .child(usd(spent)),
                        )
                        .child(profile.budget.map_or("nesta semana".into(), |limit| {
                            format!("de US$ {limit} nesta semana")
                        }))
                        .child(div().mt(px(4.)).text_color(tx2(cx)).child(if count == 1 {
                            "1 execução".into()
                        } else {
                            format!("{count} execuções")
                        })),
                ),
        );
        v_flex()
            .flex_none()
            .gap(px(12.))
            .child(brief)
            .children(self.suggestions(cx))
            .child(self.day_strip(now, cx))
            .child(budget)
    }

    fn day_strip(&self, now: DateTime<Local>, cx: &Context<Self>) -> Div {
        let mut strip = div()
            .relative()
            .h(px(58.))
            .mt(px(6.))
            .text_size(fonts::ui(cx, 11.))
            .text_color(tx4(cx))
            .child(
                div()
                    .absolute()
                    .top(px(26.))
                    .h(px(2.))
                    .w_full()
                    .bg(a::vidro_forte(cx)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(26.))
                    .h(px(2.))
                    .w(relative(position(now)))
                    .bg(a::borda_forte(cx)),
            );
        let mut n = 0;
        for r in self.store.runs.iter().filter(|r| r.bot == self.focus) {
            if let Some(at) = local(r.started).filter(|t| t.date_naive() == now.date_naive()) {
                strip = strip.child(marker(
                    n,
                    at,
                    format!("{} · {}", r.title, r.result),
                    Some(r.status),
                    cx,
                ));
                n += 1;
            }
        }
        for r in self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == self.focus && r.on())
        {
            if let Some(at) = r
                .due
                .and_then(|due| local(due.saturating_mul(1000)))
                .filter(|t| t.date_naive() == now.date_naive())
            {
                strip = strip.child(marker(n, at, r.name(), None, cx));
                n += 1;
            }
        }
        strip = strip
            .child(
                div()
                    .absolute()
                    .top(px(8.))
                    .left(relative(position(now)))
                    .h(px(38.))
                    .w(px(1.))
                    .bg(a::tinta_2(cx)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-6.))
                    .left(relative(position(now).clamp(0.05, 0.95)))
                    .ml(px(-15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tx2(cx))
                    .child("agora"),
            )
            .children([0, 6, 12, 18, 24].into_iter().map(|h| {
                let tick = div()
                    .absolute()
                    .top(px(42.))
                    .whitespace_nowrap()
                    .child(format!("{h}h"));
                match h {
                    0 => tick.left_0(),
                    24 => tick.right_0(),
                    _ => tick.left(relative(h as f32 / 24.)).ml(px(-8.)),
                }
            }));
        let ink = a::tinta(cx);
        card(cx)
            .p(px(16.))
            .child(
                section("Linha do dia", None, false, cx).child(
                    h_flex()
                        .id("day-automations")
                        .cursor_pointer()
                        .ml_auto()
                        .gap(px(4.))
                        .font_weight(FontWeight::NORMAL)
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(tx3(cx))
                        .hover(move |s| s.text_color(ink))
                        .child("Automações")
                        .child(glyph(Lucide::ArrowRight, 13., tx3(cx)))
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Automations, cx))),
                ),
            )
            .child(strip)
    }

    /// Unresolved automation failures are actionable suggestions, never commands.
    fn suggestions(&self, cx: &Context<Self>) -> Option<Div> {
        let mut seen = std::collections::HashSet::new();
        let failures = self
            .store
            .runs
            .iter()
            .filter(|r| {
                r.bot == self.focus
                    && r.status != RunStatus::Skipped
                    && seen.insert(r.routine)
                    && r.status == RunStatus::Failed
                    && (!r.suggestion_dismissed || self.board.fading == Some(r.id))
            })
            .take(2);
        let mut card = card(cx)
            .p(px(16.))
            .child(section("Sugestões", None, false, cx));
        let mut count = 0;
        for run in failures {
            let id = run.id;
            let suggestion = v_flex()
                .py(px(12.))
                .when(count > 0, |d| d.border_t_1().border_color(a::borda(cx)))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Revisar {}", run.title)),
                )
                .child(
                    div()
                        .mt(px(3.))
                        .mb(px(9.))
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(tx2(cx))
                        .line_height(relative(1.5))
                        .child(first_line(if run.detail.is_empty() {
                            &run.result
                        } else {
                            &run.detail
                        })),
                )
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            btn(
                                ("start-suggestion", id as usize),
                                None,
                                "Começar",
                                Kind::Plain,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(run) = this
                                        .store
                                        .runs
                                        .iter_mut()
                                        .find(|r| r.id == id && r.bot == this.focus)
                                    {
                                        run.suggestion_dismissed = true;
                                        let title = format!("Revisar {}", run.title);
                                        this.create_item(
                                            title,
                                            "A automação concluir sem falhas".into(),
                                            cx,
                                        );
                                    }
                                },
                            )),
                        )
                        .child(
                            btn(
                                ("dismiss-suggestion", id as usize),
                                None,
                                "Dispensar",
                                Kind::Ghost,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(run) = this
                                        .store
                                        .runs
                                        .iter_mut()
                                        .find(|r| r.id == id && r.bot == this.focus)
                                    {
                                        run.suggestion_dismissed = true;
                                        if !motion::reduced() {
                                            this.board.fading = Some(id);
                                            let project = this.project.clone();
                                            cx.spawn(async move |this, cx| {
                                                cx.background_executor()
                                                    .timer(Duration::from_millis(260))
                                                    .await;
                                                this.update(cx, |this, cx| {
                                                    if this.project == project
                                                        && this.board.fading == Some(id)
                                                    {
                                                        this.board.fading = None;
                                                        cx.notify();
                                                    }
                                                })
                                                .ok();
                                            })
                                            .detach();
                                        }
                                        this.changed(cx);
                                    }
                                },
                            )),
                        ),
                );
            card = if self.board.fading == Some(id) {
                card.child(suggestion.with_animation(
                    ("dismiss", id as usize),
                    Animation::new(Duration::from_millis(250)),
                    |el, t| el.opacity(1. - t),
                ))
            } else {
                card.child(suggestion)
            };
            count += 1;
        }
        (count > 0).then_some(card)
    }
}
