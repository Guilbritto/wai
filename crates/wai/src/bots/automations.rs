//! 11 · Automações (`#automacoes`): each automation as one sentence, the day's timeline above.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Timelike};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::automation::AutoEdit;
use super::autoui::{self as ui, Kind, Tone};
use super::botpage::BotTab;
use super::routines::{Routine, Seg, failure_streak, presets};
use super::runs::{Run, RunFilter, RunStatus, hour, local};
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

/// What the automation pages keep between frames.
#[derive(Default)]
pub(super) struct Auto {
    /// The poll of event triggers; it only exists while one is on.
    pub poll: Option<Task<()>>,
    /// Why a source (`gh`) could not be read, by automation.
    pub errors: HashMap<u64, String>,
    pub edit: Option<AutoEdit>,
    /// The run shown in the receipt.
    pub run: Option<u64>,
    pub filter: RunFilter,
    /// The toggle that just moved (its knob slides for 180 ms).
    pub toggled: Option<(u64, Instant)>,
}

/// `.hd8`: the last runs, oldest first. Grey ran, hollow was skipped, white brought something,
/// red failed.
fn history(runs: &[Run], routine: u64) -> Vec<(RunStatus, bool)> {
    let mut last: Vec<_> = runs
        .iter()
        .filter(|r| r.routine == routine && r.status != RunStatus::Running)
        .take(8)
        .map(|r| (r.status, r.brought))
        .collect();
    last.reverse();
    last
}

/// `✓ 9h14 · item e auxiliar`, `↷ ignorada às 8h02 · PR em rascunho`: the last run in a line.
fn last_line(runs: &[Run], routine: u64) -> (String, bool) {
    let Some(r) = runs
        .iter()
        .find(|r| r.routine == routine && r.status != RunStatus::Running)
    else {
        return ("ainda não rodou".into(), false);
    };
    let at = local(r.started).map(hour).unwrap_or_default();
    match r.status {
        RunStatus::Skipped => (
            format!(
                "↷ ignorada às {at} · {}",
                r.result.trim_start_matches("ignorada: ")
            ),
            false,
        ),
        RunStatus::Failed => (
            format!("✕ {at} · {}", r.result.trim_start_matches("falhou: ")),
            true,
        ),
        _ => (format!("✓ {at} · {}", r.result), false),
    }
}

/// A sentence as one wrapping text: bold words, dim arrows.
fn sentence(segs: &[Seg], off: bool, cx: &App) -> StyledText {
    let mut text = String::new();
    let mut marks = Vec::new();
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        color: Some(if off { ui::tx2(cx) } else { a::tinta(cx) }),
        ..Default::default()
    };
    let arrow = HighlightStyle {
        color: Some(ui::tx4(cx)),
        ..Default::default()
    };
    for seg in segs {
        let start = text.len();
        match seg {
            Seg::Plain(t) => text.push_str(t),
            Seg::Bold(t) => {
                text.push_str(t);
                marks.push((start..text.len(), bold));
            }
            Seg::Arrow => {
                text.push_str("  →  ");
                marks.push((start..text.len(), arrow));
            }
        }
    }
    StyledText::new(text).with_highlights(marks)
}

