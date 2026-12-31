//! 01 · Primeiro contato (`#entrada`): the Bots area with no bot yet.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;

use super::cards::{push_button, serif};
use super::constellation::empty_cross;
use super::i18n;
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

/// How many ready-made roles the template gallery (`#modelos`) offers.
const TEMPLATES: usize = super::templates::catalog::TEMPLATES.len();

impl Bots {
    pub(super) fn welcome_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let _ = window;
        let l = self.language;
        let this = cx.entity();
        let sky = empty_cross(
            move |_, cx| {
                this.update(cx, |b, cx| b.go(Page::Templates, cx));
            },
            cx,
        );
        let choice = |index: usize,
                      icon: Lucide,
                      title: &'static str,
                      text: String,
                      button: (&'static str, Option<Lucide>, bool),
                      go: fn(&mut Bots, &mut Window, &mut Context<Bots>),
                      cx: &mut Context<Self>| {
            let hover = a::noite_2(cx);
            let hover_border = a::borda_forte(cx).opacity(1.);
            let card = v_flex()
                .id(("start", index))
                .min_w_0()
                .flex_1()
                .p(px(18.))
                .gap(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_color(a::borda_forte(cx).opacity(0.8))
                .bg(a::noite(cx))
                .cursor_pointer()
                .hover(move |s| s.bg(hover).border_color(hover_border))
                .child(
                    div()
                        .size(px(32.))
                        .mb(px(4.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(a::vidro(cx))
                        .text_color(a::tinta_2(cx))
                        .child(Icon::new(icon).size(px(17.))),
                )
                .child(
                    div()
                        .text_size(fonts::ui(cx, 14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(fonts::ui(cx, 13.))
                        .line_height(relative(1.55))
                        .text_color(a::nevoa(cx))
                        .child(text),
                )
                .child(
                    push_button(
                        ("start-button", index),
                        None,
                        button.0,
                        button.1,
                        button.2,
                        true,
                        cx,
                    )
                    .self_start(),
                )
                .on_click(cx.listener(move |this, _, w, cx| go(this, w, cx)));
            motion::rise(("start-rise", index), index, card)
        };
        let choices = h_flex()
            .w_full()
            .max_w(px(960.))
            .gap(px(14.))
            .items_stretch()
            .child(choice(
                0,
                Lucide::Layers,
                i18n::t(l, i18n::USE_TEMPLATE),
                match l {
                    wai_settings::UiLanguage::Portuguese => format!(
                        "{TEMPLATES} funções prontas, como revisar PRs ou investigar falhas na CI. Você escolhe o que ativar."
                    ),
                    wai_settings::UiLanguage::English => format!(
                        "{TEMPLATES} ready-made roles, like reviewing PRs or investigating CI failures. You choose what to enable."
                    ),
                },
                (i18n::t(l, i18n::VIEW_TEMPLATES), Some(Lucide::ArrowRight), true),
                |this, _, cx| this.go(Page::Templates, cx),
                cx,
            ))
            .child(choice(
                1,
                Lucide::Sparkles,
                i18n::t(l, i18n::START_SCRATCH),
                i18n::t(l, i18n::START_SCRATCH_DESC).into(),
                (i18n::t(l, i18n::CREATE_BOT), None, false),
                |this, w, cx| this.begin_hire(None, w, cx),
                cx,
            ))
            .child(choice(
                2,
                Lucide::Download,
                i18n::t(l, i18n::IMPORT),
                i18n::t(l, i18n::IMPORT_DESC).into(),
                (i18n::t(l, i18n::IMPORT_ELLIPSIS), None, false),
                |this, w, cx| this.import_profile(w, cx),
                cx,
            ));
        let principle = |icon: Lucide, title: &'static str, text: &'static str, cx: &App| {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(10.))
                .items_start()
                .child(
                    Icon::new(icon)
                        .size(px(16.))
                        .mt(px(2.))
                        .text_color(a::nevoa_2(cx)),
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            div()
                                .mb(px(2.))
                                .text_size(fonts::ui(cx, 13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(fonts::ui(cx, 12.))
                                .line_height(relative(1.5))
                                .text_color(a::nevoa_2(cx))
                                .child(text),
                        ),
                )
        };
        let principles = h_flex()
            .w_full()
            .max_w(px(960.))
            .mt(px(18.))
            .pt(px(24.))
            .gap(px(22.))
            .items_start()
            .border_t_1()
            .border_color(a::borda(cx))
            .child(principle(
                Lucide::Brain,
                i18n::t(l, i18n::PRINCIPLE_MEM_TITLE),
                i18n::t(l, i18n::PRINCIPLE_MEM_DESC),
                cx,
            ))
            .child(principle(
                Lucide::CalendarClock,
                i18n::t(l, i18n::PRINCIPLE_AUTO_TITLE),
                i18n::t(l, i18n::PRINCIPLE_AUTO_DESC),
                cx,
            ))
            .child(principle(
                Lucide::GitBranch,
                i18n::t(l, i18n::PRINCIPLE_WT_TITLE),
                i18n::t(l, i18n::PRINCIPLE_WT_DESC),
                cx,
            ))
            .child(principle(
                Lucide::Hand,
                i18n::t(l, i18n::PRINCIPLE_DECIDE_TITLE),
                i18n::t(l, i18n::PRINCIPLE_DECIDE_DESC),
                cx,
            ));
        v_flex()
            .id("welcome-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .px(px(56.))
            .pt(px(20.))
            .pb(px(36.))
            .child(sky)
            .child(
                div()
                    .mt(px(6.))
                    .mb(px(12.))
                    .font_family(serif(cx))
                    .italic()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(a::nevoa_2(cx))
                    .child(i18n::t(l, i18n::SKY_EMPTY)),
            )
            .child(
                div()
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 44.))
                    .line_height(relative(1.05))
                    .text_center()
                    .child(i18n::t(l, i18n::WELCOME_TITLE)),
            )
            .child(
                div()
                    .max_w(px(600.))
                    .mt(px(12.))
                    .mb(px(16.))
                    .text_size(fonts::ui(cx, 15.))
                    .line_height(relative(1.6))
                    .text_center()
                    .text_color(a::nevoa(cx))
                    .child(i18n::t(l, i18n::WELCOME_SUBTITLE)),
            )
            .child(choices)
            .child(principles)
            .child(
                div()
                    .mt(px(26.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(i18n::t(l, i18n::WELCOME_FOOTNOTE)),
            )
            .into_any_element()
    }
}
