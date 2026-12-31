//! The frame of a bot's own pages (`.bh` + `.tabs` in WAI-V4.html): the bot's header and the
//! tabs Hoje, Conversas, Automações, Atividade, Memória, Ferramentas, Ajustes. Each tab page draws
//! only its body and wraps it with `bot_frame`.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::Mood;
use super::i18n;
use super::model::Target;
use super::view::{first_line, glyph};
use super::{Bots, Overlay, Page};
use crate::{appearance::fonts, aurora as a};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BotTab {
    Today,
    Chat,
    Automations,
    Activity,
    Memory,
    Tools,
    Settings,
}

impl BotTab {
    pub(super) const ALL: [BotTab; 7] = [
        BotTab::Today,
        BotTab::Chat,
        BotTab::Automations,
        BotTab::Activity,
        BotTab::Memory,
        BotTab::Tools,
        BotTab::Settings,
    ];
}

impl Bots {
    pub(super) fn toggle_pause(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.store.bots.len() {
            return;
        }
        let pausing = !self.store.bots[i].paused;
        // Flip paused BEFORE cancelling so pump_queue cannot launch a queued job mid-pause.
        self.store.bots[i].paused = pausing;
        if pausing {
            let doomed: Vec<u64> = self
                .jobs
                .iter()
                .filter(|j| {
                    j.bot == i
                        || matches!(j.target, Target::Group(g) if self.store.groups.get(g).is_some_and(|gr| gr.members.iter().all(|&m| m == i)))
                })
                .map(|j| j.id)
                .collect();
            for id in doomed {
                self.cancel_no_pump(id, cx);
            }
            self.pump_queue(cx);
        } else {
            self.pump_queue(cx);
        }
        self.changed(cx);
    }

    /// Opens a tab of the focused bot.
    pub(super) fn open_tab(&mut self, tab: BotTab, window: &mut Window, cx: &mut Context<Self>) {
        match tab {
            BotTab::Chat => self.select(Target::Direct(self.focus), window, cx),
            BotTab::Today => self.go(Page::Today, cx),
            BotTab::Automations => self.go(Page::Automations, cx),
            BotTab::Activity => self.go(Page::Activity, cx),
            BotTab::Memory => self.go(Page::Memory, cx),
            BotTab::Tools => self.go(Page::Tools, cx),
            BotTab::Settings => self.go(Page::Settings, cx),
        }
    }

