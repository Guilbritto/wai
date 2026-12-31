//! The project tabs in the top bar, and "+", which opens a project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Size, WindowExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_settings::shown;

use crate::app::{CloseProject, NewSession, OpenFolder, ReopenProject};
use crate::appearance::fonts;
use crate::campo::menu::{Menu as _, glyph};
use crate::chat::{ChatSession, TurnState};
use crate::faces::{Mood, face};
use crate::hover::{Hover, Part, Waits};
use crate::pins::KeyMenu;
use crate::sidebar::{Bucket, place, session_title};
use crate::workspace::{Leave, WIDE, Workspace, folder_name};
use crate::{aurora, campo, git};

/// A tab's height, the most its name takes with its sides, those sides, and its × in the right one.
const TAB: f32 = 32.;
const NAME: f32 = 180.;
const SIDE: f32 = 16.;
const CLOSE: f32 = 18.;
const GAP: f32 = 4.;
const TEXT: f32 = 13.5;
/// How far a pressed tab goes before it is dragged.
const DRAG: f32 = 6.;

/// What Finder is called here, in the menu of a tab.
pub(super) const REVEAL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else if cfg!(windows) {
    "Reveal in File Explorer"
} else {
    "Reveal in the file manager"
};

/// A tab held down, and once it moved `DRAG`, the place it would take.
struct Press {
    folder: PathBuf,
    from: Pixels,
    to: Option<usize>,
}

/// What the bar keeps of its tabs between two frames.
#[derive(Default)]
struct Strip {
    scroll: ScrollHandle,
    focus: HashMap<PathBuf, FocusHandle>,
    /// The tab under the pointer, which has its ×.
    over: Option<PathBuf>,
    press: Option<Press>,
    /// The button that ended a drag is not a click.
    dragged: bool,
    /// The active tab, its place and the window's width when it was last brought into view.
    seen: Option<(PathBuf, usize, Pixels)>,
    adding: Option<Adding>,
}

/// The open "+" menu.
struct Adding {
    field: Entity<InputState>,
    state: Entity<CommandState>,
    recent: Vec<PathBuf>,
    _typed: Subscription,
    _gone: Task<()>,
}

#[derive(Clone)]
enum Add {
    Project(PathBuf),
    Choose,
    Clone,
}

/// The names of `folders`, no two alike: those that share one add the folder they are in, and
/// more of the way there while that does not tell them apart.
pub(super) fn tab_names(folders: &[PathBuf]) -> Vec<String> {
    let long = |folder: &Path, parents: usize| {
        let around: Vec<_> = (folder.ancestors().skip(1))
            .take(parents)
            .map(folder_name)
            .collect();
        match around.is_empty() {
            true => folder_name(folder),
            false => {
                let around: Vec<_> = around.into_iter().rev().collect();
                format!("{}, {}", folder_name(folder), around.join("/"))
            }
        }
    };
    (folders.iter())
        .map(|folder| {
            let twins = (folders.iter()).filter(|f| *f != folder);
            let twins: Vec<_> = twins
                .filter(|f| folder_name(f) == folder_name(folder))
                .collect();
            let alone = |n: &usize| twins.iter().all(|t| long(t, *n) != long(folder, *n));
            let most = folder.components().count();
            long(folder, (0..most).find(alone).unwrap_or(most))
        })
        .collect()
}

/// Where the tab `from` goes when the pointer is at `x`: it takes the place of one whose middle
/// the pointer passed. `tabs`: the left and right of each.
pub(super) fn drop_place(from: usize, x: Pixels, tabs: &[(Pixels, Pixels)]) -> usize {
    let middle = |ix: usize| (tabs[ix].0 + tabs[ix].1) / 2.;
    let before = (0..from).find(|ix| x < middle(*ix));
    let after = (from + 1..tabs.len()).rfind(|ix| x > middle(*ix));
    before.or(after).unwrap_or(from)
}

