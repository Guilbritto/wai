//! The menus several places open: the project's, a new session's, the account's, the look's.

use std::path::Path;
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, ThemeColor, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_settings::{Change, DEFAULT_REPO, Processing, ThemeChoice, load_templates};

use crate::app::{NewSession, OpenSettings, ToggleSidebar};
use crate::appearance::catalog::{CatalogTheme, ThemeCatalog};
use crate::appearance::colors::Palette;
use crate::appearance::fonts;
use crate::campo::menu::{Menu as _, glyph, unchecked};
use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::Lifecycle;
use crate::settings_view::Section;
use crate::sidebar::{Bucket, place};
use crate::tools::{Form, Tool, own};
use crate::update::UpdateStatus;
use crate::workspace::{Leave, Place, Workspace, folder_name};
use crate::{aurora, campo};

/// "…" of the list: what is done to the whole project on screen.
pub(crate) fn project_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let this = workspace.read(cx);
    let told = this.told(cx).len();
    let busy = this.busy_here(cx).len();
    let ended = this.ended_here(cx).len();
    // The rows that can be picked before the last one.
    let last = 6 + [told, busy, ended].iter().filter(|n| **n > 0).count();
    let item =
        |icon: Lucide, label: &'static str, f: Act| item(workspace, label, f).icon(glyph(icon, cx));
    let rows = [
        item(Lucide::FolderPlus, "New group", Workspace::add_group),
        item(Lucide::Columns2, "New work area", Workspace::add_work_area),
        item(Lucide::ChevronsDownUp, "Collapse all", |w, _, cx| {
            w.collapse_all(cx)
        }),
        PopupMenuItem::separator(),
        item(
            Lucide::Megaphone,
            "Message all sessions…",
            Workspace::ask_message,
        )
        .disabled(told == 0),
        item(Lucide::Square, "Stop all…", Workspace::ask_stop_all).disabled(busy == 0),
        item(
            Lucide::Archive,
            "Archive the ended ones…",
            Workspace::ask_archive_ended,
        )
        .disabled(ended == 0),
        PopupMenuItem::separator(),
        item(Lucide::LayoutGrid, "See in the Room", |w, window, cx| {
            w.show_place(Place::Room, window, cx)
        }),
        item(
            Lucide::SlidersHorizontal,
            "Settings of this project",
            |w, window, cx| w.open_page(Section::Worktrees, window, cx),
        ),
        PopupMenuItem::separator(),
        item(Lucide::PanelLeft, "Fold the list", |w, window, cx| {
            w.toggle_sidebar(&ToggleSidebar, window, cx)
        })
        .action(Box::new(ToggleSidebar)),
        unchecked(compact(workspace, (cx.entity_id(), last), cx)),
    ];
    rows.into_iter()
        .fold(menu.tall(window), |menu, r| menu.row(r))
}

/// The chevron beside "New session": the templates and the other ways to start.
pub(crate) fn new_session_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let templates = workspace.read(cx).all_templates(cx);
    let menu = (menu.tall(window).max_w(px(340.)))
        .row(
            item(workspace, "Resume a session", |w, window, cx| {
                w.show_place(Place::History, window, cx)
            })
            .icon(glyph(Lucide::RotateCcwClock, cx)),
        )
        .row(
            item(workspace, "New session in a worktree", |w, window, cx| {
                w.new_in_worktree(window, cx)
            })
            .icon(glyph(Lucide::GitBranch, cx)),
        )
        .separator();
    let menu = match templates.is_empty() {
        true => menu,
        false => menu.heading("Templates"),
    };
    let menu = (templates.into_iter().enumerate()).fold(menu, |menu, (ix, template)| {
        // One line each.
        let name = wai_ext::panel::clamp(&template.name, 32);
        let words = wai_ext::panel::clamp(&template.prompt, 60);
        let workspace = workspace.downgrade();
        menu.row(
            PopupMenuItem::element(move |_, cx| {
                h_flex()
                    .id(("template", ix))
                    .role(Role::MenuItem)
                    .aria_label(name.clone())
                    .aria_description(words.clone())
                    .flex_1()
                    .min_w_0()
                    // The menu's 340 without the icon and the padding.
                    .max_w(px(280.))
                    .gap(px(12.))
                    .child(div().flex_none().child(name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .text_size(fonts::ui(cx, 12.5))
                            .text_color(aurora::nevoa(cx))
                            .child(words.clone()),
                    )
                    .test_support()
            })
            .icon(glyph(Lucide::LayoutTemplate, cx))
            .on_click(move |_, window, cx| {
                workspace
                    .update(cx, |w, cx| w.start_template(ix, window, cx))
                    .ok();
            }),
        )
    });
    menu.row(
        item(workspace, "Manage templates", |w, window, cx| {
            w.edit_templates(window, cx)
        })
        .icon(glyph(Lucide::Pencil, cx)),
    )
}

