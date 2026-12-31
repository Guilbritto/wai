//! 04 · Primeira conversa. The interview writes only the answers the owner confirms.
use super::autoui::{self as ui, Kind, Tone};
use super::avatar::with_seal;
use super::botpage::BotTab;
use super::cards::serif;
use super::{Bots, Mood, Page, motion};
use crate::{appearance::fonts, aurora as a, campo};
use chrono::Local;
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Interview {
    pub birth: bool,
    pub timer: Option<Task<()>>,
    step: usize,
    typing: bool,
    time: String,
    base: String,
    projects: Vec<(String, bool)>,
    direct: bool,
    limits: [bool; 3],
    scroll: ScrollHandle,
}
const QUESTIONS: [&str; 3] = [
    "Quais repositórios devo acompanhar?",
    "Como devo revisar um PR?",
    "Tem algo que eu nunca devo fazer?",
];
const REVIEW: [&str; 2] = [
    "Resumo para você antes de comentar",
    "Comentar direto no GitHub",
];
const LIMITS: [&str; 3] = [
    "Enviar para a main",
    "Fazer merge",
    "Fechar PRs de outras pessoas",
];

impl Interview {
    fn choices(&self, q: usize) -> Vec<(&str, bool)> {
        match q {
            0 => self
                .projects
                .iter()
                .map(|(n, p)| (n.as_str(), *p))
                .collect(),
            1 => vec![(REVIEW[0], !self.direct), (REVIEW[1], self.direct)],
            _ => LIMITS.into_iter().zip(self.limits).collect(),
        }
    }
    fn answer(&self, q: usize) -> String {
        self.choices(q)
            .into_iter()
            .filter_map(|(s, on)| on.then_some(s))
            .collect::<Vec<_>>()
            .join(", ")
    }
    fn soul(&self) -> String {
        let mut text = self.base.clone();
        if self.step >= 2 {
            text.push_str(&format!(
                "\n\n## Como trabalho\n- Acompanho {}.",
                self.answer(0)
            ));
        }
        if self.step >= 3 {
            text.push_str(if self.direct {"\n- Comente no GitHub somente quando as permissões e as aprovações do projeto permitirem."}else{"\n- Primeiro o resumo. Só comento no GitHub com aprovação."});
        }
        if self.step >= 4 && self.limits.iter().any(|v| *v) {
            text.push_str(&format!("\n\n## Nunca\n- {}.", self.answer(2)));
        }
        text
    }
}

impl Bots {
    pub(super) fn start_interview(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.store.bots.get(self.focus) else {
            return;
        };
        let profile = &bot.current.profile;
        let mut projects = profile.projects.clone();
        if projects.is_empty() {
            projects.push(self.project.clone())
        }
        self.intro = Interview {
            time: Local::now().format("%H:%M").to_string(),
            base: profile.instructions.clone(),
            projects: projects
                .into_iter()
                .map(|p| {
                    (
                        p.file_name()
                            .unwrap_or(p.as_os_str())
                            .to_string_lossy()
                            .into_owned(),
                        true,
                    )
                })
                .collect(),
            limits: [true; 3],
            ..Default::default()
        };
        self.go(Page::Interview, cx);
        self.ask_next(cx);
    }

    fn ask_next(&mut self, cx: &mut Context<Self>) {
        let owner = self.focus;
        self.intro.timer = Some(cx.spawn(async move |this, cx| {
            for (delay, typing) in [(900, true), (1100, false)] {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                if !matches!(
                    this.update(cx, |this, cx| {
                        if this.page != Page::Interview || this.focus != owner {
                            return false;
                        }
                        this.intro.typing = typing;
                        if !typing {
                            this.intro.step += 1;
                        }
                        this.intro.scroll.scroll_to_bottom();
                        cx.notify();
                        true
                    }),
                    Ok(true)
                ) {
                    break;
                }
            }
        }));
    }

    pub(super) fn skip_interview(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Interview {
            return;
        }
        self.intro.timer = None;
        self.intro.typing = false;
        self.intro.step = 4;
        self.intro.scroll.scroll_to_bottom();
        cx.notify()
    }

