use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDate};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::{Mood, Portrait};
use super::i18n;
use super::model::{Look, Outcome, Post, Target};
use super::runtime::Job;
use super::view::{action, note};
use super::{BotEvent, Bots, Page};
use crate::appearance::fonts;
use crate::chat::ChatItem;
use crate::{aurora as a, campo};

fn glyph(name: Lucide, size: f32) -> Icon {
    Icon::new(name).size(px(size))
}

fn contrast(b: Button, cx: &App) -> Button {
    a::filled(b, a::tinta(cx), a::tinta_2(cx), a::noite(cx), cx)
}

fn day_line(date: NaiveDate, cx: &App) -> Div {
    let today = Local::now().date_naive();
    let label = if date == today {
        "Hoje".into()
    } else if today.pred_opt() == Some(date) {
        "Ontem".into()
    } else {
        date.format("%d/%m/%Y").to_string()
    };
    let rule = || div().flex_1().h(px(1.)).bg(a::borda_forte(cx));
    h_flex()
        .gap(px(14.))
        .mt(px(11.))
        .mb(px(18.))
        .child(rule())
        .child(note(label, cx))
        .child(rule())
}

// A portrait only while the bot is interacting. Finished replies share the library stills.
#[derive(IntoElement)]
struct LiveFace {
    look: Look,
    mood: Mood,
    size: f32,
}

impl RenderOnce for LiveFace {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let face = window.use_keyed_state("thread-face", cx, |_, _| Portrait::default());
        face.update(cx, |portrait, cx| portrait.set(self.look, self.mood, cx));
        div().size(px(self.size)).flex_none().child(face)
    }
}

fn bubble(idx: usize, text: &str, cx: &Context<Bots>) -> Div {
    let request = text.to_owned();
    let reuse = campo::icon(Button::new(("reuse", idx)))
        .icon(glyph(Lucide::RotateCcw, 14.))
        .tooltip("Reutilizar mensagem")
        .accessibility_label("Reutilizar mensagem")
        .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| {
            this.compose(request.clone(), w, cx);
            this.composer.focus_handle(cx).focus(w, cx);
            cx.notify();
        }));
    h_flex()
        .group("bot-prompt")
        .flex_none()
        .justify_end()
        .gap_2()
        .my(px(24.))
        .child(
            div()
                .opacity(0.)
                .group_hover("bot-prompt", |s| s.opacity(1.))
                .child(reuse),
        )
        .child(
            div()
                .max_w(relative(0.86))
                .rounded(px(18.))
                .rounded_br(px(5.))
                .border_1()
                .border_color(a::borda_forte(cx))
                .bg(a::vidro(cx))
                .px(px(16.))
                .py(px(12.))
                .line_height(fonts::chat(cx, 22.))
                .child(text.to_owned()),
        )
}

fn bot_message(
    name: &str,
    time: String,
    avatar: impl IntoElement,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    h_flex()
        .items_start()
        .gap(px(12.))
        .flex_none()
        .child(avatar)
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(
                    h_flex()
                        .gap(px(9.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.to_owned()),
                        )
                        .child(note(time, cx).text_size(fonts::ui(cx, 11.))),
                )
                .child(
                    div()
                        .my(px(3.))
                        .text_color(a::tinta_2(cx))
                        .line_height(fonts::chat(cx, 22.))
                        .child(content),
                ),
        )
}

impl Bots {
    fn handoff(&self, from: usize, to: usize, cx: &App) -> Div {
        h_flex()
            .flex_wrap()
            .ml(px(49.))
            .mt(px(12.))
            .mb(px(12.))
            .gap(px(7.))
            .text_color(a::nevoa(cx))
            .text_size(fonts::ui(cx, 12.))
            .child(glyph(Lucide::CornerDownRight, 15.))
            .child("Repasse")
            .child(self.store.bots[from].current.profile.name.clone())
            .child(glyph(Lucide::ArrowRight, 15.))
            .child(self.store.bots[to].current.profile.name.clone())
    }