/// How `session` is, in a word or two, and the colour of those that ask for the user.
pub(crate) fn state_word(session: &ChatSession, cx: &App) -> (&'static str, Hsla) {
    match place(session) {
        Bucket::Needs if matches!(session.status(), TurnState::Error(_)) => {
            ("Failed", aurora::erro(cx))
        }
        Bucket::Needs => ("Waiting", aurora::brasa_text(cx)),
        Bucket::Working => ("Working", aurora::nevoa(cx)),
        Bucket::Active => ("Ready", aurora::nevoa(cx)),
        Bucket::Snoozed => ("Snoozed", aurora::nevoa(cx)),
        Bucket::Done => ("Ended", aurora::nevoa(cx)),
    }
}

fn text_width(text: &str, weight: FontWeight, window: &Window, cx: &App) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..font(cx.theme().font_family.clone())
        },
        color: aurora::tinta(cx),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = text.to_string().into();
    let line = (window.text_system()).shape_line(text, fonts::ui(cx, TEXT), &[run], None);
    f32::from(line.width()).ceil()
}

/// `what` under a tab, in line with its left side and inside the window.
fn under(what: impl IntoElement) -> Div {
    let under = anchored()
        .offset(point(px(0.), px(TAB + 6.)))
        .snap_to_window_with_margin(px(8.))
        .child(what);
    div()
        .absolute()
        .top_0()
        .left_0()
        .child(deferred(under).with_priority(gpui_kit::base::POPUP_PRIORITY))
}

/// The menu of `folder`'s tab. `active`: ⌘⇧W closes it; `alone`: there is no other; `closed`:
/// there is one to reopen.
fn tab_menu(
    menu: PopupMenu,
    folder: &Path,
    (active, alone, closed): (bool, bool, bool),
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> PopupMenu {
    type Act = fn(&mut Workspace, &Path, &mut Window, &mut Context<Workspace>);
    let item = |icon: Lucide, label: &'static str, act: Act| {
        let (folder, workspace) = (folder.to_path_buf(), workspace.clone());
        let item = PopupMenuItem::new(label).icon(glyph(icon, cx));
        item.on_click(move |_, window, cx| {
            (workspace.update(cx, |w, cx| act(w, &folder, window, cx))).ok();
        })
    };
    let close = item(Lucide::X, "Close project", |w, folder, window, cx| {
        if let Some(ix) = w.tabs.at(folder) {
            w.close_tab(ix, window, cx);
        }
    });
    let close = match active {
        true => close.action(Box::new(CloseProject)),
        false => close,
    };
    menu.dressed()
        .row(item(Lucide::ArrowRight, "Open", |w, folder, window, cx| {
            w.visit(folder, window, cx)
        }))
        .row(item(
            Lucide::Plus,
            "New session here",
            |w, folder, window, cx| {
                w.visit(folder, window, cx);
                w.new_session(&NewSession, window, cx);
            },
        ))
        .separator()
        .row(item(Lucide::FolderOpen, REVEAL, |w, folder, _, cx| {
            w.reveal_folder(folder, cx)
        }))
        .row(item(Lucide::Copy, "Copy path", |_, folder, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(folder.display().to_string()))
        }))
        .separator()
        .row(close)
        .row(
            item(Lucide::X, "Close the others", |w, folder, window, cx| {
                w.leave(Leave::Others(folder.to_path_buf()), window, cx)
            })
            .disabled(alone),
        )
        .row(
            item(
                Lucide::Undo2,
                "Reopen the last closed one",
                |w, _, window, cx| {
                    w.uncover(window, cx);
                    w.reopen_tab(window, cx);
                },
            )
            .action(Box::new(ReopenProject))
            .disabled(!closed),
        )
}

/// Fills a tab's menu.
type TabMenu = dyn Fn(PopupMenu, &App) -> PopupMenu;

impl Workspace {
    /// `folder`'s project on screen, whatever covers it.
    pub(crate) fn visit(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover(window, cx);
        self.open_tab(folder, window, cx);
        // A click on a tab takes the focus from the pane.
        self.focus_pane(self.focused_pane, window, cx);
        cx.notify();
    }

