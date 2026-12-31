//! Local calendar days for the chart, calendar week for the spending limit.
use chrono::{DateTime, Datelike, Local, Timelike};
use gpui_kit::component::{h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::BTreeMap;

use super::{panel, usd};
use crate::bots::{Bots, autoui as ui, runs::RunStatus};
use crate::{appearance::fonts, aurora as a};

const DAYS: [&str; 7] = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];

#[derive(Default)]
pub(super) struct Week {
    pub count: usize,
    pub skipped: usize,
    pub spent: f64,
    pub average: f64,
    days: [f64; 7],
    first: usize,
    hours: [[u32; 24]; 7],
    origins: BTreeMap<String, (usize, f64)>,
}

impl Week {
    pub fn for_bot(bots: &Bots) -> Self {
        let today = Local::now().date_naive();
        let weekday = today.weekday().num_days_from_monday() as usize;
        let mut week = Self {
            first: (weekday + 1) % 7,
            ..Self::default()
        };
        let runs = || bots.store.runs.iter().filter(|r| r.bot == bots.focus);
        for r in &bots.store.bots[bots.focus].receipts {
            let Some(at) =
                DateTime::from_timestamp_millis(r.finished).map(|t| t.with_timezone(&Local))
            else {
                continue;
            };
            let age = (today - at.date_naive()).num_days();
            if !(0..7).contains(&age) {
                continue;
            }
            let cost = r.cost.unwrap_or_default();
            week.count += 1;
            week.days[6 - age as usize] += cost;
            week.hours[at.weekday().num_days_from_monday() as usize][at.hour() as usize] += 1;
            if age <= weekday as i64 {
                let origin = runs()
                    .find(|run| run.finished == Some(r.finished))
                    .map_or_else(
                        || {
                            if r.case.is_some() {
                                "Avaliações"
                            } else {
                                "Conversa principal"
                            }
                        },
                        |run| &run.title,
                    );
                let entry = week.origins.entry(origin.to_owned()).or_default();
                entry.0 += 1;
                entry.1 += cost;
                week.spent += cost;
            }
        }
        week.skipped = runs()
            .filter(|r| {
                r.status == RunStatus::Skipped
                    && DateTime::from_timestamp_millis(r.started).is_some_and(|t| {
                        (0..7).contains(&(today - t.with_timezone(&Local).date_naive()).num_days())
                    })
            })
            .count();
        let bot = &bots.store.bots[bots.focus];
        let today_num = super::super::model::today_day();
        let min_day = today_num - 6;
        let week_start = today_num - weekday as i32;
        if !bot.usage_days.is_empty() {
            week.count = bot.runs_since_day(min_day);
            week.spent = bot.spent_since_day(week_start);
            week.days = [0.; 7];
            for d in &bot.usage_days {
                let age = today_num - d.day;
                if (0..7).contains(&age) && d.cost_usd.is_finite() && d.cost_usd > 0. {
                    week.days[6 - age as usize] += d.cost_usd;
                }
            }
        }
        week.average = week.days.iter().sum::<f64>() / 7.;
        week
    }

