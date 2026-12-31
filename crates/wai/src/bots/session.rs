//! Bot actions in an ordinary session. Only the explicit question or objective crosses views.
use std::path::Path;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind};
use super::model::{Look, Post, Target};
use super::{BotEvent, Bots, Page, motion};
use crate::{app, appearance::fonts, aurora as a, chat::ChatSession};

pub(crate) struct Contact {
    pub name: String,
    pub handle: String,
    pub role: String,
    look: Look,
}

#[derive(Default)]
pub(crate) struct Shortcuts {
    pub(crate) expanded: bool,
    picker: Option<Picker>,
    reply: Option<Reply>,
}

struct Reply {
    job: Option<u64>,
    handle: String,
    text: String,
}

struct Picker {
    handoff: bool,
    handle: String,
    field: Entity<InputState>,
}

impl Bots {
    pub(crate) fn contacts(&self, folder: &Path) -> Vec<Contact> {
        if self.project != folder || self.store.blocked {
            return Vec::new();
        }
        self.store
            .bots
            .iter()
            .map(|b| {
                let p = &b.current.profile;
                Contact {
                    name: p.name.clone(),
                    handle: p.handle.clone(),
                    role: p.role.clone(),
                    look: p.look,
                }
            })
            .collect()
    }

    pub(crate) fn show_contact(
        &mut self,
        handle: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self
            .store
            .bots
            .iter()
            .position(|b| b.current.profile.handle == handle)
        {
            self.select(Target::Direct(id), window, cx);
            self.go(Page::Today, cx);
        } else {
            self.go(Page::Overview, cx);
        }
        cx.emit(BotEvent::Show);
    }

    fn request(
        &mut self,
        handle: &str,
        question: &str,
        owner: WeakEntity<ChatSession>,
        cx: &mut Context<Self>,
    ) -> Result<u64, &'static str> {
        let bot = self
            .store
            .bots
            .iter()
            .position(|b| b.current.profile.handle == handle)
            .ok_or("Bot indisponível.")?;
        if self.store.bots[bot].paused {
            return Err("Bot pausado. Retome antes de chamar.");
        }
        if self.jobs.iter().any(|j| j.involves(bot)) {
            return Err("Aguarde a tarefa atual terminar.");
        }
        let target = Target::Direct(bot);
        let posted_at = chrono::Utc::now().timestamp_millis();
        self.store.post(
            target,
            Post {
                author: None,
                former: None,
                time: posted_at,
                text: question.into(),
                outcome: None,
                from: None,
                session: None,
            },
        );
        self.enqueue(
            target,
            bot,
            question.to_owned(),
            Default::default(),
            None,
            Default::default(),
            false,
            cx,
        );
        if let Some(job) = self.jobs.last_mut() {
            job.requester = Some(owner);
            job.fresh = true;
            job.post_time = Some(posted_at);
        }
        Ok(self.sequence)
    }
}

impl ChatSession {
    pub(crate) fn library(&self, cx: &App) -> Option<Entity<Bots>> {
        let lib = self.bot_library.as_ref()?.upgrade()?;
        let bots = lib.read(cx);
        (bots.project == self.cwd && !bots.store.blocked && !bots.store.bots.is_empty())
            .then_some(lib)
    }

    pub(crate) fn ask_bot(&mut self, handle: &str, question: &str, cx: &mut Context<Self>) -> bool {
        let Some(lib) = self.library(cx) else {
            return false;
        };
        if self.bot_bar.reply.as_ref().is_some_and(|r| r.job.is_some()) {
            return false;
        }
        let owner = cx.weak_entity();
        let result = lib.update(cx, |b, cx| b.request(handle, question, owner, cx));
        let text = match result {
            Ok(_) => format!("{} · Acompanhar tarefa", super::view::first_line(question)),
            Err(msg) => msg.to_owned(),
        };
        self.bot_bar.reply = Some(Reply {
            job: result.ok(),
            handle: handle.to_owned(),
            text,
        });
        cx.notify();
        result.is_ok()
    }

