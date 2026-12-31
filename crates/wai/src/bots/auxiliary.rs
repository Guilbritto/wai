//! Metadata and inspector for a bot job bound to an ordinary ACP session.
use std::path::PathBuf;
use std::sync::Arc;

use chrono::Local;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::tx2;
use super::avatar::{Mood, Portrait};
use super::botpage::BotTab;
use super::cards::serif;
use super::runs::hour;

use super::{BotEvent, Bots, motion};
use crate::chat::{ChatSession, TurnState};
use crate::{appearance::fonts, aurora as a};
use gpui_kit::component::button::{Button, ButtonVariants as _};

/// Tied to this live session, never inferred from a session name or an agent's text.
#[derive(Clone)]
pub(crate) struct Auxiliary {
    project: PathBuf,
    bot: usize,
    item: Option<u64>,
    face: Arc<RenderImage>,
    pub(crate) handle: String,
    origin: String,
    task: String,
    expanded: bool,
}

impl Bots {
    pub(super) fn auxiliary(&mut self, index: usize, window: &mut Window) -> Auxiliary {
        let job = &self.jobs[index];
        let profile = &self.store.bots[job.bot].current.profile;
        let item = self
            .store
            .items
            .iter()
            .find(|item| Some(item.id) == job.item && item.bot == job.bot);
        let run = self.store.runs.iter().find(|run| Some(run.id) == job.run);
        let origin = match (run, item) {
            (Some(r), _) => format!("Aberta pela automação {}", r.title),
            (_, Some(i)) => format!("Aberta pelo item #{}", i.id),
            _ if job.case.is_some() => "Aberta por uma avaliação".into(),
            _ => "Aberta pela conversa".into(),
        };
        Auxiliary {
            project: self.project.clone(),
            bot: job.bot,
            item: job.item,
            face: self.thumbs.get(profile.look, window),
            handle: profile.handle.clone(),
            origin: format!("{origin} às {}", hour(Local::now())),
            task: job.task.clone(),
            expanded: false,
        }
    }
}

impl Auxiliary {
    pub(crate) fn face(&self) -> Arc<RenderImage> {
        self.face.clone()
    }

