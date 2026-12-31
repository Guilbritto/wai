//! Groups and work areas: their headers, and making, naming, deleting and filling them.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_settings::{SessionGroup, WorkArea};

use super::list::{Bucket, place, shows};
use super::rows::needs_count;
use super::{GROUP_COLORS, session_title};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::campo::menu::Menu as _;
use crate::chat::ChatSession;
use crate::workspace::{Dragged, DraggedSession, Place, Renamed, Workspace};

impl Workspace {
    /// The group holding session `id`.
    pub(super) fn group_of(&self, id: &str) -> Option<usize> {
        let holds = |group: &SessionGroup| group.sessions.iter().any(|s| s == id);
        self.groups.iter().position(holds)
    }

    /// Takes session `id` out of its group and its work area.
    pub(crate) fn ungroup(&mut self, id: &str) {
        for group in &mut self.groups {
            group.sessions.retain(|s| s != id);
        }
        for area in &mut self.work_areas {
            area.panes.retain(|s| s != id);
        }
    }

    /// An open session dropped on group `to`'s header joins it; dropped on the ungrouped rows
    /// (`None`), it leaves its group.
    pub(super) fn group_session(
        &mut self,
        dragged: &DraggedSession,
        to: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if let Dragged::Open(session) = &dragged.source {
            let id = session.read(cx).id.clone();
            self.move_to_group(&id, to, cx);
        }
    }

    /// An open session dropped on `target`'s row takes its place and joins its group: from above
    /// it lands after it, from below before it. The Agents cards and the saved state follow.
    pub(super) fn reorder(
        &mut self,
        dragged: &DraggedSession,
        target: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Dragged::Open(session) = &dragged.source else {
            return;
        };
        if let Some(area) = self.area_of(&target.read(cx).id) {
            self.add_to_area(area, session, window, cx);
            return;
        }
        let at = |s: &Entity<ChatSession>| self.sessions.iter().position(|x| x == s);
        let (Some(from), Some(to)) = (at(session), at(target)) else {
            return;
        };
        if from == to {
            return;
        }
        let moved = self.sessions.remove(from);
        self.sessions.insert(to, moved);
        self.sync_agents(cx);
        let (id, group) = (
            session.read(cx).id.clone(),
            self.group_of(&target.read(cx).id),
        );
        self.move_to_group(&id, group, cx);
    }

    /// Session `id` joins group `to`, leaving the one it was in; `None` only takes it out.
    pub(super) fn move_to_group(&mut self, id: &str, to: Option<usize>, cx: &mut Context<Self>) {
        self.ungroup(id);
        if let Some(group) = to.and_then(|ix| self.groups.get_mut(ix)) {
            group.sessions.push(id.to_string());
        }
        self.save_state(cx);
        cx.notify();
    }

    /// A group named "New group" at the end of the list, holding session `with` if given, its
    /// name being typed.
    pub(super) fn new_group(
        &mut self,
        with: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = with {
            self.ungroup(id);
        }
        self.groups.push(SessionGroup {
            name: "New group".into(),
            collapsed: false,
            sessions: with.map(str::to_string).into_iter().collect(),
            color: (self.groups.len() % GROUP_COLORS.len()) as u8,
        });
        self.save_state(cx);
        self.rename(Renamed::Group(self.groups.len() - 1), window, cx);
    }

    /// Deletes group `ix`; its sessions stay open, in no group.
    fn delete_group(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.renaming = None;
        self.groups.remove(ix);
        self.save_state(cx);
        cx.notify();
    }

