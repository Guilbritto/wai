//! The agreement, its permissions matrix and the spending limits a bot can follow.
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{
    h_flex,
    slider::{SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind};
use super::botpage::BotTab;
use super::model::{Autonomy, Profile};
use super::{Bots, Page, motion, runs::usd};
use crate::{appearance::fonts, aurora as a};

pub(super) const LEVELS: [(Autonomy, &str, &str); 3] = [
    (
        Autonomy::AskAll,
        "Pedir antes de mudar algo",
        "Cada edição, comando ou comentário pede aprovação.",
    ),
    (
        Autonomy::AskBeforeLeaving,
        "Pedir antes de sair do Mac",
        "Trabalha à vontade nas worktrees. Push, PRs e comentários pedem.",
    ),
    (
        Autonomy::Worktrees,
        "Autonomia nas worktrees",
        "Envia branches e abre PRs em rascunho. Merge sempre pede.",
    ),
];

impl Autonomy {
    /// Instructions never grant permissions the agent or its host has not granted.
    pub(super) fn directive(self) -> &'static str {
        match self {
            Self::AskAll => {
                "Peça aprovação antes de editar arquivos, executar comandos ou comentar. Nunca faça merge ou push na main."
            }
            Self::AskBeforeLeaving => {
                "Trabalhe somente na worktree. Peça aprovação antes de enviar branches, abrir PRs ou comentar. Nunca faça merge ou push na main."
            }
            Self::Worktrees => {
                "Respeite o escopo do pedido. Peça aprovação antes de comentar em PRs de outras pessoas. Nunca faça merge ou push na main."
            }
        }
    }
}

