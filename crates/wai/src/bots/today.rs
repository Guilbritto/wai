//! 06 · Hoje com o bot. Decisions, active work, queue and the day's summary.
mod summary;

use chrono::Local;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind, btn, glyph, tx2, tx3};
use super::botpage::BotTab;
use super::item::{needs_chip, trail};
use super::model::Outcome;
use super::routines::Seg;
use super::runs::when_label;
use super::runtime::Job;
use super::view::first_line;
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a, campo};

fn card(cx: &App) -> Div {
    v_flex()
        .flex_none()
        .rounded(px(12.))
        .bg(a::noite(cx))
        .border_1()
        .border_color(a::borda(cx))
}

fn section(title: &'static str, count: Option<usize>, hot: bool, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .gap(px(8.))
        .mb(px(10.))
        .min_h(px(18.))
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
        .when_some(count, |d, n| {
            d.child(
                div()
                    .px(px(6.))
                    .rounded(px(6.))
                    .line_height(px(18.))
                    .bg(if hot {
                        a::brasa(cx).opacity(0.14)
                    } else {
                        a::vidro(cx)
                    })
                    .text_color(if hot { a::brasa_text(cx) } else { tx2(cx) })
                    .text_size(fonts::ui(cx, 11.))
                    .child(n.to_string()),
            )
        })
}

fn queue_row(
    id: impl Into<ElementId>,
    icon: Lucide,
    title: String,
    subtitle: String,
    detail: String,
    cx: &App,
) -> Stateful<Div> {
    let hover = a::vidro(cx);
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .gap(px(12.))
        .px(px(14.))
        .py(px(11.))
        .border_b_1()
        .border_color(a::borda(cx))
        .hover(move |s| s.bg(hover))
        .child(glyph(icon, 16., tx3(cx)))
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(div().truncate().child(title))
                .child(
                    div()
                        .truncate()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(tx3(cx))
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .text_size(fonts::ui(cx, 12.))
                .text_color(tx3(cx))
                .child(detail),
        )
}

