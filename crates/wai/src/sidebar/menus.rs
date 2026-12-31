//! The menus (a session's, a subagent's, Snooze) and the outline of a row with one.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_settings::CheckStatus;

use super::now;
use crate::app::ToggleDone;
use crate::aurora;
use crate::campo;
use crate::campo::menu::{Menu as _, glyph};
use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::{Lifecycle, Preset, preset_until};
use crate::workspace::Workspace;

/// The context menu that is open: the row it belongs to and the menu itself, so a menu replaced
/// by another one is not taken for the closed one.
pub(super) struct OpenMenu {
    pub(super) row: EntityId,
    menu: EntityId,
}
impl Global for OpenMenu {}

/// Called by a menu's builder as it opens: the row outlines itself.
pub(super) fn track_menu(row: EntityId, cx: &mut Context<PopupMenu>) {
    let menu = cx.entity_id();
    cx.set_global(OpenMenu { row, menu });
    cx.subscribe_self(move |_, _: &DismissEvent, cx| {
        if cx.try_global::<OpenMenu>().is_some_and(|m| m.menu == menu) {
            cx.remove_global::<OpenMenu>();
        }
        cx.refresh_windows();
    })
    .detach();
    cx.refresh_windows();
}

/// A row's frame while its context menu is open: a 2 px outline of the theme's `ring`, in the
/// row's corners.
pub(super) fn menu_outline(ix: usize, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(("open-outline", ix))
        .aria_label("Menu open")
        .test_support()
        .absolute()
        .inset_0()
        .rounded(px(10.))
        .border_2()
        .border_color(cx.theme().ring)
}

impl Workspace {
    /// A click on a subagent's row: its session shows (unless a pane already has it) and the
    /// drawer opens on the subagent.
    pub(crate) fn open_subagent(
        &mut self,
        session: &Entity<ChatSession>,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.panes.iter().any(|p| p.session() == Some(session)) {
            self.show(session.clone(), false, window, cx);
        }
        let id = id.to_string();
        session.update(cx, |s, cx| s.open_drawer(Some(id), cx));
    }

    /// A subagent row's menu: Open, and the session's own menu under Session.
    pub(crate) fn subagent_menu(
        menu: PopupMenu,
        workspace: &Entity<Self>,
        session: &Entity<ChatSession>,
        id: &str,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let (open, id) = (session.clone(), id.to_string());
        let (w, session) = (workspace.clone(), session.clone());
        let open = item(workspace, "Open", move |w, window, cx| {
            w.open_subagent(&open, &id, window, cx)
        });
        let session_icon = glyph(Lucide::MessageSquare, cx);
        (menu.dressed().row(open.icon(glyph(Lucide::ArrowRight, cx)))).sub(
            session_icon,
            "Session",
            window,
            cx,
            move |menu, window, cx| Workspace::session_menu(menu, &w, &session, window, cx),
        )
    }

