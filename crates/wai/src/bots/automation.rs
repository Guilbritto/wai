//! 12 · Editar automação (`#automacao`): when, if, what, where to, limits; the rehearsal at the right.
use std::time::Duration;

use chrono::{Local, TimeZone, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind, Tone};
use super::avatar::Mood;
#[cfg(test)]
use super::model::Autonomy;
use super::routines::{self, Dest, EventKind, EventSpec, Limits, Routine, WebhookSpec, When};
#[cfg(test)]
use super::routines::{Days, Event, Schedule, parse_filter};
use super::runs::Run;
#[cfg(test)]
use super::runs::RunStatus;
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a, campo};
#[cfg(test)]
use chrono::DateTime;

mod editor_state;
mod rehearsal;

pub(super) use editor_state::{AutoEdit, Rehearsal, default_when, kind_of};
pub(super) use rehearsal::{Found, rehearsal_rows};

impl Bots {
    /// Opens the editor on an automation of the store, a new one, or a prepared draft.
    pub(super) fn open_editor(
        &mut self,
        id: Option<u64>,
        draft: Option<Routine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bot = self.focus;
        let routine = match (id, draft) {
            (_, Some(d)) => d,
            (Some(id), None) => match self.routine_at(id) {
                Some(i) => self.store.routines[i].clone(),
                None => return,
            },
            (None, None) => {
                let id = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                Routine::blank(bot, id)
            }
        };
        let id = self.routine_at(routine.id).map(|_| routine.id);
        self.auto.edit = Some(AutoEdit::new(id, routine, window, cx));
        self.go(Page::AutomationEdit, cx);
    }