impl Bots {
    pub(super) fn today(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.store.bots.get(self.focus).is_none() {
            return self.welcome_page(window, cx);
        }
        self.warm_faces(window);
        let strip = self.conversation_tasks(cx);
        let requests: Vec<_> = self
            .requests(cx)
            .into_iter()
            .filter(|r| r.bot == self.focus)
            .collect();
        let hotkeys = requests
            .first()
            .map(|r| r.choices.clone())
            .unwrap_or_default();
        let bot = &self.store.bots[self.focus];
        let mut left = v_flex().min_w_0().gap(px(12.));
        if bot.paused {
            left = left.child(
                h_flex()
                    .gap(px(10.))
                    .rounded(px(10.))
                    .bg(a::vidro(cx))
                    .p(px(12.))
                    .child(glyph(Lucide::Pause, 15., tx3(cx)))
                    .child(div().flex_1().child(format!(
                        "{} está pausado. Durante a pausa, os eventos são descartados.",
                        bot.current.profile.name
                    )))
                    .child(
                        btn("today-resume", None, "Retomar", Kind::Primary, true, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                if this.store.bots[this.focus].paused {
                                    this.toggle_pause(this.focus, cx);
                                }
                            }),
                        ),
                    ),
            );
        }
        if !requests.is_empty() {
            let ink = a::tinta(cx);
            left = left.child(
                section("Precisa de você", Some(requests.len()), true, cx).child(
                    h_flex()
                        .ml_auto()
                        .gap(px(4.))
                        .id("today-inbox")
                        .cursor_pointer()
                        .text_color(tx3(cx))
                        .text_size(fonts::ui(cx, 12.))
                        .font_weight(FontWeight::NORMAL)
                        .hover(move |s| s.text_color(ink))
                        .child(glyph(Lucide::Keyboard, 13., tx3(cx)))
                        .child("1, 2, 3 respondem")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Inbox, cx))),
                ),
            );
            for (n, r) in requests.iter().enumerate() {
                left = left.child(self.request_card(r, n == 0, false, false, cx));
            }
        }
        left = left
            .children(self.active_items(window, cx))
            .children(self.queue(cx));
        let wide = f32::from(window.viewport_size().width) >= 1190.
            || (self.nav.hidden && f32::from(window.viewport_size().width) >= 980.);
        let right = self.daily_summary(window, cx);
        let grid = h_flex()
            .flex_none()
            .items_start()
            .w_full()
            .gap(px(22.))
            .px(px(28.))
            .pt(px(22.))
            .pb(px(40.))
            .when(!wide, |d| d.flex_col())
            .child(left.when(wide, |d| d.flex_1()).when(!wide, |d| d.w_full()))
            .child(
                right
                    .when(wide, |d| d.w(px(340.)))
                    .when(!wide, |d| d.w_full()),
            );
        if !hotkeys.is_empty() && window.focused(cx).is_none() {
            window.focus(&self.needs.keys, cx);
        }
        let body = v_flex()
            .id(("today", self.focus))
            .track_focus(&self.needs.keys)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.modifiers.modified() || !this.needs.keys.is_focused(w) || e.is_held {
                    return;
                }
                let key = e.keystroke.key.as_str();
                let selected = match key {
                    "enter" => hotkeys.iter().find(|c| c.key == "⏎"),
                    "v" => hotkeys.iter().find(|c| c.key.eq_ignore_ascii_case("v")),
                    "1" | "2" | "3" => hotkeys.get((key.as_bytes()[0] - b'1') as usize),
                    _ => None,
                };
                if let Some(choice) = selected {
                    this.resolve(&choice.act, cx);
                    cx.stop_propagation();
                }
            }))
            .children(strip.map(|s| s.mt(px(16.)).mx_auto().w_full().max_w(px(980.)).flex_none()))
            .child(grid)
            .into_any_element();
        self.bot_frame(BotTab::Today, body, window, cx)
    }

    fn active_items(&mut self, window: &mut Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let bot = &self.store.bots[self.focus];
        let now = Local::now().timestamp_millis();
        let jobs = self
            .jobs
            .iter()
            .filter(|j| j.bot == self.focus && j.case.is_none());
        let items = self
            .store
            .items
            .iter()
            .filter(|i| i.bot == self.focus && i.done.is_none() && !i.waiting(now));
        let count = jobs.clone().filter(|j| j.item.is_none()).count() + items.clone().count();
        let mut rows = vec![
            section("Em andamento", Some(count), false, cx)
                .mt(px(8.))
                .into_any_element(),
        ];
        let face =
            self.thumbs
                .get_mood(bot.current.profile.look, self.mood(self.focus, cx), window);
        if count == 0 {
            let name = &bot.current.profile.name;
            let status = if bot.paused { "pausado" } else { "livre" };
            rows.push(
                card(cx)
                    .p(px(28.))
                    .items_center()
                    .gap(px(8.))
                    .child(img(face).size(px(40.)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{name} está {status}")),
                    )
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(tx3(cx))
                            .child("Peça uma tarefa ou ligue uma automação."),
                    )
                    .child(
                        btn(
                            "today-ask",
                            None,
                            &format!("Perguntar ao {name}"),
                            Kind::Plain,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.open_tab(BotTab::Chat, w, cx))),
                    )
                    .into_any_element(),
            );
            return rows;
        }
        let work = |title: String, job: Option<&Job>, answered: bool, age: i64, detail: String| {
            let elapsed = match age / 60_000 {
                0 => "agora".into(),
                n @ 1..60 => format!("{n} min"),
                n => format!("{}h", n / 60),
            };
            let asking = job.is_some_and(|j| j.needs_you(cx));
            let border = tx3(cx);
            card(cx)
                .px(px(16.))
                .py(px(14.))
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |s| s.border_color(border))
                .child(
                    h_flex()
                        .gap(px(10.))
                        .child(img(face.clone()).size(px(22.)).flex_none())
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .when(asking, |d| d.child(needs_chip("precisa de você", cx)))
                        .child(
                            div()
                                .ml_auto()
                                .text_color(tx3(cx))
                                .text_size(fonts::ui(cx, 12.))
                                .child(elapsed),
                        ),
                )
                .child(trail(job, answered, false, cx))
                .child(
                    h_flex()
                        .mt(px(12.))
                        .gap(px(8.))
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(tx3(cx))
                        .child(glyph(Lucide::Target, 13., tx3(cx)))
                        .child(div().truncate().child(detail)),
                )
        };
        for job in jobs.clone().filter(|j| j.item.is_none()) {
            let id = job.id;
            let detail = format!("{} · Abrir item", self.job_state(job, cx));
            rows.push(
                work(
                    first_line(&job.task),
                    Some(job),
                    false,
                    job.elapsed_ms(),
                    detail,
                )
                .id(("track-job", id as usize))
                .role(Role::Button)
                .tab_index(0)
                .on_click(cx.listener(move |this, _, w, cx| this.track_task(id, w, cx)))
                .into_any_element(),
            );
        }
        for item in items {
            let id = item.id;
            let job = jobs.clone().find(|j| j.item == Some(id));
            let answer = item.messages.iter().any(|p| p.author.is_some());
            let goal = if item.criterion.is_empty() {
                &item.title
            } else {
                &item.criterion
            };
            let age = if item.created > 0 {
                now.saturating_sub(item.created).max(0)
            } else {
                0
            };
            rows.push(
                work(
                    item.title.clone(),
                    job,
                    answer,
                    age,
                    format!("Pronto quando: {goal}"),
                )
                .id(("today-item", id as usize))
                .role(Role::Button)
                .tab_index(0)
                .on_click(cx.listener(move |this, _, w, cx| this.open_item(id, w, cx)))
                .into_any_element(),
            );
        }
        rows
    }

    fn queue(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let now = Local::now();
        let items = self.store.items.iter().filter(|i| i.bot == self.focus);
        let scheduled = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == self.focus && r.on() && r.due.is_some());
        let waiting = items
            .clone()
            .filter(|i| i.waiting(now.timestamp_millis()))
            .count()
            + scheduled.clone().count();
        let closed = items.clone().filter(|i| i.done.is_some()).count();
        let done = self.board.completed;
        let controls = ui::seg(cx).ml_auto().children(
            [(false, "Próximos", waiting), (true, "Concluídos", closed)]
                .into_iter()
                .map(|(selected, title, n)| {
                    ui::seg_btn(
                        ("queue-filter", selected as usize),
                        None,
                        &format!("{title} {n}"),
                        done == selected,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.board.completed = selected;
                        cx.notify();
                    }))
                }),
        );
        let header = section("Fila", None, false, cx).mt(px(8.)).child(controls);
        let mut rows = vec![header.into_any_element()];
        let mut queue = card(cx).overflow_hidden();
        let mut upcoming = Vec::new();
        for item in items {
            if !(done && item.done.is_some() || !done && item.waiting(now.timestamp_millis())) {
                continue;
            }
            let id = item.id;
            let status = item.done.map_or("Adiado", Outcome::label);
            let at = item
                .due
                .or_else(|| item.events.last().map(|e| e.0))
                .unwrap_or(item.created);
            let row = queue_row(
                ("queued", id as usize),
                if done {
                    Lucide::CircleCheck
                } else {
                    Lucide::Hourglass
                },
                item.title.clone(),
                status.into(),
                when_label(at, now),
                cx,
            )
            .on_click(cx.listener(move |this, _, w, cx| this.open_item(id, w, cx)));
            upcoming.push((at, row));
        }
        if !done {
            for routine in scheduled {
                let id = routine.id;
                let schedule: String = routine
                    .when_segs(now)
                    .into_iter()
                    .filter_map(|seg| match seg {
                        Seg::Bold(t) | Seg::Plain(t) => Some(t),
                        Seg::Arrow => None,
                    })
                    .collect();
                let row = queue_row(
                    ("queue-routine", id as usize),
                    routine.icon(),
                    routine.name(),
                    schedule,
                    routine.next_text(now),
                    cx,
                )
                .on_click(
                    cx.listener(move |this, _, w, cx| this.open_editor(Some(id), None, w, cx)),
                );
                upcoming.push((routine.due.unwrap_or_default().saturating_mul(1000), row));
            }
        }
        upcoming.sort_by_key(|(at, _)| *at);
        if done {
            upcoming.reverse();
        }
        if upcoming.is_empty() {
            queue = queue.child(div().p(px(14.)).text_color(tx3(cx)).child(if done {
                "Nenhum item encerrado."
            } else {
                "Nenhuma tarefa na fila."
            }));
        }
        queue = queue.children(upcoming.into_iter().map(|(_, row)| row));
        if let Some((bot, title, goal)) = self
            .board
            .creating
            .as_ref()
            .filter(|(bot, _, _)| *bot == self.focus)
        {
            let bot = *bot;
            let form = v_flex()
                .p(px(14.))
                .gap(px(8.))
                .child(campo::field(Input::new(title), false, cx))
                .child(campo::field(Input::new(goal), false, cx))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            btn("create-item", None, "Criar item", Kind::Primary, true, cx)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    let Some((_, title, goal)) = &this.board.creating else {
                                        return;
                                    };
                                    let title = title.read(cx).value().to_string();
                                    let goal = goal.read(cx).value().to_string();
                                    if this.focus == bot
                                        && let Some(id) = this.create_item(title, goal, cx)
                                    {
                                        this.open_item(id, w, cx);
                                    }
                                })),
                        )
                        .child(
                            btn("cancel-new-item", None, "Cancelar", Kind::Ghost, true, cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.board.creating = None;
                                    cx.notify();
                                })),
                        ),
                );
            queue = queue.child(motion::rise("item-form", 0, form));
        } else {
            queue = queue.child(
                h_flex().py(px(8.)).px(px(14.)).child(
                    btn(
                        "new-item",
                        Some(Lucide::Plus),
                        "Novo item",
                        Kind::Ghost,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        let title =
                            cx.new(|cx| InputState::new(w, cx).placeholder("Título do item"));
                        let goal =
                            cx.new(|cx| InputState::new(w, cx).placeholder("Pronto quando…"));
                        title.focus_handle(cx).focus(w, cx);
                        this.board.creating = Some((this.focus, title, goal));
                        cx.notify();
                    })),
                ),
            );
        }
        rows.push(queue.into_any_element());
        rows
    }
}
