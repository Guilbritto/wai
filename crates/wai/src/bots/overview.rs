//! 05 · Visão geral (`#tripulacao` in WAI-V4.html): the star chart, what needs you and the day.
use chrono::{Datelike, Local, TimeZone, Timelike, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::Mood;
use super::cards::{push_button, serif};
use super::constellation::{Badge, Crew, Link};
use super::i18n;
use super::model::{Outcome, Target};
use super::view::{action, first_line, heading, note};
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

const WEEKDAYS: [&str; 7] = [
    "Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo",
];
const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// "Bom dia." / "Boa tarde." / "Boa noite." by the local hour.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn greeting(hour: u32) -> &'static str {
    i18n::greeting(wai_settings::UiLanguage::Portuguese, hour)
}

fn dollars(lang: wai_settings::UiLanguage, v: f64) -> String {
    i18n::money(lang, v)
}

/// A section title (`.st-t`): the name, an optional count and a link at the right.
fn section_title(text: &'static str, cx: &App) -> Div {
    h_flex()
        .gap(px(8.))
        .mb(px(10.))
        .items_center()
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn side_link(
    id: &'static str,
    text: &'static str,
    cx: &Context<Bots>,
    f: impl Fn(&mut Bots, &mut Window, &mut Context<Bots>) + 'static,
) -> Stateful<Div> {
    let hover = a::tinta(cx);
    h_flex()
        .id(id)
        .ml_auto()
        .gap(px(4.))
        .items_center()
        .cursor_pointer()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::NORMAL)
        .text_color(a::nevoa_2(cx))
        .hover(move |s| s.text_color(hover))
        .child(text)
        .child(Icon::new(Lucide::ArrowRight).size(px(13.)))
        .on_click(cx.listener(move |this, _, w, cx| f(this, w, cx)))
}

fn panel(cx: &App) -> Div {
    v_flex()
        .p(px(16.))
        .min_w_0()
        .rounded(px(12.))
        .bg(a::noite(cx))
        .border_1()
        .border_color(a::borda(cx))
}

impl Bots {
    pub(super) fn overview(&self, cx: &Context<Self>) -> Div {
        let overview = self.page == Page::Overview;
        let mut body = v_flex().gap_3();
        if overview {
            let count = self.store.bots.iter().filter(|b| !b.paused).count();
            body = body
                .child(heading(
                    self.project
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    cx,
                ))
                .child(note(
                    format!(
                        "{count} bots ativos   ·   {} grupos   ·   {} tarefas em andamento",
                        self.store.groups.len(),
                        self.jobs.len()
                    ),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .child(action(
                            cx,
                            "create",
                            i18n::t(self.language, i18n::NEW_BOT),
                            true,
                            |this, w, cx| this.begin_hire(None, w, cx),
                        ))
                        .child(action(
                            cx,
                            "group",
                            i18n::t(self.language, i18n::NEW_GROUP),
                            false,
                            |this, w, cx| this.room(None, w, cx),
                        ))
                        .child(action(
                            cx,
                            "import-bot",
                            i18n::t(self.language, i18n::IMPORT_WAIBOT),
                            false,
                            |this, w, cx| this.import_profile(w, cx),
                        )),
                );
        }
        let jobs = self
            .jobs
            .iter()
            .filter(|j| overview || j.needs_you(cx))
            .collect::<Vec<_>>();
        if jobs.is_empty() {
            body = body.child(note(
                if overview {
                    i18n::t(self.language, i18n::PICK_BOT_OR_ROOM)
                } else {
                    i18n::t(self.language, i18n::NO_PENDING_DECISIONS)
                },
                cx,
            ));
        }
        for j in jobs {
            let target = j.target;
            body = body.child(self.job_card(j, cx).child(h_flex().child(action(
                cx,
                ("show-job", j.id as usize),
                i18n::t(self.language, i18n::OPEN_CHAT),
                false,
                move |this, w, cx| this.select(target, w, cx),
            ))));
        }
        body
    }
}

/// What a receipt says happened, for the day's feed.
fn outcome_verb(lang: wai_settings::UiLanguage, o: Outcome) -> &'static str {
    match o {
        Outcome::Completed => i18n::t(lang, ("concluiu", "completed")),
        Outcome::Passed => i18n::t(lang, ("passou em", "passed")),
        Outcome::Failed => i18n::t(lang, ("falhou em", "failed")),
        Outcome::Cancelled => i18n::t(lang, ("cancelou", "cancelled")),
        Outcome::Interrupted => i18n::t(lang, ("foi interrompido em", "was interrupted in")),
        Outcome::Modified => i18n::t(lang, ("alterou", "modified")),
    }
}