    /// The bot's header and tabs above `body`: `.bh` and `.tabs` of WAI-V4.html.
    pub(super) fn bot_frame(
        &mut self,
        tab: BotTab,
        body: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.store.bots.get(self.focus).is_none() {
            return body;
        }
        let i = self.focus;
        let mood = self.mood(i, cx);
        let bot = &self.store.bots[i];
        let (profile, paused) = (bot.current.profile.clone(), bot.paused);
        let ring = a::borda_forte(cx);
        let face = super::avatar::with_seal(
            super::avatar::live("bot-head-face", 60., profile.look, mood, false, window, cx),
            60.,
            mood,
            a::noite(cx),
            cx,
        );
        let live = self.live_line(i, mood, cx);
        let lang = self.language;
        let material = i18n::t(
            lang,
            if profile.look.satin {
                i18n::MAT_SATIN
            } else {
                i18n::MAT_GLASS
            },
        );
        let name_row = h_flex()
            .items_baseline()
            .child(
                div()
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 32.))
                    .line_height(relative(1.05))
                    .text_color(a::tinta(cx))
                    .child(profile.name.clone()),
            )
            .child(
                div()
                    .ml(px(10.))
                    .font_family(fonts::chat_code_family(cx))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(format!("@{}", profile.handle)),
            )
            .child(
                h_flex()
                    .ml(px(12.))
                    .gap(px(6.))
                    .text_size(fonts::ui(cx, 12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(a::nevoa(cx))
                    .child(glyph(Lucide::SlidersHorizontal, 13., cx).text_color(a::nevoa_2(cx)))
                    .child(material),
            );
        let identity = first_line(&profile.instructions);
        let buttons = h_flex()
            .gap(px(6.))
            .child(
                bh_button("bot-ask", cx)
                    .child(glyph(Lucide::MessageSquare, 13., cx).text_color(a::tinta(cx)))
                    .child(match lang {
                        wai_settings::UiLanguage::Portuguese => {
                            format!("Perguntar ao {}", profile.name)
                        }
                        wai_settings::UiLanguage::English => format!("Ask {}", profile.name),
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.open_tab(BotTab::Chat, w, cx))),
            )
            .child(
                bh_button("bot-pause", cx)
                    .when(paused, |v| {
                        v.bg(a::boreal(cx)).border_color(transparent_black())
                    })
                    .child(
                        glyph(if paused { Lucide::Play } else { Lucide::Pause }, 13., cx)
                            .text_color(a::tinta(cx)),
                    )
                    .child(i18n::t(
                        lang,
                        if paused { i18n::RESUME } else { i18n::PAUSE },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_pause(i, cx);
                    })),
            )
            .child(
                bh_button("bot-more", cx)
                    .w(px(26.))
                    .px_0()
                    .aria_label(i18n::t(lang, i18n::MORE))
                    .aria_expanded(self.nav.overlay == Overlay::Tools)
                    .child(glyph(Lucide::Ellipsis, 15., cx).text_color(a::tinta(cx)))
                    .on_click(
                        cx.listener(|this, _, _, cx| this.toggle_overlay(Overlay::Tools, cx)),
                    ),
            );
        let spent = self.spent_this_week(i);
        let agent = profile
            .agent
            .clone()
            .unwrap_or_else(|| i18n::t(lang, i18n::DEFAULT_AGENT).into());
        let engine = match &profile.model {
            Some(model) => format!("{agent} · {model}"),
            None => agent,
        };
        let chip = |icon: AnyElement, text: String| {
            h_flex()
                .h(px(20.))
                .px(px(6.5))
                .gap(px(4.))
                .flex_none()
                .rounded(px(6.))
                .border_1()
                .border_color(ring)
                .text_size(fonts::ui(cx, 11.))
                .text_color(a::tinta_2(cx))
                .child(icon)
                .child(text)
        };
        let budget_text = match (lang, profile.budget) {
            (wai_settings::UiLanguage::Portuguese, Some(limit)) => {
                format!("{} de US$ {limit}", i18n::money(lang, spent))
            }
            (wai_settings::UiLanguage::English, Some(limit)) => {
                format!("{} of ${limit}", i18n::money(lang, spent))
            }
            (wai_settings::UiLanguage::Portuguese, None) => {
                format!("{} na semana", i18n::money(lang, spent))
            }
            (wai_settings::UiLanguage::English, None) => {
                format!("{} this week", i18n::money(lang, spent))
            }
        };
        let fraction = profile
            .budget
            .filter(|l| *l > 0)
            .map_or(0., |l| (spent / l as f64) as f32);
        let chips = h_flex()
            .gap(px(6.))
            .child(chip(glyph(Lucide::Cpu, 12., cx).into_any_element(), engine))
            .child(chip(
                glyph(Lucide::ShieldCheck, 12., cx).into_any_element(),
                i18n::autonomy_label(lang, profile.autonomy).into(),
            ))
            .when(profile.budget.is_some() || spent > 0., |v| {
                v.child(
                    chip(budget_ring(fraction, 12., 2., cx), budget_text)
                        .id("bot-budget")
                        .tooltip(move |w, cx| {
                            Tooltip::new(i18n::t(lang, i18n::WEEKLY_BUDGET)).build(w, cx)
                        }),
                )
            });
        let header = v_flex()
            .flex_none()
            .px(px(28.))
            .pt(px(20.))
            .bg(a::noite(cx))
            .border_b_1()
            .border_color(a::borda(cx))
            .child(
                h_flex()
                    .gap(px(18.))
                    .items_center()
                    .child(face)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(name_row)
                            .child(
                                div()
                                    .mt(px(4.))
                                    .truncate()
                                    .line_height(px(17.))
                                    .text_size(fonts::ui(cx, 13.))
                                    .text_color(a::nevoa(cx))
                                    .child(identity),
                            )
                            .child(live),
                    )
                    .child(
                        v_flex()
                            .flex_none()
                            .items_end()
                            .gap(px(10.))
                            .child(buttons)
                            .child(chips),
                    ),
            )
            .child(self.tab_strip(tab, cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(v_flex().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    /// `.tabs`: the seven tabs with their counts, the open one underlined.
    fn tab_strip(&self, tab: BotTab, cx: &Context<Self>) -> Div {
        let i = self.focus;
        let pending = self
            .jobs
            .iter()
            .filter(|j| j.bot == i && j.needs_you(cx))
            .count();
        let talks = 1 + self
            .store
            .groups
            .iter()
            .filter(|g| !g.collection && g.members.contains(&i))
            .count();
        let routines = self.store.routines.iter().filter(|r| r.bot == i).count();
        let count = |t: BotTab| match t {
            BotTab::Today => (pending, true),
            BotTab::Chat => (talks, false),
            BotTab::Automations => (routines, false),
            _ => (0, false),
        };
        h_flex()
            .mt(px(14.))
            .gap(px(2.))
            .children(BotTab::ALL.into_iter().map(|t| {
                let cx_ink = a::tinta(cx);
                let on = t == tab;
                let (n, hot) = count(t);
                plain(("bot-tab", t as usize), cx)
                    .h(px(36.))
                    .px(px(10.))
                    .gap(px(7.))
                    .rounded_none()
                    .mb(px(-1.))
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::MEDIUM)
                    .border_b(px(1.5))
                    .border_color(if on {
                        a::tinta(cx)
                    } else {
                        transparent_black()
                    })
                    .text_color(if on { a::tinta(cx) } else { a::nevoa_2(cx) })
                    .hover(move |s| s.text_color(cx_ink))
                    .child(i18n::bot_tab(self.language, t))
                    .when(n > 0, |v| {
                        v.child(
                            div()
                                .px(px(5.))
                                .rounded(px(5.))
                                .text_size(fonts::ui(cx, 11.))
                                .font_weight(FontWeight::NORMAL)
                                .line_height(px(17.))
                                .bg(if hot {
                                    a::brasa(cx).opacity(0.14)
                                } else {
                                    a::vidro(cx)
                                })
                                .text_color(if hot {
                                    a::brasa_text(cx)
                                } else {
                                    a::nevoa_2(cx)
                                })
                                .child(n.to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.open_tab(t, w, cx)))
            }))
    }

    /// `.live`: what the bot is doing now.
    fn live_line(&self, bot: usize, mood: Mood, cx: &App) -> Div {
        let lang = self.language;
        let now_prefix = i18n::t(lang, ("Agora", "Now"));
        let task = self
            .jobs
            .iter()
            .find(|j| j.bot == bot)
            .map(|j| first_line(&j.task));
        let (icon, text, color) = match (mood, task) {
            (Mood::Setup, _) => (
                Lucide::LoaderCircle,
                i18n::t(
                    lang,
                    (
                        "Em configuração · primeira conversa",
                        "Setting up · first chat",
                    ),
                )
                .into(),
                a::nevoa(cx),
            ),
            (Mood::Ask, Some(task)) => (
                Lucide::Hand,
                format!(
                    "{now_prefix}: {} · {task}",
                    i18n::t(lang, ("esperando sua aprovação", "awaiting your approval"))
                ),
                a::brasa_text(cx),
            ),
            (Mood::Ask, None) => (
                Lucide::Hand,
                format!(
                    "{now_prefix}: {}",
                    i18n::mood_label(lang, Mood::Ask).to_lowercase()
                ),
                a::brasa_text(cx),
            ),
            (Mood::Work, Some(task)) => (
                Lucide::LoaderCircle,
                format!(
                    "{now_prefix}: {} · {task}",
                    i18n::mood_label(lang, Mood::Work).to_lowercase()
                ),
                a::tinta_2(cx),
            ),
            (Mood::Pause, _) => (
                Lucide::Pause,
                format!(
                    "{now_prefix}: {}",
                    i18n::mood_label(lang, Mood::Pause).to_lowercase()
                ),
                a::tinta_2(cx),
            ),
            (Mood::Error, _) => (
                Lucide::TriangleAlert,
                format!(
                    "{now_prefix}: {}",
                    i18n::t(lang, ("a última tarefa falhou", "last task failed"))
                ),
                a::erro(cx),
            ),
            (m, _) => (
                Lucide::Moon,
                format!("{now_prefix}: {}", i18n::mood_label(lang, m).to_lowercase()),
                a::tinta_2(cx),
            ),
        };
        let dim = !matches!(mood, Mood::Ask | Mood::Error | Mood::Work);
        h_flex()
            .mt(px(6.))
            .gap(px(7.))
            .line_height(px(16.))
            .text_size(fonts::ui(cx, 12.))
            .text_color(color)
            .child(glyph(icon, 13., cx).text_color(if dim { a::nevoa_2(cx) } else { color }))
            .child(div().truncate().child(text))
    }

    /// What the bot's finished runs cost in the last seven days, in US dollars.
    pub(super) fn spent_this_week(&self, bot: usize) -> f64 {
        let min_day = super::model::today_day() - 6;
        self.store.bots[bot].spent_since_day(min_day)
    }
}

/// The prototype's `--serif`: New York, loaded once with italic; elsewhere Georgia.
pub(super) fn serif(cx: &App) -> SharedString {
    super::cards::serif(cx).into()
}

/// A focusable button without a hover style, for the caller to give its own.
fn plain(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let ring = a::boreal(cx);
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .focus_visible(move |s| s.bg(ring.opacity(0.26)))
}

/// `.btn.sm`: a 26 px button of the bot header.
fn bh_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let hover = a::vidro_forte(cx);
    plain(id, cx)
        .h(px(26.))
        .px(px(9.))
        .gap(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(a::borda_forte(cx))
        .bg(a::vidro(cx))
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(a::tinta(cx))
        .hover(move |s| s.bg(hover))
}

/// `ring(p, s, w)`: a progress ring, a track under an arc from the top, clockwise.
pub(super) fn budget_ring(fraction: f32, size: f32, width: f32, cx: &App) -> AnyElement {
    crate::campo::progress_ring(fraction, size, width, a::tinta_2(cx), cx)
}