/// The account's disc in the top bar.
pub(crate) fn account_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let this = workspace.read(cx);
    let login = this.account.read(cx).login().map(str::to_string);
    let who = match login {
        Some(login) => format!("Signed in as {login}"),
        None => "Sign in".into(),
    };
    let ready = matches!(this.update, UpdateStatus::Ready(_));
    let item =
        |icon: Lucide, label: SharedString, f: Act| item(workspace, label, f).icon(glyph(icon, cx));
    let link = |icon: Lucide, label: &'static str, page: &str| {
        let url = format!("https://github.com/{DEFAULT_REPO}/{page}");
        PopupMenuItem::link(label, url).icon(glyph(icon, cx))
    };
    let update = match ready {
        true => item(
            Lucide::RotateCw,
            "Restart to update".into(),
            |w, window, cx| w.leave(Leave::Update, window, cx),
        ),
        // The page says what came of it.
        false => item(
            Lucide::RefreshCw,
            "Check for updates".into(),
            |w, window, cx| {
                w.open_page(Section::Updates, window, cx);
                w.check_updates(false, window, cx)
            },
        ),
    };
    menu.tall(window)
        .row(item(Lucide::CircleUser, who.into(), |w, window, cx| {
            w.open_page(Section::Account, window, cx)
        }))
        .separator()
        .row(
            item(Lucide::Settings, "Settings".into(), |w, window, cx| {
                w.open_page(Section::Ai, window, cx)
            })
            .action(Box::new(OpenSettings)),
        )
        .row(link(
            Lucide::Keyboard,
            "Keyboard shortcuts",
            "blob/main/docs/user-guide.md#keyboard-shortcuts",
        ))
        .row(link(
            Lucide::BookOpen,
            "User guide",
            "blob/main/docs/user-guide.md",
        ))
        .row(link(Lucide::Newspaper, "Release notes", "releases"))
        .separator()
        .heading(format!("wai {}", crate::bars::version()))
        .row(update)
}

/// The footer's Interface button: how wai looks. A choice applies at once and the menu stays.
pub(crate) fn interface_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let id = cx.entity_id();
    let row = |row| (id, row);
    let modes = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];
    let steps = [Processing::Steps, Processing::Grouped, Processing::Hidden];
    let mode = choice(
        workspace,
        "Mode",
        [
            ("look-system", "System"),
            ("look-light", "Light"),
            ("look-dark", "Dark"),
        ],
        row(0),
        move |w| modes.iter().position(|m| *m == w.settings.theme.mode),
        move |w, ix, window, cx| w.change_setting(Change::ThemeMode(modes[ix]), window, cx),
        cx,
    );
    let list = choice(
        workspace,
        "List",
        [("look-open", "Open"), ("look-folded", "Folded")],
        row(2),
        |w| Some(usize::from(!w.list_open())),
        |w, ix, window, cx| w.set_list_open(ix == 0, window, cx),
        cx,
    );
    let tools = choice(
        workspace,
        "Tools",
        [("look-over", "Over the chat"), ("look-beside", "Beside it")],
        row(3),
        Workspace::tools_side,
        |w, ix, window, cx| w.put_tools(ix == 1, window, cx),
        cx,
    );
    let shown = choice(
        workspace,
        "Steps",
        [
            ("look-steps", "Step by step"),
            ("look-grouped", "Grouped"),
            ("look-hidden", "Hidden"),
        ],
        row(4),
        move |w| {
            let now = w.settings.conversation.processing;
            steps.iter().position(|s| *s == now)
        },
        move |w, ix, window, cx| w.change_setting(Change::Processing(steps[ix]), window, cx),
        cx,
    );
    let menu = (menu.tall(window).min_w(px(330.)))
        .row(mode)
        .row(compact(workspace, row(1), cx))
        .row(list)
        .row(tools)
        .row(shown)
        .separator()
        .row(item(
            workspace,
            "All appearance settings",
            |w, window, cx| w.open_page(Section::Appearance, window, cx),
        ))
        .separator()
        .heading("Theme");
    let themes = ThemeCatalog::global(cx).themes.clone();
    (themes.iter().enumerate()).fold(menu, |menu, (ix, theme)| {
        menu.row(theme_row(workspace, theme, ix, (id, 6 + ix)))
    })
}

