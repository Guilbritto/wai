//! The focused bot beside the conversation (V4 `.profilePanel`): its portrait, the room's
//! participants and its latest tasks.
use std::ops::Range;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::model::Target;
use super::view::{control, first_line, glyph, icon_button, link_row, mood_color, note, when};
use super::{BotEvent, Bots, Overlay, Page};
use crate::{appearance::fonts, aurora as a};

/// A section of the panel: a hairline above, the title and a control at its right.
fn section(title: String, trailing: Option<AnyElement>, cx: &App) -> Div {
    v_flex()
        .flex_none()
        .border_t_1()
        .border_color(a::borda(cx))
        .pt(px(12.))
        .pb(px(13.))
        .child(
            h_flex()
                .min_h(px(25.))
                .mb(px(8.))
                .justify_between()
                .text_size(fonts::ui(cx, 13.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .children(trailing),
        )
}

impl Bots {
    /// A participant (`.memberLine`): picking one keeps the panel on it until "Seguir tarefa".
    fn member_line(&mut self, i: usize, window: &mut Window, cx: &Context<Self>) -> Stateful<Div> {
        let mood = self.mood(i, cx);
        let p = &self.store.bots[i].current.profile;
        let (look, name) = (p.look, p.name.clone());
        let current = i == self.focus;
        let face = self.thumbs.get_mood(look, mood, window);
        control(("member-line", i), cx)
            .w_full()
            .h(px(46.))
            .gap(px(9.))
            .text_size(fonts::ui(cx, 13.))
            .aria_label(format!("Ver o perfil de {name}"))
            .aria_selected(current)
            .when(current, |v| v.bg(a::vidro_forte(cx)))
            .child(img(face).size(px(32.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                note(mood.label(), cx)
                    .flex_none()
                    .text_color(mood_color(mood, cx)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focus = i;
                this.nav.pinned = true;
                cx.notify();
            }))
    }

    pub(super) fn inspector(
        &self,
        width: f32,
        height: f32,
        room: bool,
        drawer: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let i = self.focus;
        let bot = &self.store.bots[i];
        let p = &bot.current.profile;
        let mood = self.mood(i, cx);
        let pinned = self.nav.pinned;
        let paused = bot.paused;
        let header = h_flex()
            .min_h(px(25.))
            .flex_none()
            .gap(px(5.))
            .text_size(fonts::ui(cx, 13.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(if pinned {
                "Perfil"
            } else {
                "Em foco"
            }))
            .child(div().flex_1())
            .when(pinned, |v| {
                v.child(
                    control("follow-task", cx)
                        .h(px(24.))
                        .px(px(9.))
                        .child("Seguir tarefa")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.nav.pinned = false;
                            if let Some(j) = this.jobs.iter().find(|j| j.target == this.target) {
                                this.focus = j.bot;
                            }
                            cx.notify();
                        })),
                )
            })
            .when(drawer, |v| {
                v.child(icon_button(
                    "close-profile",
                    "Fechar perfil",
                    Lucide::X,
                    cx,
                    |this, _, cx| {
                        this.nav.overlay = Overlay::None;
                        cx.notify();
                    },
                ))
            });
        let figure = (height * 0.22).min((width - 34.) * 0.88).clamp(114., 215.);
        let look = control("inspector-look", cx)
            .border_1()
            .border_color(a::borda_forte(cx))
            .px(px(9.))
            .child(glyph(Lucide::SlidersHorizontal, 14., cx))
            .child("Aparência")
            .on_click(cx.listener(move |this, _, w, cx| {
                this.nav.overlay = Overlay::None;
                this.profile(Some(i), w, cx);
            }));
        let spot = v_flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .pt(px(4.))
            .pb(px(21.))
            .child(
                div()
                    .size(px(figure))
                    .flex_none()
                    .child(self.portrait.clone()),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .font_family(super::cards::serif(cx))
                    .text_size(fonts::ui(cx, 34.))
                    .line_height(fonts::ui(cx, 38.))
                    .child(p.name.clone()),
            )
            .child(
                note(format!("@{} · #{:04}", p.handle, i + 1), cx)
                    .max_w_full()
                    .truncate(),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(mood_color(mood, cx))
                    .child(mood.label()),
            )
            .child(
                div()
                    .max_w(px(245.))
                    .mt(px(3.))
                    .mb(px(10.))
                    .text_center()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(a::nevoa(cx))
                    .child(p.role.clone()),
            )
            .child(
                h_flex()
                    .gap(px(4.))
                    .child(look)
                    .when(room, |v| {
                        v.child(icon_button(
                            "inspector-direct",
                            "Conversa individual",
                            Lucide::MessageSquare,
                            cx,
                            move |this, w, cx| this.select(Target::Direct(i), w, cx),
                        ))
                    })
                    .child(icon_button(
                        "inspector-pause",
                        if paused { "Retomar bot" } else { "Pausar bot" },
                        if paused { Lucide::Play } else { Lucide::Pause },
                        cx,
                        move |this, _, cx| {
                            this.toggle_pause(i, cx);
                        },
                    )),
            );
        let members = match self.target {
            Target::Group(g) if room => {
                let ids = self.store.groups[g].members.clone();
                let count = ids.len();
                let invite = icon_button(
                    "inspector-invite",
                    "Adicionar bot",
                    Lucide::UserPlus,
                    cx,
                    move |this, w, cx| {
                        this.nav.overlay = Overlay::None;
                        this.room(Some(g), w, cx);
                    },
                );
                let list = uniform_list(
                    "inspector-members",
                    count,
                    cx.processor(move |this, range: Range<usize>, window, cx| {
                        range
                            .map(|row| this.member_line(ids[row], window, cx))
                            .collect()
                    }),
                )
                .h(px((count as f32 * 46.).min(190.)))
                .w_full();
                Some(
                    section(
                        format!("Participantes · {count}"),
                        Some(invite.into_any_element()),
                        cx,
                    )
                    .child(list),
                )
            }
            _ => None,
        };
        let history = control("inspector-history", cx)
            .h(px(24.))
            .px(px(9.))
            .gap(px(4.))
            .child("Hoje")
            .child(glyph(Lucide::ChevronRight, 13., cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focus = i;
                this.go(Page::Today, cx);
            }));
        let mut activity = section("Atividade".into(), Some(history.into_any_element()), cx);
        let mut shown = 0;
        for j in self.jobs.iter().rev().filter(|j| j.involves(i)).take(6) {
            let title = j
                .case
                .as_ref()
                .map_or_else(|| first_line(&j.task), |c| c.name.clone());
            let state = if j.bot == i {
                self.job_state(j, cx)
            } else {
                "Na fila"
            };
            let place = match j.target {
                Target::Direct(b) => &self.store.bots[b].current.profile.name,
                Target::Group(g) => &self.store.groups[g].name,
            };
            let (session, target) = (j.session.clone(), j.target);
            activity = activity.child(
                link_row(
                    ("inspector-job", j.id as usize),
                    title,
                    format!("{place} · {state}"),
                    cx,
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.nav.overlay = Overlay::None;
                    match &session {
                        Some(s) => cx.emit(BotEvent::Inspect(s.clone())),
                        None => this.select(target, w, cx),
                    }
                })),
            );
            shown += 1;
        }
        for (k, r) in bot.receipts.iter().take(6 - shown).enumerate() {
            let source = self.source.get(&(i, r.finished)).and_then(|s| s.upgrade());
            let saved = r.session.clone();
            activity = activity.child(
                link_row(
                    ("inspector-receipt", k),
                    r.label.clone(),
                    format!("{} · {}", r.outcome.label(), when(r.finished)),
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nav.overlay = Overlay::None;
                    match (&source, &saved) {
                        (Some(s), _) => cx.emit(BotEvent::Inspect(s.clone())),
                        (None, Some(saved)) => cx.emit(BotEvent::OpenSession(saved.clone())),
                        (None, None) => {
                            this.focus = i;
                            this.go(Page::Activity, cx);
                        }
                    }
                })),
            );
            shown += 1;
        }
        if shown == 0 {
            activity = activity.child(note("Nenhuma tarefa neste projeto.", cx).px(px(8.)));
        }
        v_flex()
            .id(if drawer {
                "inspector-drawer"
            } else {
                "inspector"
            })
            .flex_none()
            .w(px(width))
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(17.))
            .py(px(15.))
            .bg(a::glass(cx))
            .border_l_1()
            .border_color(a::borda(cx))
            .child(header)
            .child(spot)
            .children(members)
            .child(activity)
    }
}