    pub(crate) fn request(
        &self,
        ix: usize,
        original: &str,
        cx: &Context<ChatSession>,
    ) -> AnyElement {
        let l = cx.entity().downgrade();
        let expanded = self.expanded;
        let toggle = Button::new(("aux-instructions", ix))
            .ghost()
            .xsmall()
            .icon(Lucide::Info)
            .tooltip(self.origin.clone())
            .accessibility_label("Instruções do bot")
            .on_click(move |_, _, cx| {
                l.update(cx, |session, cx| {
                    if let Some(aux) = session.bot_aux_rows.get_mut(&ix) {
                        aux.expanded = !aux.expanded;
                        session.remeasure_auxiliary(ix, cx);
                    } else if let Some(aux) = session.bot_auxiliary.as_mut() {
                        aux.expanded = !aux.expanded;
                        session.remeasure_auxiliary(ix, cx);
                    }
                })
                .ok();
            });
        h_flex()
            .justify_end()
            .gap(px(6.))
            .child(toggle)
            .child(
                v_flex()
                    .max_w(relative(0.72))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(12.))
                    .bg(a::vidro_forte(cx))
                    .text_size(fonts::chat(cx, 14.))
                    .line_height(relative(1.55))
                    .child(base::SelectableText::new(
                        ("aux-task", ix),
                        format!("@{} {}", self.handle, self.task),
                    ))
                    .when(expanded, |d| {
                        d.child(
                            div()
                                .pt_2()
                                .text_color(tx2(cx))
                                .child(base::SelectableText::new(
                                    ("aux-original", ix),
                                    original.to_owned(),
                                )),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[derive(Clone, Copy)]
enum Destination {
    Tab(BotTab),
    Origin,
    Pause,
}

fn section(title: &'static str, first: bool, cx: &App) -> Div {
    v_flex()
        .gap(px(10.))
        .pt(px(if first { 0. } else { 14. }))
        .pb(px(14.))
        .when(!first, |d| d.border_t_1().border_color(a::borda(cx)))
        .child(
            div()
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(a::nevoa(cx))
                .child(title),
        )
}

fn meter(value: String, label: String, fraction: f32, warn: bool, cx: &App) -> Div {
    let color = if warn && fraction >= 0.85 {
        a::brasa_text(cx)
    } else {
        a::tinta_2(cx)
    };
    h_flex()
        .gap(px(12.))
        .items_center()
        .child(crate::campo::progress_ring(fraction, 34., 3., color, cx))
        .child(
            v_flex()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(fonts::ui(cx, 13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(value),
                )
                .child(
                    div()
                        .text_size(fonts::ui(cx, 11.))
                        .text_color(a::nevoa(cx))
                        .truncate()
                        .child(label),
                ),
        )
}

fn agent_model(session: &ChatSession) -> String {
    let label = wai_settings::agent_label(&session.agent);
    let model = session
        .model
        .config
        .iter()
        .find(|o| o.category == wai_agent::ConfigCategory::Model)
        .and_then(|o| {
            o.values
                .iter()
                .find(|v| v.id == o.current)
                .map(|v| v.name.as_str())
                .or(Some(o.current.as_str()))
        });
    match model {
        Some(m) if !m.is_empty() => format!("{label} · {m}"),
        _ => label,
    }
}

fn effort(session: &ChatSession) -> Option<&str> {
    session
        .model
        .config
        .iter()
        .find(|o| o.category == wai_agent::ConfigCategory::ThoughtLevel)
        .and_then(|o| {
            o.values
                .iter()
                .find(|v| v.id == o.current)
                .map(|v| v.name.as_str())
                .or(Some(o.current.as_str()))
        })
}

impl ChatSession {
    fn bot_action(&self, action: Destination, w: &mut Window, cx: &mut Context<Self>) {
        let Some(aux) = &self.bot_auxiliary else {
            return;
        };
        let Some(lib) = self.bot_library.as_ref().and_then(|b| b.upgrade()) else {
            return;
        };
        let self_id = cx.entity_id();
        lib.update(cx, |bots, cx| {
            let i = aux.bot;
            if bots.project != aux.project
                || bots.store.blocked
                || bots
                    .store
                    .bots
                    .get(i)
                    .is_none_or(|b| b.current.profile.handle != aux.handle)
            {
                return;
            }
            match action {
                Destination::Pause => {
                    bots.toggle_pause(i, cx);
                    return;
                }
                Destination::Tab(tab) => {
                    bots.focus = i;
                    bots.open_tab(tab, w, cx);
                }
                Destination::Origin => {
                    bots.focus = i;
                    let item = aux.item.or_else(|| {
                        bots.jobs
                            .iter()
                            .find(|j| j.session.as_ref().is_some_and(|s| s.entity_id() == self_id))
                            .and_then(|j| j.item)
                    });
                    if let Some(id) =
                        item.filter(|id| bots.store.items.iter().any(|t| t.id == *id && t.bot == i))
                    {
                        bots.open_item(id, w, cx);
                    } else {
                        bots.open_tab(BotTab::Chat, w, cx)
                    }
                }
            }
            cx.emit(BotEvent::Show);
        });
        cx.notify();
    }

    pub(crate) fn bot_inspector(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let aux = self.bot_auxiliary.as_ref()?;
        let lib = self.bot_library.as_ref()?.upgrade()?;
        let l = self.language;
        let portrait = w.use_keyed_state(("acp-portrait", cx.entity_id()), cx, |_, _| {
            Portrait::sized(192)
        });
        let mood = match self.status() {
            TurnState::Working => Mood::Work,
            TurnState::NeedsYou => Mood::Ask,
            TurnState::Error(_) => Mood::Error,
            TurnState::Idle if self.model.done => Mood::Done,
            _ => Mood::Idle,
        };
        let i = aux.bot;
        let bots = lib.read(cx);
        let bot = bots.store.bots.get(i)?;
        let p = &bot.current.profile;
        if bots.project != aux.project || bots.store.blocked || p.handle != aux.handle {
            return None;
        }
        let look = p.look;
        let paused = bot.paused;
        let spent = bots.spent_this_week(i);
        let limit = p.budget.filter(|n| *n > 0);
        let ratio = limit.map_or(0., |n| spent as f32 / n as f32);
        let money = super::view::dollars(spent, l);
        let budget = limit.map_or_else(
            || format!("{} · {}", money, l.pick("Sem limite", "No limit")),
            |n| format!("{money} / {}", super::view::dollars(n as f64, l)),
        );
        let link = |id: &'static str, label: &'static str, icon: Lucide, action: Destination| {
            Button::new(id)
                .small()
                .ghost()
                .icon(icon)
                .label(label)
                .on_click(cx.listener(move |this, _, w, cx| this.bot_action(action, w, cx)))
        };
        let star = super::constellation::HOME_STARS
            .get(i)
            .map_or(String::new(), |s| format!(" · {}", s.2));
        let profile = v_flex()
            .flex_none()
            .pb(px(16.))
            .gap(px(10.))
            .child(
                h_flex()
                    .justify_between()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(a::nevoa(cx))
                    .child("Bot")
                    .child(link(
                        "aux-profile",
                        l.pick("Perfil", "Profile"),
                        Lucide::ChevronRight,
                        Destination::Tab(BotTab::Settings),
                    )),
            )
            .child(
                v_flex()
                    .items_center()
                    .text_center()
                    .gap(px(4.))
                    .child(div().size(px(96.)).child(portrait.clone()))
                    .child(
                        div()
                            .mt(px(6.))
                            .max_w_full()
                            .truncate()
                            .font_family(serif(cx))
                            .text_size(fonts::ui(cx, 34.))
                            .line_height(px(38.))
                            .text_color(a::tinta(cx))
                            .child(p.name.clone()),
                    )
                    .child(
                        div()
                            .font_family(fonts::chat_code_family(cx))
                            .text_color(a::nevoa(cx))
                            .child(format!("@{}{star}", p.handle)),
                    )
                    .child(
                        div()
                            .text_color(a::nevoa(cx))
                            .line_clamp(3)
                            .child(p.role.clone()),
                    ),
            );
        let line = |key: &'static str, value: String| {
            h_flex()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(84.))
                        .flex_none()
                        .text_color(a::nevoa(cx))
                        .child(key),
                )
                .child(div().min_w_0().truncate().child(value))
        };
        use super::model::Autonomy::*;
        let autonomy = l.pick(
            p.autonomy.label(),
            match p.autonomy {
                AskAll => "Ask every time",
                AskBeforeLeaving => "Ask before leaving this Mac",
                Worktrees => "Autonomous in worktrees",
            },
        );
        let contract = section(l.pick("Contrato", "Contract"), false, cx).child(
            v_flex()
                .gap(px(8.))
                .child(line(l.pick("Agente", "Agent"), agent_model(self)))
                .child(line(
                    l.pick("Esforço", "Effort"),
                    effort(self)
                        .or(p.effort.as_deref())
                        .unwrap_or(l.pick("Padrão", "Default"))
                        .to_owned(),
                ))
                .child(line(l.pick("Autonomia", "Autonomy"), autonomy.to_owned()))
                .child(line(
                    l.pick("Memória", "Memory"),
                    if p.memory.trim().is_empty() {
                        l.pick("Vazia", "Empty")
                    } else {
                        l.pick("Configurada", "Configured")
                    }
                    .to_owned(),
                )),
        );
        let usage = section(l.pick("Orçamento", "Budget"), false, cx).child(meter(
            budget,
            l.pick("Últimos 7 dias", "Last 7 days").to_string(),
            ratio,
            true,
            cx,
        ));
        let pause = if paused {
            l.pick("Retomar bot", "Resume bot")
        } else {
            l.pick("Pausar bot", "Pause bot")
        };
        let actions = v_flex()
            .gap(px(6.))
            .pt(px(16.))
            .border_t_1()
            .border_color(a::borda(cx))
            .child(
                crate::campo::button(
                    Button::new("aux-automations")
                        .w_full()
                        .icon(Lucide::Zap)
                        .label(l.pick("Automações", "Automations")),
                    cx,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.bot_action(Destination::Tab(BotTab::Automations), w, cx)
                })),
            )
            .child(
                link(
                    "aux-pause",
                    pause,
                    if paused { Lucide::Play } else { Lucide::Pause },
                    Destination::Pause,
                )
                .w_full()
                .tooltip(if paused {
                    pause
                } else {
                    l.pick(
                        "Pausar interrompe a tarefa ativa",
                        "Pausing stops the active task",
                    )
                }),
            )
            .child(
                link(
                    "aux-return",
                    l.pick("Abrir origem", "Open source"),
                    Lucide::ArrowLeft,
                    Destination::Origin,
                )
                .w_full()
                .tooltip(aux.origin.clone()),
            );
        portrait.update(cx, |face, cx| {
            face.set_still(motion::reduced(), cx);
            face.set(look, mood, cx)
        });
        Some(
            v_flex()
                .child(profile)
                .child(contract)
                .child(usage)
                .child(actions),
        )
    }
}