type Act = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

fn item(workspace: &Entity<Workspace>, label: impl Into<SharedString>, f: Act) -> PopupMenuItem {
    let workspace = workspace.downgrade();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        workspace.update(cx, |w, cx| f(w, window, cx)).ok();
    })
}

/// A menu that a row leaves open, and which of its rows that can be picked it was.
type Stays = (EntityId, usize);

struct Keep(Stays);
impl Global for Keep {}

/// Called when `menu` closes, by who shows it: whether a row asked it to stay. The library closes
/// a menu at every pick and forgets the row: the focus and the row come back.
pub(crate) fn kept(menu: &Entity<PopupMenu>, window: &mut Window, cx: &mut App) -> bool {
    let stays = |keep: &Keep| (keep.0.0 == menu.entity_id()).then_some(keep.0.1);
    let Some(row) = cx.try_global::<Keep>().and_then(stays) else {
        return false;
    };
    cx.remove_global::<Keep>();
    menu.focus_handle(cx).focus(window, cx);
    for _ in 0..=row {
        window.dispatch_action(Box::new(gpui_kit::base::actions::SelectDown), cx);
    }
    true
}

/// A setting with its sides at the right. A click on a side picks it; Return on the row takes the
/// next one.
fn choice<const N: usize>(
    workspace: &Entity<Workspace>,
    name: &'static str,
    sides: [(&'static str, &'static str); N],
    stays: Stays,
    now: impl Fn(&Workspace) -> Option<usize> + 'static,
    pick: impl Fn(&mut Workspace, usize, &mut Window, &mut Context<Workspace>) + 'static,
    cx: &Context<PopupMenu>,
) -> PopupMenuItem {
    let menu = cx.weak_entity();
    let (now, workspace) = (Rc::new(now), workspace.clone());
    let pick = {
        let workspace = workspace.downgrade();
        Rc::new(move |ix: usize, window: &mut Window, cx: &mut App| {
            workspace.update(cx, |w, cx| pick(w, ix, window, cx)).ok();
        })
    };
    let (current, take) = (now.clone(), pick.clone());
    let read = workspace.downgrade();
    PopupMenuItem::element(move |_, cx| {
        let at = now(workspace.read(cx));
        let said = match at {
            Some(at) => format!("{name}: {}", sides[at].1),
            None => name.to_string(),
        };
        let (pick, menu) = (pick.clone(), menu.clone());
        let mut ix = 0;
        let sides = sides.map(|(id, label)| {
            ix += 1;
            (id, label, at == Some(ix - 1))
        });
        let track = campo::segmented(
            sides,
            move |ix, window, cx| {
                // Not the row's click too: it closes the menu.
                cx.stop_propagation();
                if at != Some(ix) {
                    pick(ix, window, cx);
                }
                // A tool that moved took the keys.
                if let Some(menu) = menu.upgrade() {
                    menu.focus_handle(cx).focus(window, cx);
                }
            },
            cx,
        );
        h_flex()
            .id(name)
            .role(Role::MenuItem)
            .aria_label(said)
            .flex_1()
            .justify_between()
            .gap(px(16.))
            .child(name)
            .child(track)
            .test_support()
    })
    .on_click(move |_, window, cx| {
        let Some(workspace) = read.upgrade() else {
            return;
        };
        let next = current(workspace.read(cx)).map_or(0, |at| (at + 1) % N);
        cx.set_global(Keep(stays));
        take(next, window, cx);
    })
}

fn compact(workspace: &Entity<Workspace>, stays: Stays, cx: &Context<PopupMenu>) -> PopupMenuItem {
    choice(
        workspace,
        "Rows",
        [("look-detailed", "Detailed"), ("look-compact", "Compact")],
        stays,
        |w| Some(usize::from(w.compact_rows)),
        |w, ix, _, cx| {
            w.compact_rows = ix == 1;
            w.save_state(cx);
            cx.notify();
        },
        cx,
    )
}