    fn confirm_interview(&mut self, cx: &mut Context<Self>) {
        if self.jobs.iter().any(|j| j.involves(self.focus)) {
            return self.warn("Aguarde o fim da tarefa para alterar o perfil.", cx);
        }
        if !self.intro.projects.iter().any(|(_, p)| *p) {
            return self.warn("Selecione uma pasta para acompanhar.", cx);
        }
        let bot = &mut self.store.bots[self.focus];
        let mut p = bot.current.profile.clone();
        if p.instructions != self.intro.base {
            return self.warn(
                "A identidade foi alterada. Repita a entrevista para usar a nova versão.",
                cx,
            );
        }
        let mut selected = self.intro.projects.iter();
        p.projects
            .retain(|_| selected.next().is_some_and(|(_, on)| *on));
        p.instructions = self.intro.soul();
        bot.revise(p);
        self.intro.step = 5;
        self.notice = None;
        self.intro.scroll.scroll_to_bottom();
        self.changed(cx);
    }

    pub(super) fn interview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let f = &self.intro;
        let profile = &self.store.bots[self.focus].current.profile;
        let name = profile.name.clone();
        let face = self.thumbs.get(profile.look, window);
        let stacked = self.onboard_width(window) < 730.;
        let message = |content: Div| {
            h_flex()
                .items_start()
                .gap(px(12.))
                .mt(px(16.))
                .child(img(face.clone()).size(px(30.)).flex_none())
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(
                            h_flex()
                                .gap(px(7.))
                                .text_size(fonts::ui(cx, 12.))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 11.))
                                        .text_color(ui::tx4(cx))
                                        .child(f.time.clone()),
                                ),
                        )
                        .child(content),
                )
        };
        let mut left=v_flex().flex_none().px(px(if stacked{20.}else{36.})).pt(px(22.)).pb(px(30.))
            .child(h_flex().flex_wrap().gap(px(8.)).child(div().flex_1().min_w_0().text_size(fonts::ui(cx,12.)).text_color(ui::tx3(cx)).child(format!("Conversa principal · hoje, {}",f.time)))
                .when(f.step<4,|d|d.child(ui::btn("skip-interview",Some(Icon::ChevronRight),"Pular para o fim",Kind::Ghost,true,cx).on_click(cx.listener(|this,_,_,cx|this.skip_interview(cx)))))
                .child(ui::btn("repeat-interview",Some(Icon::RotateCcw),"Repetir",Kind::Ghost,true,cx).on_click(cx.listener(|this,_,_,cx|this.start_interview(cx)))))
            .child(message(div().mt(px(3.)).text_size(fonts::ui(cx,14.)).child("Oi! Antes de começar, quero entender como você trabalha. São três perguntas rápidas.")));
        for (q, question) in QUESTIONS.into_iter().enumerate().take(f.step) {
            let active = f.step == q + 1;
            let mut choices = h_flex().mt(px(10.)).gap(px(8.)).flex_wrap();
            for (k, (label, selected)) in f.choices(q).into_iter().enumerate() {
                let button = ui::btn(
                    ("interview-choice", q * 1024 + k),
                    selected.then_some(Icon::Check),
                    label,
                    Kind::Plain,
                    true,
                    cx,
                )
                .aria_selected(selected)
                .h(px(28.))
                .px(px(11.))
                .when(selected, |d| d.bg(a::vidro_forte(cx)))
                .when(q == 1 && k == 0, |d| {
                    d.child(ui::chip("recomendado", None, Tone::Plain, cx).h(px(18.)))
                })
                .when(f.step < 5, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        let form = &mut this.intro;
                        match q {
                            0 => form.projects[k].1 = !form.projects[k].1,
                            1 => form.direct = k == 1,
                            _ => form.limits[k] = !form.limits[k],
                        }
                        this.notice = None;
                        cx.notify()
                    }))
                })
                .when(f.step == 5, |d| d.cursor_default());
                choices = choices.child(button);
            }
            let block = v_flex()
                .child(message(
                    v_flex()
                        .child(
                            ui::chip(format!("Pergunta {} de 3", q + 1), None, Tone::Plain, cx)
                                .self_start()
                                .h(px(18.)),
                        )
                        .child(
                            div()
                                .font_family(serif(cx))
                                .text_size(fonts::ui(cx, 22.))
                                .line_height(relative(1.3))
                                .mt(px(4.))
                                .child(question),
                        )
                        .child(choices),
                ))
                .when(active, |d| {
                    d.child(
                        ui::btn(
                            ("answer", q),
                            Some(Icon::ArrowRight),
                            "Responder",
                            Kind::Primary,
                            false,
                            cx,
                        )
                        .self_end()
                        .mt(px(10.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if q == 0 && this.intro.answer(0).is_empty() {
                                return this.warn("Selecione uma pasta para acompanhar.", cx);
                            }
                            this.notice = None;
                            this.intro.step += 1;
                            this.intro.scroll.scroll_to_bottom();
                            cx.notify()
                        })),
                    )
                })
                .when(!active, |d| {
                    d.child(
                        div()
                            .self_end()
                            .mt(px(12.))
                            .bg(a::vidro(cx))
                            .px(px(14.))
                            .py(px(9.))
                            .rounded(px(12.))
                            .child(f.answer(q)),
                    )
                });
            left = left.child(if motion::reduced() {
                block.into_any_element()
            } else {
                block
                    .with_animation(
                        ("question", q),
                        Animation::new(Duration::from_millis(450)).with_easing(motion::ease),
                        |el, t| el.relative().top(px(4. * (1. - t))).opacity(t),
                    )
                    .into_any_element()
            });
        }
        if f.typing {
            let mut dots = h_flex()
                .gap(px(4.))
                .py(px(10.))
                .px(px(12.))
                .rounded_full()
                .bg(a::vidro(cx));
            for i in 0usize..3 {
                let dot = div().size(px(6.)).rounded_full().bg(ui::tx3(cx));
                dots = dots.child(if motion::reduced() {
                    dot.into_any_element()
                } else {
                    dot.with_animation(
                        ("typing", i),
                        Animation::new(Duration::from_millis(1050)).repeat(),
                        move |d, t| {
                            let amount = ((t - i as f32 * 0.14) * std::f32::consts::TAU)
                                .sin()
                                .max(0.);
                            d.relative()
                                .top(px(-2. * amount))
                                .opacity(0.5 + 0.5 * amount)
                        },
                    )
                    .into_any_element()
                });
            }
            left = left.child(
                h_flex()
                    .mt(px(16.))
                    .gap(px(12.))
                    .child(with_seal(
                        img(face.clone()).size(px(30.)).into_any_element(),
                        30.,
                        Mood::Listen,
                        a::noite(cx),
                        cx,
                    ))
                    .child(dots),
            );
        }
        if f.step >= 4 {
            left = left
                .child(message(div().text_size(fonts::ui(cx, 14.)).child(
                    "Entendi. Escrevi o SOUL.md com o que você disse. Pode ajustar o que quiser.",
                )))
                .child(
                    h_flex()
                        .ml(px(42.))
                        .mt(px(12.))
                        .p(px(12.))
                        .gap(px(8.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(a::borda(cx))
                        .child(ui::glyph(Icon::FileText, 16., ui::tx3(cx)))
                        .child(div().flex_1().child(if f.step == 5 {
                            "SOUL.md salvo"
                        } else {
                            "Revisar SOUL.md"
                        }))
                        .child(
                            ui::btn(
                                "save-soul",
                                None,
                                if f.step == 5 { "Abrir" } else { "Salvar" },
                                Kind::Plain,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.intro.step == 5 {
                                    this.go(Page::Memory, cx)
                                } else {
                                    this.confirm_interview(cx)
                                }
                            })),
                        ),
                );
        }
        if f.step == 5 {
            let routines = self.store.routines.iter().filter(|r| r.bot == self.focus);
            if routines.clone().next().is_some() {
                left = left.child(message(
                    div().child("Sugiro estas automações. Você decide quais ligar."),
                ));
            }
            for r in routines {
                let id = r.id;
                let slide = self.auto.toggled.is_some_and(|(last, t)| {
                    last == id && t.elapsed() < Duration::from_millis(220)
                });
                left = left.child(
                    h_flex()
                        .ml(px(42.))
                        .mt(px(8.))
                        .gap(px(12.))
                        .px(px(14.))
                        .py(px(12.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(a::borda(cx))
                        .child(ui::glyph(r.icon(), 15., ui::tx2(cx)))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(r.name()))
                                .child(ui::hint(r.does(), cx)),
                        )
                        .child(
                            ui::btn(
                                ("review-auto", id as usize),
                                None,
                                "Editar",
                                Kind::Ghost,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, w, cx| this.open_editor(Some(id), None, w, cx),
                            )),
                        )
                        .child(
                            ui::toggle(("enable-auto", id as usize), id, r.on(), slide, cx)
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.toggle_routine(id, cx)),
                                ),
                        ),
                );
            }
            left = left.child(
                ui::btn(
                    "interview-today",
                    None,
                    &format!("Ir para Hoje com {name}"),
                    Kind::Primary,
                    false,
                    cx,
                )
                .self_start()
                .ml(px(42.))
                .mt(px(16.))
                .h(px(34.))
                .child(ui::glyph(Icon::ArrowRight, 15., a::on_boreal(cx)))
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Today, cx))),
            );
        }
        let right = self.interview_side(cx);
        let body = if stacked {
            v_flex()
                .id("interview-stack")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(left)
                .child(right)
                .into_any_element()
        } else {
            h_flex()
                .items_stretch()
                .flex_1()
                .min_h_0()
                .line_height(relative(1.5))
                .child(
                    v_flex()
                        .id("interview-messages")
                        .track_scroll(&f.scroll)
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(left),
                )
                .child(
                    v_flex()
                        .id("interview-side")
                        .w(px(380.))
                        .overflow_y_scroll()
                        .bg(a::glass(cx))
                        .border_l_1()
                        .border_color(a::borda(cx))
                        .child(right),
                )
                .into_any_element()
        };
        self.bot_frame(BotTab::Chat, body, window, cx)
    }

    fn interview_side(&self, cx: &App) -> Div {
        let f = &self.intro;
        let profile = &self.store.bots[self.focus].current.profile;
        let count = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == self.focus)
            .count();
        let enabled = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == self.focus && r.on())
            .count();
        let rows = [
            ("Identidade", "SOUL.md".to_string(), 2),
            ("Repositórios", f.answer(0), 2),
            ("Como revisar", f.answer(1), 3),
            (
                "Limites",
                format!(
                    "{} regras em “Nunca”",
                    f.limits.iter().filter(|x| **x).count()
                ),
                4,
            ),
            ("Automações", format!("{enabled} de {count} ligadas"), 5),
            ("GitHub", "ver em Ferramentas".into(), 6),
        ];
        let done = rows.iter().filter(|(_, _, step)| f.step >= *step).count();
        let head = |label: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(label);
        let lines = format!("# {}\n{}", profile.name, f.soul());
        let mut soul = v_flex()
            .min_h(px(250.))
            .py(px(14.))
            .px(px(16.))
            .bg(campo::recessed(cx))
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda(cx))
            .font_family(fonts::chat_code_family(cx))
            .text_size(fonts::ui(cx, 12.))
            .line_height(relative(1.75))
            .text_color(ui::tx2(cx));
        for (i, line) in lines.lines().enumerate() {
            let d = div()
                .when(line.starts_with('#'), |d| {
                    d.text_color(a::tinta(cx)).font_weight(FontWeight::SEMIBOLD)
                })
                .child(line.to_string());
            let highlight = a::boreal(cx);
            soul = soul.child(if !motion::reduced() && i > f.base.lines().count() {
                d.with_animation(
                    ("soul-line", i),
                    Animation::new(Duration::from_millis(1600)).with_easing(motion::ease),
                    move |el, t| el.bg(highlight.opacity((1. - t) * 0.22)),
                )
                .into_any_element()
            } else {
                d.into_any_element()
            });
        }
        v_flex().flex_none().py(px(22.)).px(px(24.))
            .child(h_flex().mb(px(10.)).gap(px(8.)).child(head("SOUL.md")).child(ui::chip(if f.step==5{"salvo"}else{"sendo escrito"},if f.step==5{Some(Icon::Check)}else{Some(Icon::LoaderCircle)},Tone::Info,cx))
                .child(div().flex_1()).child(div().font_family(fonts::chat_code_family(cx)).text_size(fonts::ui(cx,12.)).text_color(ui::tx3(cx)).child(format!("{}/",profile.handle))))
            .child(soul)
            .child(h_flex().mt(px(22.)).mb(px(12.)).justify_between().child(head("Configuração")).child(div().text_size(fonts::ui(cx,12.)).text_color(ui::tx3(cx)).child(format!("{done} de 6"))))
            .children(rows.into_iter().enumerate().map(|(i,(label,value,min))|{
                let checked=f.step>=min;
                h_flex().gap(px(10.)).px(px(2.)).py(px(8.)).mb(px(2.)).text_size(fonts::ui(cx,12.)).when(i<5,|d|d.border_b_1().border_color(a::borda(cx)))
                    .child(ui::glyph(if checked{Icon::CircleCheck}else{Icon::CircleDashed},15.,if checked{a::ok(cx)}else{ui::tx4(cx)}))
                    .child(div().text_color(if checked{a::tinta(cx)}else{ui::tx3(cx)}).child(label))
                    .child(div().min_w_0().flex_1().text_right().text_color(ui::tx3(cx)).child(if checked || f.step==5{value}else{"—".into()}))
            }))
            .child(ui::hint("Para recomeçar, use Ajustes › Refazer configuração. As respostas ficam no perfil e no SOUL.md.",cx).mt(px(14.)))
    }
}