    /// An open session's menu: snooze, done and archive, then rename, fork, and moving it between
    /// groups and work areas, those of other projects too.
    pub(crate) fn session_menu(
        menu: PopupMenu,
        workspace: &Entity<Self>,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let this = workspace.read(cx);
        let (names, can_fork_here) = (
            this.groups
                .iter()
                .map(|g| g.name.clone())
                .collect::<Vec<_>>(),
            this.can_fork(&session.read(cx).agent, cx),
        );
        let current = this.group_of(&session.read(cx).id);
        let area = this.area_of(&session.read(cx).id);
        let areas: Vec<_> = (this.work_areas.iter().map(|a| a.name.clone()).enumerate())
            .filter(|(ix, _)| Some(*ix) != area)
            .collect();
        let s = session.read(cx);
        let (lifecycle, waiting, can_done) = (
            s.model.lifecycle,
            matches!(s.model.state, TurnState::NeedsYou),
            Workspace::can_be_done(s),
        );
        let (agent, id, cwd) = (s.agent.clone(), s.id.clone(), s.cwd.clone());
        let resumes = s.resumes_in_terminal();
        let title = s.model.shown_title().map(str::to_string);
        let menu = menu.tall(window);
        let renamed = session.clone();
        let working = matches!(s.model.state, TurnState::Working);
        let menu = menu.when(working, |menu| {
            let session = session.clone();
            menu.item(
                item(workspace, "Stop", move |_, _, cx| session.read(cx).stop())
                    .icon(Lucide::CircleStop),
            )
        });
        let menu = if waiting {
            menu.row(
                PopupMenuItem::new("Snooze")
                    .icon(glyph(Lucide::Clock, cx))
                    .disabled(true),
            )
        } else {
            let (workspace, session) = (workspace.clone(), session.clone());
            menu.sub(
                glyph(Lucide::Clock, cx),
                "Snooze",
                window,
                cx,
                move |menu, _, cx| snooze_menu(menu, &workspace, &session, now(), cx),
            )
        };
        let menu = menu
            .when(matches!(lifecycle, Lifecycle::Snoozed { .. }), |menu| {
                let session = session.clone();
                menu.row(
                    item(workspace, "Wake now", move |w, _, cx| w.wake(&session, cx))
                        .icon(glyph(Lucide::AlarmClock, cx)),
                )
            })
            .row({
                let session = session.clone();
                let done = matches!(lifecycle, Lifecycle::Done);
                item(
                    workspace,
                    if done {
                        "Mark as active"
                    } else {
                        "Mark as done"
                    },
                    move |w, window, cx| {
                        if done {
                            w.wake(&session, cx)
                        } else {
                            w.mark_done(&session, window, cx)
                        }
                    },
                )
                .icon(glyph(Lucide::CircleCheck, cx))
                .disabled(!done && !can_done)
                .action(Box::new(ToggleDone))
            })
            .row({
                let session = session.clone();
                item(workspace, "Archive", move |w, window, cx| {
                    w.close_session(&session, window, cx)
                })
                .icon(glyph(Lucide::Archive, cx))
            })
            .separator()
            .row({
                let session = session.clone();
                item(workspace, "Open to the side", move |w, window, cx| {
                    w.show(session.clone(), true, window, cx)
                })
                .icon(glyph(Lucide::PanelRight, cx))
            })
            .row(
                item(workspace, "Rename…", move |w, window, cx| {
                    w.rename_session(&renamed, window, cx)
                })
                .icon(glyph(Lucide::Pencil, cx)),
            )
            .when(can_fork_here, |menu| {
                let (id, cwd) = (id.clone(), cwd.clone());
                menu.row(
                    item(workspace, "Fork", move |w, window, cx| {
                        let (agent, id, title) = (agent.clone(), id.clone(), title.clone());
                        w.fork(agent, id, title, cwd.clone(), window, cx)
                    })
                    .icon(glyph(Lucide::GitFork, cx)),
                )
            })
            .when(resumes, |menu| {
                let session = session.clone();
                menu.row(
                    item(workspace, "Continue in terminal", move |w, window, cx| {
                        w.continue_in_terminal(&session, window, cx)
                    })
                    .icon(glyph(Lucide::SquareTerminal, cx)),
                )
            })
            .separator();
        let menu = names
            .iter()
            .enumerate()
            .filter(|(ix, _)| Some(*ix) != current)
            .fold(menu, |menu, (ix, name)| {
                let id = id.clone();
                let label = format!("Move to {name}");
                menu.row(
                    item(workspace, label, move |w, _, cx| {
                        w.move_to_group(&id, Some(ix), cx)
                    })
                    .icon(glyph(Lucide::FolderInput, cx)),
                )
            });
        let menu = areas.into_iter().fold(menu, |menu, (ix, name)| {
            let session = session.clone();
            menu.row(
                item(workspace, format!("Add to {name}"), move |w, window, cx| {
                    w.add_to_area(ix, &session, window, cx);
                })
                .icon(glyph(Lucide::LayoutGrid, cx)),
            )
        });
        let new = id.clone();
        menu.row(
            item(
                workspace,
                "New group with this session",
                move |w, window, cx| w.new_group(Some(&new), window, cx),
            )
            .icon(glyph(Lucide::FolderPlus, cx)),
        )
        .when(current.is_some(), |menu| {
            menu.row(
                item(workspace, "Remove from group", move |w, _, cx| {
                    w.move_to_group(&id, None, cx)
                })
                .icon(glyph(Lucide::FolderMinus, cx)),
            )
        })
    }
}

