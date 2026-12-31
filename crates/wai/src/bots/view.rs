use chrono::{DateTime, Local};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, button::Button, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::Mood;
use super::model::Target;

use super::{Bots, Overlay, Page};

use crate::{appearance::fonts, aurora as a, campo};

pub(super) fn action(
    cx: &Context<Bots>,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    active: bool,
    f: impl Fn(&mut Bots, &mut Window, &mut Context<Bots>) + 'static,
) -> Button {
    let b = Button::new(id)
        .label(text)
        .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| f(this, w, cx)));
    if active {
        campo::primary(b, cx)
    } else {
        campo::button(b, cx)
    }
}
pub(super) fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
pub(super) fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 12.))
        .text_color(a::nevoa(cx))
        .child(text.into())
}
pub(super) fn when(time: i64) -> String {
    DateTime::from_timestamp_millis(time)
        .map(|d| d.with_timezone(&Local).format("%d/%m  %H:%M").to_string())
        .unwrap_or_default()
}
pub(super) fn mood_color(mood: Mood, cx: &App) -> Hsla {
    match mood {
        Mood::Ask => a::brasa_text(cx),
        Mood::Error | Mood::Broke => a::erro(cx),
        Mood::Done => a::ok(cx),
        Mood::Listen | Mood::Work | Mood::Read => a::boreal(cx),
        _ => a::nevoa(cx),
    }
}
pub(super) fn status_in(mood: Mood, lang: wai_settings::UiLanguage, cx: &App) -> Div {
    note(super::i18n::mood_label(lang, mood), cx).text_color(mood_color(mood, cx))
}
pub(super) fn card(cx: &App) -> Div {
    campo::card(cx).flex().flex_col().gap_2().p_3().flex_none()
}

pub(super) fn glyph(icon: Lucide, size: f32, cx: &App) -> Icon {
    Icon::new(icon).size(px(size)).text_color(a::nevoa(cx))
}
pub(super) fn control(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let hover = a::vidro(cx);
    let ring = a::boreal(cx);
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .h(px(31.))
        .rounded(px(8.))
        .gap(px(7.))
        .px(px(8.))
        .text_size(fonts::ui(cx, 12.))
        .hover(move |s| s.bg(hover))
        .focus_visible(move |s| s.bg(ring.opacity(0.26)))
}
pub(super) fn icon_button(
    id: &'static str,
    label: &'static str,
    icon: Lucide,
    cx: &Context<Bots>,
    f: impl Fn(&mut Bots, &mut Window, &mut Context<Bots>) + 'static,
) -> Stateful<Div> {
    control(id, cx)
        .aria_label(label)
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
        .size(px(31.))
        .px_0()
        .justify_center()
        .child(glyph(icon, 16., cx))
        .on_click(cx.listener(move |this, _, w, cx| f(this, w, cx)))
}