    fn receipt_row(
        &self,
        idx: usize,
        bot: usize,
        post: &Post,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let name = &self.store.bots[bot].current.profile.name;
        let source = self.source.get(&(bot, post.time)).and_then(|s| s.upgrade());
        let saved = post.session.clone();
        let (icon, label, color) = match post.outcome {
            Some(Outcome::Completed | Outcome::Passed) => (Lucide::Check, "Concluída", a::ok(cx)),
            Some(Outcome::Cancelled) => (Lucide::CircleX, "Cancelada", a::nevoa(cx)),
            Some(Outcome::Modified) => (Lucide::MessageSquare, "Alterada", a::nevoa(cx)),
            _ => (Lucide::TriangleAlert, "Interrompida", a::erro(cx)),
        };
        let hint = if source.is_some() || saved.is_some() {
            "Ver execução"
        } else {
            "Ver atividade"
        };
        h_flex()
            .id(("task-summary", idx))
            .role(Role::Button)
            .aria_label(format!("{hint} de {name}"))
            .cursor_pointer()
            .ml(px(49.))
            .mt(px(11.))
            .mb(px(7.))
            .px(px(15.))
            .py(px(12.))
            .rounded(px(13.))
            .gap(px(8.))
            .border_1()
            .border_color(a::borda_forte(cx))
            .bg(a::glass(cx))
            .hover(|s| s.bg(a::vidro(cx)))
            .text_size(fonts::ui(cx, 13.))
            .text_color(a::nevoa(cx))
            .child(glyph(icon, 16.).text_color(color))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(format!("{hint} · {name}")),
            )
            .child(glyph(Lucide::ChevronRight, 15.))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(s) = &source {
                    cx.emit(BotEvent::Inspect(s.clone()));
                } else if let Some(saved) = &saved {
                    cx.emit(BotEvent::OpenSession(saved.clone()));
                } else {
                    this.focus = bot;
                    this.page = Page::Activity;
                    cx.notify();
                }
            }))
    }

    fn step_text(&self, j: &Job, cx: &App) -> String {
        let who = &self.store.bots[j.bot].current.profile.name;
        if let Some(pause) = &j.budget_pause {
            let label = if pause.weekly {
                "Gasto na semana"
            } else {
                "Gasto nesta execução"
            };
            return format!(
                "{} {label}: {}. Aprove para continuar ou encerre.",
                pause.reason,
                super::runs::usd(pause.spent)
            );
        }
        if j.queued {
            return format!("Na fila aguardando {who} terminar a tarefa atual.");
        }
        if j.review {
            return j.from.map_or_else(
                || format!("Posso iniciar a tarefa de {who}?"),
                |i| {
                    let from = &self.store.bots[i].current.profile.name;
                    format!(
                        "Autorizar o repasse de {from} para {who} com o histórico recente da sala?"
                    )
                },
            );
        }
        let Some(s) = j.session.as_ref() else {
            return format!("Conectando {who}…");
        };
        let model = &s.read(cx).model;
        match model.waiting.first() {
            Some(ChatItem::Permission { request, .. }) => {
                format!("Permissão solicitada · {}", request.title)
            }
            Some(ChatItem::Question { request, .. }) => request.message.clone(),
            _ => {
                let reply = super::runtime::answer_since(model, j.start_item);
                if reply.is_empty() {
                    "Trabalhando na tarefa…".into()
                } else {
                    reply
                }
            }
        }
    }

    pub(super) fn job_card(&self, j: &Job, cx: &Context<Self>) -> Div {
        self.job_card_with(j, &[], cx)
    }

    /// The task box of a conversation (`.taskBox`); `faces` are the portraits of the chain that
    /// the open details list.
    pub(super) fn job_card_with(
        &self,
        j: &Job,
        faces: &[(usize, Arc<RenderImage>)],
        cx: &Context<Self>,
    ) -> Div {
        let id = j.id;
        let ask = j.needs_you(cx);
        let inside = self.page == Page::Chat && j.case.is_none();
        let name = &self.store.bots[j.bot].current.profile.name;
        let (icon, state, accent) = if j.budget_pause.is_some() {
            (
                Lucide::Wallet,
                i18n::t(self.language, i18n::BUDGET_PAUSED),
                a::brasa_text(cx),
            )
        } else if j.queued {
            (
                Lucide::Clock,
                i18n::t(self.language, i18n::QUEUED),
                a::nevoa(cx),
            )
        } else if ask {
            (
                Lucide::Hand,
                i18n::t(self.language, i18n::NEEDS_YOU),
                a::brasa_text(cx),
            )
        } else {
            (
                Lucide::LoaderCircle,
                i18n::t(self.language, i18n::WORKING),
                a::ceu(cx),
            )
        };
        let title = j.case.as_ref().map_or_else(
            || format!("Tarefa {id:02} · {name}"),
            |case| format!("{} · {name}", case.name),
        );
        let meta = h_flex()
            .id(("task-meta", id as usize))
            .role(Role::Button)
            .aria_label(format!("{state}. {title}"))
            .aria_expanded(j.open)
            .cursor_pointer()
            .w_full()
            .px(px(15.))
            .py(px(12.))
            .gap(px(8.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(accent)
            .child(glyph(icon, 16.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(state),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(a::nevoa(cx))
                    .child(title),
            )
            .child(
                glyph(
                    if j.open {
                        Lucide::ChevronDown
                    } else {
                        Lucide::ChevronRight
                    },
                    16.,
                )
                .text_color(a::nevoa(cx)),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(j) = this.jobs.iter_mut().find(|j| j.id == id) {
                    j.open = !j.open;
                    cx.notify();
                }
            }));
        let mut card = v_flex()
            .flex_none()
            .overflow_hidden()
            .rounded(px(13.))
            .border_1()
            .border_color(a::borda_forte(cx))
            .bg(a::glass(cx))
            .when(ask, |v| {
                v.bg(a::brasa(cx).opacity(0.06))
                    .border_color(a::brasa(cx).opacity(0.32))
            })
            .child(meta);
        if j.open {
            let chain = j
                .from
                .into_iter()
                .chain([j.bot])
                .chain(j.next.iter().copied());
            let mut detail = v_flex()
                .px(px(16.))
                .pb(px(13.))
                .gap(px(6.))
                .border_b_1()
                .border_color(a::borda(cx))
                .text_size(fonts::ui(cx, 12.))
                .text_color(a::tinta_2(cx));
            for who in chain {
                let state = if Some(who) == j.from {
                    "Concluída"
                } else if who == j.bot {
                    state
                } else {
                    "Aguarda repasse"
                };
                detail = detail.child(
                    h_flex()
                        .gap(px(7.))
                        .children(
                            faces
                                .iter()
                                .find(|(b, _)| *b == who)
                                .map(|(_, f)| img(f.clone()).size(px(21.))),
                        )
                        .child(self.store.bots[who].current.profile.name.clone())
                        .child(div().flex_1())
                        .child(note(state, cx).text_size(fonts::ui(cx, 11.))),
                );
            }
            card = card.child(detail);
        }
        if !ask && !j.queued && j.budget_pause.is_none() {
            card = card.child(
                div().h(px(2.)).w_full().bg(a::borda_forte(cx)).child(
                    div()
                        .h(px(2.))
                        .w(relative(0.3))
                        .bg(cx.theme().ring)
                        .with_animation(
                            ("runbar", id as usize),
                            Animation::new(Duration::from_millis(1800))
                                .repeat()
                                .with_easing(ease_in_out),
                            |el, t| {
                                if super::motion::reduced() {
                                    el
                                } else {
                                    // `progress`: from -101% to 345% of its own width.
                                    el.relative().left(relative(-0.303 + 1.338 * t))
                                }
                            },
                        ),
                ),
            );
        }
        let mut body = v_flex().px(px(15.)).pb(px(14.));
        if !inside {
            body = body
                .gap(px(8.))
                .child(self.step_text(j, cx))
                .child(note(j.task.clone(), cx));
        }
        if !j.queued
            && j.budget_pause.is_none()
            && let Some(s) = &j.session
        {
            let sess = s.read(cx);
            let m = &sess.model;
            let turn_items = m.items.get(j.start_item..).unwrap_or(&[]);
            let tools_count = j.accumulated_tools
                + turn_items
                    .iter()
                    .filter(|i| matches!(i, crate::chat::ChatItem::Tool(_)))
                    .count();
            let edits_count =
                j.accumulated_edits + turn_items.iter().filter(|i| i.is_edit()).count();
            let live_cost = if j.start_cost_known {
                m.usage.as_ref().and_then(|u| u.cost_usd).and_then(|cur| {
                    let delta = cur - j.start_cost;
                    (delta.is_finite() && delta > 0.).then_some(delta)
                })
            } else {
                None
            };
            let secs = (j.elapsed_ms().max(0) / 1000) as u64;
            let elapsed = if secs >= 60 {
                format!("{}m{:02}s", secs / 60, secs % 60)
            } else {
                format!("{secs}s")
            };
            let running_tool = turn_items.iter().rev().find_map(|i| match i {
                crate::chat::ChatItem::Tool(t)
                    if matches!(
                        t.status,
                        wai_agent::ToolStatus::Pending | wai_agent::ToolStatus::InProgress
                    ) =>
                {
                    Some(t.title.trim().to_owned())
                }
                _ => None,
            });
            let step_shown = self.step_text(j, cx);
            let latest_text = if ask {
                None
            } else {
                turn_items.iter().rev().find_map(|i| match i {
                    crate::chat::ChatItem::Agent { text } if !text.trim().is_empty() => {
                        let t = text.trim();
                        if t == step_shown.trim() || step_shown.lines().any(|l| l.trim() == t) {
                            return None;
                        }
                        let clipped = if t.len() > 220 {
                            format!("{}…", &t[..t.floor_char_boundary(220)])
                        } else {
                            t.to_owned()
                        };
                        Some(clipped)
                    }
                    _ => None,
                })
            };
            let mut stats = h_flex()
                .mt(px(8.))
                .gap(px(10.))
                .flex_wrap()
                .text_size(fonts::ui(cx, 11.5))
                .text_color(a::nevoa(cx))
                .child(div().child(elapsed))
                .when(tools_count > 0, |r| {
                    r.child(div().child(format!(
                        "{tools_count} {}",
                        if tools_count == 1 {
                            "ferramenta"
                        } else {
                            "ferramentas"
                        }
                    )))
                })
                .when(edits_count > 0, |r| {
                    r.child(div().child(format!(
                        "{edits_count} {}",
                        if edits_count == 1 {
                            "edição"
                        } else {
                            "edições"
                        }
                    )))
                })
                .when_some(live_cost, |r, c| r.child(div().child(super::runs::usd(c))));
            if let Some(title) = running_tool {
                let short = if title.len() > 54 {
                    format!("{}…", &title[..title.floor_char_boundary(54)])
                } else {
                    title
                };
                stats = stats.child(
                    div()
                        .min_w_0()
                        .max_w(px(280.))
                        .truncate()
                        .font_family(fonts::chat_code_family(cx))
                        .text_color(a::ceu(cx))
                        .child(short),
                );
            }
            body = body.child(stats);
            if let Some(preview) = latest_text {
                body = body.child(
                    div()
                        .mt(px(6.))
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(8.))
                        .bg(a::noite(cx))
                        .border_1()
                        .border_color(a::borda(cx))
                        .text_size(fonts::ui(cx, 12.))
                        .line_height(relative(1.45))
                        .text_color(a::tinta_2(cx))
                        .child(preview),
                );
            }
        }
        if let Some(&next) = j.next.front() {
            body = body.child(
                h_flex()
                    .gap(px(7.))
                    .mt(px(7.))
                    .mb(px(3.))
                    .text_color(a::nevoa(cx))
                    .child(glyph(Lucide::CornerDownRight, 15.))
                    .child(note(
                        format!("A seguir · {}", self.store.bots[next].current.profile.name),
                        cx,
                    )),
            );
        }
        let mut controls = h_flex().mt(px(12.)).gap(px(8.)).flex_wrap();
        if j.budget_pause.is_some() {
            let label = if j.pending_override {
                "Retomando…"
            } else {
                "Continuar só esta vez"
            };
            let resume = action(
                cx,
                ("override-budget", id as usize),
                label,
                j.pending_override,
                move |this, _, cx| this.override_budget(id, cx),
            )
            .h(px(30.))
            .rounded(px(7.))
            .font_weight(FontWeight::SEMIBOLD);
            controls = controls.child(contrast(resume, cx));
        }
        if j.review {
            let approve = action(
                cx,
                ("approve", id as usize),
                "Aprovar",
                false,
                move |this, _, cx| this.approve(id, cx),
            )
            .icon(glyph(Lucide::Check, 14.))
            .h(px(30.))
            .rounded(px(7.))
            .font_weight(FontWeight::SEMIBOLD);
            controls = controls.child(contrast(approve, cx));
        }
        if let Some(s) = j.session.clone() {
            let inspect = action(
                cx,
                ("inspect", id as usize),
                if ask {
                    "Revisar no chat"
                } else {
                    i18n::t(self.language, i18n::OPEN_ACP_SESSION)
                },
                false,
                move |_, _, cx| cx.emit(BotEvent::Inspect(s.clone())),
            )
            .h(px(30.))
            .rounded(px(7.));
            controls = controls.child(if ask { contrast(inspect, cx) } else { inspect });
        }
        card.child(
            body.child(
                controls.child(
                    action(
                        cx,
                        ("stop", id as usize),
                        if j.review { "Negar" } else { "Cancelar tarefa" },
                        false,
                        move |this, _, cx| this.cancel(id, cx),
                    )
                    .ghost()
                    .text_color(a::tinta_2(cx)),
                ),
            ),
        )
    }

    fn welcome(&self, room: bool, window: &Window, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus].current.profile;
        let title = if room {
            "Conversa da equipe".into()
        } else {
            bot.name.clone()
        };
        let prompt = if room {
            "Mencione os participantes na ordem em que devem trabalhar.".into()
        } else {
            bot.role.clone()
        };
        let cta = if room {
            "Delegar à equipe"
        } else {
            "Experimentar uma tarefa"
        };
        let sample = action(cx, "draft-task", cta, false, move |this, w, cx| {
            if this.composer.read(cx).value().is_empty() {
                let members = this.store.members(&this.target);
                let text = if room && members.len() > 1 {
                    let handle = |i: usize| &this.store.bots[members[i]].current.profile.handle;
                    format!(
                        "@{} revise as mudanças. @{} prepare um resumo.",
                        handle(0),
                        handle(1)
                    )
                } else {
                    "Revise as mudanças do projeto e destaque os riscos.".into()
                };
                this.compose(text, w, cx);
            }
            this.composer.focus_handle(cx).focus(w, cx);
            cx.notify();
        })
        .child(glyph(Lucide::ArrowRight, 15.));
        let height = f32::from(window.viewport_size().height);
        v_flex()
            .items_center()
            .pt(px(height * 0.03))
            .pb(px(21.))
            .gap(px(4.))
            .child(LiveFace {
                look: bot.look,
                mood: self.mood(self.focus, cx),
                size: (height * 0.22).clamp(114., 215.),
            })
            .child(
                div()
                    .font_family(super::cards::serif(cx))
                    .text_size(fonts::ui(cx, 34.))
                    .child(title),
            )
            .child(
                note(prompt, cx)
                    .text_size(fonts::ui(cx, 13.))
                    .text_center()
                    .max_w(px(330.))
                    .my_2(),
            )
            .child(sample)
    }

    fn controls(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let mention = campo::icon(Button::new("mention").icon(glyph(Lucide::AtSign, 16.)))
            .tooltip(i18n::t(self.language, i18n::MENTION_BOT))
            .accessibility_label("Mencionar bot")
            .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                let value = this.composer.read(cx).value();
                let sep = if value.is_empty() || value.ends_with(char::is_whitespace) {
                    ""
                } else {
                    " "
                };
                this.compose(format!("{value}{sep}@"), w, cx);
                this.composer.focus_handle(cx).focus(w, cx);
                cx.notify();
            }));
        let mut row = h_flex()
            .mt(px(6.))
            .gap(px(6.))
            .flex_wrap()
            .items_center()
            .text_color(a::nevoa(cx))
            .child(mention);
        let bot = &self.store.bots[self.focus].current.profile;
        if let Target::Group(g) = self.target {
            let is_room = self
                .store
                .groups
                .get(g)
                .is_some_and(|group| !group.collection);
            if is_room {
                let target = Target::Group(g);
                let parallel = self.parallel_rooms.contains(&target);
                let mode = Button::new("room-mode")
                    .ghost()
                    .px(px(7.))
                    .tooltip(if parallel {
                        "Paralelo: cada @bot mencionado trabalha em worktree isolada e o WAI consolida ao final."
                    } else {
                        "Sequência: cada @bot mencionado recebe o artefato estruturado da etapa anterior."
                    })
                    .accessibility_label("Modo de execução da sala")
                    .child(glyph(
                        if parallel {
                            Lucide::GitBranch
                        } else {
                            Lucide::CornerDownRight
                        },
                        14.,
                    ))
                    .child(note(i18n::t(self.language, if parallel { i18n::MODE_PARALLEL } else { i18n::MODE_SEQUENCE }), cx))
                    .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| {
                        if !this.parallel_rooms.remove(&target) {
                            this.parallel_rooms.insert(target);
                        }
                        this.composer_hint(w, cx);
                        cx.notify();
                    }));
                row = row.child(mode);
            }
            let selected = self.focus;
            let weak = cx.weak_entity();
            let owner = Button::new("assign")
                .ghost()
                .px(px(4.))
                .accessibility_label("Responsável sem menção")
                .child(img(self.thumbs.get(bot.look, window)).size(px(21.)))
                .child(
                    div()
                        .max_w(px(106.))
                        .truncate()
                        .text_size(fonts::ui(cx, 12.))
                        .child(bot.name.clone()),
                )
                .child(glyph(Lucide::ChevronDown, 13.))
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, cx| {
                    let Some(view) = weak.upgrade() else {
                        return menu;
                    };
                    let store = &view.read(cx).store;
                    let Some(group) = store.groups.get(g) else {
                        return menu;
                    };
                    menu = menu.scrollable(true).max_h(px(310.));
                    for &i in &group.members {
                        let bot = &store.bots[i].current.profile;
                        let weak = weak.clone();
                        menu = menu.item(
                            PopupMenuItem::new(format!("{} · @{}", bot.name, bot.handle))
                                .checked(i == selected)
                                .on_click(move |_, window, cx| {
                                    weak.update(cx, |this, cx| {
                                        if this.target == Target::Group(g)
                                            && this.store.members(&this.target).contains(&i)
                                        {
                                            this.focus = i;
                                            this.composer.focus_handle(cx).focus(window, cx);
                                            cx.notify();
                                        }
                                    })
                                    .ok();
                                }),
                        );
                    }
                    menu
                });
            row = row.child(owner);
        }
        let disabled = self.composer.read(cx).value().trim().is_empty();
        let send = Button::new("send-bot")
            .icon(glyph(Lucide::ArrowUp, 19.))
            .accessibility_label(i18n::t(self.language, i18n::SEND_MESSAGE))
            .tooltip(i18n::t(self.language, i18n::SEND_MESSAGE))
            .disabled(disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.submit(w, cx)));
        let send = if disabled {
            send.bg(a::tinta(cx).opacity(0.45))
                .border_color(transparent_black())
                .text_color(a::noite(cx))
        } else {
            contrast(send, cx)
        };
        let settings = Button::new("review-policy")
            .ghost()
            .tooltip("Configurar aprovação do bot")
            .accessibility_label("Configurar aprovação")
            .px(px(5.))
            .child(glyph(Lucide::ShieldCheck, 15.))
            .when(window.viewport_size().width > px(740.), |b| {
                b.child(note(
                    i18n::t(
                        self.language,
                        if bot.review {
                            i18n::WITH_APPROVAL
                        } else {
                            i18n::PERMISSIONS
                        },
                    ),
                    cx,
                ))
            })
            .child(glyph(Lucide::ChevronDown, 13.))
            .on_click(
                cx.listener(|this, _: &ClickEvent, w, cx| this.profile(Some(this.focus), w, cx)),
            );
        let slash_btn = campo::icon(Button::new("slash-cmd").icon(glyph(Lucide::Slash, 15.)))
            .tooltip(i18n::t(self.language, i18n::SLASH_TOOLTIP))
            .accessibility_label("Inserir comando")
            .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                this.dismissed_autocomplete = None;
                let value = this.composer.read(cx).value();
                let sep = if value.is_empty() || value.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
                this.compose(format!("{value}{sep}/"), w, cx);
                this.composer.focus_handle(cx).focus(w, cx);
                cx.notify();
            }));
        let agent_name = bot
            .agent
            .as_deref()
            .or(self.catalog.default_agent.as_deref())
            .unwrap_or("padrão");
        let model_tag = bot
            .model
            .as_deref()
            .map(|m| format!(" · {}", self.model_label(bot.agent.as_deref(), Some(m))))
            .unwrap_or_default();
        let target_tag = if bot_uses_worktree(&self.project, bot) {
            "Worktree"
        } else {
            "Local"
        };
        let meta_label = format!("{agent_name}{model_tag} · {target_tag}");
        let width = window.viewport_size().width;
        let meta_pill = Button::new("composer-model-pill")
            .ghost()
            .min_w_0()
            .max_w(px(210.))
            .flex_shrink(1.)
            .px(px(6.))
            .tooltip(meta_label.clone())
            .accessibility_label("Configurar agente e modelo")
            .child(note(meta_label, cx).min_w_0().truncate())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go(Page::Settings, cx)));
        row.child(slash_btn)
            .child(settings)
            .when(width > px(820.), |r| r.child(meta_pill))
            .child(div().flex_1())
            .child(send.size(px(32.)).rounded(px(16.)))
    }

    fn composer_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let controls = self.controls(window, cx);
        let input = self.composer.read(cx);
        let text = input.value();
        let focused = input.focus_handle(cx).is_focused(window);
        let at_end = input.selected_range().start == text.len();
        let token = if focused && at_end {
            trailing_autocomplete_token(&text)
        } else {
            None
        };
        let query_key = token.as_ref().map(|(trigger, prefix)| {
            let scope = match self.target {
                Target::Direct(i) => format!("d{i}"),
                Target::Group(g) => format!("g{g}"),
            };
            format!("{scope}:{trigger}{prefix}")
        });
        if query_key.is_none() || self.dismissed_autocomplete != query_key {
            self.dismissed_autocomplete = None;
        }
        let suppressed = query_key.is_some() && self.dismissed_autocomplete == query_key;
        let members = self.store.members(&self.target);
        let mut candidates = Vec::new();
        let mut slash_mode = false;
        if !suppressed && let Some((trigger, prefix)) = token {
            if trigger == '@' {
                for &i in members {
                    let profile = &self.store.bots[i].current.profile;
                    if !profile.handle.starts_with(&prefix) {
                        continue;
                    }
                    let row = h_flex()
                        .gap(px(7.))
                        .px(px(10.))
                        .py(px(7.))
                        .text_size(fonts::ui(cx, 13.))
                        .child(img(self.thumbs.get(profile.look, window)).size(px(27.)))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("@{}", profile.handle)),
                        )
                        .child(note(profile.role.clone(), cx).flex_1().min_w_0().truncate());
                    candidates.push((profile.handle.clone(), row));
                    if candidates.len() == 12 {
                        break;
                    }
                }
            } else {
                slash_mode = true;
                let bot_skills = &self.store.bots[self.focus].current.profile.access.skills;
                for (insert, label) in slash_candidates_in(self.language, bot_skills, &prefix) {
                    let row = h_flex()
                        .gap(px(7.))
                        .px(px(10.))
                        .py(px(7.))
                        .text_size(fonts::ui(cx, 13.))
                        .child(glyph(Lucide::Slash, 14.).text_color(a::nevoa_2(cx)))
                        .child(note(label, cx).flex_1().min_w_0().truncate());
                    candidates.push((insert, row));
                }
            }
        }
        let is_parallel = self.parallel_rooms.contains(&self.target);
        let hint = if text
            .split_whitespace()
            .filter(|s| s.starts_with('@'))
            .take(2)
            .count()
            > 1
        {
            if is_parallel {
                i18n::t(self.language, i18n::HINT_PARALLEL).to_string()
            } else {
                i18n::t(self.language, i18n::HINT_SEQUENCE).to_string()
            }
        } else if let [a, b, ..] = members {
            format!(
                "Use @{} e depois @{} para encadear tarefas.",
                self.store.bots[*a].current.profile.handle,
                self.store.bots[*b].current.profile.handle
            )
        } else {
            i18n::t(self.language, i18n::HINT_ENTER).into()
        };
        v_flex()
            .pt(px(10.))
            .pb(px(12.))
            .flex_none()
            .child(Composer {
                input: self.composer.clone(),
                owner: cx.weak_entity(),
                candidates,
                slash_mode,
                query_key: query_key.unwrap_or_default(),
                controls,
            })
            .when(window.viewport_size().width > px(530.), |v| {
                v.child(
                    note(hint, cx)
                        .mt(px(8.))
                        .text_size(fonts::ui(cx, 11.))
                        .text_center(),
                )
            })
    }

    pub(super) fn conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let has_live_job = self.jobs.iter().any(|j| {
            j.target == self.target
                && j.case.is_none()
                && !j.queued
                && j.budget_pause.is_none()
                && j.session.is_some()
        });
        if has_live_job && self.chat_tick.is_none() {
            self.chat_tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                this.update(cx, |this, cx| {
                    this.chat_tick = None;
                    if this.page == Page::Chat {
                        cx.notify();
                    }
                })
                .ok();
            }));
        }
        let mut page = v_flex().flex_1().min_h_0();
        if let Target::Group(g) = self.target
            && self.store.groups[g].collection
        {
            let ids = self.store.groups[g].members.clone();
            return page
                .p_3()
                .gap_2()
                .child(note("Abra um bot para conversar individualmente.", cx))
                .child(
                    uniform_list(
                        "collection",
                        ids.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                            range.map(|i| this.bot_row(ids[i], window, cx)).collect()
                        }),
                    )
                    .flex_1()
                    .w_full(),
                );
        }
        let width = f32::from(window.viewport_size().width);
        let pad = if width <= 530. {
            12.
        } else if width < 1040. {
            18.
        } else {
            (width * 0.028).min(46.)
        };
        let frame = |body: Div| {
            h_flex()
                .w_full()
                .justify_center()
                .flex_none()
                .child(body.w_full().max_w(px(806.)).px(px(pad)))
        };
        let mut stream = v_flex().py(px(17.)).text_size(fonts::ui(cx, 14.));
        let history = Button::new("thread-history")
            .ghost()
            .accessibility_label("Histórico de atividade")
            .child(glyph(Lucide::MessageSquare, 14.))
            .child(note(i18n::t(self.language, i18n::HISTORY), cx))
            .child(glyph(Lucide::ChevronRight, 13.))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Activity;
                cx.notify();
            }));
        stream = stream.child(
            h_flex()
                .justify_center()
                .text_color(a::nevoa(cx))
                .child(history),
        );
        let posts = self.store.thread(self.target);
        let job = self
            .jobs
            .iter()
            .find(|j| j.target == self.target && j.case.is_none() && !j.queued)
            .or_else(|| {
                self.jobs
                    .iter()
                    .find(|j| j.target == self.target && j.case.is_none())
            });
        let queued_jobs: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| {
                j.target == self.target
                    && j.case.is_none()
                    && job.is_none_or(|active| active.id != j.id)
            })
            .map(|j| j.id)
            .collect();
        let mut date = None;
        if posts.is_empty() {
            stream = stream.child(day_line(Local::now().date_naive(), cx));
            if job.is_none() {
                stream =
                    stream.child(self.welcome(matches!(self.target, Target::Group(_)), window, cx));
            }
        }
        for (idx, p) in posts.iter().enumerate() {
            let time = DateTime::from_timestamp_millis(p.time).map(|d| d.with_timezone(&Local));
            if let Some(t) = time
                && date != Some(t.date_naive())
            {
                date = Some(t.date_naive());
                stream = stream.child(day_line(t.date_naive(), cx));
            }
            let Some(i) = p.author else {
                if let Some(name) = &p.former {
                    let face = h_flex()
                        .size(px(36.))
                        .flex_none()
                        .rounded_full()
                        .bg(a::vidro(cx))
                        .justify_center()
                        .child(glyph(Lucide::Bot, 16.));
                    let reply =
                        TextView::markdown(("bot-former", idx), SharedString::from(p.text.clone()))
                            .style(fonts::chat_markdown(cx))
                            .on_link_click(|url, _, _, cx| {
                                if wai_ext::panel::web_url(url) {
                                    cx.open_url(url);
                                }
                            });
                    let stamp = time
                        .map(|time| time.format("%H:%M").to_string())
                        .unwrap_or_default();
                    stream = stream.child(bot_message(name, stamp, face, reply, cx));
                } else {
                    stream = stream.child(bubble(idx, &p.text, cx));
                }
                continue;
            };
            let profile = &self.store.bots[i].current.profile;
            if let Some(from) = p.from {
                stream = stream.child(self.handoff(from, i, cx));
            }
            let stamp = time
                .map(|time| time.format("%H:%M").to_string())
                .unwrap_or_default();
            let face = div()
                .id(("author", idx))
                .cursor_pointer()
                .flex_none()
                .role(Role::Button)
                .aria_label(format!("Conversar com {}", profile.name))
                .child(img(self.thumbs.get(profile.look, window)).size(px(36.)))
                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| {
                    this.select(Target::Direct(i), w, cx)
                }));
            let reply =
                TextView::markdown(("bot-response", idx), SharedString::from(p.text.clone()))
                    .style(fonts::chat_markdown(cx))
                    .on_link_click(|url, _, _, cx| {
                        if wai_ext::panel::web_url(url) {
                            cx.open_url(url);
                        }
                    });
            stream = stream.child(bot_message(&profile.name, stamp, face, reply, cx));
            let next = posts.get(idx + 1);
            if next.is_none_or(|next| next.author.is_none())
                && !(next.is_none() && job.is_some_and(|j| j.from == Some(i)))
            {
                stream = stream.child(self.receipt_row(idx, i, p, cx));
            } else if let Some(s) = self.source.get(&(i, p.time)).and_then(|s| s.upgrade()) {
                stream = stream.child(
                    h_flex().pl(px(49.)).child(
                        action(
                            cx,
                            ("source", idx),
                            "Ver execução",
                            false,
                            move |_, _, cx| cx.emit(BotEvent::Inspect(s.clone())),
                        )
                        .ghost(),
                    ),
                );
            } else if let Some(saved) = p.session.clone() {
                stream = stream.child(
                    h_flex().pl(px(49.)).child(
                        action(
                            cx,
                            ("source", idx),
                            "Ver execução",
                            false,
                            move |_, _, cx| cx.emit(BotEvent::OpenSession(saved.clone())),
                        )
                        .ghost(),
                    ),
                );
            }
        }
        if let Some(j) = job {
            if let Some(from) = j.from {
                stream = stream.child(self.handoff(from, j.bot, cx));
            }
            let profile = &self.store.bots[j.bot].current.profile;
            let face = LiveFace {
                look: profile.look,
                mood: self.mood(j.bot, cx),
                size: 38.,
            };
            let stamp = posts
                .last()
                .and_then(|p| DateTime::from_timestamp_millis(p.time))
                .map(|d| d.with_timezone(&Local).format("%H:%M").to_string())
                .unwrap_or_default();
            let faces = if j.open {
                j.from
                    .into_iter()
                    .chain([j.bot])
                    .chain(j.next.iter().copied())
                    .map(|b| {
                        let look = self.store.bots[b].current.profile.look;
                        (b, self.thumbs.get(look, window))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            stream = stream
                .child(bot_message(
                    &profile.name,
                    stamp,
                    face,
                    self.step_text(j, cx),
                    cx,
                ))
                .child(
                    self.job_card_with(j, &faces, cx)
                        .mt(px(11.))
                        .ml(px(if width <= 785. { 15. } else { 49. })),
                );
        }
        for qid in queued_jobs {
            if let Some(qj) = self.jobs.iter().find(|j| j.id == qid) {
                stream = stream.child(
                    self.job_card_with(qj, &[], cx)
                        .mt(px(8.))
                        .ml(px(if width <= 785. { 15. } else { 49. })),
                );
            }
        }
        let paused_chains: Vec<super::model::PausedChain> = self
            .store
            .paused_chains
            .iter()
            .filter(|c| c.target == self.target)
            .cloned()
            .collect();
        for chain in paused_chains {
            let cid = chain.id;
            let next_names = chain
                .next
                .iter()
                .filter_map(|&b| {
                    self.store
                        .bots
                        .get(b)
                        .map(|entry| format!("@{}", entry.current.profile.handle))
                })
                .collect::<Vec<_>>()
                .join(" → ");
            let mut card = v_flex()
                .mt(px(10.))
                .ml(px(if width <= 785. { 15. } else { 49. }))
                .p(px(14.))
                .gap(px(8.))
                .rounded(px(12.))
                .border_1()
                .border_color(a::brasa(cx).opacity(0.45))
                .bg(a::brasa(cx).opacity(0.06))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(glyph(Lucide::Pause, 15.).text_color(a::brasa_text(cx)))
                        .child(
                            div()
                                .text_size(fonts::ui(cx, 13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(a::tinta(cx))
                                .child(match self.language {
                                    wai_settings::UiLanguage::Portuguese => {
                                        format!("Cadeia pausada · próximo: {next_names}")
                                    }
                                    wai_settings::UiLanguage::English => {
                                        format!("Paused chain · next: {next_names}")
                                    }
                                }),
                        ),
                )
                .child(note(chain.reason, cx));
            if let Some(art) = &chain.artifact
                && !art.files.is_empty()
            {
                card = card.child(note(
                    format!(
                        "{} arquivo(s) alterados (+{} −{})",
                        art.files.len(),
                        art.additions,
                        art.deletions
                    ),
                    cx,
                ));
            }
            card = card.child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(contrast(
                        action(
                            cx,
                            ("chain-resume", cid as usize),
                            i18n::t(self.language, ("Retomar próximo passo", "Resume next step")),
                            false,
                            move |this, _, cx| this.resume_chain(cid, cx),
                        )
                        .h(px(30.))
                        .rounded(px(7.))
                        .font_weight(FontWeight::SEMIBOLD),
                        cx,
                    ))
                    .child(
                        action(
                            cx,
                            ("chain-replan", cid as usize),
                            i18n::t(self.language, ("Replanejar", "Replan")),
                            false,
                            move |this, w, cx| this.replan_chain(cid, w, cx),
                        )
                        .h(px(30.))
                        .rounded(px(7.)),
                    )
                    .child(
                        action(
                            cx,
                            ("chain-dismiss", cid as usize),
                            i18n::t(self.language, i18n::DISMISS_CHAIN),
                            false,
                            move |this, _, cx| this.dismiss_chain(cid, cx),
                        )
                        .ghost()
                        .text_color(a::tinta_2(cx)),
                    ),
            );
            stream = stream.child(card);
        }
        let flow = v_flex()
            .id("bot-transcript")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(frame(stream));
        page = page.child(flow);
        page.child(frame(self.composer_view(window, cx)))
    }
}

#[derive(IntoElement)]
struct Composer {
    input: Entity<TextareaState>,
    owner: WeakEntity<Bots>,
    candidates: Vec<(String, Div)>,
    slash_mode: bool,
    query_key: String,
    controls: Div,
}

fn bot_uses_worktree(default_project: &std::path::Path, profile: &super::model::Profile) -> bool {
    let raw = if profile.projects.is_empty() {
        default_project
    } else if let Some(dir) = profile.projects.iter().find(|d| d.is_dir()) {
        dir.as_path()
    } else {
        return false;
    };
    let canonical = raw.canonicalize().ok();
    let project = canonical.as_deref().unwrap_or(raw);
    let has_git = project.ancestors().any(|dir| dir.join(".git").exists());
    has_git
        && matches!(
            profile.autonomy,
            super::model::Autonomy::AskBeforeLeaving | super::model::Autonomy::Worktrees
        )
}

fn sanitize_skill_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && *c != '@')
        .collect::<String>()
        .trim()
        .to_owned()
}