impl Bots {
    pub(super) fn automations(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Local::now();
        let bot = self.focus;
        let name = self.store.bots[bot].current.profile.name.clone();
        let own: Vec<usize> = self
            .store
            .routines
            .iter()
            .enumerate()
            .filter(|(_, r)| r.bot == bot && r.builtin.is_none())
            .map(|(i, _)| i)
            .collect();
        let on = own.iter().filter(|i| self.store.routines[**i].on()).count();

        let mut cards = v_flex().gap(px(10.));
        for (n, i) in own.iter().enumerate() {
            let card = self.automation_card(*i, &name, now, cx);
            cards = cards.child(motion::rise(("au-rise", n), n, card));
        }
        if own.is_empty() {
            cards = cards.child(
                div()
                    .py(px(18.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(ui::tx3(cx))
                    .child("Nenhuma automação ainda. Crie uma para que o bot trabalhe sozinho."),
            );
        }

        let mut built = v_flex().gap(px(10.));
        for p in presets() {
            let at = self
                .store
                .routines
                .iter()
                .position(|r| r.bot == bot && r.builtin.as_deref() == Some(p.key));
            built = built.child(self.builtin_card(&p, at, now, cx));
        }

        let section = |title: &str, sub: String, cx: &App| {
            h_flex()
                .gap(px(8.))
                .mt(px(22.))
                .mb(px(10.))
                .child(
                    div()
                        .text_size(fonts::ui(cx, 14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(ui::tx3(cx))
                        .child(sub),
                )
        };
        let page = v_flex()
            .id("automations-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(28.))
            .pt(px(22.))
            .pb(px(40.))
            .child(self.day_card(now, cx))
            .child(
                section(
                    "Automações",
                    format!("{on} ligadas · rodam com o wai aberto"),
                    cx,
                )
                .child(div().flex_1())
                .child(
                    ui::btn(
                        "new-automation",
                        Some(Lucide::Plus),
                        "Nova automação",
                        Kind::Primary,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.open_editor(None, None, w, cx))),
                ),
            )
            .child(cards)
            .child(section(
                "Integradas",
                "Todo bot tem as duas. Dá para ajustar em Ajustes.".into(),
                cx,
            ))
            .child(built)
            .when_some(self.task_candidates(cx), |d, c| {
                d.child(div().mt(px(22.)).child(c))
            })
            .into_any_element();
        let _ = window;
        self.bot_frame(BotTab::Automations, page, window, cx)
    }

    /// One automation as a card: icon, name and kind, the toggle, the sentence, the last runs.
    fn automation_card(
        &self,
        i: usize,
        bot_name: &str,
        now: DateTime<Local>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let r = &self.store.routines[i];
        let (id, on) = (r.id, r.on());
        let strikes = failure_streak(&self.store.runs, id);
        let broken = strikes >= super::routines::STRIKES && !on;
        let (last, last_failed) = last_line(&self.store.runs, id);
        let error = self.auto.errors.get(&id).cloned();
        let slide = self
            .auto
            .toggled
            .is_some_and(|(t, at)| t == id && at.elapsed() < Duration::from_millis(220));
        let squares = history(&self.store.runs, id);
        let hover = a::borda_forte(cx);
        let off = !on;
        v_flex()
            .id(("automation", id as usize))
            .cursor_pointer()
            .flex_none()
            .child(
                h_flex()
                    .items_start()
                    .gap(px(14.))
                    .px(px(16.))
                    .py(px(15.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(a::borda(cx))
                    .when(on, |d| d.bg(a::noite(cx)))
                    .hover(move |s| s.border_color(hover))
                    .child(
                        div()
                            .flex_none()
                            .size(px(32.))
                            .rounded(px(8.))
                            .bg(a::vidro(cx))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::glyph(
                                r.icon(),
                                17.,
                                if r.kind() == "evento" {
                                    a::tinta_2(cx)
                                } else {
                                    ui::tx2(cx)
                                },
                            )),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .text_size(fonts::ui(cx, 13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(r.name())
                                    .child(ui::chip(r.kind(), None, Tone::Plain, cx))
                                    .when(broken, |d| {
                                        d.child(ui::chip(
                                            format!("{} falhas", strikes),
                                            Some(Lucide::CircleAlert),
                                            Tone::Err,
                                            cx,
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .mt(px(5.))
                                    .text_size(fonts::ui(cx, 13.))
                                    .line_height(relative(1.55))
                                    .text_color(if off { ui::tx3(cx) } else { ui::tx2(cx) })
                                    .child(sentence(&r.sentence(bot_name, now), off, cx)),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap(px(12.))
                                    .mt(px(9.))
                                    .text_size(fonts::ui(cx, 12.))
                                    .text_color(ui::tx3(cx))
                                    .child(squares_row(&squares, cx))
                                    .child(
                                        div()
                                            .text_color(if last_failed || broken {
                                                a::erro(cx)
                                            } else {
                                                ui::tx3(cx)
                                            })
                                            .child(last),
                                    )
                                    .child(div().text_color(ui::tx4(cx)).child("·"))
                                    .child(format!("próxima: {}", r.next_text(now))),
                            )
                            .when_some(error, |d, e| {
                                d.child(
                                    h_flex()
                                        .mt(px(6.))
                                        .gap(px(6.))
                                        .text_size(fonts::ui(cx, 12.))
                                        .text_color(a::ambar_text(cx))
                                        .child(ui::glyph(
                                            Lucide::TriangleAlert,
                                            13.,
                                            a::ambar_text(cx),
                                        ))
                                        .child(e),
                                )
                            }),
                    )
                    .child(v_flex().ml_auto().items_end().gap(px(8.)).child(
                        ui::toggle(("auto-tg", id as usize), id, on, slide, cx).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_routine(id, cx);
                            }),
                        ),
                    )),
            )
            .on_click(cx.listener(move |this, _, w, cx| this.open_editor(Some(id), None, w, cx)))
    }

    /// An integrated automation: it exists in the store once switched on.
    fn builtin_card(
        &self,
        p: &super::routines::Preset,
        at: Option<usize>,
        now: DateTime<Local>,
        cx: &mut Context<Self>,
    ) -> Div {
        let routine = at.map(|i| &self.store.routines[i]);
        let on = routine.is_some_and(Routine::on);
        let id = routine.map_or(0, |r| r.id);
        let (last, failed) = last_line(&self.store.runs, id);
        let next = match routine {
            Some(r) if on => {
                let due = r
                    .due
                    .and_then(|d| chrono::Utc.timestamp_opt(d, 0).single())
                    .map(|t| super::routines::day_word(t.with_timezone(&Local), now));
                due.unwrap_or_default()
            }
            _ => "desligada".into(),
        };
        let key = p.key;
        let slide = self
            .auto
            .toggled
            .is_some_and(|(t, at)| t == id && id != 0 && at.elapsed() < Duration::from_millis(220));
        let squares = history(&self.store.runs, id);
        let off = !on;
        h_flex()
            .items_start()
            .gap(px(14.))
            .px(px(16.))
            .py(px(15.))
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda(cx))
            .when(on, |d| d.bg(a::noite(cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(32.))
                    .rounded(px(8.))
                    .bg(a::vidro(cx))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ui::glyph(p.icon, 17., ui::tx2(cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .text_size(fonts::ui(cx, 13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.title)
                            .child(ui::chip("integrada", None, Tone::Plain, cx)),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .text_size(fonts::ui(cx, 13.))
                            .line_height(relative(1.55))
                            .text_color(if off { ui::tx3(cx) } else { ui::tx2(cx) })
                            .child(sentence(&p.sentence, off, cx)),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .mt(px(9.))
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(ui::tx3(cx))
                            .child(squares_row(&squares, cx))
                            .child(
                                div()
                                    .text_color(if failed { a::erro(cx) } else { ui::tx3(cx) })
                                    .child(last),
                            )
                            .child(div().text_color(ui::tx4(cx)).child("·"))
                            .child(format!("próxima: {next}")),
                    ),
            )
            .child(
                v_flex().ml_auto().items_end().child(
                    ui::toggle(("builtin-tg", key.len() + id as usize), id, on, slide, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_builtin(key, cx))),
                ),
            )
    }

    /// Switches an automation on or off.
    pub(super) fn toggle_routine(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.routine_at(id) else { return };
        let r = &mut self.store.routines[i];
        let now = Local::now();
        r.set_on(!r.on(), now);
        self.auto.toggled = Some((id, Instant::now()));
        self.changed(cx);
        self.settle(cx);
    }

    /// Switches on one of the automations every bot has, creating it the first time.
    pub(super) fn toggle_builtin(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let bot = self.focus;
        let id = match self
            .store
            .routines
            .iter()
            .find(|r| r.bot == bot && r.builtin.as_deref() == Some(key))
        {
            Some(r) => r.id,
            None => {
                let Some(p) = presets().into_iter().find(|p| p.key == key) else {
                    return;
                };
                let id = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                let mut r = Routine::blank(bot, id);
                r.title = p.title.into();
                r.task = p.task.into();
                r.when = Some(p.when);
                r.builtin = Some(key.into());
                r.dest = super::routines::Dest::Chat;
                r.check = String::new();
                self.store.routines.push(r);
                id
            }
        };
        self.toggle_routine(id, cx);
    }

    /// Repaints when the toggle's slide is over, so the card settles into its resting state.
    fn settle(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(240))
                .await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// The card with the day: counts, the line from 0h to 24h, a dot per run.
    fn day_card(&self, now: DateTime<Local>, cx: &mut Context<Self>) -> Div {
        let bot = self.focus;
        let today = now.date_naive();
        let todays: Vec<&Run> = self
            .store
            .runs
            .iter()
            .filter(|r| r.bot == bot && local(r.started).is_some_and(|t| t.date_naive() == today))
            .collect();
        let skipped = todays
            .iter()
            .filter(|r| r.status == RunStatus::Skipped)
            .count();
        let counts = if todays.is_empty() {
            "nenhuma execução ainda".to_owned()
        } else {
            let n = todays.len();
            let mut s = format!("{n} {}", if n == 1 { "execução" } else { "execuções" });
            if skipped > 0 {
                s.push_str(&format!(
                    ", {skipped} {} pela verificação prévia",
                    if skipped == 1 {
                        "ignorada"
                    } else {
                        "ignoradas"
                    }
                ));
            }
            s
        };
        let day = |t: DateTime<Local>| {
            (f64::from(t.hour()) * 3600. + f64::from(t.minute()) * 60. + f64::from(t.second()))
                / 86400.
        };
        // (position, filled, dashed, red, tooltip)
        let mut marks: Vec<(f64, u8, String)> = Vec::new();
        for r in &todays {
            let Some(t) = local(r.started) else { continue };
            let kind = match r.status {
                RunStatus::Skipped => 1,
                RunStatus::Failed => 3,
                _ => 0,
            };
            marks.push((
                day(t),
                kind,
                format!("{} · {}: {}", t.format("%H:%M"), r.title, r.result),
            ));
        }
        for r in self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == bot && r.on())
        {
            if let super::routines::When::Agenda(s) = r.when() {
                for t in s.on_day(today).into_iter().filter(|t| *t > now) {
                    marks.push((day(t), 2, format!("{} · {}", t.format("%H:%M"), r.name())));
                }
            }
        }
        let here = day(now) as f32;
        let strong = a::tinta(cx);
        let tx = ui::tx2(cx);
        let mut strip = div()
            .relative()
            .h(px(66.))
            .mt(px(6.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(26.))
                    .h(px(2.))
                    .rounded(px(2.))
                    .bg(a::vidro_forte(cx)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(26.))
                    .h(px(2.))
                    .w(relative(here))
                    .rounded(px(2.))
                    .bg(a::borda_forte(cx)),
            );
        for (n, (pos, kind, tip)) in marks.into_iter().enumerate() {
            let dot = div()
                .id(("day-mark", n))
                .absolute()
                .top(px(20.))
                .left(relative(pos as f32))
                .ml(px(-7.))
                .size(px(14.))
                .rounded_full()
                .border_2()
                .map(|d| match kind {
                    0 => d.border_color(tx).bg(tx),
                    1 => d.border_color(ui::tx4(cx)).border_dashed().bg(a::noite(cx)),
                    3 => d.border_color(a::erro(cx)).bg(a::erro(cx)),
                    _ => d.border_color(ui::tx3(cx)).bg(a::noite(cx)),
                })
                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx));
            strip = strip.child(dot);
        }
        strip = strip.child(
            div()
                .absolute()
                .top(px(8.))
                .left(relative(here))
                .w(px(1.))
                .h(px(38.))
                .bg(a::tinta_2(cx))
                .child(
                    div()
                        .absolute()
                        .top(px(-14.))
                        .left(px(-20.))
                        .w(px(41.))
                        .text_center()
                        .text_size(fonts::ui(cx, 11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tx)
                        .child("agora"),
                ),
        );
        for h in [0., 6., 12., 18., 24.] {
            strip = strip.child(
                div()
                    .absolute()
                    .top(px(42.))
                    .left(relative(h as f32 / 24.))
                    .ml(px(-20.))
                    .w(px(40.))
                    .text_center()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(ui::tx4(cx))
                    .child(format!("{h}h")),
            );
        }
        v_flex()
            .flex_none()
            .px(px(18.))
            .pt(px(16.))
            .pb(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda(cx))
            .bg(a::noite(cx))
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Hoje")
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(ui::tx3(cx))
                            .child(format!("· {counts}")),
                    )
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .id("history-link")
                            .cursor_pointer()
                            .gap(px(4.))
                            .text_size(fonts::ui(cx, 12.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(ui::tx3(cx))
                            .hover(move |s| s.text_color(strong))
                            .child("Histórico de execuções")
                            .child(ui::glyph(Lucide::ArrowRight, 13., ui::tx3(cx)))
                            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Runs, cx))),
                    ),
            )
            .child(strip)
    }
}

/// `.hd8`: eight-pixel squares, three apart.
fn squares_row(squares: &[(RunStatus, bool)], cx: &App) -> Div {
    h_flex()
        .gap(px(3.))
        .children(squares.iter().map(|(status, brought)| {
            let sq = div().size(px(8.)).rounded(px(2.));
            match (status, brought) {
                (RunStatus::Skipped, _) => sq.border_1().border_color(a::borda_forte(cx)),
                (RunStatus::Failed, _) => sq.bg(a::erro(cx)),
                (_, true) => sq.bg(a::tinta(cx)),
                _ => sq.bg(ui::tx3(cx)),
            }
        }))
}

use chrono::TimeZone as _;