/// A theme of the catalogue: its sheet and its accent, its name, a check on the one in use.
/// Picking one of the other mode takes that mode too.
fn theme_row(
    workspace: &Entity<Workspace>,
    theme: &CatalogTheme,
    ix: usize,
    stays: Stays,
) -> PopupMenuItem {
    let name = theme.config.name.clone();
    let dark = theme.config.mode.is_dark();
    let base = match dark {
        true => ThemeColor::dark(),
        false => ThemeColor::light(),
    };
    let (own, _) = Palette::from(&theme.wai, &base);
    let (picked, workspace) = (name.clone(), workspace.downgrade());
    PopupMenuItem::element(move |_, cx| {
        let on = *cx.theme().theme_name() == name;
        let swatch = h_flex()
            .flex_none()
            .size(px(18.))
            .justify_center()
            .rounded(px(campo::TAG_RADIUS))
            .border_1()
            .border_color(aurora::borda_forte(cx))
            .bg(own.noite)
            .child(div().size(px(7.)).rounded_full().bg(own.boreal));
        h_flex()
            .id(("look-theme", ix))
            .role(Role::MenuItem)
            .aria_label(name.clone())
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .child(swatch)
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .when(on, |el| el.child(Icon::new(Lucide::Check).size(px(15.))))
            .test_support()
    })
    .on_click(move |_, window, cx| {
        cx.set_global(Keep(stays));
        let name = Some(picked.to_string());
        workspace
            .update(cx, |w, cx| {
                w.change_setting(Change::ThemeName { dark, name }, window, cx);
                if cx.theme().is_dark() != dark {
                    let mode = match dark {
                        true => ThemeChoice::Dark,
                        false => ThemeChoice::Light,
                    };
                    w.change_setting(Change::ThemeMode(mode), window, cx);
                }
            })
            .ok();
    })
}

/// "1 session", "3 sessions".
fn sessions(n: usize) -> String {
    match n {
        1 => "1 session".into(),
        n => format!("{n} sessions"),
    }
}

/// Whether a message to all reaches `session`: not while it starts or loads, sleeps, is done, runs
/// in a terminal or has failed.
fn takes_message(session: &ChatSession) -> bool {
    let ready = session.unloaded
        || session.model.in_turn
        || (!session.is_loading() && session.model.state == TurnState::Idle);
    ready
        && !session.is_starting()
        && !session.in_terminal()
        && session.model.lifecycle == Lifecycle::Active
}

impl Workspace {
    /// The sessions of the tab on screen that `keep` lets through.
    fn here(&self, keep: impl Fn(&ChatSession) -> bool, cx: &App) -> Vec<Entity<ChatSession>> {
        (self.visible_sessions())
            .filter(|s| self.in_tab(s, cx) && keep(s.read(cx)))
            .cloned()
            .collect()
    }

    fn told(&self, cx: &App) -> Vec<Entity<ChatSession>> {
        self.here(takes_message, cx)
    }

    fn busy_here(&self, cx: &App) -> Vec<Entity<ChatSession>> {
        self.here(ChatSession::busy, cx)
    }

    fn ended_here(&self, cx: &App) -> Vec<Entity<ChatSession>> {
        self.here(|s| place(s) == Bucket::Done, cx)
    }

    fn list_open(&self) -> bool {
        !self.list_folded
    }