fn trailing_autocomplete_token(text: &str) -> Option<(char, String)> {
    let word_start = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let last_word = &text[word_start..];
    if let Some(prefix) = last_word.strip_prefix('@') {
        return Some(('@', prefix.to_lowercase()));
    }
    let line_start = text.rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..];
    if let Some(prefix) = line.strip_prefix('/')
        && !prefix.contains(char::is_whitespace)
    {
        return Some(('/', prefix.to_lowercase()));
    }
    None
}

#[cfg(test)]
fn slash_candidates(skills: &[super::tools::Skill], prefix: &str) -> Vec<(String, String)> {
    slash_candidates_in(wai_settings::UiLanguage::Portuguese, skills, prefix)
}

fn slash_candidates_in(
    lang: wai_settings::UiLanguage,
    skills: &[super::tools::Skill],
    prefix: &str,
) -> Vec<(String, String)> {
    let prefix = prefix.to_lowercase();
    let mut commands: Vec<(&str, String, String)> = ["revisar", "resumir", "testes"]
        .into_iter()
        .map(|slug| {
            let (insert, label) = i18n::slash_prompt(lang, slug);
            (slug, insert.into(), label.into())
        })
        .collect();
    let mut skill_rows: Vec<(String, String, String)> = Vec::new();
    for skill in skills.iter().filter(|s| s.enabled) {
        let safe = sanitize_skill_name(&skill.name);
        if safe.is_empty() {
            continue;
        }
        let (insert, label) = match lang {
            wai_settings::UiLanguage::Portuguese => (
                format!("Use a habilidade {safe}: "),
                format!("/{safe} · habilidade"),
            ),
            wai_settings::UiLanguage::English => {
                (format!("Use skill {safe}: "), format!("/{safe} · skill"))
            }
        };
        skill_rows.push((safe.to_lowercase(), insert, label));
    }
    let mut out = Vec::new();
    for (slug, insert, label) in commands.drain(..) {
        if slug.starts_with(&prefix) {
            out.push((insert, label));
            if out.len() == 12 {
                return out;
            }
        }
    }
    for (slug, insert, label) in skill_rows {
        if slug.starts_with(&prefix) {
            out.push((insert, label));
            if out.len() == 12 {
                return out;
            }
        }
    }
    out
}

