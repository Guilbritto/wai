//! 03 · Criar o bot. All fields stay local until the user hires the bot.
mod form;

use super::autoui::{self as ui, Tone};
use super::avatar::with_seal;
use super::cards::serif;
use super::model::{Autonomy, Bot, Profile, Target};
use super::templates::catalog::{FACES, TEMPLATES, Template, look};
use super::{Bots, Mood, Page, motion};
use crate::{appearance::fonts, aurora as a, campo};
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{
    h_flex,
    input::{InputEvent, InputState, TextareaState},
    slider::{SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;

pub(super) struct Hire {
    template: Option<&'static Template>,
    name: Entity<InputState>,
    identity: Entity<TextareaState>,
    projects: Vec<PathBuf>,
    pub(super) agent: Option<String>,
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    pub(super) picker: Option<super::settings::EnginePicker>,
    face: usize,
    autonomy: Autonomy,
    week: Entity<SliderState>,
    run: Entity<SliderState>,
    _changes: Vec<Subscription>,
}

fn slug(name: &str) -> String {
    let mut handle = String::new();
    let mut separator = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        let c = match ch {
            'á' | 'à' | 'ã' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => {
                separator = !handle.is_empty();
                continue;
            }
        };
        if separator {
            handle.push('-');
            separator = false
        }
        handle.push(c);
    }
    if handle.is_empty() {
        "bot".into()
    } else {
        handle
    }
}

impl Hire {
    pub(super) fn name(&self, cx: &App) -> String {
        let value = self.name.read(cx).value();
        let name = value.trim();
        if name.is_empty() {
            "Sem nome".into()
        } else {
            name.into()
        }
    }

    pub(super) fn face(&self) -> super::model::Look {
        look(self.face)
    }
    fn cost(&self, cx: &App) -> u32 {
        self.run.read(cx).value().start().round() as u32
    }
    fn budget(&self, cx: &App) -> u32 {
        self.week.read(cx).value().start().round() as u32
    }
}

impl Bots {
    pub(super) fn begin_hire(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let template = index.and_then(|i| TEMPLATES.get(i));
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Nome do bot")
                .validate(|value, _| value.chars().count() <= 24)
        });
        let identity = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(2)
                .placeholder("O que este bot faz?")
        });
        if let Some(t) = template {
            identity.update(cx, |s, cx| s.set_value(t.role, window, cx));
            let suggestion = ["Atlas", "Echo", "Scout", "Quill", "Sentinel"]
                .into_iter()
                .find(|n| {
                    !self
                        .store
                        .bots
                        .iter()
                        .any(|b| b.current.profile.handle == n.to_lowercase())
                });
            if let Some(n) = suggestion {
                name.update(cx, |s, cx| s.set_value(n, window, cx));
            }
        }
        let week = cx.new(|_| {
            SliderState::new()
                .min(5.)
                .max(50.)
                .step(5.)
                .default_value(15.)
        });
        let run = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(10.)
                .step(1.)
                .default_value(2.)
        });
        let changes = vec![
            cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&identity, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&week, |_, _, _: &SliderEvent, cx| cx.notify()),
            cx.subscribe(&run, |_, _, _: &SliderEvent, cx| cx.notify()),
        ];
        self.hiring = Some(Hire {
            template,
            name,
            identity,
            projects: vec![self.project.clone()],
            agent: None,
            model: None,
            effort: None,
            picker: None,
            face: template.map_or(0, |t| t.face),
            autonomy: Autonomy::default(),
            week,
            run,
            _changes: changes,
        });
        self.go(Page::Hire, cx);
    }

    fn confirm_hire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.hiring else { return };
        let name = form.name.read(cx).value().trim().to_owned();
        let identity = form.identity.read(cx).value().trim().to_owned();
        if name.is_empty() || name.chars().count() > 24 || identity.is_empty() {
            return self.warn(
                "Informe um nome de até 24 caracteres e a identidade do bot.",
                cx,
            );
        }
        let handle = slug(&name);
        if self
            .store
            .bots
            .iter()
            .any(|b| b.current.profile.handle == handle)
        {
            return self.warn(
                format!("O endereço @{handle} já está em uso. Escolha outro nome."),
                cx,
            );
        }
        let id = self.store.bots.len();
        let mut profile = Profile {
            name,
            handle,
            role: identity.lines().next().unwrap_or_default().to_string(),
            instructions: identity,
            projects: form.projects.clone(),
            look: form.face(),
            agent: form.agent.clone(),
            model: form.model.clone(),
            effort: form.effort.clone(),
            review: true,
            autonomy: form.autonomy,
            budget: Some(form.budget(cx)),
            run_cents: Some(form.cost(cx) * 100),
            ..Default::default()
        };
        if let Some(t) = form.template {
            profile.template = Some(t.name.into());
            profile.access.skills.push(super::tools::Skill {
                name: t.skill.into(),
                instructions: t.task.into(),
                enabled: true,
            });
            let next = self.store.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
            for (i, s) in t.suggestions.iter().enumerate() {
                if let Some(r) = s.routine(id, next + i as u64, form.cost(cx)) {
                    self.store.routines.push(r);
                }
            }
        }
        self.store.bots.push(Bot::new(profile));
        self.hiring = None;
        self.select(Target::Direct(id), window, cx);
        self.changed(cx);
        self.start_interview(cx);
        if !motion::reduced() {
            self.intro.birth = true;
            self.intro.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3400))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.intro.birth = false;
                    if this.page == Page::Interview && this.focus == id {
                        this.start_interview(cx);
                    }
                });
            }));
        }
    }

    pub(super) fn birth(&self, cx: &mut Context<Self>) -> AnyElement {
        let bot = &self.store.bots[self.focus].current.profile;
        self.portrait
            .update(cx, |p, cx| p.set(bot.look, Mood::Setup, cx));
        let core = div()
            .relative()
            .size(px(120.))
            .mb(px(28.))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(a::vidro(cx))
                    .rounded_full()
                    .child(ui::glyph(Icon::Sparkles, 40., a::nevoa(cx)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .with_animation(
                        "birth-cloud",
                        Animation::new(Duration::from_millis(2200)),
                        |d, t| d.opacity(1. - motion::ease((t * 2.2 - 0.8) / 1.4)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(self.portrait.clone())
                    .with_animation(
                        "birth-face",
                        Animation::new(Duration::from_millis(2200)),
                        |d, t| d.opacity(motion::ease((t * 2.2 - 0.8) / 1.4)),
                    ),
            );
        let rise = |id: &'static str, delay: f32, el: Div| {
            el.with_animation(
                id,
                Animation::new(Duration::from_secs_f32(delay + 0.5)),
                move |d, t| {
                    let y = motion::ease((t * (delay + 0.5) - delay) / 0.5);
                    d.relative().top(px(4. * (1. - y))).opacity(y)
                },
            )
        };
        v_flex()
            .absolute()
            .inset_0()
            .occlude()
            .items_center()
            .justify_center()
            .bg(a::noite(cx))
            .child(core)
            .child(rise(
                "birth-title",
                1.7,
                div()
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 40.))
                    .child(format!("Olá. Eu sou {}.", bot.name)),
            ))
            .child(rise(
                "birth-opening",
                1.9,
                div()
                    .mt(px(10.))
                    .text_color(ui::tx2(cx))
                    .child("Abrindo nossa primeira conversa…"),
            ))
            .with_animation(
                "birth",
                Animation::new(Duration::from_millis(300)).with_easing(motion::ease),
                |d, t| d.opacity(t),
            )
            .into_any_element()
    }

    pub(super) fn hire(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = &self.hiring else {
            return self.templates(window, cx);
        };
        let width = self.onboard_width(window);
        let stacked = width < 820.;
        let badge_width = (width * 0.37).clamp(300., 410.);
        let agents = self.registry.read(cx).names();
        let controls = form.controls(
            if stacked { width } else { width - badge_width },
            &agents,
            &self.catalog,
            &mut self.thumbs,
            window,
            cx,
        );
        self.portrait
            .update(cx, |p, cx| p.set(form.face(), Mood::Setup, cx));
        let badge = form.badge(self.portrait.clone(), cx);
        if stacked {
            return v_flex()
                .id("hire-stacked")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .line_height(relative(1.5))
                .child(controls)
                .child(badge)
                .into_any_element();
        }
        h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .line_height(relative(1.5))
            .child(
                v_flex()
                    .id("hire-form")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .child(controls),
            )
            .child(
                v_flex()
                    .id("hire-preview")
                    .w(px(badge_width))
                    .overflow_y_scroll()
                    .bg(a::glass(cx))
                    .border_l_1()
                    .border_color(a::borda(cx))
                    .child(badge),
            )
            .into_any_element()
    }
}

