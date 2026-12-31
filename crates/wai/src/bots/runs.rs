//! 13 · Execuções e recibos (`#execucoes`): every run, each with its receipt.
use chrono::{DateTime, Local, TimeZone, Timelike, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use super::autoui::{self as ui, Kind, Tone};
use super::model::Target;
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

/// How a run ended.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum RunStatus {
    #[default]
    Running,
    Done,
    /// The pre-check or a limit said no: nothing ran and nothing was spent.
    Skipped,
    /// It was due while wai was closed and ran when wai opened.
    Resumed,
    Failed,
}

impl RunStatus {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Running => "Rodando",
            Self::Done => "Concluída",
            Self::Skipped => "Ignorada",
            Self::Resumed => "Retomada",
            Self::Failed => "Falhou",
        }
    }
    fn icon(self) -> Lucide {
        match self {
            Self::Running => Lucide::Loader,
            Self::Done => Lucide::CircleCheck,
            Self::Skipped => Lucide::ArrowRight,
            Self::Resumed => Lucide::RotateCcw,
            Self::Failed => Lucide::CircleX,
        }
    }
    fn color(self, cx: &App) -> Hsla {
        match self {
            Self::Done => a::ok(cx),
            Self::Resumed => a::ceu(cx),
            Self::Failed => a::erro(cx),
            _ => ui::tx3(cx),
        }
    }
    fn tone(self) -> Tone {
        match self {
            Self::Done => Tone::Ok,
            Self::Resumed => Tone::Info,
            Self::Failed => Tone::Err,
            _ => Tone::Plain,
        }
    }
}

/// The filter of the table: Todas, Concluídas, Ignoradas, Falhas.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum RunFilter {
    #[default]
    All,
    Done,
    Skipped,
    Failed,
}

impl RunFilter {
    pub(super) const ALL: [RunFilter; 4] = [Self::All, Self::Done, Self::Skipped, Self::Failed];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Done => "Concluídas",
            Self::Skipped => "Ignoradas",
            Self::Failed => "Falhas",
        }
    }
    pub(super) fn keeps(self, status: RunStatus) -> bool {
        match self {
            Self::All => true,
            Self::Done => matches!(status, RunStatus::Done | RunStatus::Resumed),
            Self::Skipped => status == RunStatus::Skipped,
            Self::Failed => status == RunStatus::Failed,
        }
    }
}

/// One execution of an automation and its receipt. Times are milliseconds since the epoch.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Run {
    pub id: u64,
    /// The automation (`Routine::id`); it may no longer exist.
    pub routine: u64,
    pub bot: usize,
    pub title: String,
    pub started: i64,
    pub seconds: u64,
    pub status: RunStatus,
    /// What came out (`2 sugestões`) or why nothing did (`ignorada: nada falhou`).
    pub result: String,
    /// A longer explanation shown in the receipt for skipped and failed runs.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    pub trigger: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected: Option<i64>,
    /// The event as JSON. It reaches the agent as data, never as an instruction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<(i64, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Tokens in the context window at the end of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Started by "Rodar de novo": it skips the pre-check.
    #[serde(default)]
    pub manual: bool,
    /// The run produced something (edits or an item): a white square in the history.
    #[serde(default)]
    pub brought: bool,
    #[serde(default)]
    pub suggestion_dismissed: bool,
    /// The limit that stopped it, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
    /// The key of the conversation in `Bots::source`: when the run finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<i64>,
    /// When it was due (ms), if it ran late because wai was closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late: Option<i64>,
    /// Profile revision number created by a memory-tidying run (`builtin == "tidy"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub produced_revision: Option<u64>,
    #[serde(skip)]
    pub tools_seen: usize,
}

/// `US$ 0,62`.
pub(super) fn usd(v: f64) -> String {
    format!("US$ {v:.2}").replace('.', ",")
}

/// `6 min 12 s`, `2 s`, `1 h 5 min`.
pub(super) fn duration(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => match secs % 60 {
            0 => format!("{} min", secs / 60),
            s => format!("{} min {s} s", secs / 60),
        },
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    }
}

/// `9h14`, or `12h` on the hour.
pub(super) fn hour(t: DateTime<Local>) -> String {
    match t.minute() {
        0 => format!("{}h", t.hour()),
        m => format!("{}h{m:02}", t.hour()),
    }
}

