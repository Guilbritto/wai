//! The toolbar, the conversation header and their popovers, after the V4 `.tb` and `.topic`.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::editor::Editor;
use super::i18n;
use super::model::Target;
use super::runtime::Job;
use super::view::{control, first_line, glyph, icon_button, link_row, note, popover};
use super::{BotEvent, Bots, Overlay, Page};
use crate::{appearance::fonts, aurora as a};

/// A row of the "Mais" menu; picking one closes the menu.
fn menu_item(
    id: &'static str,
    label: &'static str,
    icon: Lucide,
    cx: &Context<Bots>,
    f: impl Fn(&mut Bots, &mut Window, &mut Context<Bots>) + 'static,
) -> Stateful<Div> {
    control(id, cx)
        .w_full()
        .h(px(32.))
        .gap(px(9.))
        .text_size(fonts::ui(cx, 13.))
        .child(glyph(icon, 15., cx))
        .child(label)
        .on_click(cx.listener(move |this, _, w, cx| {
            this.nav.overlay = Overlay::None;
            f(this, w, cx);
            cx.notify();
        }))
}

impl Bots {
    /// Where the step stands, in the words of the job card.
    pub(super) fn job_state(&self, j: &Job, cx: &App) -> &'static str {
        let l = self.language;
        if j.budget_pause.is_some() {
            i18n::t(l, i18n::BUDGET_PAUSED)
        } else if j.queued {
            i18n::t(l, i18n::QUEUED)
        } else if j.review || j.needs_you(cx) {
            i18n::t(l, i18n::NEEDS_YOU)
        } else if j.session.is_none() {
            i18n::t(l, ("Conectando", "Connecting"))
        } else {
            i18n::t(l, i18n::WORKING)
        }
    }

    /// The crumb's last word: what the stage shows.
    fn section_label(&self) -> &'static str {
        let l = self.language;
        let conversation = if matches!(self.target, Target::Group(_)) {
            i18n::t(l, i18n::NAV_GROUPS)
        } else {
            i18n::t(l, i18n::TAB_CHAT)
        };
        match self.page {
            Page::Chat => conversation,
            Page::Edit => match &self.editor {
                Some(Editor::Room { .. }) => i18n::t(l, i18n::NAV_GROUPS),
                Some(Editor::Eval { .. }) => "Evals",
                Some(Editor::Profile { id: None, .. }) => i18n::t(l, i18n::NEW_BOT),
                _ => conversation,
            },
            page => i18n::page_label(l, page),
        }
    }

    /// The crumb trail (`crumbs(...)` in WAI-V4.html): each step but the last links to a page.
    fn crumbs(&self) -> Vec<(String, Option<Page>)> {
        let l = self.language;
        let bot = self
            .store
            .bots
            .get(self.focus)
            .map(|b| b.current.profile.name.clone());
        let home = if self.store.bots.is_empty() {
            Page::Welcome
        } else {
            Page::Overview
        };
        let root = ("Bots".to_string(), Some(home));
        let of_bot = |tail: &[(&str, Option<Page>)]| {
            let mut trail = vec![root.clone()];
            trail.push((bot.clone().unwrap_or_default(), Some(Page::Today)));
            trail.extend(tail.iter().map(|(label, p)| (label.to_string(), *p)));
            trail
        };
        let own = |label: &str| vec![root.clone(), (label.to_string(), None)];
        match self.page {
            Page::Welcome => vec![("Bots".into(), None)],
            Page::Overview => own(i18n::page_label(l, Page::Overview)),
            Page::Inbox => vec![(i18n::page_label(l, Page::Inbox).into(), None)],
            Page::Templates => own(i18n::page_label(l, Page::Templates)),
            Page::Hire => vec![
                root.clone(),
                (
                    i18n::page_label(l, Page::Templates).into(),
                    Some(Page::Templates),
                ),
                (i18n::page_label(l, Page::Hire).into(), None),
            ],
            Page::Transfer => own(i18n::page_label(l, Page::Transfer)),
            Page::Today => {
                let mut t = of_bot(&[]);
                if let Some(entry) = t.last_mut() {
                    entry.1 = None;
                }
                t
            }
            Page::Interview => of_bot(&[(i18n::page_label(l, Page::Interview), None)]),
            Page::Item => of_bot(&[(self.item_title(), None)]),
            Page::Automations | Page::Routines => {
                of_bot(&[(i18n::page_label(l, Page::Automations), None)])
            }
            Page::AutomationEdit => of_bot(&[
                (
                    i18n::page_label(l, Page::Automations),
                    Some(Page::Automations),
                ),
                (i18n::page_label(l, Page::AutomationEdit), None),
            ]),
            Page::Runs => of_bot(&[
                (
                    i18n::page_label(l, Page::Automations),
                    Some(Page::Automations),
                ),
                (i18n::page_label(l, Page::Runs), None),
            ]),
            Page::Activity => of_bot(&[(i18n::page_label(l, Page::Activity), None)]),
            Page::Memory => of_bot(&[(i18n::page_label(l, Page::Memory), None)]),
            Page::Tools => of_bot(&[(i18n::page_label(l, Page::Tools), None)]),
            Page::Settings => of_bot(&[(i18n::page_label(l, Page::Settings), None)]),
            _ => own(self.section_label()),
        }
    }

    /// The centred island (`.isl`): how many decisions wait, or that all is in order. It opens
    /// the inbox.
    fn island(&self, max: f32, cx: &Context<Self>) -> Stateful<Div> {
        let l = self.language;
        let ring = a::boreal(cx);
        let pending = self.pending(cx);
        let (icon, text) = match pending {
            0 => (
                Lucide::Check,
                i18n::t(l, ("Tudo em dia", "All caught up")).to_string(),
            ),
            1 => (
                Lucide::Inbox,
                i18n::t(l, ("1 pendência", "1 pending")).to_string(),
            ),
            n => (
                Lucide::Inbox,
                match l {
                    wai_settings::UiLanguage::Portuguese => format!("{n} pendências"),
                    wai_settings::UiLanguage::English => format!("{n} pending"),
                },
            ),
        };
        let (edge, hover) = if pending > 0 {
            (a::brasa(cx).opacity(0.5), a::brasa(cx))
        } else {
            (a::borda_forte(cx), a::nevoa_2(cx))
        };
        h_flex()
            .id("bot-pulse")
            .role(Role::Button)
            .tab_index(0)
            .cursor_pointer()
            .flex_shrink(1.)
            .min_w_0()
            .max_w(px(max))
            .h(px(28.))
            .gap(px(8.))
            .pl(px(9.))
            .pr(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(edge)
            .hover(move |s| s.border_color(hover))
            .focus_visible(move |s| s.bg(ring.opacity(0.26)))
            .bg(a::noite_2(cx))
            .text_size(fonts::ui(cx, 12.))
            .text_color(a::tinta_2(cx))
            .aria_label(format!("{text}. Abrir a caixa de entrada"))
            .child(glyph(icon, 13., cx).text_color(a::tinta_2(cx)))
            .child(div().min_w_0().truncate().child(text))
            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Inbox, cx)))
    }

    /// The stage's toolbar (`.tb`): the library toggle, the crumb, the island, search and "Mais".
    pub(super) fn toolbar(
        &self,
        inline_library: bool,
        compact: bool,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let trail = self.crumbs();
        let last = trail.len() - 1;
        let chat = self.page == Page::Chat;
        // The island sits in the middle of the bar, clear of the crumb and the buttons.
        let room = (width - 440.).min(470.);
        let show_island = !(self.store.bots.is_empty() && self.page == Page::Welcome);
        let island = (show_island && room >= 130.).then(|| self.island(room, cx));
        let mut crumb = h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .text_color(a::nevoa(cx))
            .when(island.is_some(), |d| {
                d.max_w(px(((width - 300.) * 0.45).max(140.)))
            });
        for (i, (label, page)) in trail.into_iter().enumerate() {
            if i > 0 {
                crumb = crumb.child(
                    glyph(Lucide::ChevronRight, 13., cx)
                        .flex_none()
                        .text_color(a::nevoa_2(cx)),
                );
            }
            let tinta = a::tinta(cx);
            crumb = crumb.child(if i == last {
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tinta)
                    .child(label)
                    .into_any_element()
            } else {
                div()
                    .id(("crumb", i))
                    .flex_none()
                    .text_size(fonts::ui(cx, 13.))
                    .when_some(page, |d, page| {
                        d.cursor_pointer()
                            .hover(move |s| s.text_color(tinta))
                            .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                    })
                    .child(label)
                    .into_any_element()
            });
        }
        let tools = self.nav.overlay == Overlay::Tools;
        let search = control("bots-palette", cx)
            .aria_label("Buscar e executar comandos")
            .tooltip(|w, cx| Tooltip::new("Buscar e executar comandos").build(w, cx))
            .text_color(a::nevoa(cx))
            .child(glyph(Lucide::Search, 14., cx))
            .child(
                div()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(a::nevoa_2(cx))
                    .child(if cfg!(target_os = "macos") {
                        "⌘K"
                    } else {
                        "Ctrl K"
                    }),
            )
            .on_click(|_, window, cx| {
                window.dispatch_action(Box::new(crate::app::OpenPalette), cx)
            });
        let more = icon_button(
            "bots-more",
            "Mais ações",
            Lucide::Ellipsis,
            cx,
            |this, _, cx| this.toggle_overlay(Overlay::Tools, cx),
        )
        .aria_expanded(tools)
        .when(tools, |v| v.bg(a::vidro_forte(cx)));
        h_flex()
            .relative()
            .h(px(if chat { 46. } else { 52. }))
            .flex_none()
            .gap(px(10.))
            .pl(px(if inline_library { 20. } else { 10. }))
            .pr(px(10.))
            .border_b_1()
            .border_color(a::borda(cx))
            .when(!inline_library, |v| {
                v.child(icon_button(
                    "show-library",
                    "Mostrar bots e grupos",
                    Lucide::PanelLeft,
                    cx,
                    move |this, _, cx| {
                        if compact {
                            this.toggle_overlay(Overlay::Library, cx);
                        } else {
                            this.nav.hidden = false;
                            cx.notify();
                        }
                    },
                ))
            })
            .child(crumb)
            .child(div().flex_1().min_w_0())
            .child(search)
            // Beside the bot's own header there is its "⋯"; the chat screens keep this one.
            .when(chat, |v| v.child(more))
            .when_some(island, |v, island| {
                v.child(
                    h_flex()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .justify_center()
                        .child(island),
                )
            })
    }

    /// The conversation's header (`.topic`): who is in it, its tasks, the look and the profile.
    pub(super) fn header(
        &mut self,
        room: bool,
        shown: bool,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Div {
        let width = f32::from(window.viewport_size().width);
        let narrow = width < 786.;
        let tiny = width <= 530.;
        let pad = if narrow {
            8.
        } else if width < 1040. {
            12.
        } else {
            20.
        };
        let (face, name, detail, group) = match self.target {
            Target::Direct(i) => {
                let mood = self.mood(i, cx);
                let p = &self.store.bots[i].current.profile;
                let (look, name) = (p.look, p.name.clone());
                let detail = format!("@{} · {}", p.handle, i18n::mood_label(self.language, mood));
                let face = img(self.thumbs.get_mood(look, mood, window))
                    .size(px(40.))
                    .flex_none()
                    .into_any_element();
                (face, name, detail, None)
            }
            Target::Group(g) => {
                let face = self.stack(g, !narrow, window, cx).into_any_element();
                let group = &self.store.groups[g];
                let count = group.members.len();
                let detail = if group.collection {
                    format!("Coleção · {count} bots")
                } else {
                    format!("Sala · {count} participantes")
                };
                (face, group.name.clone(), detail, Some(g))
            }
        };
        let collection = group.is_some() && !room;
        // A drawer below 786 px, a column beside the conversation above.
        let toggle = move |this: &mut Bots, _: &mut Window, cx: &mut Context<Bots>| {
            if narrow {
                this.toggle_overlay(Overlay::Inspector, cx);
            } else {
                this.panel = !this.panel;
                cx.notify();
            }
        };
        let title = control("thread-name", cx)
            .flex_shrink(1.)
            .min_w_0()
            .h(px(52.))
            .px(px(6.))
            .gap(px(if narrow { 6. } else { 11. }))
            .aria_label(format!("{name}. Exibir perfil"))
            .child(face)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .text_size(fonts::ui(cx, if narrow { 14. } else { 16. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(a::tinta(cx))
                            .child(name),
                    )
                    .child(
                        note(detail, cx)
                            .truncate()
                            .when(tiny, |v| v.text_size(fonts::ui(cx, 11.))),
                    ),
            )
            .on_click(cx.listener(move |this, _, w, cx| toggle(this, w, cx)));
        let open = self.nav.overlay == Overlay::Tasks;
        let active = self
            .jobs
            .iter()
            .filter(|j| j.target == self.target && j.case.is_none())
            .count();
        let tasks = control("conversation-tasks", cx)
            .h(px(30.))
            .px(px(if tiny { 4. } else { 9. }))
            .aria_expanded(open)
            .when(open, |v| v.bg(a::vidro_forte(cx)))
            .when(!tiny, |v| v.child(glyph(Lucide::Activity, 15., cx)))
            .child(if active > 0 {
                format!("Tarefas · {active}")
            } else {
                "Tarefas".into()
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_overlay(Overlay::Tasks, cx)));
        let panel = icon_button(
            "toggle-profile",
            "Mostrar ou ocultar perfil",
            if group.is_some() {
                Lucide::Users
            } else {
                Lucide::PanelRight
            },
            cx,
            toggle,
        )
        .aria_expanded(shown)
        .when(shown, |v| v.bg(a::vidro_forte(cx)));
        h_flex()
            .h(px(72.))
            .flex_none()
            .gap(px(if width < 1040. { 3. } else { 7. }))
            .px(px(pad))
            .border_b_1()
            .border_color(a::borda(cx))
            .child(title)
            .child(div().flex_1())
            .when_some(group.filter(|_| !tiny), |v, g| {
                v.child(icon_button(
                    "add-member",
                    "Adicionar participante",
                    Lucide::UserPlus,
                    cx,
                    move |this, w, cx| {
                        this.nav.overlay = Overlay::None;
                        this.room(Some(g), w, cx);
                    },
                ))
            })
            .when(!collection, |v| v.child(tasks))
            .child(icon_button(
                "edit-look",
                "Editar aparência",
                Lucide::SlidersHorizontal,
                cx,
                |this, w, cx| {
                    this.nav.overlay = Overlay::None;
                    this.profile(Some(this.focus), w, cx);
                },
            ))
            .child(panel)
    }

    /// The conversation's tasks (`.jobList`), the running ones first, then the finished, newest
    /// first.
    pub(super) fn tasks(&self, cx: &Context<Self>) -> Div {
        let mut rows = Vec::new();
        for j in self
            .jobs
            .iter()
            .rev()
            .filter(|j| j.target == self.target && j.case.is_none())
        {
            let names = j
                .from
                .into_iter()
                .chain([j.bot])
                .chain(j.next.iter().copied())
                .map(|b| self.store.bots[b].current.profile.name.as_str())
                .collect::<Vec<_>>()
                .join(" → ");
            let session = j.session.clone();
            rows.push(
                link_row(
                    ("task-link", j.id as usize),
                    first_line(&j.task),
                    format!("{names} · {}", self.job_state(j, cx)),
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nav.overlay = Overlay::None;
                    match &session {
                        Some(s) => cx.emit(BotEvent::Inspect(s.clone())),
                        None => this.scroll.scroll_to_bottom(),
                    }
                    cx.notify();
                })),
            );
        }
        let thread = self.store.thread(self.target);
        let finished = thread
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(idx, p)| Some((idx, p, p.author?, p.outcome?)))
            .take(12);
        for (idx, post, bot, outcome) in finished {
            let request = thread[..idx]
                .iter()
                .rev()
                .find(|p| p.author.is_none() && p.former.is_none())
                .map_or_else(|| first_line(&post.text), |p| first_line(&p.text));
            let name = &self.store.bots[bot].current.profile.name;
            let source = self.source.get(&(bot, post.time)).and_then(|s| s.upgrade());
            let saved = post.session.clone();
            rows.push(
                link_row(
                    ("task-done", idx),
                    request,
                    format!("{name} · {}", outcome.label()),
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nav.overlay = Overlay::None;
                    match (&source, &saved) {
                        (Some(s), _) => cx.emit(BotEvent::Inspect(s.clone())),
                        (None, Some(saved)) => cx.emit(BotEvent::OpenSession(saved.clone())),
                        (None, None) => {
                            this.focus = bot;
                            this.page = Page::Activity;
                        }
                    }
                    cx.notify();
                })),
            );
        }
        let empty = rows.is_empty();
        popover(cx)
            .p(px(12.))
            .child(
                h_flex()
                    .justify_between()
                    .mb(px(4.))
                    .text_size(fonts::ui(cx, 13.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Tarefas da conversa"),
                    )
                    .child(icon_button(
                        "close-tasks",
                        "Fechar tarefas",
                        Lucide::X,
                        cx,
                        |this, _, cx| this.toggle_overlay(Overlay::Tasks, cx),
                    )),
            )
            .when(empty, |v| {
                v.child(
                    note("Envie uma mensagem para criar a primeira tarefa.", cx)
                        .px(px(8.))
                        .py(px(4.)),
                )
            })
            .when(!empty, |v| {
                v.child(
                    div()
                        .id("conversation-task-list")
                        .flex()
                        .flex_col()
                        .max_h(px(400.))
                        .overflow_y_scroll()
                        .children(rows),
                )
            })
    }

    /// The "Mais" menu: the focused bot's pages, its profile and the portable file.
    pub(super) fn tools(&self, cx: &Context<Self>) -> Div {
        let i = self.focus;
        let name = &self.store.bots[i].current.profile.name;
        let group = match self.target {
            Target::Group(g) => Some(g),
            Target::Direct(_) => None,
        };
        let rule = || div().h(px(1.)).mx(px(6.)).my(px(5.)).bg(a::borda(cx));
        popover(cx)
            .child(
                note(format!("Em foco · {name}"), cx)
                    .truncate()
                    .px(px(8.))
                    .pt(px(4.))
                    .pb(px(6.)),
            )
            .child(menu_item(
                "tool-today",
                "Hoje",
                Lucide::CalendarClock,
                cx,
                |this, _, cx| this.go(Page::Today, cx),
            ))
            .child(menu_item(
                "tool-states",
                "Estados e movimento",
                Lucide::Sparkles,
                cx,
                |this, _, cx| this.go(Page::States, cx),
            ))
            .child(menu_item(
                "tool-activity",
                "Atividade",
                Lucide::ListChecks,
                cx,
                |this, _, cx| this.go(Page::Activity, cx),
            ))
            .child(menu_item(
                "tool-routines",
                "Rotinas",
                Lucide::CalendarClock,
                cx,
                |this, _, cx| this.go(Page::Routines, cx),
            ))
            .child(menu_item(
                "tool-evals",
                "Evals",
                Lucide::FlaskConical,
                cx,
                |this, _, cx| this.go(Page::Evals, cx),
            ))
            .child(rule())
            .child(menu_item(
                "tool-profile",
                "Editar perfil",
                Lucide::UserPen,
                cx,
                move |this, w, cx| this.profile_details(Some(i), w, cx),
            ))
            .when_some(group, |v, g| {
                v.child(menu_item(
                    "tool-group",
                    "Editar grupo",
                    Lucide::Users,
                    cx,
                    move |this, w, cx| this.room(Some(g), w, cx),
                ))
            })
            .child(rule())
            .child(menu_item(
                "tool-export",
                "Exportar .waibot",
                Lucide::FileDown,
                cx,
                |this, _, cx| this.go(Page::Transfer, cx),
            ))
            .child(menu_item(
                "tool-import",
                "Importar .waibot",
                Lucide::FileUp,
                cx,
                |this, w, cx| this.import_profile(w, cx),
            ))
            .child(rule())
            .child(
                menu_item(
                    "tool-delete",
                    "Excluir…",
                    Lucide::Trash,
                    cx,
                    move |this, w, cx| this.ask_delete(i, w, cx),
                )
                .text_color(a::erro(cx)),
            )
    }
}