    fn reveal_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        // the test platform does not implement reveal_path
        #[cfg(not(test))]
        cx.reveal_path(folder);
        #[cfg(test)]
        {
            let _ = cx;
            self.revealed.push(folder.to_path_buf());
        }
    }

    /// Clones `url` into `parent` off the UI thread, then shows it.
    pub(super) fn clone_project(
        &mut self,
        url: String,
        parent: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.push_notification(campo::toast::info(format!("Cloning {url}"), cx), cx);
        let job = {
            let url = url.clone();
            cx.background_spawn(async move { git::clone(&url, &parent) })
        };
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            this.update_in(cx, |this, window, cx| match done {
                Ok(folder) => this.visit(&folder, window, cx),
                Err(why) => {
                    let failed = campo::toast::fail(format!("Could not clone {url}"), cx);
                    window.push_notification(failed.message(why.to_string()), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The tabs, then "+". The strip scrolls when they do not fit; the active one is in view.
    pub(super) fn render_tabs(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let strip = window.use_keyed_state("project-strip", cx, |_, _| Strip::default());
        let hover = window.use_keyed_state("project-hover", cx, |_, _| {
            Hover::new(Waits {
                open: 200,
                next: 70,
                close: 260,
            })
        });
        let menu = window.use_keyed_state("project-menu", cx, |_, _| KeyMenu::default());
        let folders: Vec<_> = self.tabs.list.iter().map(|t| t.folder.clone()).collect();
        let width = window.viewport_size().width;
        let active = self.tabs.active;
        let focused = strip.update(cx, |strip, cx| {
            strip.focus.retain(|folder, _| folders.contains(folder));
            for folder in &folders {
                (strip.focus.entry(folder.clone())).or_insert_with(|| cx.focus_handle());
            }
            strip.over.take_if(|folder| !folders.contains(folder));
            strip
                .press
                .take_if(|press| !folders.contains(&press.folder));
            let seen = active.map(|ix| (folders[ix].clone(), ix, width));
            if strip.seen != seen {
                strip.seen = seen;
                if let Some(ix) = active {
                    strip.scroll.scroll_to_item(ix);
                }
            }
            (folders.iter()).position(|folder| strip.focus[folder].is_focused(window))
        });
        // The strip is one stop of Tab; the arrows go along it.
        let stop = focused.or(active).unwrap_or(0);
        let names = tab_names(&folders);
        let tabs: Vec<_> = (folders.iter().zip(&names).enumerate())
            .map(|(ix, (folder, name))| {
                let of = (ix, folder, name.as_str());
                self.tab(of, ix == stop, (&strip, &hover, &menu), window, cx)
            })
            .collect();
        let scroll = strip.read(cx).scroll.clone();
        let held = strip.read(cx).press.is_some();
        let list = h_flex()
            .id("projects")
            .role(Role::TabList)
            .aria_label("Projects")
            .min_w(px(TAB))
            .py(px(6.))
            .gap(px(GAP))
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .children(tabs)
            .test_support();
        h_flex()
            .min_w_0()
            .gap(px(GAP))
            // A press on a tab, dragged or not, does not move the window (`TitleBar`).
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!folders.is_empty(), |el| el.child(list))
            .child(self.add_button(&strip, cx))
            .when(held, |el| el.child(self.drag_watch(&strip, &hover, cx)))
    }

    /// Tab `ix`. `stop`: Tab goes to this one.
    fn tab(
        &self,
        (ix, folder, name): (usize, &PathBuf, &str),
        stop: bool,
        (strip, hover, menu): (&Entity<Strip>, &Entity<Hover<PathBuf>>, &Entity<KeyMenu>),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = self.tabs.list.len();
        let active = self.tabs.active == Some(ix);
        let on = active && self.in_project(cx);
        let short = window.viewport_size().width < px(WIDE) && !active;
        let waiting = if on { 0 } else { self.waiting_in(folder, cx) };
        let state = strip.read(cx);
        let handle = state.focus[folder].clone();
        let keyed = handle.is_focused(window) && window.last_input_was_keyboard();
        let drop = state.press.as_ref().and_then(|p| Some((&p.folder, p.to?)));
        let near = !short && drop.is_none() && (state.over.as_ref() == Some(folder) || keyed);
        let dragged = drop.is_some_and(|(from, _)| from == folder);
        // The side of this tab where the dragged one lands.
        let lands = drop.filter(|(_, to)| *to == ix).and_then(|(from, to)| {
            let from = self.tabs.at(from)?;
            (from != to).then_some(from > to)
        });
        let weight = match active {
            true => FontWeight::SEMIBOLD,
            false => FontWeight::MEDIUM,
        };
        let (ink, ring) = (aurora::tinta(cx), cx.theme().ring);
        let fill = match on {
            true => aurora::selected(cx),
            false => aurora::hover_over(cx),
        };
        let label = match waiting {
            0 => name.to_string(),
            1 => format!("{name}, 1 waiting for you"),
            n => format!("{name}, {n} waiting for you"),
        };
        let named = (text_width(name, weight, window, cx) + 2. * SIDE).min(NAME);
        let number = (waiting > 0).then(|| campo::count(waiting, cx));
        let body = if short {
            let letter = name.chars().next().unwrap_or('?').to_uppercase();
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(letter.to_string())
                .children(number.map(|n| n.absolute().top_0().right(px(2.)).line_height(px(12.))))
        } else {
            h_flex()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        // The tab's edge is in its padding.
                        .w(px(named))
                        .px(px(SIDE - 1.))
                        .truncate()
                        .child(name.to_string()),
                )
                .children(number.map(|n| {
                    n.ml(px(-10.))
                        .pr(px(SIDE - 1.))
                        .when(near, |n| n.invisible())
                }))
        };
        let close = near.then(|| {
            let folder = folder.clone();
            div()
                .id(("project-close", ix))
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(px(CLOSE - 1.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(aurora::tinta_2(cx))
                .hover(move |el| el.text_color(ink))
                .role(Role::Button)
                .aria_label(format!("Close {name}"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if let Some(ix) = this.tabs.at(&folder) {
                        this.close_tab(ix, window, cx);
                    }
                }))
                .child(Icon::new(Lucide::X).size(px(12.)))
                .test_support()
        });
        let line = lands.map(|before| {
            let line = div()
                .id("project-drop")
                .absolute()
                .top(px(4.))
                .bottom(px(4.))
                .w(px(2.))
                .rounded(px(1.))
                .bg(aurora::boreal(cx))
                .test_support();
            // In the middle of the gap; the first tab has none before it.
            match before {
                true if ix == 0 => line.left(px(-1.)),
                true => line.left(px(-4.)),
                false if ix + 1 == count => line.right(px(-1.)),
                false => line.right(px(-4.)),
            }
        });
        let key: SharedString = folder.display().to_string().into();
        let opened = menu.read(cx).menu_over(&key);
        let card = (hover.read(cx).shown() == Some(folder) && drop.is_none() && opened.is_none())
            .then(|| under(self.tab_card(folder, name, hover, cx)));
        let build: Rc<TabMenu> = {
            let (folder, workspace) = (folder.clone(), cx.entity().downgrade());
            let can = (active, count == 1, self.tabs.can_reopen());
            Rc::new(move |menu, cx| tab_menu(menu, &folder, can, &workspace, cx))
        };
        div()
            .id(("project-tab", ix))
            .relative()
            .flex_none()
            .h(px(TAB))
            .when(short, |el| el.w(px(TAB)))
            .rounded(px(9.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .text_size(fonts::ui(cx, TEXT))
            .font_weight(weight)
            .text_color(if active { ink } else { aurora::tinta_2(cx) })
            .when(on, |el| el.bg(fill))
            .when(dragged, |el| el.opacity(0.6))
            .when(drop.is_none(), |el| {
                el.hover(move |el| el.bg(fill).text_color(ink))
            })
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(active)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(count)
            .test_support()
            .track_focus(&handle.tab_index(0).tab_stop(stop))
            .focus_visible(move |el| el.border_color(ring))
            .on_hover({
                let (strip, hover, folder) = (strip.clone(), hover.clone(), folder.clone());
                move |over, _, cx| {
                    strip.update(cx, |strip, cx| {
                        match over {
                            true => strip.over = Some(folder.clone()),
                            false => _ = strip.over.take_if(|at| *at == folder),
                        }
                        cx.notify();
                    });
                    hover.update(cx, |h, cx| {
                        h.hovered(folder.clone(), Part::Anchor, *over, cx)
                    });
                }
            })
            .on_mouse_down(MouseButton::Left, {
                let (strip, folder) = (strip.clone(), folder.clone());
                move |event, _, cx| {
                    strip.update(cx, |strip, cx| {
                        strip.press = Some(Press {
                            folder: folder.clone(),
                            from: event.position.x,
                            to: None,
                        });
                        cx.notify();
                    })
                }
            })
            .on_mouse_down(MouseButton::Right, {
                let hover = hover.clone();
                move |_, _, cx| hover.update(cx, |h, cx| h.close(cx))
            })
            .on_click(cx.listener({
                let (strip, hover, folder) = (strip.clone(), hover.clone(), folder.clone());
                move |this, _, window, cx| {
                    if strip.read(cx).dragged {
                        return;
                    }
                    hover.update(cx, |h, cx| h.close(cx));
                    this.visit(&folder, window, cx);
                }
            }))
            .on_aux_click(cx.listener({
                let folder = folder.clone();
                move |this, event: &ClickEvent, window, cx| {
                    if let Some(ix) = this.tabs.at(&folder).filter(|_| event.is_middle_click()) {
                        this.close_tab(ix, window, cx);
                    }
                }
            }))
            .on_key_down(cx.listener({
                let (strip, menu, build) = (strip.clone(), menu.clone(), build.clone());
                let (folder, key) = (folder.clone(), key.clone());
                move |this, event: &KeyDownEvent, window, cx| {
                    let last = this.tabs.list.len().saturating_sub(1);
                    let to = match event.keystroke.key.as_str() {
                        "left" => ix.checked_sub(1).unwrap_or(last),
                        "right" if ix == last => 0,
                        "right" => ix + 1,
                        "home" => 0,
                        "end" => last,
                        "delete" | "backspace" => {
                            cx.stop_propagation();
                            if let Some(ix) = this.tabs.at(&folder) {
                                this.close_tab(ix, window, cx);
                            }
                            return;
                        }
                        "f10" if event.keystroke.modifiers.shift => {
                            cx.stop_propagation();
                            let (focus, build) = (strip.read(cx).focus[&folder].clone(), &build);
                            menu.update(cx, |menu, cx| {
                                menu.open(key.clone(), focus, |m, _, cx| build(m, cx), window, cx)
                            });
                            return;
                        }
                        _ => return,
                    };
                    cx.stop_propagation();
                    let Some(tab) = this.tabs.list.get(to) else {
                        return;
                    };
                    let strip = strip.read(cx);
                    strip.scroll.scroll_to_item(to);
                    if let Some(handle) = strip.focus.get(&tab.folder).cloned() {
                        handle.focus(window, cx);
                    }
                }
            }))
            .child(body)
            .children(close)
            .children(line)
            .children(card)
            .children(opened.map(under))
            .context_menu(move |menu, _, cx| build(menu, cx))
            .into_any_element()
    }

    /// `folder`'s sessions, those that wait first; a click shows one.
    fn tab_card(
        &self,
        folder: &Path,
        name: &str,
        hover: &Entity<Hover<PathBuf>>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let sessions = self.visible_sessions();
        let mut sessions: Vec<_> = sessions.filter(|s| self.tab_of(s, cx) == folder).collect();
        sessions.sort_by_key(|s| place(s.read(cx)) as u8);
        let row_hover = cx.theme().list_hover;
        let rows = sessions.iter().enumerate().map(|(ix, session)| {
            let s = session.read(cx);
            let (word, color) = state_word(s, cx);
            let title = session_title(s).to_string();
            let (session, hover) = ((*session).clone(), hover.clone());
            h_flex()
                .id(("project-session", ix))
                .flex_none()
                .h(px(36.))
                .px(px(8.))
                .gap(px(10.))
                .rounded(px(campo::RADIUS))
                .cursor_pointer()
                .hover(move |el| el.bg(row_hover))
                .aria_label(format!("{title}, {word}"))
                .role(Role::Button)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    hover.update(cx, |h, cx| h.close(cx));
                    this.uncover(window, cx);
                    this.show(session.clone(), false, window, cx);
                }))
                .child(face(&s.id, Mood::of(s), 24., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(aurora::tinta(cx))
                        .child(title),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(color)
                        .child(word),
                )
                .test_support()
        });
        let faint = || {
            div()
                .text_size(fonts::ui(cx, 12.))
                .text_color(aurora::nevoa(cx))
        };
        let (keep, folder) = (hover.clone(), folder.to_path_buf());
        aurora::float(cx)
            .id("project-card")
            .occlude()
            .w(px(280.))
            .p(px(6.))
            .cursor_default()
            .text_size(fonts::ui(cx, 13.))
            .font_weight(FontWeight::NORMAL)
            // It is drawn from its tab, which must not take its presses.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .on_hover({
                let folder = folder.clone();
                move |over, _, cx| {
                    keep.update(cx, |h, cx| h.hovered(folder.clone(), Part::Card, *over, cx))
                }
            })
            .child(
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(8.))
                    .child(
                        div()
                            .truncate()
                            .text_size(fonts::ui(cx, 14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(aurora::tinta(cx))
                            .child(name.to_string()),
                    )
                    .child(faint().truncate().child(shown(&folder))),
            )
            .child(
                div()
                    .id("project-sessions")
                    .flex()
                    .flex_col()
                    .max_h(px(324.))
                    .overflow_y_scroll()
                    .children(rows)
                    .when(sessions.is_empty(), |el| {
                        el.child(faint().px(px(8.)).pb(px(8.)).child("No session open"))
                    }),
            )
            .test_support()
    }

    /// Follows the pointer while a tab is held, wherever it goes. Not gpui's own drag: while one
    /// is on, the sheet shows the project's panes for a session to drop on.
    fn drag_watch(
        &self,
        strip: &Entity<Strip>,
        hover: &Entity<Hover<PathBuf>>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (strip, hover) = (strip.clone(), hover.clone());
        let workspace = cx.entity();
        let paint = move |_, _, window: &mut Window, _: &mut App| {
            let (state, workspace_at) = (strip.clone(), workspace.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let tabs = &workspace_at.read(cx).tabs;
                let from = (state.read(cx).press.as_ref()).and_then(|p| tabs.at(&p.folder));
                let count = tabs.list.len();
                state.update(cx, |strip, cx| {
                    let (Some(press), Some(from)) = (&mut strip.press, from) else {
                        return;
                    };
                    if event.pressed_button != Some(MouseButton::Left) {
                        strip.press = None;
                        return cx.notify();
                    }
                    let x = event.position.x;
                    if press.to.is_none() && (x - press.from).abs() < px(DRAG) {
                        return;
                    }
                    let sides = |ix| strip.scroll.bounds_for_item(ix);
                    let tabs: Vec<_> = (0..count)
                        .filter_map(sides)
                        .map(|b| (b.left(), b.right()))
                        .collect();
                    if tabs.len() != count {
                        return;
                    }
                    let to = Some(drop_place(from, x - strip.scroll.offset().x, &tabs));
                    if press.to != to {
                        press.to = to;
                        cx.notify();
                    }
                });
                if state
                    .read(cx)
                    .press
                    .as_ref()
                    .is_some_and(|p| p.to.is_some())
                {
                    hover.update(cx, |h, cx| h.close(cx));
                }
            });
            let (strip, workspace) = (strip.clone(), workspace.clone());
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(press) = strip.update(cx, |strip, _| strip.press.take()) else {
                    return;
                };
                cx.notify(workspace.entity_id());
                let Some(to) = press.to else { return };
                strip.update(cx, |strip, _| strip.dragged = true);
                let strip = strip.clone();
                window.defer(cx, move |_, cx| {
                    strip.update(cx, |strip, _| strip.dragged = false)
                });
                workspace.update(cx, |w, cx| {
                    if let Some(from) = w.tabs.at(&press.folder) {
                        w.move_tab(from, to, cx);
                    }
                    // The press took the focus.
                    if w.in_project(cx) {
                        w.focus_pane(w.focused_pane, window, cx);
                    }
                });
            });
        };
        canvas(|_, _, _| {}, paint).absolute().size_0()
    }

    /// "+": the folders wai knows, with a filter, and the ways to another one.
    fn add_button(&self, strip: &Entity<Strip>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (workspace, state) = (cx.entity().downgrade(), strip.clone());
        let adding = strip.read(cx).adding.as_ref();
        let field = adding.map(|adding| adding.field.focus_handle(cx));
        let button = Button::new("project-add")
            .ghost()
            .flex_none()
            .size(px(30.))
            .p_0()
            .rounded(px(campo::RADIUS))
            .accessibility_label("Open a project")
            .tooltip("Open a project")
            .child(
                Icon::new(Lucide::Plus)
                    .size(px(17.))
                    .text_color(aurora::nevoa(cx)),
            );
        Popover::new("project-add-menu")
            .appearance(false)
            .trigger(button)
            .open(adding.is_some())
            .when_some(field, |el, field| el.track_focus(&field))
            .on_open_change({
                let workspace = workspace.clone();
                move |open, window, cx| match open {
                    true => _ = workspace.update(cx, |w, cx| w.start_adding(&state, window, cx)),
                    false => state.update(cx, |strip, cx| {
                        strip.adding = None;
                        cx.notify();
                    }),
                }
            })
            .content({
                let strip = strip.clone();
                move |_, _, cx| add_menu(&strip, &workspace, cx)
            })
    }

    fn start_adding(&self, strip: &Entity<Strip>, window: &mut Window, cx: &mut Context<Self>) {
        let recent = self.recent_projects(cx);
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Search projects"));
        let state = cx.new(|cx| CommandState::new(window, cx));
        let known = recent.clone();
        strip.update(cx, |strip, cx| {
            let typed = cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            // Those of History may be gone from the disk, which is not read on this thread.
            let here = cx.background_spawn(async move {
                known.into_iter().filter(|f| f.is_dir()).collect::<Vec<_>>()
            });
            let gone = cx.spawn(async move |strip, cx| {
                let here = here.await;
                strip
                    .update(cx, |strip, cx| {
                        if let Some(adding) = &mut strip.adding {
                            adding.recent = here;
                            cx.notify();
                        }
                    })
                    .ok();
            });
            strip.adding = Some(Adding {
                field: field.clone(),
                state,
                recent,
                _typed: typed,
                _gone: gone,
            });
        });
        cx.notify();
        window.defer(cx, move |window, cx| {
            field.update(cx, |field, cx| field.focus(window, cx))
        });
    }

    fn add(&mut self, add: Add, window: &mut Window, cx: &mut Context<Self>) {
        match add {
            Add::Project(folder) => self.visit(&folder, window, cx),
            Add::Choose => self.open_folder(&OpenFolder, window, cx),
            Add::Clone => {
                let this = cx.entity().downgrade();
                crate::chat::clone_dialog(
                    move |url, parent, window, cx| {
                        this.update(cx, |w, cx| w.clone_project(url, parent, window, cx))
                            .ok();
                    },
                    window,
                    cx,
                )
            }
        }
    }
}