    /// A work area named "New work area" at the end of the list, its name being typed. It stays
    /// hidden until clicked.
    pub(super) fn new_work_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work_areas.push(WorkArea {
            name: "New work area".into(),
            ..Default::default()
        });
        self.save_state(cx);
        self.rename(Renamed::Area(self.work_areas.len() - 1), window, cx);
    }

    /// Deletes work area `ix`; its sessions stay open, back in the Open list. Panes stay as they are.
    pub(crate) fn delete_work_area(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.renaming = None;
        let hidden = self.tabs.hidden_mut().map(|tab| &mut tab.area);
        for shown in hidden.chain([&mut self.shown_area]) {
            *shown = match *shown {
                Some(shown) if shown == ix => None,
                Some(shown) if shown > ix => Some(shown - 1),
                other => other,
            };
        }
        self.work_areas.remove(ix);
        self.save_state(cx);
        cx.notify();
    }

    /// "Rename…" of a session's menu, which its header and its face have too: in its row, else in
    /// its header, else in a row brought to the screen.
    pub(super) fn rename_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.row_shown(session, cx) {
            if self.on_screen(session, cx) {
                return session.update(cx, |s, cx| s.start_header_rename(window, cx));
            }
            self.show_list(window, cx);
            self.sessions_filter
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.folded.remove(place(session.read(cx)).key());
        }
        self.rename(Renamed::Session(session.clone()), window, cx)
    }

    /// Whether the list draws a row for `session` now.
    fn row_shown(&self, session: &Entity<ChatSession>, cx: &App) -> bool {
        let s = session.read(cx);
        let filter = self.filter(cx);
        let unfolded = match (self.area_of(&s.id), self.group_of(&s.id)) {
            _ if !filter.is_empty() => shows(&filter, session_title(s)),
            (Some(area), _) => !self.work_areas[area].collapsed && !self.folded.contains("areas"),
            (_, Some(group)) if !matches!(place(s), Bucket::Snoozed | Bucket::Done) => {
                !self.groups[group].collapsed && !self.folded.contains("areas")
            }
            _ => !self.folded.contains(place(s).key()),
        };
        let listed =
            !self.list_folded && self.shown_place() == Place::Project && self.in_tab(session, cx);
        listed && unfolded
    }

    /// Turns a session's title or a group's name into an input holding it: Enter, or the focus
    /// leaving, renames; Esc does not.
    pub(super) fn rename(&mut self, what: Renamed, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &what {
            Renamed::Session(session) => {
                let title = session.read(cx).model.named_title();
                title.unwrap_or_default().to_string()
            }
            Renamed::Group(ix) => self.groups[*ix].name.clone(),
            Renamed::Area(ix) => self.work_areas[*ix].name.clone(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.end_rename(true, window, cx),
            InputEvent::Blur => this.commit_rename(cx),
            _ => {}
        });
        self.renaming = Some((what, input, events));
        cx.notify();
    }

    /// Enter (`commit`) or Esc in the input: the focus goes back to the focused pane.
    pub(super) fn end_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        match commit {
            true => self.commit_rename(cx),
            false => self.renaming = None,
        }
        self.focus_pane(self.focused_pane, window, cx);
    }

    /// A session takes the typed name; an empty one, or the agent's title unchanged, gives it
    /// the agent's title back. A group keeps its name when the typed one is empty.
    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some((what, input, _)) = self.renaming.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        match what {
            Renamed::Session(session) => session.update(cx, |s, cx| {
                let new = !name.is_empty() && s.model.title.as_ref() != Some(&name);
                s.rename(new.then_some(name), cx)
            }),
            Renamed::Group(ix) => {
                if let Some(group) = self.groups.get_mut(ix).filter(|_| !name.is_empty()) {
                    group.name = name;
                }
            }
            Renamed::Area(ix) => {
                if let Some(area) = self.work_areas.get_mut(ix).filter(|_| !name.is_empty()) {
                    area.name = name;
                }
            }
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The input of `what` while it is renamed.
    pub(super) fn renaming(&self, what: &Renamed) -> Option<Input> {
        let (renamed, input, _) = self.renaming.as_ref()?;
        (renamed == what).then(|| Input::new(input).xsmall().flex_1())
    }

    /// A group's header (the mockup's `.grp`): its chevron, swatch, name and session count, and
    /// while collapsed `needs_count` for those that need you; its menu renames or deletes it. An
    /// open session dropped on it joins the group.
    pub(super) fn group_header(
        &self,
        ix: usize,
        group: &SessionGroup,
        count: usize,
        needs: usize,
        collapsed: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chevron = match collapsed {
            true => IconName::ChevronRight,
            false => IconName::ChevronDown,
        };
        let input = self.renaming(&Renamed::Group(ix));
        let name = group.name.clone();
        let swatch = GROUP_COLORS[group.color as usize % GROUP_COLORS.len()](cx);
        let what = Renamed::Group(ix);
        let held = self.held_menu(&what);
        let menu = Self::heading_menu_of(cx.weak_entity(), what.clone());
        let renamed = input.is_some();
        let ring = cx.theme().ring;
        h_flex()
            .id(("group-row", ix))
            .relative()
            .w_full()
            .h(px(28.))
            // Its chevron sits under the section heading's.
            .pl(px(5.))
            .pr(px(9.))
            .gap(px(2.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .child(
                Button::new(("group-toggle", ix))
                    .ghost()
                    .xsmall()
                    .icon(chevron)
                    .accessibility_label(match collapsed {
                        true => "Expand group",
                        false => "Collapse group",
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.fold_heading(&Renamed::Group(ix), cx)
                    })),
            )
            .child(
                h_flex()
                    .id(("group", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(4.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .aria_label(format!("{name}, {count}"))
                    // Enter or Space clicks it; the arrows stop at it.
                    .map(|el| self.lines.keys.at(el, format!("group-{ix}"), cx))
                    .when(!renamed, |el| {
                        el.role(Role::Button)
                            .aria_expanded(!collapsed)
                            .focus_visible(move |el| el.border_color(ring))
                            .on_key_down(cx.listener(move |this, event, window, cx| {
                                this.heading_key(what.clone(), event, window, cx)
                            }))
                    })
                    .drag_over(light)
                    .on_drop(cx.listener(move |this, dragged: &DraggedSession, _, cx| {
                        this.group_session(dragged, Some(ix), cx)
                    }))
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    .child(Icon::new(Lucide::Folder).size(px(14.)).text_color(swatch))
                    .map(|el| match input {
                        Some(input) => el.child(input),
                        None => el
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(aurora::nevoa(cx))
                                    .child(count.to_string()),
                            )
                            .children(
                                (collapsed && needs > 0)
                                    .then(|| needs_count(("group-needs", ix), needs, cx)),
                            )
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                match event.is_keyboard() {
                                    true => this.fold_heading(&Renamed::Group(ix), cx),
                                    false if event.click_count() > 1 => {
                                        this.rename(Renamed::Group(ix), window, cx)
                                    }
                                    false => {}
                                }
                            })),
                    })
                    // Registers the id so tests can find it and drop on it.
                    .test_support(),
            )
            .children(held)
            .context_menu(move |now, window, cx| menu(now, window, cx))
    }

    /// A work area's row, built like `group_header`: its chevron, then `▥`, its name and session
    /// count, and while hidden `needs_count` for those that need you. A click shows the area, a
    /// double click renames it; an open session dropped on it joins it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn work_area_row(
        &self,
        ix: usize,
        area: &WorkArea,
        count: usize,
        shown: bool,
        needs: usize,
        collapsed: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chevron = match collapsed {
            true => IconName::ChevronRight,
            false => IconName::ChevronDown,
        };
        let input = self.renaming(&Renamed::Area(ix));
        let name = area.name.clone();
        let what = Renamed::Area(ix);
        let held = self.held_menu(&what);
        let menu = Self::heading_menu_of(cx.weak_entity(), what.clone());
        let renamed = input.is_some();
        let ring = cx.theme().ring;
        h_flex()
            .id(("work-area-row", ix))
            .relative()
            .w_full()
            .h(px(28.))
            // Its chevron sits under the section heading's.
            .pl(px(5.))
            .pr(px(9.))
            .gap(px(2.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .child(
                Button::new(("work-area-toggle", ix))
                    .ghost()
                    .xsmall()
                    .icon(chevron)
                    .accessibility_label(match collapsed {
                        true => "Expand work area",
                        false => "Collapse work area",
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.fold_heading(&Renamed::Area(ix), cx)
                        }),
                    ),
            )
            .child(
                aurora::tab(shown, cx)
                    .id(("work-area", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(4.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .aria_label(format!("{name}, {count}"))
                    .aria_selected(shown)
                    // Enter or Space clicks it; the arrows stop at it.
                    .map(|el| self.lines.keys.at(el, format!("area-{ix}"), cx))
                    .when(!renamed, |el| {
                        el.role(Role::Button)
                            .focus_visible(move |el| el.border_color(ring))
                            .on_key_down(cx.listener(move |this, event, window, cx| {
                                this.heading_key(what.clone(), event, window, cx)
                            }))
                    })
                    .drag_over(light)
                    .on_drop(
                        cx.listener(move |this, dragged: &DraggedSession, window, cx| {
                            if let Dragged::Open(session) = &dragged.source {
                                this.add_to_area(ix, session, window, cx);
                            }
                        }),
                    )
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    .child(
                        Icon::new(Lucide::LayoutPanelLeft)
                            .size(px(14.))
                            .text_color(aurora::ceu(cx)),
                    )
                    .map(|el| match input {
                        Some(input) => el.child(input),
                        None => el
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(aurora::nevoa(cx))
                                    .child(count.to_string()),
                            )
                            .children(
                                (!shown && needs > 0)
                                    .then(|| needs_count(("work-area-needs", ix), needs, cx)),
                            )
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                match event.click_count() {
                                    1 => this.show_area(ix, None, window, cx),
                                    _ => this.rename(Renamed::Area(ix), window, cx),
                                }
                            })),
                    })
                    .test_support(),
            )
            .children(held)
            .context_menu(move |now, window, cx| menu(now, window, cx))
    }
}