impl Hire {
    fn badge(&self, portrait: Entity<super::Portrait>, cx: &App) -> Div {
        let name = self.name(cx);
        let handle = slug(&self.name.read(cx).value());
        let value = self.identity.read(cx).value();
        let first = value
            .split_once(". ")
            .map_or_else(|| value.to_string(), |(v, _)| format!("{v}."));
        let mut outline = format!(
            "@{handle}/\n  Perfil · {}\n  SOUL.md · escrito com você\n  MEMORY.md",
            self.autonomy.label()
        );
        if let Some(t) = self.template {
            let count = t.suggestions.iter().filter(|s| s.supported()).count();
            outline.push_str(&format!(
                "\n  Automações · {count} de {count} desligadas\n  skills/{}",
                t.skill
            ));
        }
        let heading = |s: &'static str| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(fonts::ui(cx, 12.))
                .text_color(ui::tx3(cx))
                .child(s)
        };
        let card = v_flex()
            .mt(px(12.))
            .rounded(px(12.))
            .overflow_hidden()
            .border_1()
            .border_color(a::borda_forte(cx))
            .bg(a::noite(cx))
            .child(
                v_flex()
                    .items_center()
                    .justify_center()
                    .h(px(196.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .child(with_seal(
                        portrait.into_any_element(),
                        96.,
                        Mood::Setup,
                        a::noite(cx),
                        cx,
                    ))
                    .child(
                        div()
                            .text_color(ui::tx3(cx))
                            .font_family(serif(cx))
                            .italic()
                            .child(FACES[self.face]),
                    ),
            )
            .child(
                v_flex()
                    .px(px(22.))
                    .pt(px(18.))
                    .pb(px(20.))
                    .child(
                        div()
                            .text_center()
                            .font_family(serif(cx))
                            .text_size(fonts::ui(cx, 32.))
                            .line_height(relative(1.))
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .text_center()
                            .mt(px(4.))
                            .font_family(fonts::chat_code_family(cx))
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(ui::tx3(cx))
                            .child(format!("@{handle}")),
                    )
                    .child(
                        div()
                            .text_center()
                            .mt(px(12.))
                            .mb(px(14.))
                            .text_color(ui::tx2(cx))
                            .child(first),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(6.))
                            .child(ui::chip(
                                self.agent.clone().unwrap_or_else(|| "Agente padrão".into()),
                                Some(Icon::Cpu),
                                Tone::Plain,
                                cx,
                            ))
                            .child(ui::chip(
                                self.autonomy.label(),
                                Some(Icon::ShieldCheck),
                                Tone::Plain,
                                cx,
                            ))
                            .child(ui::chip(
                                format!("US$ {}/semana", self.budget(cx)),
                                Some(Icon::Wallet),
                                Tone::Plain,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .mt(px(14.))
                            .py(px(12.))
                            .px(px(14.))
                            .text_size(fonts::ui(cx, 12.))
                            .line_height(relative(1.75))
                            .font_family(fonts::chat_code_family(cx))
                            .text_color(ui::tx3(cx))
                            .bg(campo::recessed(cx))
                            .border_1()
                            .border_color(a::borda(cx))
                            .rounded(px(12.))
                            .child(outline),
                    ),
            );
        let steps = [
            (
                Icon::MessageSquare,
                format!("{name} abre a primeira conversa e faz três perguntas."),
            ),
            (Icon::FileText, "Vocês escrevem o SOUL.md juntos.".into()),
            (
                Icon::Zap,
                "Ele sugere automações e você liga as que quiser.".into(),
            ),
        ];
        v_flex()
            .flex_none()
            .px(px(28.))
            .py(px(26.))
            .child(heading("Crachá"))
            .child(card)
            .child(heading("Depois de contratar").mt(px(24.)).mb(px(10.)))
            .children(steps.into_iter().enumerate().map(|(i, (icon, text))| {
                h_flex()
                    .gap(px(10.))
                    .py(px(8.))
                    .px(px(2.))
                    .when(i < 2, |d| d.border_b_1().border_color(a::borda(cx)))
                    .text_size(fonts::ui(cx, 12.))
                    .child(ui::glyph(icon, 14., ui::tx3(cx)))
                    .child(div().flex_1().child(text))
            }))
    }
}