    pub(crate) fn receive_bot_reply(&mut self, id: u64, text: &str, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.bot_bar.reply
            && r.job == Some(id)
        {
            r.text = text.to_owned();
            r.job = None;
            cx.notify();
        }
    }

    pub(crate) fn hand_to_bot(
        &mut self,
        _: &app::HandToBot,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_bot(true, w, cx);
    }

    fn pick_bot(&mut self, handoff: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lib) = self.library(cx) else {
            return;
        };
        let handle = lib.read(cx).store.bots[0].current.profile.handle.clone();
        let field = cx.new(|cx| {
            InputState::new(w, cx).placeholder(if handoff {
                "Objetivo"
            } else {
                "Faça uma pergunta"
            })
        });
        self.bot_bar.picker = Some(Picker {
            handoff,
            handle,
            field,
        });
        cx.notify();
    }

    fn confirm_bot(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lib) = self.library(cx) else {
            return;
        };
        let Some(pick) = self.bot_bar.picker.as_ref() else {
            return;
        };
        let text = pick.field.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let handle = pick.handle.clone();
        if pick.handoff {
            let title = self.model.shown_title().unwrap_or("Sessão").to_owned();
            let origin = self
                .head
                .as_ref()
                .and_then(|h| h.branch.as_deref())
                .map_or(title.clone(), |branch| format!("{title} · {branch}"));
            lib.update(cx, |bots, cx| {
                if let Some(i) = bots
                    .store
                    .bots
                    .iter()
                    .position(|b| b.current.profile.handle == handle)
                {
                    bots.select(Target::Direct(i), w, cx);
                    if let Some(id) =
                        bots.create_item(text, format!("Sessão de origem · {origin}"), cx)
                    {
                        bots.open_item(id, w, cx);
                        cx.emit(BotEvent::Show);
                    }
                }
            });
        } else if !self.ask_bot(&handle, &text, cx) {
            return;
        }
        self.bot_bar.picker = None;
        cx.notify();
    }

    pub(crate) fn bot_shortcuts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.bot_auxiliary.is_some() {
            return None;
        }
        let lib = self.library(cx)?;
        if !self.bot_bar.expanded && self.bot_bar.picker.is_none() && self.bot_bar.reply.is_none() {
            return None;
        }
        let compact = self.in_split || window.viewport_size().width < px(1150.);
        let links = h_flex()
            .h(px(45.))
            .gap(px(8.))
            .px(px(if compact { 10. } else { 24. }))
            .border_b_1()
            .border_color(a::borda(cx))
            .when(!compact, |v| {
                v.child(ui::glyph(Lucide::Sparkles, 14., ui::tx3(cx)))
                    .child(super::view::note("Bots em qualquer sessão", cx))
                    .child(
                        ui::btn(
                            "shortcut-palette",
                            None,
                            if cfg!(target_os = "macos") {
                                "⌘ ⇧ P   Paleta"
                            } else {
                                "Ctrl ⇧ P   Paleta"
                            },
                            Kind::Plain,
                            true,
                            cx,
                        )
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(app::OpenPalette), cx)),
                    )
            })
            .child(
                ui::btn(
                    "shortcut-ask",
                    Some(Lucide::AtSign),
                    if compact { "Chamar" } else { "Chamar um bot" },
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, w, cx| this.pick_bot(false, w, cx))),
            )
            .child(
                ui::btn(
                    "shortcut-hand",
                    None,
                    if compact {
                        "Passar"
                    } else if cfg!(target_os = "macos") {
                        "⌘ ⇧ H   Passar a sessão"
                    } else {
                        "Ctrl ⇧ H   Passar a sessão"
                    },
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, w, cx| this.pick_bot(true, w, cx))),
            )
            .child(
                ui::btn(
                    "shortcut-menu",
                    Some(Lucide::Ellipsis),
                    if compact { "" } else { "Menu do bot" },
                    Kind::Plain,
                    true,
                    cx,
                )
                .aria_label("Menu do bot")
                .on_click(cx.listener(|this, _, w, cx| {
                    if let Some(lib) = this.library(cx) {
                        lib.update(cx, |bots, cx| bots.show_contact("", w, cx));
                    }
                })),
            );
        let mut bar = v_flex()
            .flex_none()
            .when(self.bot_bar.expanded, |v| v.child(links));
        if let Some(pick) = &self.bot_bar.picker {
            let contacts = lib.read(cx).contacts(&self.cwd);
            let hand = pick.handoff;
            let mut choices = h_flex().gap(px(6.)).flex_wrap();
            for (i, bot) in contacts.into_iter().enumerate() {
                let active = pick.handle == bot.handle;
                let face = lib.update(cx, |bots, _| bots.thumbs.get(bot.look, window));
                choices = choices.child(
                    super::view::control(("bot-destination", i), cx)
                        .when(active, |v| {
                            v.bg(a::vidro_forte(cx))
                                .border_1()
                                .border_color(a::borda_forte(cx))
                        })
                        .child(img(face).size(px(24.)))
                        .child(bot.name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = &mut this.bot_bar.picker {
                                p.handle = bot.handle.clone();
                                cx.notify();
                            }
                        })),
                );
            }
            let form=v_flex().id("session-bot-form").max_h(px(285.)).overflow_y_scroll().mx(px(24.)).my(px(10.)).p(px(16.)).gap(px(10.)).rounded(px(12.)).border_1().border_color(a::borda(cx))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(if hand{"Passar esta sessão para um bot"}else{"Chamar um bot"}))
                .child(choices).child(Input::new(&pick.field))
                .child(super::view::note(if hand{"Cria um item com o objetivo, o título e a branch. A sessão continua aberta com você."}else{"O bot recebe só a pergunta e trabalha no projeto com as permissões configuradas."},cx))
                .child(h_flex().justify_end().gap(px(8.))
                    .child(ui::btn("cancel-pick",None,"Cancelar",Kind::Plain,true,cx).on_click(cx.listener(|this,_,_,cx|{this.bot_bar.picker=None;cx.notify();})))
                    .child(ui::btn("confirm-pick",Some(Lucide::ArrowRight),if hand{"Criar item"}else{"Perguntar"},Kind::Primary,true,cx)
                        .on_click(cx.listener(|this,_,w,cx|this.confirm_bot(w,cx)))));
            bar = bar.child(motion::rise("session-choose", 0, form));
        }
        if let Some(reply) = &self.bot_bar.reply {
            let handle = reply.handle.clone();
            let message = h_flex()
                .gap(px(10.))
                .mx(px(24.))
                .my(px(8.))
                .p(px(12.))
                .bg(a::noite_2(cx))
                .rounded(px(12.))
                .border_1()
                .border_color(a::borda_forte(cx))
                .child(
                    ui::btn(
                        "bot-reply-open",
                        Some(Lucide::Bot),
                        &format!("@{handle}"),
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some(lib) = this.library(cx) {
                            lib.update(cx, |b, cx| b.show_contact(&handle, w, cx));
                        }
                    })),
                )
                .child(
                    div()
                        .id("bot-answer")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(104.))
                        .overflow_y_scroll()
                        .text_size(fonts::ui(cx, 13.))
                        .child(reply.text.clone()),
                )
                .child(
                    ui::btn("dismiss-reply", Some(Lucide::X), "", Kind::Ghost, true, cx)
                        .aria_label("Fechar resposta")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.bot_bar.reply = None;
                            cx.notify();
                        })),
                );
            bar = bar.child(motion::rise("session-answer", 0, message));
        }
        Some(bar.into_any_element())
    }
}