/// A task link (`.jobLink`): what was asked over where it stands, a chevron at the right.
pub(super) fn link_row(
    id: impl Into<ElementId>,
    title: String,
    detail: String,
    cx: &App,
) -> Stateful<Div> {
    control(id, cx)
        .w_full()
        .h_auto()
        .py(px(7.))
        .gap(px(9.))
        .text_size(fonts::ui(cx, 13.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(div().truncate().child(title))
                .child(note(detail, cx).truncate()),
        )
        .child(glyph(Lucide::ChevronRight, 14., cx))
}

/// The floating card of the task list and the "Mais" menu.
pub(super) fn popover(cx: &App) -> Div {
    v_flex()
        .p(px(6.))
        .rounded(px(14.))
        .border_1()
        .border_color(a::borda_forte(cx))
        .bg(a::noite_2(cx))
        .shadow(vec![
            BoxShadow::new(px(0.), px(15.), a::shadow(cx).alpha(0.4)).blur_radius(px(48.)),
        ])
}

/// Format a US dollar amount according to the active UI language.
pub(crate) fn dollars(v: f64, l: wai_settings::UiLanguage) -> String {
    super::i18n::money(l, v)
}

/// The first line with text, for a one-line title.
pub(super) fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    match line.char_indices().nth(140) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

impl Bots {
    /// How many bots are running a task now (none when the store has no bots).
    pub(crate) fn working(&self) -> Option<usize> {
        (!self.store.bots.is_empty()).then(|| {
            let mut bots: Vec<usize> = self
                .jobs
                .iter()
                .filter(|j| !j.review && !j.queued && j.budget_pause.is_none())
                .map(|j| j.bot)
                .collect();
            bots.sort_unstable();
            bots.dedup();
            bots.len()
        })
    }

    /// What the bots' runs finished since midnight cost, in US dollars.
    pub(crate) fn spent_today(&self) -> f64 {
        let today = super::model::today_day();
        self.store
            .bots
            .iter()
            .map(|b| b.spent_since_day(today))
            .sum()
    }

    pub(super) fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = if self.store.bots.is_empty()
            && !matches!(
                page,
                Page::Templates | Page::Hire | Page::Inbox | Page::Transfer | Page::Edit
            ) {
            Page::Welcome
        } else {
            page
        };
        self.nav.overlay = Overlay::None;
        self.editor = None;
        self.notice = None;
        cx.notify();
    }

    pub(super) fn toggle_overlay(&mut self, overlay: Overlay, cx: &mut Context<Self>) {
        self.nav.overlay = if self.nav.overlay == overlay {
            Overlay::None
        } else {
            overlay
        };
        cx.notify();
    }

    fn page_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Chat => self.conversation(window, cx).into_any_element(),
            Page::Edit if self.store.bots.is_empty() => self.welcome_page(window, cx),
            Page::Edit if self.preview().is_some() => {
                self.conversation(window, cx).into_any_element()
            }
            Page::Welcome => self.welcome_page(window, cx),
            Page::Templates => self.templates(window, cx),
            Page::Hire => self.hire(window, cx),
            Page::Interview => self.interview(window, cx),
            Page::Today => self.today(window, cx),
            Page::Item => self.item(window, cx),
            Page::Overview => self.overview_page(window, cx),
            Page::Inbox => self.inbox(window, cx),
            Page::Automations | Page::Routines => self.automations(window, cx),
            Page::AutomationEdit => self.automation(window, cx),
            Page::Runs => self.runs(window, cx),
            Page::Activity => self.activity(window, cx),
            Page::Memory => self.memory(window, cx),
            Page::Tools => self.tools_page(window, cx),
            Page::Settings => self.settings(window, cx),
            Page::Transfer => self.transfer(window, cx),
            Page::States => self.states(window, cx),
            page => {
                let body = match page {
                    Page::Evals => self.evals(cx),

                    Page::Scale => self.scale_page(cx),
                    _ => self.overview(cx),
                };
                body.id(("bot-page", page as usize))
                    .p_4()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .into_any_element()
            }
        }
    }

    fn backdrop(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("dismiss-popover")
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.nav.overlay = Overlay::None;
                cx.notify();
            }))
    }
}
impl Render for Bots {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height) - 26.;
        let compact = width < 1040.;
        let narrow = width < 786.;
        let inline_library = !compact && !self.nav.hidden;
        let profile_width = if compact {
            245.
        } else {
            (width * 0.22).clamp(238., 322.)
        };
        let editing = self.page == Page::Edit;
        let look = editing && self.preview().is_some();
        let chat = (self.page == Page::Chat || look) && !self.store.bots.is_empty();
        // The chat screens keep the V4 chat's proportions; the others the 264 px column.
        let library_width = if chat {
            (width * 0.19).clamp(230., 290.)
        } else {
            264.
        };
        let room = matches!(self.target,Target::Group(i) if !self.store.groups[i].collection);
        let portrait = chat || self.page == Page::Evals;
        let inline_profile = portrait && self.panel && !narrow;
        let overlay = match self.nav.overlay {
            _ if editing => Overlay::None,
            Overlay::Tasks | Overlay::Tools | Overlay::Inspector if self.store.bots.is_empty() => {
                Overlay::None
            }
            // The drawer gives way to the column when the window widens.
            Overlay::Inspector if inline_profile || !portrait => Overlay::None,
            overlay => overlay,
        };
        let mut root = h_flex()
            .relative()
            .key_context("Bots")
            .size_full()
            .items_stretch()
            .bg(a::noite(cx))
            .text_color(a::tinta(cx))
            .text_size(fonts::ui(cx, 13.));
        if self.store.blocked {
            return root
                .p_4()
                .child(self.store.error.clone().unwrap_or_default());
        }
        if inline_library {
            root = root.child(self.library(library_width, height, cx));
        }
        let mut middle = v_flex().flex_1().min_w_0().h_full();
        if chat {
            middle = middle.child(self.header(
                room,
                inline_profile || overlay == Overlay::Inspector,
                window,
                cx,
            ));
        }
        if !look && let Some(message) = self.store.error.as_ref().or(self.notice.as_ref()) {
            middle = middle.child(
                div()
                    .px_4()
                    .py_2()
                    .text_color(a::ambar_text(cx))
                    .child(message.clone()),
            );
        }
        if editing && !look {
            middle = middle.child(self.editor_view(window, cx));
        } else {
            middle = middle.child(self.page_body(window, cx));
        }
        let mut stage = h_flex().items_stretch().min_h_0().flex_1().child(middle);
        if portrait && !look && (inline_profile || overlay == Overlay::Inspector) {
            let profile = self.store.bots[self.focus].current.profile.look;
            let mood = self.mood(self.focus, cx);
            self.portrait.update(cx, |p, cx| p.set(profile, mood, cx));
        }
        if inline_profile {
            stage = stage.child(self.inspector(profile_width, height, room, false, cx));
        }
        let bar_width = width - if inline_library { library_width } else { 0. };
        let toolbar = self.toolbar(inline_library, compact, bar_width, cx);
        root = root.child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(toolbar)
                .child(stage),
        );
        if overlay != Overlay::None {
            let drawer = matches!(overlay, Overlay::Library | Overlay::Inspector);
            root = root.child(
                self.backdrop(cx)
                    .when(drawer, |v| v.bg(a::shadow(cx).opacity(0.55))),
            );
            let layer = div().absolute().occlude();
            let right = if inline_profile { profile_width } else { 0. };
            let available =
                (width - 52. - if inline_library { library_width } else { 0. } - right - 28.)
                    .max(225.);
            root = match overlay {
                Overlay::Library => {
                    root.child(layer.left_0().top_0().bottom_0().child(self.library(
                        284f32.min(width - 64.),
                        height,
                        cx,
                    )))
                }
                Overlay::Inspector => root.child(
                    layer
                        .right_0()
                        .top(px(46.))
                        .bottom_0()
                        .child(self.inspector(310f32.min(width - 64.), height, room, true, cx)),
                ),
                Overlay::Tasks => root.child(
                    layer
                        .right(px(right + 16.))
                        .top(px(46. + 64.))
                        .w(px(available.min(370.)))
                        .child(super::motion::fade("tasks-pop", 180, self.tasks(cx))),
                ),
                Overlay::Tools => root.child(
                    layer
                        .right(px(if chat { 14. } else { 28. }))
                        .top(px(if chat { 41. } else { 114. }))
                        .w(px(226.))
                        .child(super::motion::fade("tools-pop", 150, self.tools(cx))),
                ),
                _ => root,
            };
        }
        if look {
            let modal = self.editor_view(window, cx);
            root = root.child(super::motion::fade(
                "look-scrim",
                180,
                h_flex()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .justify_center()
                    .items_center()
                    .bg(a::shadow(cx).opacity(0.72))
                    .child(
                        v_flex()
                            .w(px((width - 84.).clamp(200., 790.)))
                            .h(px((height - 32.).clamp(160., 778.)))
                            .child(div().flex_1().min_h_0().child(modal)),
                    ),
            ));
        }
        if self.page == Page::Interview && self.intro.birth {
            root = root.child(self.birth(cx));
        }
        root
    }
}
