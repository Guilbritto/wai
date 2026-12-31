//! Project roster, shared by the full-height sidebar and its narrow-window drawer.
use std::collections::HashSet;
use std::ops::Range;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Sizable as _, h_flex, input::Input, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::Mood;
use super::i18n;
use super::model::{Target, builtins};
use super::view::{
    action, card, control, glyph, heading, icon_button, mood_color, note, status_in,
};
use super::{Bots, Overlay, Page};
use crate::{appearance::fonts, aurora as a};

impl Bots {
    pub(super) fn stack(&mut self, g: usize, large: bool, window: &mut Window, cx: &App) -> Div {
        let size = if large { 33. } else { 25. };
        let step = if large { 20. } else { 14. };
        let members = &self.store.groups[g].members;
        let width = size + step * (members.len().clamp(1, 3) - 1) as f32;
        let mut stack = div().relative().w(px(width)).h(px(size)).flex_none();
        for (idx, &bot) in members.iter().take(3).enumerate() {
            let look = self.store.bots[bot].current.profile.look;
            let mood = self.mood(bot, cx);
            let face = self.thumbs.get_mood(look, mood, window);
            stack = stack.child(
                img(face)
                    .absolute()
                    .left(px(step * idx as f32))
                    .size(px(size)),
            );
        }
        stack
    }