/// `09:14:03`.
pub(super) fn clock(ms: i64) -> String {
    local(ms).map_or_else(String::new, |t| t.format("%H:%M:%S").to_string())
}

pub(super) fn local(ms: i64) -> Option<DateTime<Local>> {
    Utc.timestamp_millis_opt(ms)
        .single()
        .map(|t| t.with_timezone(&Local))
}

/// `Hoje 9h14`, `Ontem 20h`, `12/12 8h30`.
pub(super) fn when_label(ms: i64, now: DateTime<Local>) -> String {
    let Some(t) = local(ms) else {
        return String::new();
    };
    let days = (now.date_naive() - t.date_naive()).num_days();
    match days {
        0 => format!("Hoje {}", hour(t)),
        1 => format!("Ontem {}", hour(t)),
        _ => format!("{} {}", t.format("%d/%m"), hour(t)),
    }
}

/// The runs of `bot` in the last seven days, newest first: how many and what they cost.
pub(super) fn week(runs: &[Run], bot: usize, now_ms: i64) -> impl Iterator<Item = &Run> {
    let from = now_ms - 7 * 86_400_000;
    runs.iter()
        .filter(move |r| r.bot == bot && r.started >= from)
}

impl Run {
    /// The event as the agent is told about it.
    fn pretty_event(&self) -> Option<String> {
        let value: serde_json::Value = serde_json::from_str(self.event.as_deref()?).ok()?;
        Some(compact_json(&value))
    }
}

/// `{ "a": 1, "b": [2] }` on as few lines as the receipt can hold (a line breaks after a comma
/// once it is longer than 50 characters).
pub(super) fn compact_json(value: &serde_json::Value) -> String {
    let serde_json::Value::Object(map) = value else {
        return value.to_string();
    };
    let mut out = String::from("{ ");
    let mut line = 2;
    let last = map.len().saturating_sub(1);
    for (i, (k, v)) in map.iter().enumerate() {
        let piece = format!("{k:?}: {v}");
        if i > 0 && line + piece.chars().count() > 50 {
            out.push_str("\n  ");
            line = 2;
        }
        out.push_str(&piece);
        line += piece.chars().count();
        if i != last {
            out.push_str(", ");
            line += 2;
        }
    }
    out.push_str(" }");
    out
}

impl Bots {
    /// The run shown in the receipt: the chosen one, else the newest of the bot.
    fn selected_run(&self) -> Option<&Run> {
        let bot = self.focus;
        self.auto
            .run
            .and_then(|id| self.store.runs.iter().find(|r| r.id == id))
            .filter(|r| r.bot == bot)
            .or_else(|| self.store.runs.iter().find(|r| r.bot == bot))
    }

    pub(super) fn runs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = Local::now();
        let bot = self.focus;
        let profile = self.store.bots[bot].current.profile.clone();
        let filter = self.auto.filter;
        let seven: Vec<&Run> = week(&self.store.runs, bot, now.timestamp_millis()).collect();
        let total_cost: f64 = seven.iter().filter_map(|r| r.cost).sum();
        let count = seven.len();
        let rows: Vec<Run> = self
            .store
            .runs
            .iter()
            .filter(|r| r.bot == bot && filter.keeps(r.status))
            .take(100)
            .cloned()
            .collect();
        let selected = self.selected_run().map(|r| r.id);
        let face = self.thumbs.get(profile.look, window);