    pub fn bars(&self, cx: &App) -> Div {
        let max = self.days.iter().copied().fold(0.01, f64::max);
        let scale = 10f64.powf(max.log10().floor());
        let step = ((max / scale / 2.).floor()).max(1.) * scale;
        let height = |v: f64| (v / max.max(step * 2.) * 144.) as f32;
        let mut plot = h_flex()
            .relative()
            .h(px(196.))
            .mt(px(8.))
            .pl(px(34.))
            .pb(px(22.))
            .items_end()
            .gap(px(6.))
            .text_size(fonts::ui(cx, 11.))
            .text_color(ui::tx3(cx));
        for i in 0..3 {
            let cost = i as f64 * step;
            let y = 22. + height(cost);
            plot = plot
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom(px(y - 7.))
                        .text_color(ui::tx4(cx))
                        .child(format!("US$ {cost}").replace('.', ",")),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(34.))
                        .right_0()
                        .bottom(px(y))
                        .h(px(1.))
                        .bg(a::borda(cx)),
                );
        }
        let y = 22. + height(self.average);
        plot = plot
            .child(
                div()
                    .absolute()
                    .left(px(34.))
                    .right_0()
                    .bottom(px(y))
                    .border_t_1()
                    .border_dashed()
                    .border_color(ui::tx4(cx)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(40.))
                    .bottom(px(y + 1.))
                    .child(format!("média {}", usd(self.average))),
            );
        for (i, cost) in self.days.iter().enumerate() {
            let today = i == 6;
            let label = if today {
                "Hoje"
            } else {
                DAYS[(self.first + i) % 7]
            };
            let hover = ui::tx3(cx);
            plot = plot.child(
                v_flex()
                    .group("day-bar")
                    .id(("cost-day", i))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .h_full()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .mb(px(4.))
                            .text_color(a::tinta(cx))
                            .child(usd(*cost))
                            .when(!today, |v| {
                                v.opacity(0.).group_hover("day-bar", |s| s.opacity(1.))
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(36.))
                            .rounded_t(px(4.))
                            .h(px(height(*cost).max(2.)))
                            .bg(if today {
                                ui::tx2(cx)
                            } else {
                                a::vidro_forte(cx)
                            })
                            .group_hover("day-bar", move |s| s.bg(hover)),
                    )
                    .child(div().absolute().bottom(px(-20.)).child(label)),
            );
        }
        panel("Custo por dia", "· últimos 7 dias", cx).child(plot)
    }

    pub fn sources(&self, cx: &App) -> Div {
        let mut entries = self.origins.iter().collect::<Vec<_>>();
        entries.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        let max = entries.first().map_or(0., |e| e.1.1).max(0.01);
        let mut body = panel("Semana por origem", "· seg. a hoje", cx).gap(px(5.));
        let mut total = 0;
        for (name, (count, cost)) in entries {
            total += count;
            body = body.child(
                h_flex()
                    .gap(px(10.))
                    .h(px(26.))
                    .text_size(fonts::ui(cx, 12.))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(a::vidro(cx))
                            .child(
                                div()
                                    .w(relative((*cost / max) as f32))
                                    .h_full()
                                    .rounded(px(3.))
                                    .bg(ui::tx3(cx)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(34.))
                            .text_right()
                            .text_color(ui::tx3(cx))
                            .child(format!("{count}×")),
                    )
                    .child(div().min_w(px(64.)).text_right().child(usd(*cost))),
            );
        }
        body.child(
            h_flex()
                .gap(px(10.))
                .mt(px(4.))
                .pt(px(9.))
                .border_t_1()
                .border_color(a::borda(cx))
                .text_size(fonts::ui(cx, 12.))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Total"),
                )
                .child(div().text_color(ui::tx3(cx)).child(format!("{total}×")))
                .child(div().min_w(px(64.)).text_right().child(usd(self.spent))),
        )
    }

    pub fn heat(&self, name: &str, cx: &App) -> Div {
        let max = self
            .hours
            .iter()
            .flatten()
            .copied()
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        let mut card = panel(format!("Quando {name} trabalha"), "", cx).gap(px(3.));
        for (day, hours) in self.hours.iter().enumerate() {
            let mut row = h_flex()
                .gap(px(3.))
                .text_size(fonts::ui(cx, 11.))
                .text_color(ui::tx4(cx))
                .child(div().w(px(30.)).child(DAYS[day]));
            for (h, n) in hours.iter().copied().enumerate() {
                let alpha = if n == 0 {
                    0.06
                } else {
                    0.15 + 0.85 * n as f32 / max
                };
                let tip = format!("{} {h}h · {n}", DAYS[day]);
                row = row.child(
                    div()
                        .id(("heat", day * 24 + h))
                        .flex_1()
                        .h(px(11.))
                        .rounded(px(3.))
                        .bg(ui::tx2(cx).opacity(alpha))
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                );
            }
            card = card.child(row);
        }
        card.child(
            h_flex()
                .pl(px(33.))
                .text_size(fonts::ui(cx, 11.))
                .text_color(ui::tx4(cx))
                .children(["0", "6", "12", "18"].map(|h| div().flex_1().child(h))),
        )
    }
}