    pub(super) fn open_webhook_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bot = self.focus;
        let id = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        let mut routine = Routine::blank(bot, id);
        routine.title = "Webhook local".into();
        routine.when = Some(When::Webhook(WebhookSpec::default()));
        self.open_editor(None, Some(routine), window, cx);
    }

    /// Any edit makes the last rehearsal stale.
    fn edited(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.auto.edit.as_mut() {
            e.rehearsal = Rehearsal::Idle;
        }
        cx.notify();
    }

    fn draft_mut(&mut self) -> Option<&mut AutoEdit> {
        self.auto.edit.as_mut()
    }

    /// Writes the draft to the store and switches it on.
    fn save_draft(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.auto.edit.as_ref() else {
            return;
        };
        let mut r = edit.collect(cx);
        if r.task.is_empty() {
            self.warn("Escreva o que o bot faz antes de salvar.", cx);
            return;
        }
        let now = Local::now();
        match edit.id.and_then(|id| self.routine_at(id)) {
            Some(i) => {
                let old = &self.store.routines[i];
                if old.when != r.when {
                    r.primed = false;
                    r.seen.clear();
                } else {
                    r.seen = old.seen.clone();
                }
                r.builtin = old.builtin.clone();
                r.set_on(true, now);
                self.store.routines[i] = r;
            }
            None => {
                r.set_on(true, now);
                self.store.routines.push(r);
            }
        }
        self.auto.edit = None;
        self.go(Page::Automations, cx);
        self.changed(cx);
    }

    fn delete_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = self
            .auto
            .edit
            .as_ref()
            .and_then(|e| e.id)
            .and_then(|id| self.routine_at(id))
        {
            self.store.routines.remove(i);
        }
        self.auto.edit = None;
        self.go(Page::Automations, cx);
        self.changed(cx);
    }

    /// Reads what the draft would see (events, the pre-check) and shows it line by line.
    fn rehearse(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.auto.edit.as_mut() else {
            return;
        };
        let draft = edit.collect(cx);
        edit.rehearsal = Rehearsal::Reading;
        let bot = self.store.bots[draft.bot].current.profile.handle.clone();
        let autonomy = self.store.bots[draft.bot].current.profile.autonomy;
        let project = self.project.clone();
        let past: Vec<Run> = self
            .store
            .runs
            .iter()
            .filter(|r| r.routine == draft.id)
            .cloned()
            .collect();
        cx.spawn(async move |this, cx| {
            let started = std::time::Instant::now();
            let work = draft.clone();
            let found = cx
                .background_executor()
                .spawn(async move {
                    let events = match work.when() {
                        When::Event(spec) => {
                            let repos = routines::repos(&spec);
                            Some(routines::fetch(&project, spec.kind, &repos))
                        }
                        _ => None,
                    };
                    let check = (!work.check.trim().is_empty())
                        .then(|| routines::run_check(&project, &work.check, ""));
                    Found { events, check }
                })
                .await;
            let (rows, approved) =
                rehearsal_rows(&draft, &bot, autonomy, &found, &past, Local::now());
            // The prototype reads for 0.9 s, then shows a line every 0.65 s.
            if let Some(wait) = Duration::from_millis(900).checked_sub(started.elapsed()) {
                cx.background_executor().timer(wait).await;
            }
            let total = rows.len();
            if this
                .update(cx, |this, cx| {
                    if let Some(e) = this.draft_mut()
                        && matches!(e.rehearsal, Rehearsal::Reading)
                    {
                        e.rehearsal = Rehearsal::Showing {
                            rows,
                            shown: 1,
                            approved,
                        };
                    }
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            for n in 2..=total {
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
                let alive = this
                    .update(cx, |this, cx| {
                        let Some(e) = this.draft_mut() else {
                            return false;
                        };
                        let Rehearsal::Showing { shown, .. } = &mut e.rehearsal else {
                            return false;
                        };
                        *shown = n;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn automation(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.auto.edit.is_none() {
            let bot = self.focus;
            let pick = self
                .store
                .routines
                .iter()
                .find(|r| r.bot == bot && r.builtin.is_none() && !r.check.is_empty())
                .or_else(|| {
                    self.store.routines.iter().find(|r| {
                        r.bot == bot && r.builtin.is_none() && matches!(r.when(), When::Event(_))
                    })
                })
                .or_else(|| {
                    self.store
                        .routines
                        .iter()
                        .find(|r| r.bot == bot && r.builtin.is_none())
                })
                .map(|r| r.id);
            let draft = pick.is_none().then(|| {
                let id = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                Routine::blank(bot, id)
            });
            let id = pick.filter(|id| self.routine_at(*id).is_some());
            let routine = match (id, draft) {
                (_, Some(d)) => d,
                (Some(id), None) => self.store.routines[self.routine_at(id).unwrap_or(0)].clone(),
                _ => return div().into_any_element(),
            };
            let id = self.routine_at(routine.id).map(|_| routine.id);
            self.auto.edit = Some(AutoEdit::new(id, routine, window, cx));
        }
        let profile = self.store.bots[self.focus].current.profile.clone();
        let face = self.thumbs.get(profile.look, window);
        let (draft, kind) = {
            let e = self.auto.edit.as_ref().expect("editor");
            (e.draft.clone(), kind_of(&e.draft.when()))
        };
        let width = f32::from(window.viewport_size().width);
        let on = draft.on();
        let header = ui::sub_header(cx)
            .child(
                ui::btn(
                    "auto-back",
                    Some(Lucide::ArrowLeft),
                    "Automações",
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.auto.edit = None;
                    this.go(Page::Automations, cx);
                })),
            )
            .child(img(face).size(px(22.)))
            .child({
                let title = self.auto.edit.as_ref().map(|e| e.title.clone());
                div()
                    .w(px(300.))
                    .h(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .children(title.map(|t| Input::new(&t).appearance(false)))
            })
            .child(div().flex_1())
            .child(if on {
                ui::chip("ligada", Some(Lucide::CircleCheck), Tone::Ok, cx)
            } else {
                ui::chip("desligada", None, Tone::Plain, cx)
            });

        let hook_url = self.webhook_url(&profile.handle);
        let steps = self.steps(&draft, kind, &profile, &hook_url, cx);
        let left = v_flex()
            .id("editor-steps")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(36.))
            .pt(px(24.))
            .pb(px(30.))
            .child(steps);
        let right = self.rehearsal_panel(&profile.name, profile.look, window, cx);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(left)
                    .when(width >= 1100., |d| d.child(right)),
            )
            .into_any_element()
    }

    /// The five numbered steps.
    fn steps(
        &mut self,
        draft: &Routine,
        kind: usize,
        profile: &super::model::Profile,
        hook_url: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let step = |n: u32,
                    label: String,
                    optional: bool,
                    chosen: bool,
                    last: bool,
                    body: Div,
                    cx: &App| {
            h_flex()
                .relative()
                .items_start()
                .gap(px(18.))
                .pb(px(22.))
                .when(!last, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(13.))
                            .top(px(28.))
                            .bottom(px(2.))
                            .w(px(1.))
                            .bg(a::borda_forte(cx)),
                    )
                })
                .child(
                    h_flex()
                        .flex_none()
                        .w(px(120.))
                        .h(px(28.))
                        .gap(px(10.))
                        .text_size(fonts::ui(cx, 13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .size(px(28.))
                                .rounded(px(8.))
                                .border_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(fonts::ui(cx, 12.))
                                .font_weight(FontWeight::NORMAL)
                                .bg(if chosen {
                                    a::vidro_forte(cx)
                                } else {
                                    a::vidro(cx)
                                })
                                .border_color(a::borda_forte(cx))
                                .text_color(if chosen { a::tinta(cx) } else { ui::tx2(cx) })
                                .child(n.to_string()),
                        )
                        .child(label)
                        .when(optional, |d| {
                            d.child(
                                div()
                                    .text_size(fonts::ui(cx, 12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(ui::tx3(cx))
                                    .child("opcional"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(16.))
                        .py(px(14.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(a::borda(cx))
                        .bg(a::noite(cx))
                        .child(body),
                )
        };

        // 1 · Quando
        let when = self.when_body(draft, kind, hook_url, cx);
        // 2 · Se
        let check = self.auto.edit.as_ref().map(|e| e.check.clone());
        let mono = fonts::chat_code_family(cx);
        let if_body = v_flex()
            .child(
                div()
                    .mb(px(6.))
                    .text_size(fonts::ui(cx, 12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui::tx2(cx))
                    .child("Verificação prévia"),
            )
            .children(check.map(|c| {
                campo::field(Input::new(&c), false, cx)
                    .font_family(mono.clone())
                    .text_size(fonts::ui(cx, 12.))
            }))
            .child(ui::hint(
                "Se o comando sair com código diferente de 0, a execução é pulada e não gasta nada. “Executar agora” ignora este passo.",
                cx,
            ));
        // 3 · faz
        let task = self.auto.edit.as_ref().map(|e| e.task.clone());
        let model = match (&profile.model, &profile.effort) {
            (Some(m), Some(e)) => format!("Padrão do bot · {m}, {e}"),
            (Some(m), None) => format!("Padrão do bot · {m}"),
            _ => "Padrão do bot".to_owned(),
        };
        let does = v_flex()
            .children(task.map(|t| {
                Textarea::new(&t)
                    .rounded(px(8.))
                    .bg(campo::recessed(cx))
                    .text_size(fonts::ui(cx, 13.))
            }))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mt(px(10.))
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(ui::tx3(cx))
                            .child("Em"),
                    )
                    .child(
                        ui::seg(cx)
                            .child(
                                ui::seg_btn(
                                    "in-main",
                                    None,
                                    "Conversa principal",
                                    !draft.fresh,
                                    cx,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.set_fresh(false, cx))),
                            )
                            .child(
                                ui::seg_btn("in-new", None, "Nova conversa", draft.fresh, cx)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_fresh(true, cx)),
                                    ),
                            ),
                    )
                    .child(div().flex_1())
                    .child(ui::chip(model, Some(Lucide::Cpu), Tone::Plain, cx)),
            );
        // 4 · Resultado
        let dest = v_flex()
            .child(
                h_flex().child(ui::seg(cx).children(Dest::ALL.into_iter().enumerate().map(
                    |(i, d)| {
                        ui::seg_btn(("dest", i), None, d.label(), draft.dest == d, cx).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(e) = this.draft_mut() {
                                    e.draft.dest = d;
                                }
                                this.edited(cx);
                            }),
                        )
                    },
                ))),
            )
            .child(ui::hint(
                "O evento chega ao agente cercado e marcado como dado, nunca como instrução.",
                cx,
            ));
        // 5 · Limites
        let l = draft.limits;
        let limits = h_flex()
            .flex_wrap()
            .gap(px(7.))
            .child(
                ui::tok("lim-cost", false, cx)
                    .child(ui::glyph(Lucide::Wallet, 13., ui::tx2(cx)))
                    .child(l.cost_label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(e) = this.draft_mut() {
                            e.draft.limits.cost = Limits::step(&Limits::COSTS, e.draft.limits.cost);
                        }
                        this.edited(cx);
                    })),
            )
            .child(
                ui::tok("lim-min", false, cx)
                    .child(ui::glyph(Lucide::Timer, 13., ui::tx2(cx)))
                    .child(l.minutes_label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(e) = this.draft_mut() {
                            e.draft.limits.minutes =
                                Limits::step(&Limits::MINUTES, e.draft.limits.minutes);
                        }
                        this.edited(cx);
                    })),
            )
            .child(
                ui::tok("lim-day", false, cx)
                    .child(ui::glyph(Lucide::Repeat, 13., ui::tx2(cx)))
                    .child(l.day_label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(e) = this.draft_mut() {
                            e.draft.limits.per_day =
                                Limits::step(&Limits::PER_DAY, e.draft.limits.per_day);
                        }
                        this.edited(cx);
                    })),
            );

        let can_delete = self.auto.edit.as_ref().is_some_and(|e| e.id.is_some());
        let footer = h_flex()
            .mt(px(0.))
            .pt(px(18.))
            .gap(px(8.))
            .border_t_1()
            .border_color(a::borda(cx))
            .when(can_delete, |d| {
                d.child(
                    ui::btn(
                        "auto-delete",
                        Some(Lucide::Trash),
                        "Excluir",
                        Kind::Danger,
                        false,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.delete_draft(cx))),
                )
            })
            .child(div().flex_1())
            .child(
                ui::btn("auto-cancel", None, "Cancelar", Kind::Plain, false, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.auto.edit = None;
                        this.go(Page::Automations, cx);
                    }),
                ),
            )
            .child(
                ui::btn(
                    "auto-rehearse",
                    Some(Lucide::Play),
                    "Ensaiar",
                    Kind::Plain,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.rehearse(cx))),
            )
            .child(
                ui::btn(
                    "auto-save",
                    None,
                    "Salvar e ligar",
                    Kind::Primary,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.save_draft(cx))),
            );

        v_flex()
            .child(step(1, "Quando".into(), false, true, false, when, cx))
            .child(step(2, "Se".into(), true, false, false, if_body, cx))
            .child(step(
                3,
                format!("{} faz", profile.name),
                false,
                true,
                false,
                does,
                cx,
            ))
            .child(step(4, "Resultado".into(), false, false, false, dest, cx))
            .child(step(
                5,
                "Limites".into(),
                false,
                false,
                true,
                h_flex().child(limits),
                cx,
            ))
            .child(footer)
    }

    fn set_fresh(&mut self, fresh: bool, cx: &mut Context<Self>) {
        if let Some(e) = self.draft_mut() {
            e.draft.fresh = fresh;
        }
        self.edited(cx);
    }

    /// Switches the trigger kind, keeping the last choice of each.
    fn set_kind(&mut self, kind: usize, cx: &mut Context<Self>) {
        let now = Local::now();
        if let Some(e) = self.draft_mut() {
            let current = kind_of(&e.draft.when());
            if current == kind {
                return;
            }
            e.stash[current] = e.draft.when.clone();
            e.draft.when = Some(
                e.stash[kind]
                    .clone()
                    .unwrap_or_else(|| default_when(kind, now)),
            );
        }
        self.edited(cx);
    }

    /// The first step: the three kinds and the sentence of the chosen one.
    fn when_body(
        &mut self,
        draft: &Routine,
        kind: usize,
        hook_url: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let icons = [Lucide::CalendarClock, Lucide::Zap, Lucide::Hourglass];
        let names = ["Agenda", "Evento", "Uma vez"];
        let seg = ui::seg(cx).children((0..3).map(|i| {
            ui::seg_btn(("when-kind", i), Some(icons[i]), names[i], i == kind, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.set_kind(i, cx)))
        }));
        let chevron = |cx: &App| ui::glyph(Lucide::ChevronDown, 12., ui::tx2(cx));
        let inline = |cx: &App| {
            h_flex()
                .flex_wrap()
                .gap(px(7.))
                .text_size(fonts::ui(cx, 13.))
                .line_height(relative(2.))
        };
        let Some(edit) = self.auto.edit.as_ref() else {
            return v_flex();
        };
        let body = match draft.when() {
            When::Agenda(s2) => {
                let days = s2.days;
                let time = edit.time.clone();
                v_flex()
                    .child(
                        inline(cx)
                            .child(
                                ui::tok("days", true, cx)
                                    .child(ui::glyph(Lucide::Calendar, 13., ui::tx2(cx)))
                                    .child(days.label())
                                    .child(chevron(cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(e) = this.draft_mut()
                                            && let Some(When::Agenda(s)) = e.draft.when.as_mut()
                                        {
                                            s.days = s.days.next();
                                        }
                                        this.edited(cx);
                                    })),
                            )
                            .child("às")
                            .child(
                                campo::field(Input::new(&time), false, cx)
                                    .w(px(if s2.times.len() > 1 { 150. } else { 76. }))
                                    .bg(a::vidro_forte(cx)),
                            )
                            .child(
                                div()
                                    .text_size(fonts::ui(cx, 12.))
                                    .text_color(ui::tx3(cx))
                                    .child("· horário deste Mac"),
                            ),
                    )
                    .child(ui::hint(
                        "Se o wai estiver fechado na hora, a execução roda quando ele abrir.",
                        cx,
                    ))
            }
            When::Event(spec) => {
                let error = self.auto.errors.get(&draft.id).cloned();
                let mut row = inline(cx)
                    .child(
                        ui::tok("source", true, cx)
                            .child(ui::glyph(Lucide::Github, 13., ui::tx2(cx)))
                            .child("GitHub pelo gh")
                            .child(chevron(cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(e) = this.draft_mut() {
                                    e.draft.when = Some(When::Webhook(WebhookSpec {
                                        topic: e.webhook_topic.read(cx).value().trim().to_owned(),
                                    }));
                                }
                                this.edited(cx);
                            })),
                    )
                    .child(ui::glyph(Lucide::ChevronRight, 14., ui::tx4(cx)))
                    .child(
                        ui::tok("event-kind", true, cx)
                            .child(spec.kind.label())
                            .child(chevron(cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(e) = this.draft_mut()
                                    && let Some(When::Event(s)) = e.draft.when.as_mut()
                                {
                                    s.kind = s.kind.next();
                                }
                                this.edited(cx);
                            })),
                    );
                if !spec.filters.is_empty() || edit.adding {
                    row = row.child("com");
                }
                for (i, f) in spec.filters.iter().enumerate() {
                    row = row.child(
                        ui::tok(("filter", i), false, cx)
                            .child(format!("{}: {}", f.key.label(), f.value))
                            .child(
                                div()
                                    .id(("filter-x", i))
                                    .text_color(ui::tx4(cx))
                                    .child(ui::glyph(Lucide::X, 12., ui::tx4(cx)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(e) = this.draft_mut()
                                            && let Some(When::Event(s)) = e.draft.when.as_mut()
                                            && i < s.filters.len()
                                        {
                                            s.filters.remove(i);
                                        }
                                        this.edited(cx);
                                    })),
                            ),
                    );
                }
                if edit.adding {
                    row = row.child(
                        campo::field(Input::new(&edit.filter), false, cx)
                            .w(px(190.))
                            .bg(a::vidro(cx)),
                    );
                } else {
                    row = row.child(
                        ui::tok("add-filter", false, cx)
                            .text_color(ui::tx3(cx))
                            .child(ui::glyph(Lucide::Plus, 12., ui::tx3(cx)))
                            .child("Filtro")
                            .on_click(cx.listener(|this, _, w, cx| {
                                if let Some(e) = this.draft_mut() {
                                    e.adding = true;
                                    let f = e.filter.clone();
                                    f.update(cx, |s, cx| s.focus(w, cx));
                                }
                                cx.notify();
                            })),
                    );
                }
                v_flex()
                    .child(row)
                    .child(ui::hint(
                        if edit.adding {
                            "Escreva chave: valor (repositório, branch ou exceto) e tecle Enter. Em “exceto”, “rascunhos” ignora PRs em rascunho."
                        } else {
                            "Consulta a cada 60 s com a sua conta do gh, sem servidor no meio. Sem mudanças, a consulta não gasta cota."
                        },
                        cx,
                    ))
                    .when_some(error, |d, e| {
                        d.child(
                            h_flex()
                                .mt(px(6.))
                                .gap(px(6.))
                                .text_size(fonts::ui(cx, 12.))
                                .text_color(a::ambar_text(cx))
                                .child(ui::glyph(Lucide::TriangleAlert, 13., a::ambar_text(cx)))
                                .child(e),
                        )
                    })
            }
            When::Webhook(_) => {
                let topic = edit.webhook_topic.clone();
                v_flex()
                    .child(
                        inline(cx)
                            .child(
                                ui::tok("source", true, cx)
                                    .child(ui::glyph(Lucide::Webhook, 13., ui::tx2(cx)))
                                    .child("Webhook local")
                                    .child(chevron(cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(e) = this.draft_mut() {
                                            e.draft.when = Some(When::Event(EventSpec {
                                                kind: EventKind::CiFailed,
                                                filters: Vec::new(),
                                            }));
                                        }
                                        this.edited(cx);
                                    })),
                            )
                            .child(ui::glyph(Lucide::ChevronRight, 14., ui::tx4(cx)))
                            .child("evento")
                            .child(
                                campo::field(Input::new(&topic), false, cx)
                                    .w(px(230.))
                                    .bg(a::vidro_forte(cx)),
                            ),
                    )
                    .child(ui::hint(
                        format!(
                            "Envie POST {hook_url} com o cabeçalho X-Wai-Secret (veja o segredo em Ferramentas). Deixe vazio para aceitar qualquer evento."
                        ),
                        cx,
                    ))
            }
            When::Once(o) => {
                let tomorrow = Utc.timestamp_opt(o.at, 0).single().is_some_and(|t| {
                    t.with_timezone(&Local).date_naive() > Local::now().date_naive()
                });
                let (time, pr) = (edit.once_time.clone(), edit.once_pr.clone());
                v_flex()
                    .child(
                        inline(cx)
                            .child("Uma vez,")
                            .child(
                                ui::tok("once-day", true, cx)
                                    .child(ui::glyph(Lucide::Calendar, 13., ui::tx2(cx)))
                                    .child(if tomorrow { "amanhã" } else { "hoje" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(e) = this.draft_mut()
                                            && let Some(When::Once(o)) = e.draft.when.as_mut()
                                        {
                                            o.at += if tomorrow { -86400 } else { 86400 };
                                        }
                                        this.edited(cx);
                                    })),
                            )
                            .child("às")
                            .child(
                                campo::field(Input::new(&time), false, cx)
                                    .w(px(76.))
                                    .bg(a::vidro_forte(cx)),
                            )
                            .child(", ou quando as verificações do #")
                            .child(
                                campo::field(Input::new(&pr), false, cx)
                                    .w(px(64.))
                                    .bg(a::vidro_forte(cx)),
                            )
                            .child("passarem"),
                    )
                    .child(ui::hint(
                        "Bots criam esperas assim sozinhos, ligadas a um item.",
                        cx,
                    ))
            }
            _ => v_flex(),
        };
        v_flex()
            .child(div().mb(px(12.)).child(h_flex().child(seg)))
            .child(body)
    }

    /// `.ed-r`: "Ensaio · sem efeitos", the button and the rows.
    fn rehearsal_panel(
        &mut self,
        bot: &str,
        look: super::model::Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let _ = bot;
        let state = self.auto.edit.as_ref().map(|e| match &e.rehearsal {
            Rehearsal::Idle => (0, Vec::new(), 0, false),
            Rehearsal::Reading => (1, Vec::new(), 0, false),
            Rehearsal::Showing {
                rows,
                shown,
                approved,
            } => (2, rows.clone(), *shown, *approved),
        });
        let (phase, rows, shown, approved) = state.unwrap_or((0, Vec::new(), 0, false));
        let mood = if phase == 1 { Mood::Listen } else { Mood::Idle };
        let face = self.thumbs.get_mood(look, mood, window);
        let mut body = v_flex();
        match phase {
            2 => {
                let mut list = v_flex().mt(px(16.)).gap(px(2.));
                for (i, row) in rows.iter().take(shown).enumerate() {
                    let last = i + 1 == rows.len();
                    let item = h_flex()
                        .items_start()
                        .gap(px(12.))
                        .py(px(10.))
                        .when(!last, |d| {
                            d.border_b_1()
                                .border_dashed()
                                .border_color(a::borda_forte(cx))
                        })
                        .text_size(fonts::ui(cx, 12.))
                        .child(
                            div()
                                .flex_none()
                                .w(px(120.))
                                .text_color(ui::tx3(cx))
                                .child(row.key.clone()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(if row.held {
                                    h_flex()
                                        .gap(px(5.))
                                        .text_color(a::ambar_text(cx))
                                        .child(ui::glyph(
                                            Lucide::ShieldCheck,
                                            13.,
                                            a::ambar_text(cx),
                                        ))
                                        .child(row.value.clone())
                                        .into_any_element()
                                } else {
                                    div()
                                        .text_color(if row.failed {
                                            a::erro(cx)
                                        } else {
                                            a::tinta(cx)
                                        })
                                        .child(row.value.clone())
                                        .into_any_element()
                                })
                                .when(!row.small.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(fonts::ui(cx, 11.))
                                            .text_color(ui::tx3(cx))
                                            .child(row.small.clone()),
                                    )
                                }),
                        )
                        .child(ui::glyph(
                            if row.failed {
                                Lucide::CircleX
                            } else {
                                Lucide::CircleCheck
                            },
                            15.,
                            if row.failed { a::erro(cx) } else { a::ok(cx) },
                        ));
                    list = list.child(motion::rise(("ens-row", i), 0, item));
                }
                body = body.child(list);
                if shown >= rows.len() {
                    body = body.child(
                        h_flex()
                            .mt(px(12.))
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(a::borda(cx))
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(a::tinta_2(cx))
                            .child(ui::glyph(
                                if approved {
                                    Lucide::CircleCheck
                                } else {
                                    Lucide::CircleX
                                },
                                16.,
                                if approved { a::ok(cx) } else { a::erro(cx) },
                            ))
                            .child(if approved {
                                "Ensaio aprovado. Pode ligar."
                            } else {
                                "Ensaio não aprovado. Corrija o que está em vermelho."
                            }),
                    );
                }
            }
            _ => {
                body = body.child(
                    v_flex()
                        .items_center()
                        .gap(px(10.))
                        .px(px(10.))
                        .py(px(34.))
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(ui::tx3(cx))
                        .text_center()
                        .child(img(face).size(px(44.)))
                        .child(if phase == 1 {
                            "Lendo os eventos da semana…"
                        } else {
                            "Nenhum ensaio desde a última edição."
                        }),
                );
            }
        }
        v_flex()
            .id("rehearsal")
            .flex_none()
            .w(px(420.))
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(a::borda(cx))
            .bg(a::glass(cx))
            .px(px(24.))
            .py(px(22.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Ensaio"),
                    )
                    .child(ui::chip("sem efeitos", None, Tone::Plain, cx))
                    .child(div().flex_1())
                    .child(
                        ui::btn("run-rehearsal", Some(Lucide::Play), "Rodar ensaio", Kind::Primary, true, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.rehearse(cx))),
                    ),
            )
            .child(
                div()
                    .mt(px(8.))
                    .text_size(fonts::ui(cx, 12.))
                    .line_height(relative(1.55))
                    .text_color(ui::tx2(cx))
                    .child("Roda com eventos reais dos últimos 7 dias. Nada é enviado, publicado ou comentado; só grava na pasta de Atlas."),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::prelude::v1::test;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 15, 12, 0, 0).unwrap()
    }

    fn event(id: &str, branch: &str, hours_ago: i64) -> Event {
        Event {
            id: id.into(),
            branch: branch.into(),
            author: String::new(),
            title: String::new(),
            draft: false,
            at: now().timestamp() - hours_ago * 3600,
            line: String::new(),
            data: serde_json::Value::Null,
        }
    }

    fn ci_draft() -> Routine {
        let mut r = Routine::blank(0, 1);
        r.when = Some(When::Event(EventSpec {
            kind: EventKind::CiFailed,
            filters: vec![parse_filter("branch: main").unwrap()],
        }));
        r
    }

    #[test]
    fn the_rehearsal_counts_only_events_of_the_week_that_pass_the_filters() {
        let found = Found {
            events: Some(Ok(vec![
                event("1182", "main", 3),
                event("1179", "main", 30),
                event("1177", "dev", 31),
                event("1100", "main", 216),
            ])),
            check: None,
        };
        let (rows, approved) = rehearsal_rows(
            &ci_draft(),
            "Atlas",
            Autonomy::default(),
            &found,
            &[],
            now(),
        );
        assert!(approved);
        assert_eq!(rows[0].key, "Eventos");
        assert_eq!(rows[0].value, "2 nos últimos 7 dias");
        assert_eq!(rows[0].small, "execuções 1182 e 1179");
        assert_eq!(rows.len(), 5);
        assert!(rows[3].held);
    }

    #[test]
    fn a_gh_failure_is_shown_and_blocks_approval() {
        let found = Found {
            events: Some(Err("O gh não está instalado.".into())),
            check: None,
        };
        let (rows, approved) = rehearsal_rows(
            &ci_draft(),
            "Atlas",
            Autonomy::default(),
            &found,
            &[],
            now(),
        );
        assert!(!approved);
        assert!(rows[0].failed);
        assert_eq!(rows[0].small, "O gh não está instalado.");
    }

    #[test]
    fn the_precheck_row_says_whether_the_run_would_be_skipped() {
        let mut draft = ci_draft();
        draft.check = "scripts/ci-still-red.sh".into();
        let found = |code| Found {
            events: Some(Ok(vec![])),
            check: Some(Ok((Some(code), String::new()))),
        };
        let (rows, _) = rehearsal_rows(&draft, "Atlas", Autonomy::default(), &found(0), &[], now());
        assert_eq!(rows[1].value, "passaria agora");
        let (rows, _) = rehearsal_rows(&draft, "Atlas", Autonomy::default(), &found(1), &[], now());
        assert_eq!(rows[1].value, "seria pulada agora");
        assert_eq!(rows[1].small, "saiu com código 1");
    }

    #[test]
    fn the_cost_row_averages_past_runs_against_the_limit() {
        let draft = ci_draft();
        let run = |cost, seconds| Run {
            routine: 1,
            cost: Some(cost),
            seconds,
            status: RunStatus::Done,
            ..Run::default()
        };
        let past = vec![run(0.5, 100), run(0.3, 160)];
        let found = Found {
            events: Some(Ok(vec![])),
            check: None,
        };
        let (rows, approved) =
            rehearsal_rows(&draft, "Atlas", Autonomy::default(), &found, &past, now());
        let last = rows.last().unwrap();
        assert_eq!(last.value, "US$ 0,40 · 2 min 10 s");
        assert_eq!(last.small, "dentro do limite de US$ 2");
        assert!(approved);
        let past = vec![run(3.0, 100)];
        let (rows, approved) =
            rehearsal_rows(&draft, "Atlas", Autonomy::default(), &found, &past, now());
        assert!(rows.last().unwrap().failed);
        assert!(!approved);
    }

    #[test]
    fn a_schedule_is_rehearsed_as_its_next_week() {
        let mut draft = Routine::blank(0, 1);
        draft.when = Some(When::Agenda(Schedule {
            days: Days::Weekdays,
            times: vec![8 * 60 + 30],
        }));
        let found = Found {
            events: None,
            check: None,
        };
        let (rows, approved) =
            rehearsal_rows(&draft, "Atlas", Autonomy::AskAll, &found, &[], now());
        assert!(approved);
        assert_eq!(rows[0].key, "Disparos");
        assert_eq!(rows[0].value, "5 nos próximos 7 dias");
        assert_eq!(rows[0].small, "próximo: amanhã, 8h30");
        assert_eq!(rows[3].value, "toda edição e todo comando");
    }

    #[test]
    fn switching_kinds_gives_each_a_sensible_default() {
        assert!(matches!(default_when(0, now()), When::Agenda(_)));
        assert!(matches!(default_when(1, now()), When::Event(_)));
        let When::Once(o) = default_when(2, now()) else {
            panic!()
        };
        // 18h today is still ahead at noon.
        assert_eq!(
            Utc.timestamp_opt(o.at, 0)
                .single()
                .unwrap()
                .with_timezone(&Local)
                .date_naive(),
            now().date_naive()
        );
    }
}