fn replace_trailing_token(text: &str, value: &str, slash_mode: bool) -> Option<String> {
    let word_start = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    if slash_mode {
        let line_start = text.rfind('\n').map_or(0, |i| i + 1);
        if word_start != line_start || !text[line_start..].starts_with('/') {
            return None;
        }
        return Some(format!("{}{value}", &text[..line_start]));
    }
    if !text[word_start..].starts_with('@') {
        return None;
    }
    Some(format!("{}@{value} ", &text[..word_start]))
}

fn replace_token(
    owner: &WeakEntity<Bots>,
    value: &str,
    slash_mode: bool,
    window: &mut Window,
    cx: &mut App,
) {
    owner
        .update(cx, |this, cx| {
            this.dismissed_autocomplete = None;
            let text = this.composer.read(cx).value();
            let Some(next) = replace_trailing_token(&text, value, slash_mode) else {
                return;
            };
            this.compose(next, window, cx);
            this.composer.focus_handle(cx).focus(window, cx);
            cx.notify();
        })
        .ok();
}

fn dismiss_autocomplete(owner: &WeakEntity<Bots>, query_key: &str, cx: &mut App) {
    owner
        .update(cx, |this, cx| {
            this.dismissed_autocomplete = Some(query_key.to_owned());
            cx.notify();
        })
        .ok();
}