/// The Snooze presets with their label, the time it shows at the row's end, and whether each
/// still lies ahead at `now`.
pub(super) fn snooze_presets(
    now: chrono::DateTime<chrono::Local>,
) -> [(Preset, &'static str, Option<&'static str>, bool); 4] {
    [
        (Preset::Hour, "For 1 hour", None),
        (Preset::Evening, "Until this evening", Some("18:00")),
        (Preset::Tomorrow, "Until tomorrow", Some("9:00")),
        (Preset::Monday, "Until Monday", Some("9:00")),
    ]
    .map(|(preset, label, time)| (preset, label, time, preset_until(preset, now).is_some()))
}

/// A preset row: its name at the start, its time in the muted colour at the end. The inner node
/// carries the row's accessible name, as a plain item would.
fn timed_item(name: &'static str, time: Option<&'static str>) -> PopupMenuItem {
    let said = time.map_or(name.to_string(), |t| format!("{name} {t}"));
    PopupMenuItem::element(move |_, cx| {
        h_flex()
            .id(SharedString::from(said.clone()))
            .test_support()
            .role(Role::MenuItem)
            .aria_label(said.clone())
            .flex_1()
            .justify_between()
            .gap_3()
            .child(name)
            .children(time.map(|t| div().text_color(aurora::nevoa(cx)).child(t)))
    })
}

/// "Until checks finish": disabled, with `why` as its tooltip, when it cannot apply.
fn until_checks_item(why: Option<&'static str>) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        h_flex()
            .id("Until checks finish")
            .test_support()
            .role(Role::MenuItem)
            .aria_label("Until checks finish")
            .flex_1()
            .when_some(why, |el, why| {
                el.aria_description(why).tooltip(campo::tip(why))
            })
            .child("Until checks finish")
    })
}

/// The Snooze submenu: the presets, then Custom… (the banner reuses it).
pub(crate) fn snooze_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    now: chrono::DateTime<chrono::Local>,
    cx: &App,
) -> PopupMenu {
    let why = match &session.read(cx).pr {
        None => Some("Needs a pull request"),
        Some(pr) if !pr.checks.iter().any(|c| c.status == CheckStatus::Running) => {
            Some("No checks running")
        }
        Some(_) => None,
    };
    let menu = snooze_presets(now).into_iter().fold(
        menu.dressed(),
        |menu, (preset, name, time, ahead)| {
            let (session, workspace) = (session.clone(), workspace.downgrade());
            menu.row(
                timed_item(name, time)
                    .on_click(move |_, _, cx| {
                        if let Some(at) = preset_until(preset, self::now()) {
                            workspace
                                .update(cx, |w, cx| w.snooze(&session, at.timestamp(), cx))
                                .ok();
                        }
                    })
                    .disabled(!ahead),
            )
        },
    );
    let menu = {
        let (session, workspace) = (session.clone(), workspace.downgrade());
        menu.row(
            until_checks_item(why)
                .on_click(move |_, _, cx| {
                    workspace
                        .update(cx, |w, cx| w.snooze_until_checks(&session, cx))
                        .ok();
                })
                .disabled(why.is_some()),
        )
        .separator()
    };
    let session = session.clone();
    let workspace = workspace.downgrade();
    menu.row(timed_item("Custom…", None).on_click(move |_, window, cx| {
        workspace
            .update(cx, |w, cx| w.custom_snooze(&session, window, cx))
            .ok();
    }))
}

/// A menu item that runs `f` on the workspace.
fn item(
    workspace: &Entity<Workspace>,
    label: impl Into<SharedString>,
    f: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> PopupMenuItem {
    let workspace = workspace.downgrade();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        workspace.update(cx, |w, cx| f(w, window, cx)).ok();
    })
}