impl Bots {
    /// What each bot shows on the chart: its face, state and what it is doing.
    fn crew(&mut self, limit: usize, window: &mut Window, cx: &App) -> Vec<Crew> {
        (0..self.store.bots.len().min(limit))
            .map(|bot| {
                let mood = self.mood(bot, cx);
                let look = self.store.bots[bot].current.profile.look;
                let job = self.jobs.iter().find(|j| j.involves(bot));
                let line = match (mood, job) {
                    (Mood::Ask, _) => i18n::t(self.language, i18n::NEEDS_YOU).to_owned(),
                    (Mood::Work, Some(j)) => first_line(&j.task),
                    (m, _) => i18n::mood_label(self.language, m).to_owned(),
                };
                Crew {
                    bot,
                    face: self.thumbs.get_mood(look, mood, window),
                    name: self.store.bots[bot].current.profile.name.clone(),
                    line,
                    need: mood == Mood::Ask,
                    badge: match mood {
                        Mood::Ask => Some(Badge::Need),
                        Mood::Pause => Some(Badge::Pause),
                        Mood::Work => Some(Badge::Work),
                        Mood::Error => Some(Badge::Fail),
                        Mood::Done => Some(Badge::Done),
                        _ => None,
                    },
                    count: self
                        .jobs
                        .iter()
                        .filter(|j| j.bot == bot && j.needs_you(cx))
                        .count(),
                }
            })
            .collect()
    }

    /// The receipts finished since local midnight: bot, time, text and cost.
    fn today_receipts(&self) -> Vec<(usize, i64, String, Option<f64>, Outcome)> {
        let today = super::model::today_day();
        let mut out = Vec::new();
        for (i, b) in self.store.bots.iter().enumerate() {
            for r in b
                .receipts
                .iter()
                .filter(|r| super::model::local_day(r.finished) == Some(today))
            {
                out.push((i, r.finished, r.label.clone(), r.cost, r.outcome));
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.1));
        out
    }

    fn crew_links(&self) -> Vec<Link> {
        self.jobs
            .iter()
            .filter_map(|j| {
                j.from.map(|from| Link {
                    from,
                    to: j.bot,
                    live: !j.review,
                    label: Some(format!(
                        "{} · {}",
                        i18n::t(self.language, ("repasse", "handoff")),
                        first_line(&j.task)
                    )),
                })
            })
            .chain(
                self.store
                    .groups
                    .iter()
                    .filter(|g| !g.collection && g.members.len() > 1)
                    .map(|g| Link {
                        from: g.members[0],
                        to: g.members[1],
                        live: false,
                        label: None,
                    }),
            )
            .collect()
    }