impl RenderOnce for Composer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let input = self.input.read(cx);
        let focused = input.focus_handle(cx).is_focused(window);
        let border = if focused {
            a::nevoa_2(cx)
        } else {
            a::borda_forte(cx)
        };
        let mut field = v_flex()
            .id("bot-composer")
            .relative()
            .rounded(px(16.))
            .border_1()
            .border_color(border)
            .bg(a::noite_2(cx))
            .px(px(11.))
            .pt(px(13.))
            .pb(px(10.))
            .child(
                div().px(px(5.)).min_h(px(32.)).child(
                    Textarea::new(&self.input)
                        .appearance(false)
                        .aria_label("Mensagem"),
                ),
            )
            .child(self.controls);
        if !self.candidates.is_empty() {
            let state_key = if self.slash_mode {
                "slash-index"
            } else {
                "mention-index"
            };
            let cursor = window.use_keyed_state(state_key, cx, |_, _| (String::new(), 0usize));
            let len = self.candidates.len();
            let active = {
                let (ref stored_query, stored_idx) = *cursor.read(cx);
                if stored_query == &self.query_key {
                    stored_idx.min(len - 1)
                } else {
                    0
                }
            };
            let slash_mode = self.slash_mode;
            let query_key = self.query_key.clone();
            let handles = self
                .candidates
                .iter()
                .map(|(h, _)| h.clone())
                .collect::<Vec<_>>();
            let menu = v_flex()
                .id("autocomplete-menu")
                .absolute()
                .left_0()
                .bottom(relative(1.))
                .mb_1()
                .w_full()
                .max_w(px(355.))
                .max_h(px(280.))
                .overflow_y_scroll()
                .p(px(6.))
                .rounded(px(14.))
                .border_1()
                .border_color(a::borda_forte(cx))
                .bg(a::glass(cx))
                .occlude()
                .children(
                    self.candidates
                        .into_iter()
                        .enumerate()
                        .map(|(i, (handle, row))| {
                            let owner = self.owner.clone();
                            row.id(("suggest", i))
                                .cursor_pointer()
                                .rounded(px(7.))
                                .when(i == active, |v| v.bg(a::vidro_forte(cx)))
                                .hover(|v| v.bg(a::vidro(cx)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    cx.stop_propagation();
                                    replace_token(&owner, &handle, slash_mode, w, cx);
                                })
                        }),
                );
            field = field.child(menu).capture_key_down(move |event, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "down" | "up" => cursor.update(cx, |state, cx| {
                        state.0.clone_from(&query_key);
                        state.1 = if event.keystroke.key == "down" {
                            (active + 1) % len
                        } else {
                            (active + len - 1) % len
                        };
                        cx.notify();
                    }),
                    "enter" | "tab" => {
                        replace_token(&self.owner, &handles[active], slash_mode, w, cx)
                    }
                    "escape" => dismiss_autocomplete(&self.owner, &query_key, cx),
                    _ => return,
                }
                cx.stop_propagation();
                w.prevent_default();
            });
        }
        field
    }
}

