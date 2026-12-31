use super::model::Outcome;
use super::view::{action, card, heading, note, when};
mod charts;

use super::{
    BotEvent, Bots, autoui as ui,
    botpage::{BotTab, budget_ring},
};
use crate::appearance::fonts;
use crate::aurora as a;
use charts::Week;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl Bots {
    pub(super) fn evals(&self, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let revision = bot.current.number;
        let mut body=v_flex().gap_3()
            .child(heading(format!("{}   ·   v{revision}",bot.current.profile.name),cx))
            .child(note(bot.score(revision),cx))
            .child(note("Cada caso usa o agente e as permissões reais do projeto. A pontuação compara a resposta final e o número de chamadas.",cx))
            .child(h_flex().gap_2().child(action(cx,"new-eval","Novo caso",true,|this,w,cx|this.edit_case(0,w,cx)))
                .when(!bot.cases.is_empty(),|v|v.child(action(cx,"suite","Executar todos",false,|this,_,cx|this.evaluate(None,cx)))));
        if let Some(job) = self
            .jobs
            .iter()
            .find(|j| j.bot == self.focus && j.case.is_some())
        {
            body = body.child(self.job_card(job, cx));
        }
        for case in &bot.cases {
            let id = case.id;
            let latest = bot
                .receipts
                .iter()
                .find(|r| r.case == Some(id) && r.revision == revision);
            let previous = bot.latest(case, revision.saturating_sub(1));
            body = body.child(
                card(cx)
                    .child(heading(case.name.clone(), cx))
                    .child(case.task.clone())
                    .child(note(case.rules(), cx))
                    .when_some(latest, |v, r| {
                        v.child(
                            div()
                                .text_color(if r.outcome == Outcome::Passed {
                                    a::ok(cx)
                                } else {
                                    a::ambar_text(cx)
                                })
                                .child(format!(
                                    "{}   {}",
                                    r.outcome.label(),
                                    r.failures.join(" · ")
                                )),
                        )
                        .when(!r.answer.is_empty(), |v| v.child(r.answer.clone()))
                    })
                    .when_some(previous, |v, r| {
                        v.child(note(
                            format!(
                                "v{}   ·   {}   ·   {}",
                                r.revision,
                                r.agent,
                                r.outcome.label()
                            ),
                            cx,
                        ))
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .child(action(
                                cx,
                                ("run", id as usize),
                                "Executar",
                                true,
                                move |this, _, cx| this.evaluate(Some(id), cx),
                            ))
                            .child(action(
                                cx,
                                ("case", id as usize),
                                "Editar",
                                false,
                                move |this, w, cx| this.edit_case(id, w, cx),
                            )),
                    ),
            );
        }
        body
    }
}

fn usd(n: f64) -> String {
    format!("US$ {n:.2}").replace('.', ",")
}

pub(super) fn panel(title: impl Into<SharedString>, detail: &str, cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .p(px(16.))
        .rounded(px(12.))
        .border_1()
        .border_color(a::borda(cx))
        .child(
            h_flex()
                .gap(px(8.))
                .mb(px(9.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
                .child(note(detail.to_owned(), cx)),
        )
}

impl Bots {
    pub(super) fn activity(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.warm_faces(window);
        let tasks = self.conversation_tasks(cx);
        let wide = f32::from(window.viewport_size().width) >= 1030.;
        let week = Week::for_bot(self);
        let bot = &self.store.bots[self.focus];
        let name = &bot.current.profile.name;
        let limit = bot.current.profile.budget;
        let ratio = limit
            .filter(|n| *n > 0)
            .map_or(0., |n| (week.spent / n as f64) as f32);
        let jobs = self
            .jobs
            .iter()
            .filter(|j| j.bot == self.focus)
            .collect::<Vec<_>>();
        let waiting = jobs.iter().filter(|j| j.needs_you(cx)).count();
        let active = jobs.iter().filter(|j| j.session.is_some()).count();
        let kpi = |amount: String, caption: String, ring: bool| {
            h_flex()
                .min_w_0()
                .gap(px(14.))
                .p(px(16.))
                .min_h(px(89.))
                .rounded(px(12.))
                .border_1()
                .border_color(a::borda(cx))
                .when(ring, |v| v.child(budget_ring(ratio, 52., 6., cx)))
                .child(
                    v_flex()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(fonts::ui(cx, 24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(amount),
                        )
                        .child(note(caption, cx).text_color(ui::tx3(cx))),
                )
        };
        let metrics = div()
            .grid()
            .grid_cols(if wide { 4 } else { 2 })
            .gap(px(12.))
            .child(kpi(
                usd(week.spent),
                limit.map_or_else(
                    || "nesta semana".into(),
                    |v| format!("de US$ {v} nesta semana"),
                ),
                true,
            ))
            .child(kpi(
                week.count.to_string(),
                format!("execuções em 7 dias · {} ignoradas", week.skipped),
                false,
            ))
            .child(kpi(
                usd(week.average),
                "média por dia nos últimos 7".into(),
                false,
            ))
            .child(kpi(
                active.to_string(),
                format!("auxiliares · {waiting} pendências"),
                false,
            ));
        let mut waits = panel("Esperas", &waiting.to_string(), cx);
        let mut helpers = panel("Auxiliares", "", cx);
        for job in jobs {
            let target = job.target;
            let row = |kind: &'static str| {
                super::view::link_row(
                    (kind, job.id as usize),
                    super::view::first_line(&job.task),
                    self.job_state(job, cx).to_owned(),
                    cx,
                )
            };
            if job.needs_you(cx) {
                waits = waits.child(
                    row("wait")
                        .on_click(cx.listener(move |this, _, w, cx| this.select(target, w, cx))),
                );
            }
            if let Some(chat) = job.session.clone() {
                helpers = helpers.child(row("helper").on_click(
                    cx.listener(move |_, _, _, cx| cx.emit(BotEvent::Inspect(chat.clone()))),
                ));
            }
        }
        if waiting == 0 {
            waits = waits.child(note("Nada esperando por você.", cx));
        }
        if active == 0 {
            helpers = helpers.child(note("Nenhuma sessão auxiliar em andamento.", cx));
        }
        let row = || {
            h_flex()
                .items_stretch()
                .gap(px(12.))
                .when(!wide, |r| r.flex_col())
        };
        let charts = row()
            .child(week.bars(cx).when(wide, |v| v.w(relative(0.56))))
            .child(week.sources(cx).when(wide, |v| v.flex_1()));
        let status = row()
            .child(week.heat(name, cx).when(wide, |v| v.w(relative(0.37))))
            .child(waits.when(wide, |v| v.flex_1()))
            .child(helpers.when(wide, |v| v.flex_1()));
        let mut recent = panel("Atividade recente", "", cx);
        if bot.receipts.is_empty() {
            recent = recent.child(note(
                "As execuções e os resultados das avaliações aparecem aqui.",
                cx,
            ));
        }
        for (i, r) in bot.receipts.iter().enumerate() {
            let chat = self
                .source
                .get(&(self.focus, r.finished))
                .and_then(|s| s.upgrade());
            let saved = r.session.clone();
            recent = recent.child(
                v_flex()
                    .py(px(10.))
                    .gap(px(5.))
                    .border_t_1()
                    .border_color(a::borda(cx))
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(note(when(r.finished), cx))
                            .child(div().flex_1().min_w_0().child(r.label.clone()))
                            .child(note(r.outcome.label(), cx))
                            .children(r.cost.map(usd))
                            .when(chat.is_some() || saved.is_some(), |v| {
                                v.child(
                                    ui::btn(
                                        ("inspect-receipt", i),
                                        Some(Lucide::ArrowRight),
                                        "Ver execução",
                                        ui::Kind::Ghost,
                                        true,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |_, _, _, cx| {
                                            if let Some(s) = &chat {
                                                cx.emit(BotEvent::Inspect(s.clone()));
                                            } else if let Some(saved) = &saved {
                                                cx.emit(BotEvent::OpenSession(saved.clone()));
                                            }
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(note(
                        format!(
                            "{} · {} · v{} · {} s · {} chamadas · {} edições",
                            r.agent,
                            r.model.as_deref().unwrap_or("Modelo padrão"),
                            r.revision,
                            r.seconds,
                            r.tools,
                            r.edits
                        ),
                        cx,
                    ))
                    .when(!r.failures.is_empty(), |v| {
                        v.child(note(r.failures.join(" · "), cx))
                    })
                    .when(!r.answer.is_empty(), |v| v.child(r.answer.clone())),
            );
        }
        let body = v_flex()
            .id("activity-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(28.))
            .pb(px(36.))
            .when_some(tasks, |v, strip| {
                v.child(
                    div()
                        .pt(px(16.))
                        .mx_auto()
                        .w_full()
                        .max_w(px(980.))
                        .child(strip),
                )
            })
            .child(
                v_flex()
                    .pt(px(22.))
                    .gap(px(12.))
                    .flex_none()
                    .child(metrics)
                    .child(charts)
                    .child(status)
                    .child(recent),
            )
            .into_any_element();
        self.bot_frame(BotTab::Activity, body, window, cx)
    }
}