    /// 05 · Visão geral.
    pub(super) fn overview_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.store.bots.is_empty() {
            return self.welcome_page(window, cx);
        }
        self.warm_faces(window);
        let now = Local::now();
        let wide = f32::from(window.viewport_size().width) >= 1240.;
        let requests = self.requests(cx);
        let receipts = self.today_receipts();
        let today = super::model::today_day();
        let runs_today: usize = (0..self.store.bots.len())
            .map(|i| {
                let bot = &self.store.bots[i];
                if !bot.usage_days.is_empty() {
                    bot.runs_since_day(today)
                } else {
                    receipts.iter().filter(|r| r.0 == i).count()
                }
            })
            .fold(0usize, usize::saturating_add);
        let l = self.language;
        let date = match l {
            wai_settings::UiLanguage::Portuguese => format!(
                "{}, {} de {} · {:02}:{:02}",
                WEEKDAYS[now.weekday().num_days_from_monday() as usize],
                now.day(),
                MONTHS[now.month0() as usize],
                now.hour(),
                now.minute()
            ),
            wai_settings::UiLanguage::English => now.format("%A, %B %-d · %H:%M").to_string(),
        };
        let waiting = requests.len();
        let lead = h_flex()
            .mt(px(8.))
            .gap(px(4.))
            .text_size(fonts::ui(cx, 14.))
            .text_color(a::nevoa(cx))
            .child(match (l, runs_today) {
                (wai_settings::UiLanguage::Portuguese, 1) => {
                    "Seus bots fizeram 1 coisa hoje.".into()
                }
                (wai_settings::UiLanguage::Portuguese, n) => {
                    format!("Seus bots fizeram {n} coisas hoje.")
                }
                (wai_settings::UiLanguage::English, 1) => {
                    "Your bots completed 1 item today.".into()
                }
                (wai_settings::UiLanguage::English, n) => {
                    format!("Your bots completed {n} items today.")
                }
            })
            .child(if waiting > 0 {
                div()
                    .text_color(a::brasa_text(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .child(match (l, waiting) {
                        (wai_settings::UiLanguage::Portuguese, 1) => {
                            "1 pedido de bot espera por você.".into()
                        }
                        (wai_settings::UiLanguage::Portuguese, n) => {
                            format!("{n} pedidos de bots esperam por você.")
                        }
                        (wai_settings::UiLanguage::English, 1) => {
                            "1 bot request is waiting for you.".into()
                        }
                        (wai_settings::UiLanguage::English, n) => {
                            format!("{n} bot requests are waiting for you.")
                        }
                    })
            } else {
                div().child(i18n::t(l, i18n::NO_WAITING_REQUESTS))
            });
        let head = h_flex()
            .items_end()
            .gap(px(16.))
            .mb(px(20.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(a::nevoa_2(cx))
                            .child(date),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .font_family(serif(cx))
                            .text_size(fonts::ui(cx, 44.))
                            .line_height(relative(1.))
                            .child(i18n::greeting(l, now.hour())),
                    )
                    .child(lead),
            )
            .child(
                push_button(
                    "ov-automations",
                    Some(Lucide::Zap),
                    i18n::t(l, i18n::TAB_AUTOMATIONS),
                    None,
                    false,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Automations, cx))),
            )
            .child(
                push_button(
                    "ov-new-bot",
                    Some(Lucide::Plus),
                    i18n::t(l, i18n::NEW_BOT),
                    None,
                    false,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Templates, cx))),
            );
        let strip = self.conversation_tasks(cx);
        let crew = self.crew(self.store.bots.len(), window, cx);
        let chart = self.crew_chart(&crew, &self.crew_links(), false, cx);
        let top = requests.first().map(|r| r.job);
        let mut column = v_flex()
            .gap(px(10.))
            .w(px(if wide { 336. } else { 0. }))
            .when(!wide, |c| c.w_full())
            .child(
                h_flex()
                    .mb(px(0.))
                    .gap(px(8.))
                    .items_center()
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::t(l, i18n::NEEDS_YOU))
                    .child(
                        div()
                            .px(px(6.))
                            .rounded(px(6.))
                            .line_height(px(18.))
                            .text_size(fonts::ui(cx, 11.))
                            .bg(if waiting > 0 {
                                a::brasa(cx).opacity(0.14)
                            } else {
                                a::vidro(cx)
                            })
                            .text_color(if waiting > 0 {
                                a::brasa_text(cx)
                            } else {
                                a::nevoa(cx)
                            })
                            .child(waiting.to_string()),
                    )
                    .child(side_link(
                        "ov-inbox",
                        i18n::t(l, i18n::NAV_INBOX),
                        cx,
                        |this, _, cx| this.go(Page::Inbox, cx),
                    )),
            );
        for (i, r) in requests.iter().take(3).enumerate() {
            column = column.child(motion::rise(
                ("ov-request", r.job as usize),
                i,
                self.request_card(r, Some(r.job) == top, true, false, cx),
            ));
        }
        if waiting == 0 {
            column = column.child(
                div()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(i18n::t(l, i18n::NO_BOT_REQUESTS)),
            );
        }
        column = column.child(
            h_flex()
                .mt(px(2.))
                .gap(px(12.))
                .items_center()
                .px(px(14.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(a::noite_2(cx))
                .border_1()
                .border_color(a::borda(cx))
                .text_size(fonts::ui(cx, 12.))
                .text_color(a::tinta_2(cx))
                .child(
                    Icon::new(Lucide::SquareTerminal)
                        .size(px(15.))
                        .text_color(a::nevoa_2(cx)),
                )
                .child(div().flex_1().child(if waiting > 3 {
                    match l {
                        wai_settings::UiLanguage::Portuguese => {
                            format!("Mais {} pedidos de bots.", waiting - 3)
                        }
                        wai_settings::UiLanguage::English => {
                            format!("{} more bot requests.", waiting - 3)
                        }
                    }
                } else {
                    i18n::t(l, i18n::NO_SESSION_REQUESTS).to_owned()
                }))
                .child(
                    push_button(
                        "ov-requests-more",
                        None,
                        i18n::t(l, i18n::VIEW),
                        None,
                        false,
                        true,
                        cx,
                    )
                    .bg(a::noite(cx).opacity(0.))
                    .border_0()
                    .text_color(a::nevoa(cx))
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Inbox, cx))),
                ),
        );
        let mut main_row = h_flex()
            .gap(px(16.))
            .items_start()
            .when(!wide, |r| r.flex_col());
        main_row = main_row
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!wide, |d| d.w_full())
                    .child(chart),
            )
            .child(column);
        // The day: what happened, what it cost and what is next.
        let feed = receipts.iter().take(9).enumerate().fold(
            v_flex(),
            |f, (i, (bot, at, label, _, outcome))| {
                let b = &self.store.bots[*bot].current.profile;
                let time = Utc
                    .timestamp_millis_opt(*at)
                    .single()
                    .map(|d| d.with_timezone(&Local).format("%H:%M").to_string())
                    .unwrap_or_default();
                let face = self.thumbs_peek(b.look);
                f.child(motion::rise(
                    ("ov-feed", i),
                    i,
                    h_flex()
                        .gap(px(10.))
                        .py(px(7.))
                        .items_start()
                        .text_size(fonts::ui(cx, 12.))
                        .child(
                            div()
                                .w(px(38.))
                                .flex_none()
                                .pt(px(3.))
                                .text_color(a::nevoa_2(cx).opacity(0.8))
                                .child(time),
                        )
                        .children(face.map(|f| img(f).size(px(20.)).flex_none()))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(1.))
                                .text_color(a::nevoa(cx))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(a::tinta(cx))
                                        .child(b.name.clone()),
                                )
                                .child(div().truncate().child(format!(
                                    "{} {}",
                                    outcome_verb(self.language, *outcome),
                                    first_line(label)
                                ))),
                        ),
                ))
            },
        );
        let per_bot = (0..self.store.bots.len())
            .map(|i| {
                let bot = &self.store.bots[i];
                let spent = if !bot.usage_days.is_empty() {
                    bot.spent_since_day(today)
                } else {
                    receipts
                        .iter()
                        .filter(|r| r.0 == i)
                        .filter_map(|r| r.3.filter(|c| c.is_finite() && *c > 0.0))
                        .sum::<f64>()
                };
                (
                    i,
                    if spent.is_finite() && spent > 0.0 {
                        spent
                    } else {
                        0.0
                    },
                )
            })
            .collect::<Vec<_>>();
        let total = per_bot.iter().map(|p| p.1).sum::<f64>();
        let total = if total.is_finite() && total > 0.0 {
            total
        } else {
            0.0
        };
        let peak = per_bot.iter().map(|p| p.1).fold(0., f64::max);
        let kpi = |value: String, label: String, cx: &App| {
            v_flex()
                .child(
                    div()
                        .text_size(fonts::ui(cx, 22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(a::nevoa_2(cx))
                        .child(label),
                )
        };
        let active = per_bot.iter().filter(|p| p.1 > 0.).count();
        let mut cost = panel(cx)
            .child(
                section_title(i18n::t(self.language, i18n::COST_TODAY), cx).child(side_link(
                    "ov-activity",
                    i18n::t(self.language, i18n::TAB_ACTIVITY),
                    cx,
                    |this, _, cx| this.go(Page::Activity, cx),
                )),
            )
            .child(
                h_flex()
                    .gap(px(18.))
                    .mb(px(14.))
                    .child(kpi(
                        dollars(self.language, total),
                        match (self.language, runs_today) {
                            (wai_settings::UiLanguage::Portuguese, 1) => "1 execução".into(),
                            (wai_settings::UiLanguage::Portuguese, n) => format!("{n} execuções"),
                            (wai_settings::UiLanguage::English, 1) => "1 run".into(),
                            (wai_settings::UiLanguage::English, n) => format!("{n} runs"),
                        },
                        cx,
                    ))
                    .child(kpi(
                        active.to_string(),
                        match (self.language, active) {
                            (wai_settings::UiLanguage::Portuguese, 1) => "bot com custo",
                            (wai_settings::UiLanguage::Portuguese, _) => "bots com custo",
                            (wai_settings::UiLanguage::English, 1) => "bot with spend",
                            (wai_settings::UiLanguage::English, _) => "bots with spend",
                        }
                        .to_owned(),
                        cx,
                    )),
            );
        for (i, v) in per_bot {
            let look = self.store.bots[i].current.profile.look;
            let face = self.thumbs_peek(look);
            let name = self.store.bots[i].current.profile.name.clone();
            let ratio = if peak > 0. {
                (v / peak).max(0.01)
            } else {
                0.01
            };
            cost = cost.child(
                h_flex()
                    .gap(px(10.))
                    .py(px(5.))
                    .items_center()
                    .text_size(fonts::ui(cx, 12.))
                    .children(face.map(|f| img(f).size(px(16.)).flex_none()))
                    .child(
                        div()
                            .w(px(64.))
                            .truncate()
                            .text_color(a::nevoa(cx))
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(a::vidro(cx))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio as f32))
                                    .rounded(px(3.))
                                    .bg(a::nevoa_2(cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(64.))
                            .whitespace_nowrap()
                            .text_right()
                            .child(dollars(self.language, v)),
                    ),
            );
        }
        let mut upcoming = self
            .store
            .routines
            .iter()
            .filter_map(|r| r.due_at().map(|d| (r.bot, r.label().to_owned(), d)))
            .collect::<Vec<_>>();
        upcoming.sort_by_key(|u| u.2);
        let mut next = panel(cx).child(section_title(i18n::t(self.language, i18n::UP_NEXT), cx));
        if upcoming.is_empty() {
            next = next.child(note(i18n::t(self.language, i18n::NO_SCHEDULED), cx));
        }
        for (bot, title, due) in upcoming.into_iter().take(6) {
            let face = self.thumbs_peek(self.store.bots[bot].current.profile.look);
            let at = Utc
                .timestamp_opt(due, 0)
                .single()
                .map(|d| d.with_timezone(&Local));
            let when = at.map_or(String::new(), |d| {
                if d.date_naive() == Local::now().date_naive() {
                    d.format("%H:%M").to_string()
                } else {
                    d.format("%d/%m").to_string()
                }
            });
            next = next.child(
                h_flex()
                    .gap(px(10.))
                    .py(px(7.))
                    .items_center()
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .text_size(fonts::ui(cx, 12.))
                    .children(face.map(|f| img(f).size(px(18.)).flex_none()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(first_line(&title)),
                    )
                    .child(div().text_color(a::nevoa_2(cx)).child(when)),
            );
        }
        let mut today = panel(cx).child(section_title(i18n::t(self.language, i18n::TAB_TODAY), cx));
        if receipts.is_empty() {
            today = today.child(note(i18n::t(self.language, i18n::NOTHING_DONE_TODAY), cx));
        }
        let today = today.child(feed);
        let lower = h_flex()
            .gap(px(16.))
            .mt(px(16.))
            .items_start()
            .when(!wide, |r| r.flex_col())
            .child(div().flex_1().min_w_0().child(today))
            .child(div().flex_1().min_w_0().child(cost))
            .child(div().flex_1().min_w_0().child(next));
        let mut page = v_flex()
            .id("overview-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(28.))
            .pt(px(26.))
            .pb(px(36.))
            .child(head);
        if let Some(strip) = strip {
            page = page.child(strip);
        }
        page.child(main_row).child(lower).into_any_element()
    }

    /// A bot's face already rendered, if any.
    fn thumbs_peek(&self, look: super::model::Look) -> Option<std::sync::Arc<RenderImage>> {
        self.thumbs.peek(look, Mood::Idle)
    }

    /// "Tarefas das conversas": one row for each task running in a conversation.
    pub(super) fn conversation_tasks(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let rows = self
            .jobs
            .iter()
            .filter(|j| j.case.is_none())
            .map(|j| (j.id, j.target, j.bot, first_line(&j.task), j.needs_you(cx)))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return None;
        }
        let mut card = v_flex()
            .mb(px(16.))
            .px(px(19.))
            .pt(px(17.))
            .pb(px(15.))
            .gap(px(12.))
            .rounded(px(12.))
            .bg(a::noite(cx))
            .border_1()
            .border_color(a::borda(cx))
            .child(
                div()
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::t(self.language, i18n::CONV_TASKS)),
            );
        for (id, target, bot, task, ask) in rows {
            let name = self.store.bots[bot].current.profile.name.clone();
            let face = self.thumbs_peek(self.store.bots[bot].current.profile.look);
            let hover = a::vidro(cx);
            card = card.child(
                h_flex()
                    .id(("conversation-task", id as usize))
                    .gap(px(10.))
                    .items_center()
                    .cursor_pointer()
                    .rounded(px(6.))
                    .hover(move |s| s.bg(hover))
                    .text_size(fonts::ui(cx, 13.))
                    .children(face.map(|f| img(f).size(px(22.)).flex_none()))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(a::tinta_2(cx))
                            .child(task),
                    )
                    .child(
                        div()
                            .text_color(if ask {
                                a::brasa_text(cx)
                            } else {
                                a::nevoa_2(cx)
                            })
                            .child(if ask {
                                i18n::t(self.language, i18n::NEEDS_YOU)
                            } else {
                                i18n::t(self.language, i18n::WORKING)
                            }),
                    )
                    .child(
                        Icon::new(Lucide::ChevronRight)
                            .size(px(14.))
                            .text_color(a::nevoa(cx)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let target: Target = target;
                        this.select(target, w, cx)
                    })),
            );
        }
        Some(card)
    }
}

#[cfg(test)]
mod tests {
    use super::greeting;

    #[test]
    fn greeting_follows_the_hour() {
        assert_eq!(greeting(8), "Bom dia.");
        assert_eq!(greeting(12), "Boa tarde.");
        assert_eq!(greeting(23), "Boa noite.");
        assert_eq!(greeting(3), "Boa noite.");
    }
}