#[cfg(test)]
mod tests {
    use super::{
        bot_uses_worktree, replace_trailing_token, sanitize_skill_name, slash_candidates,
        trailing_autocomplete_token,
    };
    use crate::bots::model::{Autonomy, Profile};
    use crate::bots::tools::Skill;

    #[test]
    fn slash_candidates_filters_enabled_matches_slug_prefix_sanitizes_and_caps() {
        let mut skills = vec![
            Skill {
                name: "disabled-skill".into(),
                instructions: "secret".into(),
                enabled: false,
            },
            Skill {
                name: "audit @sentinel\r\nnow".into(),
                instructions: "check".into(),
                enabled: true,
            },
        ];
        for i in 0..14 {
            skills.push(Skill {
                name: format!("skill-{i:02}"),
                instructions: "x".into(),
                enabled: true,
            });
        }
        let all = slash_candidates(&skills, "");
        assert_eq!(all.len(), 12);
        assert!(!all.iter().any(|(_, l)| l.contains("disabled-skill")));
        let audit = slash_candidates(&skills, "audit");
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0].0, "Use a habilidade audit sentinelnow: ");
        assert_eq!(sanitize_skill_name("a@b\n"), "ab");
        // Description text ("revisão", "executivo", "verificar") must NOT match
        assert!(slash_candidates(&skills, "de").is_empty());
        assert!(slash_candidates(&skills, "exec").is_empty());
        assert_eq!(slash_candidates(&skills, "rev").len(), 1);
    }

    #[test]
    fn autocomplete_token_and_replacement_respect_boundaries() {
        assert_eq!(trailing_autocomplete_token("compare /de"), None);
        assert_eq!(
            trailing_autocomplete_token("/rev"),
            Some(('/', "rev".into()))
        );
        assert_eq!(
            trailing_autocomplete_token("olá\n/tes"),
            Some(('/', "tes".into()))
        );
        assert_eq!(
            trailing_autocomplete_token("fale com @at"),
            Some(('@', "at".into()))
        );
        assert_eq!(
            replace_trailing_token("oi @foo@bar", "atlas", false),
            Some("oi @atlas ".into())
        );
        assert_eq!(
            replace_trailing_token("linha1\n/rev", "Revise", true),
            Some("linha1\nRevise".into())
        );
        assert_eq!(replace_trailing_token("oi /rev", "Revise", true), None);
    }

    #[test]
    fn bot_uses_worktree_requires_git_repo() {
        let dir = std::env::temp_dir().join(format!("wai-bot-wt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Profile {
            autonomy: Autonomy::Worktrees,
            ..Default::default()
        };
        assert!(!bot_uses_worktree(&dir, &p));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        assert!(bot_uses_worktree(&dir, &p));
        p.autonomy = Autonomy::AskAll;
        assert!(!bot_uses_worktree(&dir, &p));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