    fn list_header(&self, groups: bool, count: usize, attention: usize, cx: &Context<Self>) -> Div {
        let folded = if groups {
            self.nav.folded_groups
        } else {
            self.nav.folded_bots
        };
        let label = if groups {
            i18n::t(self.language, i18n::NAV_GROUPS)
        } else {
            "Bots"
        };
        h_flex()
            .h(px(36.))
            .flex_none()
            .gap_1()
            .px(px(3.))
            .child(
                control(if groups { "fold-groups" } else { "fold-bots" }, cx)
                    .px(px(3.))
                    .gap(px(4.))
                    .aria_label(label)
                    .child(glyph(
                        if folded {
                            Lucide::ChevronRight
                        } else {
                            Lucide::ChevronDown
                        },
                        12.,
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(a::tinta(cx))
                            .child(label),
                    )
                    .child(
                        note(count.to_string(), cx)
                            .pl(px(3.))
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(a::nevoa(cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let flag = if groups {
                            &mut this.nav.folded_groups
                        } else {
                            &mut this.nav.folded_bots
                        };
                        *flag = !*flag;
                        cx.notify();
                    })),
            )
            .when(attention > 0, |v| {
                v.child(
                    control(
                        if groups {
                            "pending-groups"
                        } else {
                            "pending-bots"
                        },
                        cx,
                    )
                    .aria_label(i18n::t(self.language, i18n::SHOW_PENDING))
                    .h(px(22.))
                    .px(px(6.))
                    .gap_1()
                    .rounded(px(6.))
                    .text_color(a::brasa_text(cx))
                    .bg(a::brasa(cx).opacity(0.14))
                    .child(glyph(Lucide::Hand, 12., cx).text_color(a::brasa_text(cx)))
                    .child(attention.to_string())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nav.attention = !this.nav.attention;
                        this.nav.folded_bots = false;
                        this.nav.folded_groups = false;
                        cx.notify();
                    })),
                )
            })
            .child(div().flex_1())
            .child(icon_button(
                if groups { "add-group" } else { "add-bot" },
                i18n::t(
                    self.language,
                    if groups {
                        i18n::NEW_GROUP
                    } else {
                        i18n::NEW_BOT
                    },
                ),
                Lucide::Plus,
                cx,
                move |this, w, cx| {
                    this.nav.overlay = Overlay::None;
                    if groups {
                        this.room(None, w, cx);
                    } else {
                        this.begin_hire(None, w, cx);
                    }
                },
            ))
    }

    pub(super) fn library(&self, width: f32, height: f32, cx: &Context<Self>) -> Div {
        if self.page == Page::Inbox {
            return self.inbox_side(width, cx);
        }
        if self.store.bots.is_empty() {
            return self.library_empty(width, cx);
        }
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let needle = query.trim_start_matches(['@', '#']);
        let code = needle.parse::<usize>().ok().and_then(|v| v.checked_sub(1));
        let needs = |i| matches!(self.mood(i, cx), Mood::Ask | Mood::Error);
        let mut included = HashSet::new();
        let mut pending_groups = HashSet::new();
        let mut groups = Vec::new();
        for (i, g) in self.store.groups.iter().enumerate() {
            if !query.is_empty() && !g.name.to_lowercase().contains(&query) {
                continue;
            }
            if !query.is_empty() {
                included.extend(g.members.iter().copied());
            }
            let active = if g.collection {
                g.members.iter().copied().any(needs)
            } else {
                self.jobs
                    .iter()
                    .any(|j| j.target == Target::Group(i) && j.needs_you(cx))
            };
            if active {
                pending_groups.insert(i);
            }
            if active || !self.nav.attention {
                groups.push(i);
            }
        }
        let mut pending = 0;
        let bots = self
            .store
            .bots
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let p = &b.current.profile;
                if !needle.is_empty()
                    && code != Some(i)
                    && !included.contains(&i)
                    && !p.handle.contains(needle)
                    && !p.name.to_lowercase().contains(needle)
                    && !p.role.to_lowercase().contains(needle)
                {
                    return None;
                }
                if needs(i) {
                    pending += 1;
                } else if self.nav.attention {
                    return None;
                }
                Some(i)
            })
            .collect::<Vec<_>>();
        let inbox = self.pending(cx);
        let menu = |id: &'static str, label: &'static str, icon: Lucide, page: Page| {
            control(id, cx)
                .gap(px(9.))
                .h(px(33.))
                .text_size(fonts::ui(cx, 13.))
                .w_full()
                .px(px(9.))
                .text_color(a::tinta(cx))
                .child(glyph(icon, 16., cx))
                .child(label)
                .when(page == Page::Inbox && inbox > 0, |v| {
                    v.child(div().flex_1()).child(
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(5.))
                            .text_size(fonts::ui(cx, 11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .bg(a::brasa(cx).opacity(0.14))
                            .text_color(a::brasa_text(cx))
                            .child(inbox.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let count = groups.len();
        // The prototype's rows are 78 px on a roomy window, 54 otherwise.
        let lh = if height >= 854. { 78. } else { 54. };
        let chat = self.page == Page::Chat;
        let available = (height - if chat { 366. } else { 372. }).max(110.);
        let group_space = if self.nav.folded_groups {
            0.
        } else {
            (lh * count as f32).min((available * 0.45).max(lh * 2.))
        };
        let bot_space = if self.nav.folded_bots {
            0.
        } else {
            // The roster scrolls as a whole when it outgrows the window, so five bots always show.
            (lh * bots.len() as f32).min((available - group_space).max(lh * 5.))
        };
        let group_space = (available - bot_space).max(lh * 2.).min(count as f32 * lh);
        let title = if self.nav.attention {
            i18n::t(self.language, i18n::PENDING)
        } else {
            "Bots"
        };
        let search = h_flex()
            .gap(px(8.))
            .px(px(9.))
            .h(px(32.))
            .mx_1()
            .mb(px(7.))
            .rounded(px(9.))
            .border_1()
            .border_color(a::borda_forte(cx))
            .bg(a::vidro(cx))
            .child(glyph(Lucide::Search, 15., cx))
            .child(
                Input::new(&self.filter)
                    .appearance(false)
                    .small()
                    .flex_1()
                    .min_w_0(),
            )
            .when(!query.is_empty(), |v| {
                v.child(icon_button(
                    "clear-search",
                    i18n::t(self.language, i18n::CLEAR_SEARCH),
                    Lucide::X,
                    cx,
                    |this, w, cx| {
                        this.filter.update(cx, |s, cx| s.set_value("", w, cx));
                    },
                ))
            });
        let mut content = v_flex()
            .px(px(10.))
            .flex_none()
            .child(
                v_flex()
                    .pt(px(8.))
                    .pb(px(9.))
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .child(menu(
                        "overview",
                        i18n::t(self.language, i18n::NAV_OVERVIEW),
                        Lucide::Activity,
                        Page::Overview,
                    ))
                    .child(menu(
                        "inbox",
                        i18n::t(self.language, i18n::NAV_INBOX),
                        Lucide::Inbox,
                        Page::Inbox,
                    )),
            )
            .child(
                h_flex()
                    .h(px(48.))
                    .px(px(6.))
                    .justify_between()
                    .child(heading(title, cx).text_size(fonts::ui(cx, 20.)))
                    .when(self.nav.attention, |v| {
                        v.child(icon_button(
                            "reset-roster",
                            i18n::t(self.language, i18n::NAV_ALL_BOTS),
                            Lucide::X,
                            cx,
                            |this, _, cx| {
                                this.nav.attention = false;
                                cx.notify();
                            },
                        ))
                    }),
            )
            .child(search)
            .child(self.list_header(false, bots.len(), pending, cx));
        if bot_space > 0. {
            content = content.child(
                uniform_list(
                    "bot-library",
                    bots.len(),
                    cx.processor(move |this, range: Range<usize>, window, cx| {
                        range
                            .map(|row| {
                                // The list's stride is `lh`: 2 px of air under the row.
                                let cell = this.bot_cell(bots[row], lh, window, cx);
                                div().w_full().h(px(lh)).pb(px(2.)).child(cell)
                            })
                            .collect()
                    }),
                )
                .h(px(bot_space))
                .w_full(),
            );
        } else if bots.is_empty() && count == 0 {
            content = content.child(note(i18n::t(self.language, i18n::NO_RESULTS), cx).p_2());
        }
        content = content.child(
            div()
                .mt(px(12.))
                .border_t_1()
                .border_color(a::borda(cx))
                .child(self.list_header(true, count, pending_groups.len(), cx)),
        );
        if count > 0 && !self.nav.folded_groups {
            content = content.child(
                uniform_list(
                    "bot-groups",
                    count,
                    cx.processor(move |this, range: Range<usize>, window, cx| {
                        range
                            .map(|row| {
                                let i = groups[row];
                                this.group_row(i, lh, pending_groups.contains(&i), window, cx)
                            })
                            .collect()
                    }),
                )
                .h(px(group_space))
                .w_full(),
            );
        }
        let footer = |label: &'static str, icon: Lucide, page: Page| {
            control(label, cx)
                .text_color(a::tinta(cx))
                .child(glyph(icon, 15., cx))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let foot = h_flex()
            .flex_none()
            .justify_between()
            .h(px(51.))
            .px(px(10.))
            .child(footer(
                i18n::t(self.language, i18n::NAV_TEMPLATES),
                Lucide::MessagesSquare,
                Page::Templates,
            ))
            .child(footer(
                i18n::t(self.language, i18n::NAV_SCALE),
                Lucide::Layers,
                Page::Scale,
            ));
        self.side_shell(width, chat, content, foot, cx)
    }

    /// The sidebar's frame: the hide button above, the scrolling roster, the footer below.
    fn side_shell(&self, width: f32, chat: bool, body: Div, foot: Div, cx: &Context<Self>) -> Div {
        let on_drawer = self.nav.overlay == Overlay::Library;
        v_flex()
            .flex_none()
            .w(px(width))
            .h_full()
            .border_r_1()
            .border_color(a::borda(cx))
            .bg(a::glass(cx))
            .child(
                h_flex()
                    .h(px(if chat { 46. } else { 52. }))
                    .flex_none()
                    .justify_end()
                    .pr(px(8.))
                    .when(chat, |v| v.border_b_1().border_color(a::borda(cx)))
                    .child(icon_button(
                        "hide-library",
                        i18n::t(self.language, i18n::HIDE_LIBRARY),
                        Lucide::PanelLeft,
                        cx,
                        move |this, _, cx| {
                            if on_drawer {
                                this.nav.overlay = Overlay::None;
                            } else {
                                this.nav.hidden = true;
                            }
                            cx.notify();
                        },
                    )),
            )
            .child(
                v_flex()
                    .id("roster")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(foot.border_t_1().border_color(a::borda(cx)))
    }

    /// The sidebar with no bot yet (`sideEmpty`): the two links, a dashed card, "Novo bot" and import.
    fn library_empty(&self, width: f32, cx: &Context<Self>) -> Div {
        let link = |id: &'static str, label: &'static str, icon: Lucide, page: Page| {
            control(id, cx)
                .gap(px(9.))
                .h(px(30.))
                .w_full()
                .px(px(8.))
                .text_size(fonts::ui(cx, 13.))
                .text_color(a::tinta_2(cx))
                .child(glyph(icon, 16., cx))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        // The ghost: a template's face, drawn inside a one-row list that can reach the thumbnails.
        let look = builtins()
            .into_iter()
            .nth(3)
            .map(|b| b.current.profile.look);
        let (edge, dim) = (a::nevoa_2(cx).opacity(0.5), a::nevoa_2(cx));
        let (size_13, size_12) = (fonts::ui(cx, 13.), fonts::ui(cx, 12.));
        let card = uniform_list(
            "ghost-face",
            1,
            cx.processor(move |this, _: Range<usize>, window, _| {
                vec![
                    v_flex()
                        .mx(px(8.))
                        .my(px(10.))
                        .px(px(13.))
                        .py(px(20.))
                        .gap(px(8.))
                        .items_center()
                        .rounded(px(10.))
                        .border_1()
                        .border_dashed()
                        .border_color(edge)
                        .when_some(look, |v, look| {
                            v.child(
                                img(this.thumbs.get_mood(look, Mood::Idle, window)).size(px(40.)),
                            )
                        })
                        .child(
                            div()
                                .text_size(size_13)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(i18n::t(this.language, i18n::NO_BOT_YET)),
                        )
                        .child(
                            div()
                                .text_size(size_12)
                                .text_color(dim)
                                .text_center()
                                .line_height(px(18.))
                                .child(i18n::t(
                                    this.language,
                                    (
                                        "Seu primeiro bot aparece aqui, com o estado ao vivo.",
                                        "Your first bot appears here, with live status.",
                                    ),
                                )),
                        ),
                ]
            }),
        )
        .h(px(174.))
        .w_full();
        let content = v_flex()
            .px(px(8.))
            .pt(px(6.))
            .child(link(
                "overview",
                i18n::t(self.language, i18n::NAV_OVERVIEW),
                Lucide::Telescope,
                Page::Overview,
            ))
            .child(link(
                "inbox",
                i18n::t(self.language, i18n::NAV_INBOX),
                Lucide::Inbox,
                Page::Inbox,
            ))
            .child(
                div()
                    .pt(px(14.))
                    .pb(px(6.))
                    .px(px(8.))
                    .text_size(fonts::ui(cx, 11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(a::nevoa(cx))
                    .child("Bots"),
            )
            .child(
                if self.page == Page::Hire
                    && let Some(form) = &self.hiring
                {
                    let name = form.name(cx);
                    let look = form.face();
                    uniform_list(
                        "hire-ghost",
                        1,
                        cx.processor(move |this, _: Range<usize>, window, cx| {
                            let face = img(this.thumbs.get(look, window))
                                .size(px(30.))
                                .into_any_element();
                            vec![
                                v_flex()
                                    .child(
                                        h_flex()
                                            .rounded(px(8.))
                                            .gap(px(10.))
                                            .px(px(8.))
                                            .h(px(44.))
                                            .bg(a::vidro(cx))
                                            .child(super::avatar::with_seal(
                                                face,
                                                30.,
                                                Mood::Setup,
                                                a::glass(cx),
                                                cx,
                                            ))
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .child(div().truncate().child(name.clone()))
                                                    .child(
                                                        note(
                                                            i18n::t(
                                                                this.language,
                                                                i18n::SETTING_UP,
                                                            ),
                                                            cx,
                                                        )
                                                        .text_size(fonts::ui(cx, 11.)),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        note(
                                            match this.language {
                                                wai_settings::UiLanguage::Portuguese => format!(
                                                    "Assim {name} aparece na barra lateral."
                                                ),
                                                wai_settings::UiLanguage::English => {
                                                    format!("How {name} appears in the sidebar.")
                                                }
                                            },
                                            cx,
                                        )
                                        .p(px(8.)),
                                    ),
                            ]
                        }),
                    )
                    .h(px(118.))
                    .w_full()
                    .into_any_element()
                } else {
                    card.into_any_element()
                },
            );
        let foot = h_flex()
            .flex_none()
            .gap(px(6.))
            .p(px(10.))
            .child(
                action(
                    cx,
                    "new-bot",
                    i18n::t(self.language, i18n::NEW_BOT),
                    false,
                    |this, w, cx| this.begin_hire(None, w, cx),
                )
                .icon(Lucide::Plus)
                .small(),
            )
            .child(
                action(cx, "import-bot", "", false, |this, w, cx| {
                    this.import_profile(w, cx)
                })
                .icon(Lucide::Download)
                .small()
                .tooltip(i18n::t(self.language, i18n::IMPORT)),
            );
        self.side_shell(width, false, content, foot, cx)
    }

    fn roster_row(
        &self,
        target: Target,
        id: impl Into<ElementId>,
        lh: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let selected = match self.page {
            Page::Chat | Page::Edit => self.target == target,
            Page::Welcome
            | Page::Overview
            | Page::Scale
            | Page::Templates
            | Page::Hire
            | Page::States
            | Page::Inbox => false,
            _ => target == Target::Direct(self.focus),
        };
        control(id, cx)
            .w_full()
            .h(px(lh - 2.))
            .gap(px(9.))
            .px(px(7.))
            .border_1()
            .border_color(transparent_black())
            .aria_selected(selected)
            .when(selected, |s| {
                s.bg(a::vidro(cx)).border_color(a::borda_forte(cx))
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                let show_today = matches!(target, Target::Direct(_))
                    && !matches!(this.page, Page::Chat | Page::Edit);
                this.select(target, w, cx);
                if show_today {
                    this.go(Page::Today, cx);
                }
            }))
    }

    /// A bot's row at the default stride.
    pub(super) fn bot_row(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.bot_cell(i, 54., window, cx)
    }

    /// A bot's row (`.botRow`) in a list whose stride is `lh`.
    fn bot_cell(
        &mut self,
        i: usize,
        lh: f32,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = &self.store.bots[i].current.profile;
        let mood = self.mood(i, cx);
        let icon = match mood {
            Mood::Ask => Some(Lucide::Hand),
            Mood::Work => Some(Lucide::LoaderCircle),
            Mood::Done => Some(Lucide::Check),
            Mood::Error => Some(Lucide::TriangleAlert),
            Mood::Pause => Some(Lucide::Pause),
            _ => None,
        };
        self.roster_row(Target::Direct(i), ("bot", i), lh, cx)
            .aria_label(p.name.clone())
            .child(
                img(self.thumbs.get_mood(p.look, mood, window))
                    .size(px(36.))
                    .flex_none(),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(fonts::ui(cx, 13.))
                            .child(p.name.clone()),
                    )
                    .child(status_in(mood, self.language, cx)),
            )
            .when_some(icon, |v, icon| {
                v.child(glyph(icon, 14., cx).text_color(mood_color(mood, cx)))
            })
    }

    fn group_row(
        &mut self,
        i: usize,
        lh: f32,
        pending: bool,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Div {
        let stack = self.stack(i, false, window, cx);
        let g = &self.store.groups[i];
        let (label, icon) = if g.collection {
            (i18n::t(self.language, i18n::COLLECTION), Lucide::Folder)
        } else {
            (i18n::t(self.language, i18n::ROOM), Lucide::MessagesSquare)
        };
        let row = self
            .roster_row(Target::Group(i), ("group", i), lh, cx)
            .aria_label(g.name.clone())
            .child(stack)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(fonts::ui(cx, 13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(g.name.clone()),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(glyph(icon, 13., cx))
                            .child(note(format!("{label} · {}", g.members.len()), cx)),
                    ),
            )
            .when(pending, |v| {
                v.child(glyph(Lucide::Hand, 14., cx).text_color(a::brasa_text(cx)))
            });
        div().w_full().h(px(lh)).pb(px(2.)).child(row)
    }

    pub(super) fn scale_page(&self, cx: &Context<Self>) -> Div {
        let l = self.language;
        let bots = &self.store.bots;
        let paused = bots.iter().filter(|b| b.paused).count();
        let active = bots.len() - paused;
        let rooms = self.store.groups.iter().filter(|g| !g.collection).count();
        let collections = self.store.groups.len() - rooms;
        v_flex()
            .gap_3()
            .child(heading(i18n::t(l, i18n::NAV_SCALE), cx))
            .child(
                card(cx)
                    .child(heading(format!("{} bots", bots.len()), cx))
                    .child(note(
                        match l {
                            wai_settings::UiLanguage::Portuguese => {
                                format!("{active} ativos · {paused} pausados")
                            }
                            wai_settings::UiLanguage::English => {
                                format!("{active} active · {paused} paused")
                            }
                        },
                        cx,
                    )),
            )
            .child(
                card(cx)
                    .child(heading(
                        match l {
                            wai_settings::UiLanguage::Portuguese => {
                                format!("{} grupos", self.store.groups.len())
                            }
                            wai_settings::UiLanguage::English => {
                                format!("{} groups", self.store.groups.len())
                            }
                        },
                        cx,
                    ))
                    .child(note(
                        match l {
                            wai_settings::UiLanguage::Portuguese => {
                                format!("{rooms} salas · {collections} coleções")
                            }
                            wai_settings::UiLanguage::English => {
                                format!("{rooms} rooms · {collections} collections")
                            }
                        },
                        cx,
                    )),
            )
            .child(note(
                i18n::t(
                    l,
                    (
                        "Busque por nome, função, grupo, @identificador ou #ID. A lista carrega apenas as linhas visíveis.",
                        "Search by name, role, group, @handle, or #ID. Only visible rows are rendered.",
                    ),
                ),
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(action(cx, "scale-bot", i18n::t(l, i18n::NEW_BOT), true, |this, w, cx| {
                        this.begin_hire(None, w, cx)
                    }))
                    .child(action(cx, "scale-group", i18n::t(l, i18n::NEW_GROUP), false, |this, w, cx| {
                        this.room(None, w, cx)
                    })),
            )
    }
}