const SECTIONS: [(Icon, &str); 9] = [
    (Icon::Cpu, "Agente"),
    (Icon::ShieldCheck, "Autonomia"),
    (Icon::Bell, "Avisos"),
    (Icon::Moon, "Com o wai fechado"),
    (Icon::Telescope, "Explorar projetos"),
    (Icon::Brain, "Memória e itens"),
    (Icon::Wallet, "Orçamento"),
    (Icon::Copy, "Cópia"),
    (Icon::TriangleAlert, "Pausar ou excluir"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnginePicker {
    Agent,
    Model,
    Effort,
}

pub(super) struct Settings {
    owner: usize,
    scroll: ScrollHandle,
    motion: Option<Task<()>>,
    sliders: [Entity<SliderState>; 2],
    _subscriptions: [Subscription; 2],
    flash: Option<(usize, Instant)>,
    picker: Option<EnginePicker>,
    confirm_delete: bool,
}

impl Settings {
    fn new(owner: usize, p: &Profile, cx: &mut Context<Bots>) -> Self {
        let sliders = [
            (5., 50., p.budget.unwrap_or(15) as f32),
            (0.5, 5., p.run_cents.unwrap_or(200) as f32 / 100.),
        ]
        .map(|(step, max, start)| {
            cx.new(|_| {
                SliderState::new()
                    .min(step)
                    .max(max)
                    .step(step)
                    .default_value(start.clamp(step, max))
            })
        });
        let subscriptions = std::array::from_fn(|i| {
            cx.subscribe(&sliders[i], move |this, _, event: &SliderEvent, cx| {
                if this.focus != owner || this.page != Page::Settings {
                    return;
                }
                if let SliderEvent::Change(v) = event {
                    let amount = v.start();
                    this.adjust(6, cx, |p| {
                        if i == 0 {
                            p.budget = Some(amount.round() as u32);
                        } else {
                            p.run_cents = Some((amount * 100.).round() as u32);
                        }
                    });
                }
            })
        });
        Self {
            owner,
            scroll: ScrollHandle::new(),
            motion: None,
            sliders,
            _subscriptions: subscriptions,
            flash: None,
            picker: None,
            confirm_delete: false,
        }
    }
}

impl Bots {
    pub(crate) fn launch_limit(&self, id: u64, cx: &App) -> Option<&'static str> {
        let job = self.jobs.iter().find(|job| job.id == id)?;
        if job.budget_override {
            return None;
        }
        let inflight = self.inflight_cost(job.bot, Some(id), cx);
        self.budget_limit(job.bot, inflight)
    }

    pub(super) fn budget_limit(&self, bot: usize, cost: f64) -> Option<&'static str> {
        let p = &self.store.bots[bot].current.profile;
        if p.budget
            .is_some_and(|limit| self.spent_this_week(bot) + cost >= f64::from(limit))
        {
            Some("O orçamento dos últimos sete dias foi atingido.")
        } else if p
            .run_cents
            .is_some_and(|limit| cost * 100. >= f64::from(limit))
        {
            Some("O limite desta execução foi atingido.")
        } else {
            None
        }
    }

    pub(super) fn ask_delete(&mut self, index: usize, _w: &mut Window, cx: &mut Context<Self>) {
        if index >= self.store.bots.len() {
            return;
        }
        self.focus = index;
        self.go(Page::Settings, cx);
        let p = self.store.bots[index].current.profile.clone();
        let state = self
            .settings
            .get_or_insert_with(|| Settings::new(index, &p, cx));
        if state.owner != index {
            *state = Settings::new(index, &p, cx);
        }
        state.confirm_delete = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            this.update(cx, |this, cx| this.jump_settings(8, cx)).ok();
        })
        .detach();
    }

    fn adjust(&mut self, section: usize, cx: &mut Context<Self>, f: impl FnOnce(&mut Profile)) {
        let bot = &mut self.store.bots[self.focus];
        let mut next = bot.current.profile.clone();
        f(&mut next);
        if next == bot.current.profile {
            return;
        }
        bot.revise(next);
        if let Some(s) = &mut self.settings {
            s.flash = Some((section, Instant::now()));
        }
        self.changed(cx);
    }

    fn jump_settings(&mut self, section: usize, cx: &mut Context<Self>) {
        let Some(s) = &mut self.settings else { return };
        let scroll = s.scroll.clone();
        let Some(item) = scroll.bounds_for_item(section + 1) else {
            return;
        };
        let start = scroll.offset().y;
        let end = (scroll.bounds().top() - item.top() + px(12.))
            .max(-scroll.max_offset().y)
            .min(px(0.));
        s.motion = None;
        if motion::reduced() {
            scroll.set_offset(point(px(0.), end));
        } else {
            s.motion = Some(cx.spawn(async move |this, cx| {
                let now = Instant::now();
                loop {
                    let t = (now.elapsed().as_secs_f32() / 0.28).min(1.);
                    scroll.set_offset(point(px(0.), start + (end - start) * motion::ease(t)));
                    if this.update(cx, |_, cx| cx.notify()).is_err() || t >= 1. {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                }
            }));
        }
        cx.notify();
    }

    pub(super) fn settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(bot) = self.store.bots.get(self.focus) else {
            return div().into_any_element();
        };
        let p = &bot.current.profile;
        let state = self
            .settings
            .get_or_insert_with(|| Settings::new(self.focus, p, cx));
        if state.owner != self.focus {
            *state = Settings::new(self.focus, p, cx);
        }
        let open_picker = state.picker;
        let confirming_delete = state.confirm_delete;
        let scroll = state.scroll.clone();
        let sliders = state.sliders.clone();
        let flash = state
            .flash
            .filter(|(_, t)| t.elapsed() < Duration::from_millis(600) && !motion::reduced())
            .map(|(id, _)| id);
        if flash.is_some() {
            window.request_animation_frame();
        }
        let narrow = window.viewport_size().width < px(1160.);
        let active = scroll.top_item().saturating_sub(1);
        let nav = v_flex()
            .w(px(190.))
            .flex_none()
            .gap(px(2.))
            .pt(px(22.))
            .children(SECTIONS.iter().enumerate().map(|(i, &(icon, label))| {
                let color = if i == active {
                    a::tinta(cx)
                } else {
                    ui::tx3(cx)
                };
                let hover = a::vidro(cx);
                h_flex()
                    .id(("settings-section", i))
                    .role(Role::Button)
                    .tab_index(0)
                    .cursor_pointer()
                    .h(px(30.))
                    .flex_none()
                    .px(px(10.))
                    .gap(px(9.))
                    .rounded(px(8.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(color)
                    .when(i == active, |v| v.bg(hover))
                    .hover(move |v| v.bg(hover))
                    .child(ui::glyph(icon, 14., color))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_settings(i, cx)))
            }));
        let face = img(self
            .thumbs
            .get_mood(p.look, super::avatar::Mood::Idle, window))
        .size(px(20.));
        let summary = v_flex()
            .flex_none()
            .border_1()
            .border_color(a::borda_forte(cx))
            .rounded(px(12.))
            .px(px(22.))
            .pt(px(20.))
            .pb(px(18.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(ui::tx3(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ui::glyph(Icon::ScrollText, 13., ui::tx3(cx)))
                    .child(format!("O combinado com {}", p.name)),
            )
            .child(self.agreement(p, flash, cx))
            .child(
                h_flex()
                    .mt(px(14.))
                    .gap(px(10.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(ui::tx3(cx))
                    .child(face)
                    .child(format!(
                        "{} · revisão {} · as permissões do agente continuam valendo",
                        p.name, bot.current.number
                    )),
            );
        let agent = p
            .agent
            .as_deref()
            .map(wai_settings::agent_label)
            .unwrap_or_else(|| "Padrão do wai".into());
        let model_label = self.model_label(p.agent.as_deref(), p.model.as_deref());
        let effort_label = self.effort_label(p.agent.as_deref(), p.effort.as_deref());
        let toggle_btn =
            |id: &'static str, kind: EnginePicker, icon: Option<Icon>, text: String| {
                let active = open_picker == Some(kind);
                ui::btn(id, icon, &text, Kind::Plain, true, cx)
                    .when(active, |b| {
                        b.border_color(a::borda_forte(cx)).bg(a::vidro(cx))
                    })
                    .child(ui::glyph(
                        if active {
                            Icon::ChevronUp
                        } else {
                            Icon::ChevronDown
                        },
                        13.,
                        ui::tx3(cx),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = &mut this.settings {
                            s.picker = if s.picker == Some(kind) {
                                None
                            } else {
                                Some(kind)
                            };
                            cx.notify();
                        }
                    }))
            };
        let agent_select = toggle_btn(
            "bot-adapter",
            EnginePicker::Agent,
            Some(Icon::SquareTerminal),
            agent,
        );
        let model_select = toggle_btn("bot-model", EnginePicker::Model, None, model_label);
        let effort_select = toggle_btn("bot-effort", EnginePicker::Effort, None, effort_label);
        let controls = h_flex()
            .gap(px(10.))
            .flex_wrap()
            .child(agent_select)
            .child(model_select)
            .child(effort_select);
        let names = self.registry.read(cx).names();
        let mut agents = section(0, "Agente", cx).child(row(
            "Agente e modelo",
            "O agente, o modelo e o esforço das novas tarefas. Se algum faltar, o wai avisa.",
            controls,
            cx,
        ));
        if let Some(kind) = open_picker {
            agents = agents.child(engine_menu(
                false,
                kind,
                &names,
                &self.catalog,
                EngineSelection {
                    agent: p.agent.as_deref(),
                    model: p.model.as_deref(),
                    effort: p.effort.as_deref(),
                },
                cx,
            ));
        }
        let levels = section(1, "O que pode fazer sem pedir", cx)
            .child(self.dial(p.autonomy, flash == Some(1), cx))
            .child(matrix(p.autonomy, cx))
            .child(ui::hint(
                "Orientações para o agente. As permissões de cada ferramenta também se aplicam.",
                cx,
            ));
        let prefs = &p.access;
        let notices = section(2, &format!("Avisar você quando {}", p.name), cx)
            .child(row(
                "Precisar de resposta ou aprovação",
                "Sempre na ilha do topo e na caixa de entrada.",
                h_flex()
                    .gap(px(8.))
                    .child(ui::glyph(Icon::Lock, 13., ui::tx3(cx)))
                    .child(ui::toggle("always-ask", 0, true, false, cx).cursor_default()),
                cx,
            ))
            .child(row(
                "Terminar uma tarefa",
                "Mostrar um aviso em Bots.",
                ui::toggle("notice-done", 1, prefs.notify_done, flash == Some(20), cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.adjust(20, cx, |p| p.access.notify_done ^= true)
                    }),
                ),
                cx,
            ))
            .child(row(
                "Não conseguir terminar",
                "Com o motivo na conversa.",
                ui::toggle(
                    "notice-failed",
                    2,
                    prefs.notify_failed,
                    flash == Some(21),
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.adjust(21, cx, |p| p.access.notify_failed ^= true)
                })),
                cx,
            ));
        let closed=section(3,"Com o wai fechado",cx)
            .child(row("Retomar execuções pendentes ao abrir o wai","Automações não rodam com o wai fechado. Desligue para pular os horários que já passaram.",ui::toggle("resume-pending",3,!prefs.skip_late,flash==Some(3),cx).on_click(cx.listener(|this,_,_,cx|this.adjust(3,cx,|p|p.access.skip_late^=true))),cx));
        let builtin = |key: &'static str, n: usize| {
            let r = self
                .store
                .routines
                .iter()
                .find(|r| r.bot == self.focus && r.builtin.as_deref() == Some(key));
            let slide = self.auto.toggled.is_some_and(|(id, at)| {
                r.is_some_and(|r| r.id == id) && at.elapsed() < Duration::from_millis(220)
            });
            ui::toggle(
                ("settings-builtin", n),
                n as u64,
                r.is_some_and(|r| r.on()),
                slide,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_builtin(key, cx)))
        };
        let explore = section(4, "Explorar projetos", cx).child(row(
            "Frequência",
            "A cada 4 horas em dias úteis · 8h, 12h, 16h e 20h.",
            h_flex()
                .gap(px(10.))
                .child(
                    ui::btn(
                        "settings-auto",
                        Some(Icon::CalendarClock),
                        "Automações",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Automations, cx))),
                )
                .child(builtin("look", 4)),
            cx,
        ));
        let memory = section(5, "Memória e itens", cx).child(row(
            "Arrumar a memória",
            "Toda noite às 3h, com resumo das mudanças.",
            h_flex()
                .gap(px(10.))
                .child(
                    ui::btn(
                        "settings-mem",
                        Some(Icon::Brain),
                        "Memória",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Memory, cx))),
                )
                .child(builtin("tidy", 5)),
            cx,
        ));
        let spent = self.spent_this_week(self.focus);
        let budget=section(6,"Orçamento",cx)
            .child(row("Por semana",&format!("Gasto nos últimos sete dias · {}",usd(spent)),budget_control(&sliders[0],p.budget.map(f64::from),Some(spent),cx),cx))
            .child(row("Limite por execução","Em conversas, o wai pausa o turno e pede aprovação antes de continuar. Em automações, encerra a execução sem contar para o desligamento automático por falhas.",budget_control(&sliders[1],p.run_cents.map(|c|f64::from(c)/100.),None,cx),cx))
            .child(ui::hint("Os limites dependem dos custos enviados pelo agente. Alguns agentes só informam o custo ao encerrar.",cx));
        let copy = section(7, "Cópia e configuração", cx).child(row(
            "Perfil",
            "Identidade, memória e automações deste projeto.",
            h_flex()
                .gap(px(10.))
                .flex_wrap()
                .child(
                    ui::btn(
                        "settings-export",
                        Some(Icon::Upload),
                        "Exportar uma cópia…",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Transfer, cx))),
                )
                .child(
                    ui::btn(
                        "settings-setup",
                        Some(Icon::RotateCcw),
                        "Refazer a configuração",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.start_interview(cx))),
                ),
            cx,
        ));
        let pause = section(8, "Pausar ou excluir", cx)
            .child(row(
                &format!("Pausar {}", p.name),
                "Interrompe o trabalho em andamento e suspende as automações.",
                ui::btn(
                    "settings-pause",
                    Some(if bot.paused { Icon::Play } else { Icon::Pause }),
                    if bot.paused { "Retomar" } else { "Pausar" },
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_pause(this.focus, cx);
                })),
                cx,
            ))
            .child(row(
                &format!("Excluir {}", p.name),
                "Interrompe automações e execuções. O histórico em grupo mantém o vínculo pelo nome.",
                ui::btn(
                    "settings-delete",
                    Some(Icon::Trash),
                    "Excluir…",
                    Kind::Plain,
                    !confirming_delete,
                    cx,
                )
                .text_color(a::erro(cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = &mut this.settings {
                        s.confirm_delete = true;
                        cx.notify();
                    }
                })),
                cx,
            ))
            .when(confirming_delete, |section| {
                section.child(
                    h_flex()
                        .mt(px(12.))
                        .p(px(12.))
                        .gap(px(12.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(a::erro(cx).opacity(0.45))
                        .bg(a::erro(cx).opacity(0.08))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(a::erro(cx))
                                        .child(format!("Excluir {}?", p.name)),
                                )
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 12.))
                                        .text_color(ui::tx3(cx))
                                        .child("Interrompe automações e tarefas ativas deste bot. Essa ação não pode ser desfeita."),
                                ),
                        )
                        .child(
                            ui::btn("delete-cancel", None, "Cancelar", Kind::Ghost, true, cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(s) = &mut this.settings {
                                        s.confirm_delete = false;
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            ui::btn(
                                "delete-confirm",
                                Some(Icon::Trash),
                                "Excluir", Kind::Plain, true, cx)
                                .bg(a::erro(cx))
                                .text_color(a::tinta(cx))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.delete_bot(this.focus, w, cx);
                                })),
                        ),
                )
            });
        let list = v_flex()
            .id(("settings-list", self.focus))
            .flex_1()
            .min_w_0()
            .h_full()
            .pt(px(22.))
            .pb(px(40.))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .on_scroll(cx.listener(|this, _, _, cx| {
                if let Some(s) = &mut this.settings {
                    s.motion = None;
                }
                cx.notify();
            }))
            .children([
                summary, agents, levels, notices, closed, explore, memory, budget, copy, pause,
            ]);
        let body = h_flex()
            .items_start()
            .flex_1()
            .min_h_0()
            .px(px(28.))
            .gap(px(28.))
            .when(!narrow, |d| d.child(nav))
            .child(list);
        self.bot_frame(BotTab::Settings, body.into_any_element(), window, cx)
    }
}

mod agreement;
mod engine_menu;

pub(super) use agreement::{budget_control, matrix};
pub(super) use engine_menu::{EngineSelection, engine_menu};

fn section(i: usize, label: &str, cx: &App) -> Div {
    v_flex().flex_none().mt(px(26.)).child(
        h_flex()
            .gap(px(8.))
            .mb(px(6.))
            .text_size(fonts::ui(cx, 14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(ui::glyph(SECTIONS[i].0, 15., ui::tx3(cx)))
            .child(label.to_owned()),
    )
}
fn row(title: &str, desc: &str, control: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap(px(16.))
        .py(px(12.))
        .flex_none()
        .child(
            v_flex()
                .flex_1()
                .min_w(px(92.))
                .text_size(fonts::ui(cx, 13.))
                .child(title.to_owned())
                .child(
                    ui::hint(desc.to_owned(), cx)
                        .mt(px(2.))
                        .line_height(relative(1.45)),
                ),
        )
        .child(control)
}
