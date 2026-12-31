//! 07 · Item de trabalho. The plan and the decision card follow the actual ACP turn.
mod board;
pub(super) use board::{Board, WorkItem};

use std::time::Duration;

use chrono::Local;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputState, Textarea};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind, Tone, btn, glyph, tx2, tx3, tx4};
use super::avatar::Mood;
use super::botpage::budget_ring;
use super::i18n;
use super::model::Outcome;
use super::runs::{local, when_label};
use super::runtime::Job;
use super::{BotEvent, Bots, Page, motion};
use crate::{appearance::fonts, aurora as a, campo};

fn time(ms: i64) -> String {
    local(ms).map_or_else(String::new, |t| t.format("%H:%M").to_string())
}

fn spinner(id: &'static str, cx: &App) -> AnyElement {
    let icon = glyph(Lucide::LoaderCircle, 13., a::ceu(cx));
    if motion::reduced() {
        icon.into_any_element()
    } else {
        icon.with_animation(
            id,
            Animation::new(Duration::from_millis(900)).repeat(),
            |i, t| i.transform(Transformation::rotate(percentage(t))),
        )
        .into_any_element()
    }
}

pub(super) fn needs_chip(label: &'static str, cx: &App) -> Div {
    ui::chip(label, Some(Lucide::Hand), Tone::Plain, cx)
        .bg(a::brasa(cx).opacity(0.14))
        .text_color(a::brasa_text(cx))
}

/// The same four milestones appear in the work card and in the item.
pub(super) fn trail(job: Option<&Job>, answered: bool, done: bool, cx: &App) -> Div {
    let asking = job.is_some_and(|j| j.needs_you(cx));
    let current = if done {
        4
    } else if asking {
        1
    } else if job.is_some() {
        2
    } else if answered {
        3
    } else {
        1
    };
    let steps = [
        "Criar item",
        if asking {
            "Precisa de você"
        } else {
            "Pedir ao bot"
        },
        "Executar",
        "Concluir",
    ];
    h_flex()
        .items_start()
        .mt(px(14.))
        .children(steps.into_iter().enumerate().map(|(n, label)| {
            let complete = n < current;
            let needs = n == current && asking;
            let running = n == current && job.is_some() && !needs;
            let color = if needs {
                a::brasa_text(cx)
            } else if running {
                a::tinta(cx)
            } else if complete {
                tx2(cx)
            } else {
                tx3(cx)
            };
            let node = h_flex()
                .justify_center()
                .relative()
                .size(px(15.))
                .rounded_full()
                .bg(if complete {
                    a::vidro_forte(cx)
                } else {
                    a::noite(cx)
                })
                .when(!complete && !running, |d| {
                    d.border(px(if needs { 1.5 } else { 1. }))
                        .border_color(if needs { a::brasa(cx) } else { tx4(cx) })
                })
                .when(complete, |d| {
                    d.child(glyph(Lucide::Check, 9., a::tinta_2(cx)))
                })
                .when(running, |d| d.child(spinner("plan-spinner", cx)));
            v_flex()
                .flex_1()
                .min_w_0()
                .relative()
                .gap(px(7.))
                .when(n < 3, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(7.))
                            .left(px(8.))
                            .w_full()
                            .h(px(1.))
                            .bg(if complete {
                                tx4(cx)
                            } else {
                                a::borda_forte(cx)
                            }),
                    )
                })
                .child(node)
                .child(
                    div()
                        .pr(px(6.))
                        .text_size(fonts::ui(cx, 11.))
                        .line_height(px(16.))
                        .text_color(color)
                        .child(label),
                )
        }))
}

fn property(label: &'static str, value: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .min_h(px(39.))
        .py(px(9.))
        .gap(px(10.))
        .border_b_1()
        .border_color(a::borda(cx))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_color(tx3(cx))
                .child(label),
        )
        .child(h_flex().flex_1().min_w_0().gap(px(7.)).child(value))
}

fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .mt(px(20.))
        .text_size(fonts::ui(cx, 12.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tx3(cx))
        .child(text.into())
}