/// What a right click and Shift+F10 on the heading of `what` offer: a new name, or its end.
pub(super) fn heading_menu(
    menu: PopupMenu,
    workspace: &WeakEntity<Workspace>,
    what: &Renamed,
    cx: &App,
) -> PopupMenu {
    let name = match what {
        Renamed::Area(_) => "work area",
        _ => "group",
    };
    let (rename, delete) = (workspace.clone(), workspace.clone());
    let (renamed, deleted) = (what.clone(), what.clone());
    menu.dressed()
        .row(
            PopupMenuItem::new(format!("Rename {name}")).on_click(move |_, window, cx| {
                rename
                    .update(cx, |w, cx| w.rename(renamed.clone(), window, cx))
                    .ok();
            }),
        )
        .separator()
        .row(
            campo::danger_item(format!("Delete {name}"), cx).on_click(move |_, window, cx| {
                delete
                    .update(cx, |w, cx| {
                        match deleted {
                            Renamed::Group(ix) => w.delete_group(ix, cx),
                            Renamed::Area(ix) => w.delete_work_area(ix, cx),
                            Renamed::Session(_) => {}
                        }
                        // Its heading had the focus, and is gone.
                        if w.heading_menu.is_some() {
                            w.regain_focus(window, cx);
                        }
                    })
                    .ok();
            }),
        )
}

/// A group's header, or the rows outside any group, while an open session is dragged over it:
/// lit as a pane is.
pub(super) fn light(
    style: StyleRefinement,
    dragged: &DraggedSession,
    _: &mut Window,
    cx: &mut App,
) -> StyleRefinement {
    match dragged.source {
        Dragged::Open(_) => aurora::drop_target(style, cx),
        _ => style,
    }
}