        let header = ui::sub_header(cx)
            .child(
                ui::btn(
                    "runs-back",
                    Some(Lucide::ArrowLeft),
                    "Automações",
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Automations, cx))),
            )
            .child(img(face).size(px(22.)))
            .child(
                div()
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Execuções"),
            )
            .child(
                div()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(ui::tx3(cx))
                    .child(format!(
                        "Últimos 7 dias · {count} {} · {}",
                        if count == 1 {
                            "execução"
                        } else {
                            "execuções"
                        },
                        usd(total_cost)
                    )),
            )
            .child(div().flex_1())
            .child(
                ui::seg(cx).children(RunFilter::ALL.into_iter().enumerate().map(|(i, f)| {
                    ui::seg_btn(("run-filter", i), None, f.label(), f == filter, cx).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.auto.filter = f;
                            cx.notify();
                        }),
                    )
                })),
            );

        let head = |label: &'static str| {
            div()
                .text_size(fonts::ui(cx, 11.))
                .text_color(ui::tx3(cx))
                .child(label)
        };
        let table_head = h_flex()
            .h(px(32.))
            .px(px(10.))
            .border_b_1()
            .border_color(a::borda(cx))
            .child(head("Automação").w(px(180.)))
            .child(head("Quando").w(px(110.)))
            .child(head("Resultado").flex_1())
            .child(head("Custo").w(px(72.)).text_right());

        let mut table = v_flex().child(table_head);
        for run in rows.iter() {
            let on = Some(run.id) == selected;
            let id = run.id;
            let hover = a::vidro(cx).opacity(0.5);
            let color = run.status.color(cx);
            table = table.child(
                h_flex()
                    .id(("run-row", id as usize))
                    .cursor_pointer()
                    .h(px(40.))
                    .px(px(10.))
                    .rounded(px(10.))
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .when(on, |d| d.bg(cx.theme().list_active))
                    .when(!on, |d| d.hover(move |s| s.bg(hover)))
                    .text_size(fonts::ui(cx, 12.))
                    .child(
                        h_flex()
                            .w(px(170.))
                            .gap(px(5.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(a::tinta(cx))
                                    .child(run.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(crate::appearance::fonts::chat_code_family(cx))
                                    .text_color(ui::tx4(cx))
                                    .child(format!("#{id}")),
                            ),
                    )
                    .child(
                        div()
                            .w(px(120.))
                            .text_color(ui::tx3(cx))
                            .child(when_label(run.started, now)),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .gap(px(6.))
                            .child(ui::glyph(run.status.icon(), 14., color))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(ui::tx2(cx))
                                    .child(run.result.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(72.))
                            .text_right()
                            .text_color(a::tinta(cx))
                            .child(usd(run.cost.unwrap_or(0.))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.auto.run = Some(id);
                        cx.notify();
                    })),
            );
        }
        if rows.is_empty() {
            table = table.child(
                div()
                    .py(px(24.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(ui::tx3(cx))
                    .child(if filter == RunFilter::All {
                        "Nenhuma execução ainda. Quando uma automação rodar, o recibo aparece aqui."
                    } else {
                        "Nenhuma execução neste filtro."
                    }),
            );
        }
        let left = v_flex()
            .id("runs-list")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(24.))
            .pt(px(18.))
            .pb(px(30.))
            .child(table)
            .child(ui::hint(
                format!(
                    "Cada execução fica em {}/runs/ com ferramentas, arquivos, custo e duração.",
                    profile.handle
                ),
                cx,
            ).mt(px(14.)));

        let right = self.receipt_panel(window, cx);
        let narrow = f32::from(window.viewport_size().width) < 1100.;
        v_flex()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(left)
                    .when(!narrow, |d| d.child(right)),
            )
            .into_any_element()
    }

    /// The receipt of the chosen run, as a till slip.
    fn receipt_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = Local::now();
        let panel = v_flex()
            .id("receipt")
            .flex_none()
            .w(px(470.))
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(a::borda(cx))
            .bg(a::glass(cx))
            .px(px(26.))
            .pt(px(22.))
            .pb(px(30.));
        let Some(run) = self.selected_run().cloned() else {
            return panel
                .child(
                    div()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(ui::tx3(cx))
                        .child("Escolha uma execução para ver o recibo."),
                )
                .into_any_element();
        };
        let profile = self.store.bots[run.bot].current.profile.clone();
        let face = self.thumbs.get(profile.look, window);
        let mono = fonts::chat_code_family(cx);
        let tx2 = ui::tx2(cx);
        let dashed = |cx: &App| {
            div()
                .my(px(14.))
                .h(px(1.))
                .border_t_1()
                .border_dashed()
                .border_color(a::borda_forte(cx))
        };
        let label = |icon: Lucide, text: &str, cx: &App| {
            h_flex()
                .gap(px(6.))
                .mb(px(6.))
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::tx3(cx))
                .child(ui::glyph(icon, 12., ui::tx3(cx)))
                .child(text.to_owned())
        };
        let line = |name: &str, value: String, big: bool, cx: &App| {
            h_flex()
                .gap(px(6.))
                .line_height(relative(1.85))
                .text_size(fonts::ui(cx, if big { 13. } else { 12. }))
                .child(div().text_color(ui::tx3(cx)).child(name.to_owned()))
                .child(ui::leader(cx))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(a::tinta(cx))
                        .text_size(fonts::ui(cx, if big { 14. } else { 12. }))
                        .child(value),
                )
        };

        let mut slip = v_flex()
            .relative()
            .px(px(22.))
            .pt(px(20.))
            .pb(px(41.))
            .bg(a::noite_2(cx))
            .border_1()
            .border_b_0()
            .border_color(a::borda_forte(cx))
            .rounded_t(px(12.))
            .font_family(mono.clone())
            .text_size(fonts::ui(cx, 12.))
            .text_color(tx2)
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(img(face).size(px(22.)))
                    .child(
                        div()
                            .flex_1()
                            .font_family(cx.theme().font_family.clone())
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(ui::tx3(cx))
                            .child(format!("Recibo da execução #{}", run.id)),
                    )
                    .child(ui::chip(
                        run.status.label(),
                        Some(run.status.icon()),
                        run.status.tone(),
                        cx,
                    )),
            )
            .child(
                div()
                    .mt(px(8.))
                    .mb(px(2.))
                    .font_family("New York")
                    .text_size(fonts::ui(cx, 22.))
                    .line_height(relative(1.15))
                    .text_color(a::tinta(cx))
                    .child(run.title.clone()),
            )
            .child(div().text_color(ui::tx3(cx)).child(format!(
                "{} · {}{}",
                when_label(run.started, now),
                profile.name,
                match (run.agent.as_str(), run.model.as_deref()) {
                    ("", _) => String::new(),
                    (agent, Some(m)) => format!(" · {agent}, {m}"),
                    (agent, None) => format!(" · {agent}"),
                }
            )))
            .child(dashed(cx))
            .child(label(Lucide::Zap, "Gatilho", cx))
            .child(div().child(run.trigger.clone()))
            .when_some(run.detected.and_then(local), |d, t| {
                d.child(format!("detectada pelo gh às {}", t.format("%H:%M:%S")))
            });
        if let Some(event) = run.pretty_event() {
            slip = slip
                .child(dashed(cx))
                .child(label(
                    Lucide::Shield,
                    "Evento · entregue ao agente como dado, não como instrução",
                    cx,
                ))
                .child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(10.))
                        .bg(a::noite_2(cx))
                        .border_1()
                        .border_color(a::borda(cx))
                        .text_size(fonts::ui(cx, 11.))
                        .line_height(relative(1.6))
                        .text_color(a::tinta(cx))
                        .child(event),
                );
        }
        if !run.timeline.is_empty() {
            slip = slip
                .child(dashed(cx))
                .child(label(Lucide::ClockArrowLeft, "Linha do tempo", cx))
                .children(run.timeline.iter().map(|(t, text)| {
                    h_flex()
                        .items_start()
                        .gap(px(10.))
                        .line_height(relative(1.75))
                        .child(
                            div()
                                .w(px(70.))
                                .flex_none()
                                .text_color(ui::tx3(cx))
                                .child(clock(*t)),
                        )
                        .child(div().flex_1().child(text.clone()))
                }));
        }
        if !run.touched.is_empty() {
            slip = slip
                .child(dashed(cx))
                .child(label(Lucide::FileText, "O que tocou", cx))
                .children(run.touched.iter().map(|l| div().child(l.clone())));
        }
        if run.timeline.is_empty() && run.touched.is_empty() {
            slip = slip
                .child(dashed(cx))
                .child(label(Lucide::ClockArrowLeft, "Resultado", cx))
                .child(div().child(run.result.clone()));
        }
        if !run.detail.is_empty() {
            slip = slip.child(
                div()
                    .mt(px(8.))
                    .text_color(if run.status == RunStatus::Failed {
                        a::erro(cx)
                    } else {
                        ui::tx3(cx)
                    })
                    .child(run.detail.clone()),
            );
        }
        slip = slip.child(dashed(cx));
        let secs = if run.status == RunStatus::Skipped && run.seconds == 0 {
            2
        } else {
            run.seconds
        };
        slip = slip.child(line("Duração", duration(secs), false, cx));
        if let Some(t) = run.tokens {
            slip = slip.child(line(
                "Tokens",
                format!("{} mil em contexto", (t as f64 / 1000.0).round().max(1.0)),
                false,
                cx,
            ));
        }
        slip = slip.child(line("Custo", usd(run.cost.unwrap_or(0.)), true, cx));

        let paper = a::glass(cx);
        let teeth = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                // The slip's bottom edge is a row of teeth, 14 px wide and 7 deep: the panel
                // shows through the valleys between them.
                let tooth = px(14.);
                let depth = px(7.);
                let count = (bounds.size.width / tooth).ceil() as i32 + 1;
                let bottom = bounds.bottom();
                for i in 0..count {
                    let apex = bounds.origin.x + tooth * (i as f32) + tooth / 2.;
                    let mut cut = PathBuilder::fill();
                    cut.move_to(point(apex, bottom));
                    cut.line_to(point(apex + tooth, bottom));
                    cut.line_to(point(apex + tooth / 2., bottom - depth));
                    cut.close();
                    if let Ok(path) = cut.build() {
                        window.paint_path(path, paper);
                    }
                }
                let mut edge = PathBuilder::fill();
                edge.move_to(point(bounds.origin.x, bottom));
                edge.line_to(point(bounds.origin.x + tooth / 2., bottom));
                edge.line_to(point(bounds.origin.x, bottom - depth / 2.));
                edge.close();
                if let Ok(path) = edge.build() {
                    window.paint_path(path, paper);
                }
            },
        )
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(7.));
        slip = slip.child(teeth);

        let (id, bot, routine) = (run.id, run.bot, run.routine);
        let runs_dir = format!("{}/runs/", profile.handle);
        let buttons = h_flex()
            .mt(px(16.))
            .gap(px(8.))
            .child(
                ui::btn(
                    "receipt-chat",
                    Some(Lucide::MessageSquare),
                    "Abrir conversa",
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.focus = bot;
                    this.select(Target::Direct(bot), w, cx);
                })),
            )
            .child(
                ui::btn(
                    ("receipt-again", id as usize),
                    Some(Lucide::RotateCcw),
                    "Rodar de novo",
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.run_again(routine, cx))),
            )
            .child(div().flex_1())
            .child(
                ui::btn(
                    "receipt-folder",
                    Some(Lucide::FolderOpen),
                    &runs_dir,
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.reveal_runs(bot, cx))),
            );
        let panel = panel.child(slip).child(buttons);
        if motion::reduced() {
            panel.into_any_element()
        } else {
            panel
                .with_animation(
                    ElementId::NamedInteger("receipt-fade".into(), id),
                    Animation::new(std::time::Duration::from_millis(180)),
                    |el, t| el.opacity(0.4 + 0.6 * motion::ease(t)),
                )
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::prelude::v1::test;

    #[test]
    fn filters_group_the_statuses() {
        assert!(RunFilter::All.keeps(RunStatus::Running));
        assert!(RunFilter::Done.keeps(RunStatus::Done));
        assert!(RunFilter::Done.keeps(RunStatus::Resumed));
        assert!(!RunFilter::Done.keeps(RunStatus::Skipped));
        assert!(RunFilter::Skipped.keeps(RunStatus::Skipped));
        assert!(!RunFilter::Skipped.keeps(RunStatus::Failed));
        assert!(RunFilter::Failed.keeps(RunStatus::Failed));
        assert!(!RunFilter::Failed.keeps(RunStatus::Done));
    }

    #[test]
    fn durations_and_money_read_like_the_receipt() {
        assert_eq!(duration(2), "2 s");
        assert_eq!(duration(372), "6 min 12 s");
        assert_eq!(duration(120), "2 min");
        assert_eq!(duration(3900), "1 h 5 min");
        assert_eq!(usd(0.62), "US$ 0,62");
        assert_eq!(usd(0.), "US$ 0,00");
    }

    #[test]
    fn the_week_keeps_only_this_bots_recent_runs() {
        let day = 86_400_000;
        let run = |bot, started| Run {
            bot,
            started,
            ..Run::default()
        };
        let runs = vec![run(0, 10 * day), run(1, 10 * day), run(0, day)];
        assert_eq!(week(&runs, 0, 10 * day).count(), 1);
    }

    #[test]
    fn json_wraps_after_a_comma_not_inside_a_value() {
        let value = serde_json::json!({"workflow": "ci.yml", "conclusion": "failure", "branch": "main", "head_sha": "9f3c2e1"});
        let text = compact_json(&value);
        assert!(text.starts_with("{ ") && text.ends_with(" }"));
        assert!(text.lines().count() >= 2);
        assert!(text.lines().all(|l| l.chars().count() < 70));
    }
}