/// What "+" opens: the projects that hold what was typed, then the two other ways, always there.
fn add_menu(strip: &Entity<Strip>, workspace: &WeakEntity<Workspace>, cx: &mut App) -> AnyElement {
    let Some(adding) = &strip.read(cx).adding else {
        return div().into_any_element();
    };
    let (field, state) = (adding.field.clone(), adding.state.clone());
    let query = field.read(cx).value().trim().to_lowercase();
    let open = |folder: &Path| {
        let of = |w: &Workspace, _: &App| w.tabs.at(folder).is_some();
        workspace.read_with(cx, of).unwrap_or_default()
    };
    let found: Vec<_> = (adding.recent.iter())
        .filter(|folder| shown(folder).to_lowercase().contains(&query))
        .map(|folder| (folder.clone(), open(folder)))
        .collect();
    let row = |icon: Lucide, name: String, path: String, end: &'static str| {
        CommandItem::new()
            .label(format!("{name} {path}"))
            .child(move |_, cx| {
                let faint = aurora::nevoa(cx);
                let small = fonts::ui(cx, 12.);
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .text_size(fonts::ui(cx, 13.))
                    .child(Icon::new(icon).size(px(15.)).text_color(faint))
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(180.))
                            .truncate()
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(small)
                            .text_color(faint)
                            .child(path.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(small)
                            .text_color(faint)
                            .child(end),
                    )
            })
    };
    let projects = found.iter().map(|(folder, open)| {
        let around = folder.parent().map(shown).unwrap_or_default();
        let end = if *open { "Open" } else { "" };
        row(Lucide::Folder, folder_name(folder), around, end)
    });
    let ways = [
        (
            row(
                Lucide::FolderOpen,
                "Choose a folder…".into(),
                String::new(),
                if cfg!(target_os = "macos") {
                    "⌘O"
                } else {
                    "Ctrl+O"
                },
            ),
            Add::Choose,
        ),
        (
            row(
                Lucide::GitFork,
                "Clone a repository…".into(),
                String::new(),
                "",
            ),
            Add::Clone,
        ),
    ];
    let (ways, act): (Vec<_>, Vec<_>) = ways.into_iter().unzip();
    let mut command = Command::new(&state);
    let mut picks = vec![act];
    if !found.is_empty() {
        command = (command.group(CommandGroup::new().label("Recent").items(projects))).separator();
        let folders = found.iter().map(|(folder, _)| Add::Project(folder.clone()));
        picks.insert(0, folders.collect());
    }
    let (strip, workspace) = (strip.clone(), workspace.clone());
    let command = command
        .group(CommandGroup::new().items(ways))
        .bordered(false)
        .searchable(false)
        .max_h(px(360.))
        .bg(transparent_black())
        .header(move |_, _, cx| {
            h_flex()
                .h(px(40.))
                .px(px(14.))
                .gap(px(8.))
                .border_b_1()
                .border_color(aurora::borda(cx))
                .child(
                    Icon::new(Lucide::Search)
                        .size(px(15.))
                        .text_color(aurora::nevoa(cx)),
                )
                .child(
                    Input::new(&field)
                        .appearance(false)
                        .with_size(Size::Small)
                        .flex_1(),
                )
        })
        .on_confirm(move |at, window, cx| {
            let add = picks.get(at.section).and_then(|picks| picks.get(at.row));
            let Some(add) = add.cloned() else { return };
            strip.update(cx, |strip, cx| {
                strip.adding = None;
                cx.notify();
            });
            (workspace.update(cx, |w, cx| w.add(add, window, cx))).ok();
        });
    aurora::float(cx)
        .id("project-adding")
        .w(px(340.))
        .overflow_hidden()
        .child(command)
        .test_support()
        .into_any_element()
}