    fn set_list_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.list_folded = !open;
        self.regain_focus(window, cx);
        self.save_state(cx);
        cx.notify();
    }

    /// 0 when every tool opens over the chat, 1 when beside it, `None` when they differ. The
    /// Browser opens beside until the user puts it over: it counts for either.
    fn tools_side(&self) -> Option<usize> {
        let mut sides = own().filter_map(|own| match self.beside.get(own.key) {
            None if own.tool == Tool::Browser => None,
            side => Some(side == Some(&true)),
        });
        let first = sides.next()?;
        sides
            .all(|side| side == first)
            .then_some(usize::from(first))
    }

    /// Every tool opens over the chat or beside it from now on; those that are open go there.
    fn put_tools(&mut self, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut tools: Vec<_> = own().map(|own| own.tool).collect();
        let panels = self.ext_host.read(cx).panels();
        tools.extend(panels.iter().map(|panel| Tool::Ext(panel.view.entity_id())));
        let form = match beside {
            true => Form::Beside,
            false => Form::Over,
        };
        for tool in tools {
            match self.tool_form(tool, cx) {
                Some(now) if now != form => self.move_tool(tool, form, window, cx),
                _ => {
                    if let Some(key) = self.tool_key(tool, cx) {
                        self.beside.insert(key, beside);
                    }
                }
            }
        }
        self.save_state(cx);
        cx.notify();
    }

    /// A new session's page with New worktree chosen, where the folder can have one.
    fn new_in_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Not `new_session`: that may open a terminal, which has no page.
        let Some(agent) = self.default_agent() else {
            return self.new_session(&NewSession, window, cx);
        };
        self.close_settings(window, cx);
        self.need_tab(window, cx);
        let ix = self.session_pane();
        self.open_draft_in(agent, self.start_folder(), None, ix, window, cx);
        let draft = self.panes[self.focused_pane].draft().cloned();
        if let Some(draft) = draft {
            draft.update(cx, |draft, cx| draft.start_in_worktree(cx));
        }
    }

    /// The user's `templates.toml` in the editor, with an example when there is none yet.
    fn edit_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const EXAMPLE: &str = "# [[template]]\n# name = \"Review\"\n# prompt = \"Review the \
                               changes on this branch\"\n# agent = \"claude\"\n";
        let path = self.user_dir.join("templates.toml");
        if !path.exists() {
            std::fs::create_dir_all(&self.user_dir).ok();
            // When this fails `open_file` says why.
            std::fs::write(&path, EXAMPLE).ok();
        }
        self.close_settings(window, cx);
        self.open_file(path, None, window, cx)
    }

    /// `path` was saved: when it holds templates the menus have them at once.
    pub(crate) fn templates_saved(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.join(".wai");
        if ![&self.user_dir, &project]
            .map(|dir| dir.join("templates.toml"))
            .iter()
            .any(|p| p == path)
        {
            return;
        }
        let (templates, notices) = load_templates(&self.user_dir, Some(&self.project));
        self.templates = templates;
        for notice in notices {
            window.push_notification(campo::toast::warn(notice, cx), cx);
        }
        cx.notify();
    }

    /// Asks for a message and gives it to every session of the project that can take one.
    fn ask_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let told = self.told(cx);
        // All may have ended while the menu was open.
        let Some(first) = told.first() else {
            return;
        };
        let project = folder_name(&self.tab_of(first, cx));
        let goes = format!("Goes to {} of {project}.", sessions(told.len()));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Message"));
        // Send follows what is typed.
        (window.observe(&input, cx, |_, window, _| window.refresh())).detach();
        let send = {
            let (this, input) = (cx.weak_entity(), input.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let text = input.read(cx).value().trim().to_string();
                if text.is_empty() {
                    return;
                }
                window.close_dialog(cx);
                this.update(cx, |w, cx| w.message_all(&told, &text, window, cx))
                    .ok();
            })
        };
        let entered = send.clone();
        window
            .subscribe(&input, cx, move |_, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    entered(window, cx)
                }
            })
            .detach();
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let send = send.clone();
            let send = campo::primary(
                Button::new("message-send")
                    .label("Send")
                    .disabled(field.read(cx).value().trim().is_empty())
                    .on_click(move |_, window, cx| send(window, cx)),
                cx,
            );
            let cancel = campo::button(
                Button::new("message-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let body = v_flex()
                .gap(px(10.))
                .child(
                    div()
                        .id("message-goes")
                        .aria_label(goes.clone())
                        .text_color(aurora::tinta_2(cx))
                        .text_size(fonts::ui(cx, 13.))
                        .test_support()
                        .child(goes.clone()),
                )
                .child(campo::field(Input::new(&field).small(), false, cx));
            campo::sheet(dialog, Lucide::Megaphone, "Message all sessions", cx)
                .child(body)
                // Return in the field sends, which closes it; with nothing typed it stays.
                .on_ok(|_, _, _| false)
                .footer(DialogFooter::new().child(cancel).child(send))
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// `text` to each of `sessions` that can still take it: queued while a turn runs, else sent.
    fn message_all(
        &mut self,
        sessions: &[Entity<ChatSession>],
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for session in sessions {
            session.update(cx, |s, cx| match takes_message(s) {
                true if s.unloaded => {
                    s.prompt_text(text, window, cx);
                }
                true => {
                    s.prompt_from_agent(text, cx);
                }
                false => {}
            });
        }
    }

    fn ask_stop_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.busy_here(cx);
        self.confirm(
            format!("Stop {}?", sessions(busy.len())),
            "What they are doing ends now. You can write to them again.",
            "Stop",
            move |_, _, cx| {
                for session in &busy {
                    session.read(cx).stop();
                }
            },
            window,
            cx,
        );
    }

    fn ask_archive_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ended = self.ended_here(cx);
        self.confirm(
            format!("Archive {}?", sessions(ended.len())),
            "They leave the list and stay in History. The project's archive script runs, if it \
             has one.",
            "Archive",
            move |this, window, cx| {
                for session in &ended {
                    // One that a message woke meanwhile stays.
                    if this.sessions.contains(session) && place(session.read(cx)) == Bucket::Done {
                        this.archive_session(session, window, cx);
                    }
                }
            },
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests;