impl Bots {
    pub(super) fn item(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.warm_faces(window);
        let Some(item) = self
            .store
            .items
            .iter()
            .find(|i| Some(i.id) == self.board.current && i.bot == self.focus)
        else {
            return self.today(window, cx);
        };
        let bot = &self.store.bots[item.bot].current.profile;
        let face = self.thumbs.get(bot.look, window);
        let job = self
            .jobs
            .iter()
            .find(|j| j.item == Some(item.id) && j.bot == item.bot);
        let waiting = item.waiting(Local::now().timestamp_millis());
        let status = item.done.map_or(
            if waiting { "Adiado" } else { "Em andamento" },
            Outcome::label,
        );
        let created = if item.created > 0 {
            when_label(item.created, Local::now())
        } else {
            "—".into()
        };
        let header = ui::sub_header(cx)
            .child(
                btn(
                    "item-back",
                    Some(Lucide::ArrowLeft),
                    "Hoje",
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Today, cx))),
            )
            .child(img(face).size(px(22.)))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(bot.name.clone()),
            )
            .child(div().text_color(tx3(cx)).child("· item"))
            .child(div().flex_1())
            .child(
                btn(
                    "item-copy",
                    Some(Lucide::Link),
                    "Copiar referência",
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let who = &this.store.bots[this.focus].current.profile.handle;
                    let reference = format!(
                        "Bots › @{who} › #{} · {}",
                        this.board.current.unwrap_or_default(),
                        this.item_title()
                    );
                    cx.write_to_clipboard(ClipboardItem::new_string(reference));
                    this.warn("Referência copiada.", cx);
                })),
            );
        let running = job.is_some_and(|j| !j.needs_you(cx));
        let request = self
            .requests(cx)
            .into_iter()
            .find(|r| job.is_some_and(|j| j.id == r.job));
        let origin = if item.origin.is_empty() {
            "Aberto por você".into()
        } else {
            format!("Aberto pela automação {}", item.origin)
        };
        let badge = h_flex()
            .h(px(20.))
            .rounded(px(6.))
            .gap(px(5.))
            .px(px(7.))
            .bg(a::boreal(cx).opacity(0.14))
            .text_color(a::ceu(cx))
            .text_size(fonts::ui(cx, 11.))
            .font_weight(FontWeight::SEMIBOLD)
            .when(running, |d| d.child(spinner("item-status", cx)))
            .child(status);
        let goal = if item.criterion.is_empty() {
            &item.title
        } else {
            &item.criterion
        };
        let name = bot.name.clone();
        let mut left = v_flex()
            .flex_1()
            .min_w_0()
            .max_w(px(820.))
            .px(px(36.))
            .pt(px(24.))
            .pb(px(30.))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mb(px(10.))
                    .child(badge)
                    .when(request.is_some(), |d| {
                        d.child(needs_chip("Precisa de você", cx))
                    })
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(tx3(cx))
                            .child(format!("{origin} · {}", created.to_lowercase())),
                    ),
            )
            .child(
                div()
                    .text_size(fonts::ui(cx, 22.))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(item.title.clone()),
            )
            .child(
                h_flex()
                    .mt(px(14.))
                    .gap(px(12.))
                    .px(px(14.))
                    .py(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(a::borda(cx))
                    .child(budget_ring(
                        if item.done == Some(Outcome::Completed) {
                            1.
                        } else {
                            0.
                        },
                        34.,
                        3.5,
                        cx,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(fonts::ui(cx, 12.))
                                    .text_color(tx3(cx))
                                    .child("Pronto quando"),
                            )
                            .child(div().font_weight(FontWeight::MEDIUM).child(goal.clone())),
                    ),
            )
            .child(label(format!("Plano de {name}"), cx).mb(px(8.)))
            .child(trail(
                job,
                item.messages.iter().any(|m| m.author.is_some()),
                item.done == Some(Outcome::Completed),
                cx,
            ));
        let mut history = v_flex().mt(px(22.));
        if let Some((at, event)) = item.events.first() {
            history = history.child(
                h_flex()
                    .gap(px(10.))
                    .py(px(8.))
                    .text_color(tx3(cx))
                    .text_size(fonts::ui(cx, 12.))
                    .child(glyph(Lucide::Zap, 13., tx3(cx)))
                    .child(format!("{} · {event}", time(*at)))
                    .child(div().flex_1().h(px(1.)).bg(a::borda(cx))),
            );
        }
        for post in &item.messages {
            let line = div()
                .text_size(fonts::ui(cx, 14.))
                .line_height(relative(1.6))
                .child(post.text.clone());
            let message = if let Some(author) =
                post.author.and_then(|index| self.store.bots.get(index))
            {
                let p = &author.current.profile;
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        img(self.thumbs.get(p.look, window))
                            .size(px(28.))
                            .flex_none(),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(px(3.))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .text_size(fonts::ui(cx, 12.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(p.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(fonts::ui(cx, 11.))
                                            .text_color(tx4(cx))
                                            .child(time(post.time)),
                                    ),
                            )
                            .child(line.text_color(a::tinta_2(cx))),
                    )
            } else if let Some(name) = &post.former {
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .size(px(28.))
                            .flex_none()
                            .rounded_full()
                            .bg(a::vidro(cx))
                            .justify_center()
                            .child(glyph(Lucide::Bot, 14., tx3(cx))),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(px(3.))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .text_size(fonts::ui(cx, 12.))
                                    .child(
                                        div().font_weight(FontWeight::SEMIBOLD).child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(fonts::ui(cx, 11.))
                                            .text_color(tx4(cx))
                                            .child(time(post.time)),
                                    ),
                            )
                            .child(line.text_color(a::tinta_2(cx))),
                    )
            } else {
                h_flex().justify_end().child(
                    line.max_w(relative(0.72))
                        .px(px(12.))
                        .py(px(8.))
                        .bg(a::vidro(cx))
                        .rounded(px(12.)),
                )
            };
            history = history.child(message.py(px(8.)));
        }
        if let Some(r) = request {
            history = history.child(
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .py(px(8.))
                    .child(
                        img(self.thumbs.get_mood(bot.look, Mood::Ask, window))
                            .size(px(28.))
                            .flex_none(),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(fonts::ui(cx, 12.))
                                    .child(name),
                            )
                            .child(self.request_card(&r, true, false, false, cx)),
                    ),
            );
        }
        left = left.child(history);
        if let Some(delivery) = &item.delivery {
            let item_id = item.id;
            let live_session = job.and_then(|j| j.session.clone()).or_else(|| {
                item.messages.iter().rev().find_map(|m| {
                    m.author
                        .and_then(|a| self.source.get(&(a, m.time))?.upgrade())
                })
            });
            let saved_session = item.messages.iter().rev().find_map(|m| m.session.clone());
            let wt_exists = delivery.worktree.as_ref().is_some_and(|p| p.is_dir());
            let can_tweak = item.done.is_none() && !waiting && job.is_none();
            let has_branch = delivery.branch.is_some();
            let mut card = v_flex()
                .mt(px(16.))
                .p(px(14.))
                .gap(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(a::borda_forte(cx))
                .bg(a::noite_2(cx))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .flex_wrap()
                        .items_center()
                        .child(glyph(Lucide::PackageCheck, 15., a::ceu(cx)))
                        .child(
                            div()
                                .text_size(fonts::ui(cx, 13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(a::tinta(cx))
                                .child("Resumo da entrega"),
                        )
                        .when_some(delivery.branch.clone(), |row, branch| {
                            row.child(
                                h_flex()
                                    .h(px(20.))
                                    .px(px(7.))
                                    .gap(px(4.))
                                    .rounded(px(6.))
                                    .bg(a::vidro(cx))
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(a::tinta_2(cx))
                                    .child(glyph(Lucide::GitBranch, 11., a::nevoa_2(cx)))
                                    .child(branch),
                            )
                        })
                        .when(!delivery.files.is_empty(), |row| {
                            row.child(
                                h_flex()
                                    .h(px(20.))
                                    .px(px(7.))
                                    .gap(px(5.))
                                    .rounded(px(6.))
                                    .bg(a::vidro(cx))
                                    .text_size(fonts::ui(cx, 11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(
                                        div()
                                            .text_color(a::ok(cx))
                                            .child(format!("+{}", delivery.additions)),
                                    )
                                    .child(
                                        div()
                                            .text_color(a::erro(cx))
                                            .child(format!("−{}", delivery.deletions)),
                                    )
                                    .child(
                                        div()
                                            .text_color(a::nevoa(cx))
                                            .child(format!("· {} arq.", delivery.files.len())),
                                    ),
                            )
                        }),
                );
            if !delivery.files.is_empty() {
                let extra = delivery.files.len().saturating_sub(6);
                let mut list = delivery
                    .files
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · ");
                if extra > 0 {
                    list.push_str(&format!(" (+{extra})"));
                }
                card = card.child(
                    div()
                        .font_family(fonts::chat_code_family(cx))
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(a::tinta_2(cx))
                        .child(list),
                );
            }
            if !delivery.checks.is_empty() {
                card = card.child(h_flex().gap(px(6.)).flex_wrap().children(
                    delivery.checks.iter().map(|c| {
                        let ok = c.starts_with("ok:");
                        h_flex()
                            .h(px(20.))
                            .px(px(7.))
                            .gap(px(4.))
                            .rounded(px(6.))
                            .bg(if ok {
                                a::ok(cx).opacity(0.14)
                            } else {
                                a::brasa(cx).opacity(0.14)
                            })
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(if ok { a::ok(cx) } else { a::brasa_text(cx) })
                            .child(glyph(
                                if ok {
                                    Lucide::Check
                                } else {
                                    Lucide::TriangleAlert
                                },
                                11.,
                                if ok { a::ok(cx) } else { a::brasa_text(cx) },
                            ))
                            .child(c.clone())
                    }),
                ));
            }
            if !delivery.risks.is_empty() {
                card = card.child(
                    div()
                        .text_size(fonts::ui(cx, 11.5))
                        .text_color(a::brasa_text(cx))
                        .child(delivery.risks.join(" · ")),
                );
            }
            let mut actions = h_flex().gap(px(8.)).flex_wrap();
            if live_session.is_some() || saved_session.is_some() {
                actions = actions.child(
                    btn(
                        "delivery-open-diff",
                        Some(Lucide::FileDiff),
                        i18n::t(self.language, i18n::OPEN_SESSION),
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(s) = &live_session {
                            cx.emit(BotEvent::Inspect(s.clone()));
                        } else if let Some(saved) = &saved_session {
                            cx.emit(BotEvent::OpenSession(saved.clone()));
                        }
                    })),
                );
            }
            if can_tweak {
                actions = actions.child(
                    btn(
                        "delivery-tweak",
                        Some(Lucide::MessageSquare),
                        i18n::t(self.language, i18n::REQUEST_ADJUST),
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(field) = &this.board.comment {
                            field.update(cx, |s, cx| {
                                if s.value().trim().is_empty() {
                                    s.set_value("Ajuste necessário: ", w, cx);
                                }
                                s.focus_handle(cx).focus(w, cx);
                            });
                            cx.notify();
                        }
                    })),
                );
                if has_branch {
                    actions = actions.child(
                        btn(
                            "delivery-keep-branch",
                            Some(Lucide::Check),
                            i18n::t(self.language, i18n::KEEP_BRANCH),
                            Kind::Primary,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit_item(
                                |i| {
                                    i.done = Some(Outcome::Completed);
                                    i.due = None;
                                    i.event("Entrega aceita · branch mantida");
                                },
                                cx,
                            );
                        })),
                    );
                }
            }
            if wt_exists {
                if self.board.pending_discard_wt {
                    actions = actions
                        .child(
                            btn(
                                "delivery-discard-confirm",
                                Some(Lucide::Trash),
                                i18n::t(self.language, i18n::CONFIRM_REMOVE),
                                Kind::Danger,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.discard_item_worktree(item_id, cx);
                                },
                            )),
                        )
                        .child(
                            btn(
                                "delivery-discard-cancel",
                                None,
                                i18n::t(self.language, ("Cancelar", "Cancel")),
                                Kind::Ghost,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.board.pending_discard_wt = false;
                                cx.notify();
                            })),
                        );
                } else {
                    actions = actions.child(
                        btn(
                            "delivery-discard-wt",
                            Some(Lucide::Trash),
                            i18n::t(self.language, i18n::REMOVE_WORKTREE),
                            Kind::Ghost,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.board.pending_discard_wt = true;
                            cx.notify();
                        })),
                    );
                }
            }
            left = left.child(card.child(actions));
        }
        if item.done.is_none()
            && !waiting
            && job.is_none()
            && let Some(field) = &self.board.comment
        {
            left = left.child(
                v_flex()
                    .mt(px(16.))
                    .p(px(12.))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(a::borda_forte(cx))
                    .bg(a::noite_2(cx))
                    .child(
                        Textarea::new(field)
                            .appearance(false)
                            .aria_label("Mensagem sobre o item"),
                    )
                    .child(
                        h_flex().mt(px(8.)).justify_end().child(
                            btn(
                                "item-send",
                                Some(Lucide::ArrowUp),
                                "Enviar",
                                Kind::Primary,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.send_comment(w, cx))),
                        ),
                    ),
            );
        }
        let right = self.item_properties(item, job, status, created, cx);
        let wide = f32::from(window.viewport_size().width) >= 900.;
        let columns = h_flex()
            .items_stretch()
            .flex_none()
            .min_h_full()
            .when(!wide, |d| d.flex_col())
            .child(left.when(!wide, |d| d.flex_none().max_w_full()))
            .child(right.when(wide, |d| d.w(px(300.)).ml_auto()));
        v_flex()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(
                v_flex()
                    .id(("work-item", item.id as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(columns),
            )
            .into_any_element()
    }

    fn item_properties(
        &self,
        item: &WorkItem,
        job: Option<&Job>,
        status: &'static str,
        created: String,
        cx: &Context<Self>,
    ) -> Div {
        let bot = &self.store.bots[item.bot].current.profile;
        let can_edit = item.done.is_none() && job.is_none();
        let who = h_flex()
            .flex_1()
            .gap(px(7.))
            .children(
                self.thumbs
                    .peek(bot.look, Mood::Idle)
                    .map(|face| img(face).size(px(18.))),
            )
            .child(div().min_w_0().flex_1().truncate().child(bot.name.clone()))
            .when(can_edit, |d| {
                d.child(
                    btn("item-assign", None, "Reatribuir", Kind::Ghost, true, cx).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.board.reassign = !this.board.reassign;
                            cx.notify();
                        }),
                    ),
                )
            });
        let mut panel = v_flex()
            .flex_none()
            .p(px(22.))
            .bg(a::glass(cx))
            .border_l_1()
            .border_color(a::borda(cx))
            .text_size(fonts::ui(cx, 12.))
            .child(property(
                "Estado",
                h_flex()
                    .gap(px(7.))
                    .when(job.is_some_and(|j| !j.needs_you(cx)), |d| {
                        d.child(spinner("property-spinner", cx))
                    })
                    .child(status),
                cx,
            ))
            .child(property("Responsável", who, cx));
        if self.board.reassign && can_edit {
            for (n, b) in self
                .store
                .bots
                .iter()
                .enumerate()
                .filter(|(n, _)| *n != item.bot)
            {
                let name = b.current.profile.name.clone();
                panel = panel.child(
                    btn(("item-owner", n), None, &name, Kind::Plain, true, cx).on_click(
                        cx.listener(move |this, _, w, cx| {
                            this.edit_item(
                                |i| {
                                    i.bot = n;
                                    i.event(format!("Reatribuído para {name}"));
                                },
                                cx,
                            );
                            if let Some(field) = &this.board.comment {
                                field.update(cx, |s, cx| {
                                    s.set_placeholder(
                                        format!("Comentar ou pedir algo para {name}…"),
                                        w,
                                        cx,
                                    )
                                });
                            }
                        }),
                    ),
                );
            }
        }
        panel = panel
            .child(property(
                "Aberto por",
                if item.origin.is_empty() {
                    "Você".to_owned()
                } else {
                    item.origin.clone()
                },
                cx,
            ))
            .child(property("Criado em", created, cx));
        let (session, saved) = match job.and_then(|j| j.session.clone()) {
            Some(live) => (Some(live), None),
            None => item
                .messages
                .iter()
                .rev()
                .find_map(|m| {
                    let live = m
                        .author
                        .and_then(|a| self.source.get(&(a, m.time))?.upgrade());
                    if live.is_some() || m.session.is_some() {
                        Some((live, m.session.clone()))
                    } else {
                        None
                    }
                })
                .unwrap_or((None, None)),
        };
        if session.is_some() || saved.is_some() {
            panel = panel.child(property(
                "Auxiliar",
                btn(
                    "item-inspect",
                    Some(Lucide::GitBranch),
                    "Abrir sessão",
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(s) = &session {
                        cx.emit(BotEvent::Inspect(s.clone()));
                    } else if let Some(saved) = &saved {
                        cx.emit(BotEvent::OpenSession(saved.clone()));
                    }
                })),
                cx,
            ));
        }
        if can_edit {
            panel = panel.child(self.snooze_controls(item, cx));
        }
        panel = panel.child(label("Atividade", cx).mb(px(6.)));
        for (at, event) in &item.events {
            panel = panel.child(
                h_flex()
                    .items_start()
                    .gap(px(10.))
                    .py(px(7.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(38.))
                            .pt(px(3.))
                            .text_color(tx4(cx))
                            .child(time(*at)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(tx2(cx))
                            .line_height(relative(1.45))
                            .child(event.clone()),
                    ),
            );
        }
        let actions = h_flex().mt(px(18.)).gap(px(8.));
        let actions = if let Some(job) = job {
            let id = job.id;
            actions.child(
                btn(
                    "item-stop",
                    Some(Lucide::Square),
                    "Interromper execução",
                    Kind::Danger,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.cancel(id, cx))),
            )
        } else if item.done.is_some() {
            actions.child(
                btn("item-reopen", None, "Reabrir item", Kind::Plain, true, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.set_item_done(None, cx))),
            )
        } else {
            actions
                .child(
                    btn(
                        "item-done",
                        Some(Lucide::Check),
                        "Concluir",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_item_done(Some(Outcome::Completed), cx)
                    })),
                )
                .child(
                    btn("item-cancel", None, "Cancelar item", Kind::Danger, true, cx).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.set_item_done(Some(Outcome::Cancelled), cx)
                        }),
                    ),
                )
        };
        panel.child(actions)
    }

    fn snooze_controls(&self, item: &WorkItem, cx: &Context<Self>) -> Div {
        let mut block = v_flex().gap(px(8.)).child(label("Adiar", cx));
        if let Some(due) = item.due.filter(|t| *t > Local::now().timestamp_millis()) {
            block = block
                .child(div().child(format!("Volta à fila · {}", when_label(due, Local::now()))))
                .child(
                    btn("resume-item", None, "Desfazer", Kind::Plain, true, cx).on_click(
                        cx.listener(|this, _, _, cx| this.edit_item(|item| item.due = None, cx)),
                    ),
                );
        }
        block = block.child(
            h_flex().flex_wrap().gap(px(6.)).children(
                [
                    "3 horas",
                    "Hoje à noite",
                    "Amanhã, 9h",
                    "Segunda",
                    "Escolher…",
                ]
                .into_iter()
                .enumerate()
                .map(|(n, title)| {
                    btn(("item-snooze", n), None, title, Kind::Plain, true, cx).on_click(
                        cx.listener(move |this, _, w, cx| {
                            if n < 4 {
                                this.defer_item(n, cx);
                            } else {
                                let input = cx.new(|cx| {
                                    InputState::new(w, cx).placeholder("DD/MM/AAAA HH:MM")
                                });
                                input.focus_handle(cx).focus(w, cx);
                                this.board.custom = Some(input);
                                cx.notify();
                            }
                        }),
                    )
                }),
            ),
        );
        if let Some(field) = &self.board.custom {
            block = block
                .child(campo::field(Input::new(field), false, cx))
                .child(
                    btn("defer-item", None, "Adiar", Kind::Plain, true, cx)
                        .on_click(cx.listener(|this, _, _, cx| this.defer_item(4, cx))),
                );
        }
        block
    }
}
