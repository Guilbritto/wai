//! Home, and what a pane without a session shows.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use chrono::{DateTime, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::PanelLocation;
use wai_settings::{agent_label, shown};

use super::{Pane, Workspace, folder_name};
use crate::agents::AgentStatus;
use crate::app::{NewSession, OpenFolder, OpenPalette, ToggleSidebar};
use crate::appearance::fonts;
use crate::campo::menu::Menu as _;
use crate::chat::{DraftView, signed_out};
use crate::faces::{self, Mood};
use crate::settings_view::Section;
use crate::sidebar::{Bucket, LastFolder, place, short_age};
use crate::workspace::Place;
use crate::{aurora, campo, nav};

const ASK: &str = "What are we building?";
/// Home's column.
const PAGE: f32 = 640.;
/// How many of the last folders Home names.
const RECENT: usize = 5;

/// The pages of Settings about what the agents have at hand: a row's id, its name, the page.
const LIBRARY: [(&str, &str, Section); 6] = [
    ("home-nav-skills", "Skills", Section::Skills),
    ("home-nav-agents", "Agents", Section::Agents),
    ("home-nav-mcp", "MCP servers", Section::Mcp),
    ("home-nav-plugins", "Plugins", Section::Plugins),
    ("home-nav-hooks", "Hooks", Section::Hooks),
    (
        "home-nav-instructions",
        "Instructions",
        Section::Instructions,
    ),
];

/// A group of rows of Home's column, under its name.
fn group(label: &'static str, cx: &App) -> Div {
    v_flex()
        .w_full()
        .pt(px(28.))
        .child(nav::heading(label, cx).mt(px(0.)).px(px(12.)))
}

/// A row of Home's column, as wide as the message box.
fn big_row(id: impl Into<ElementId>, label: String, cx: &App) -> Stateful<Div> {
    let (hover, ring) = (aurora::hover_over(cx), cx.theme().ring);
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .w_full()
        .gap(px(10.))
        .px(px(11.))
        .rounded(px(10.))
        .border_1()
        .border_color(transparent_black())
        .text_size(fonts::ui(cx, 14.))
        .cursor_pointer()
        .hover(move |el| el.bg(hover))
        .focus_visible(move |el| el.border_color(ring))
}

impl Workspace {
    /// The open projects' folders, in their tabs' order.
    pub(crate) fn open_folders(&self) -> Vec<PathBuf> {
        let tabs = self.tabs.list.iter();
        tabs.map(|tab| tab.folder.clone()).collect()
    }

    /// While Home shows, its message box is there and follows the default agent, the open
    /// projects and, with nothing typed, the folder new sessions start in.
    pub(super) fn sync_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.extensions_open || self.settings_view.is_some();
        let Some(agent) = self.default_agent().filter(|_| !page) else {
            return;
        };
        if self.shown_place() != Place::Home {
            return;
        }
        let folder = self.start_folder();
        let Some((home, last)) = &mut self.home else {
            let home = self.new_draft(agent, folder.clone(), None, window, cx);
            home.update(cx, |d, _| d.home = true);
            self.home = Some((home, folder));
            // The window has the keys until the box is there.
            if self.focus.is_focused(window) {
                self.regain_focus(window, cx);
            }
            return;
        };
        let home = home.clone();
        let moved = std::mem::replace(last, folder.clone()) != folder;
        let stale = home.read(cx).data.open != self.open_folders();
        let data = stale.then(|| self.draft_data(cx));
        home.update(cx, |d, cx| {
            if let Some(data) = data {
                d.set_data(data, cx);
            }
            if d.agent != agent {
                d.set_agent(agent, cx);
            }
            if moved && !d.prompt_typed(cx) {
                d.set_folder(folder, cx);
            }
        });
    }

    /// Sends Home's message box: its project's tab shows with the new session in it, and Home
    /// gets another box. What cannot start stays here and says why.
    pub(crate) fn send_from_home(
        &mut self,
        draft: Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (ready, folder) = {
            let d = draft.read(cx);
            (d.can_send(cx) && d.folder.is_dir(), d.folder.clone())
        };
        if !ready || Self::draft_mention(&draft, cx).is_some() {
            return self.send_draft(draft, window, cx);
        }
        self.home = None;
        draft.update(cx, |d, cx| {
            d.home = false;
            d.notice = None;
            cx.notify();
        });
        self.drafts.push(draft.clone());
        self.enter_project(cx);
        self.open_tab(&folder, window, cx);
        let ix = self.session_pane();
        self.panes[ix] = Pane::Draft(draft.clone());
        self.focus_pane(ix, window, cx);
        self.send_draft(draft, window, cx);
    }

    /// Goes to `folder`'s project; a folder that is gone says so.
    fn go_to_folder(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if !folder.is_dir() {
            let text = format!("The folder {} no longer exists.", shown(folder));
            return window.push_notification(campo::toast::warn(text, cx), cx);
        }
        self.show_place(Place::Project, window, cx);
        self.open_tab(folder, window, cx);
    }

    /// The last folders with no tab open, the newest first, each with its last session's age.
    fn recent_folders(&self, cx: &App) -> Vec<(PathBuf, Option<String>)> {
        let now = Utc::now();
        let age = |last: DateTime<Utc>| short_age((now - last).to_std().unwrap_or_default());
        (self.last_folders(cx).iter())
            .map(|(folder, last)| (folder.clone(), last.map(age)))
            .collect()
    }

    /// Those folders with the date of each one's last session. It reads all of History, so it is
    /// kept until the workspace notifies: Home is drawn again at each key typed in its box.
    fn last_folders(&self, cx: &App) -> Rc<Vec<LastFolder>> {
        if let Some(kept) = &*self.lines.folders.borrow() {
            return kept.clone();
        }
        let mut folders = self.recent_projects(cx);
        folders.retain(|folder| self.tabs.at(folder).is_none());
        folders.truncate(RECENT);
        let last = |folder: &PathBuf| {
            let rows = (self.history.iter()).filter(|(cwd, _)| self.tabs.home(cwd) == *folder);
            let dates = rows.filter_map(|(_, row)| row.updated_at.as_deref());
            let dates = dates.filter_map(|at| DateTime::parse_from_rfc3339(at).ok());
            dates.map(|at| at.to_utc()).max()
        };
        let folders = folders.into_iter();
        let folders = folders.map(|folder| (folder.clone(), last(&folder)));
        let folders = Rc::new(folders.collect::<Vec<_>>());
        *self.lines.folders.borrow_mut() = Some(folders.clone());
        folders
    }

    /// Home: the message box, or what keeps the agent from starting, over the open projects and
    /// the last folders.
    pub(super) fn render_home(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let problem = self.default_agent().is_none()
            || self.agent_missing(cx).is_some()
            || self.agent_problem(cx).is_some();
        let state = (problem || self.first_run(cx)).then(|| {
            let state = self.no_session(self.focused_pane, None, true, cx);
            state.h_auto().pb(px(28.))
        });
        let heading = state.is_none().then(|| {
            div()
                .id("home-heading")
                .role(Role::Heading)
                .aria_label(ASK)
                .test_support()
                .pb(px(28.))
                .text_center()
                .text_size(fonts::ui(cx, 30.))
                .line_height(relative(1.2))
                .font_weight(FontWeight::SEMIBOLD)
                .child(ASK)
        });
        let form = (self.home.as_ref()).filter(|_| !problem);
        let form = form.map(|(home, _)| home.clone());
        let top = (window.viewport_size().height * 0.12).max(px(24.));
        let list = v_flex()
            .w_full()
            .max_w(px(PAGE))
            .children(self.open_projects(cx))
            .children(self.recent_rows(cx));
        let page = v_flex()
            .w_full()
            .pt(top)
            .pb(px(40.))
            .children(state)
            .children(heading)
            .children(form)
            .child(h_flex().w_full().px(px(24.)).justify_center().child(list));
        div()
            .id("home")
            .size_full()
            .overflow_y_scroll()
            .debug_selector(|| "place".into())
            .child(page)
    }

    /// "Open projects": a row each, with the faces of its sessions and how many wait or work. The
    /// faces come after the name, so the names stand on one line, those of the last folders too.
    fn open_projects(&self, cx: &Context<Self>) -> Option<Div> {
        let rows = self.tabs.list.iter().enumerate().map(|(ix, tab)| {
            let mut sessions: Vec<_> = (self.visible_sessions())
                .filter(|s| self.tab_of(s, cx) == tab.folder)
                .map(|s| s.read(cx))
                .filter(|s| place(s) != Bucket::Done)
                .collect();
            // The three shown are the ones that matter most.
            sessions.sort_by_key(|s| place(s) as usize);
            let working = sessions.iter().filter(|s| place(s) == Bucket::Working);
            let working = working.count();
            let faces: Vec<_> = (sessions.iter().take(3))
                .map(|s| (SharedString::from(s.id.clone()), Mood::of(s)))
                .collect();
            let faces = (!faces.is_empty()).then(|| faces::pile(&faces, 28., cx));
            let waiting = self.waiting_in(&tab.folder, cx);
            let (says, ink) = match (waiting, working) {
                (0, 0) => (None, aurora::nevoa(cx)),
                (0, n) => (Some(format!("{n} working")), aurora::nevoa(cx)),
                (n, _) => (Some(format!("{n} waiting for you")), aurora::brasa_text(cx)),
            };
            let name = folder_name(&tab.folder);
            let label = match &says {
                Some(says) => format!("{name}, {says}"),
                None => name.clone(),
            };
            let folder = tab.folder.clone();
            big_row(("home-open", ix), label, cx)
                .h(px(52.))
                .child(nav::glyph(Lucide::Folder, false, cx))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .children(faces),
                )
                .children(says.map(|says| {
                    nav::note(says, cx)
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(ink)
                }))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.go_to_folder(&folder, window, cx)),
                )
                .test_support()
        });
        let rows: Vec<_> = rows.collect();
        (!rows.is_empty()).then(|| group("Open projects", cx).children(rows))
    }

    /// "Recent folders": the last ones closed or known from History.
    fn recent_rows(&self, cx: &Context<Self>) -> Option<Div> {
        let rows = self.recent_folders(cx).into_iter().enumerate();
        let rows = rows.map(|(ix, (folder, age))| {
            let name = folder_name(&folder);
            let parent = folder.parent().map(shown).unwrap_or_default();
            let label = format!("{name}, in {parent}");
            big_row(("home-recent", ix), label, cx)
                .h(px(40.))
                .child(nav::glyph(Lucide::Folder, false, cx))
                .child(
                    div()
                        .flex_none()
                        .max_w(relative(0.5))
                        .truncate()
                        .child(name),
                )
                .child(nav::note(parent, cx).flex_1().min_w_0().truncate())
                .children(age.map(|age| nav::note(age, cx)))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.go_to_folder(&folder, window, cx)),
                )
                .test_support()
        });
        let rows: Vec<_> = rows.collect();
        (!rows.is_empty()).then(|| group("Recent folders", cx).children(rows))
    }

    /// Left of Home and of History: search, the places, the library's pages of Settings, the last
    /// folders and the way to open another. Folded, its icons alone.
    pub(super) fn render_home_nav(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let folded = self.left_folded();
        let foot = self.ext_host.read(cx).panel_at(PanelLocation::SidebarFoot);
        let foot = foot.filter(|_| !folded).map(|p| {
            div()
                .id("sidebar-foot")
                .debug_selector(|| "sidebar-foot".into())
                .flex_none()
                .max_h(relative(0.5))
                .border_t_1()
                .border_color(cx.theme().border)
                .child(p.view.clone())
        });
        let content = match folded {
            true => self.home_icons(cx),
            false => self.home_rows(window, cx),
        };
        let width = match folded {
            true => px(nav::FOLDED),
            false => Self::list_width(window),
        };
        v_flex()
            .flex_none()
            .h_full()
            .w(width)
            .py(px(5.))
            .px(px(10.))
            .debug_selector(|| "sidebar".into())
            .child(content.flex_1().min_h_0())
            .children(foot)
            .into_any_element()
    }

    /// The places, each with its id, icon and name.
    fn place_rows(&self) -> [(&'static str, Lucide, &'static str, Place, bool); 3] {
        let at = self.shown_place();
        [
            (
                "home-nav-projects",
                Lucide::FolderOpen,
                "Projects",
                Place::Home,
            ),
            ("home-nav-room", Lucide::LayoutGrid, "Room", Place::Room),
            (
                "home-nav-history",
                Lucide::RotateCcwClock,
                "History",
                Place::History,
            ),
        ]
        .map(|(id, icon, label, place)| {
            (id, icon, label, place, at == place && !self.extensions_open)
        })
    }

    fn home_rows(&self, window: &Window, cx: &Context<Self>) -> Div {
        let places = self.place_rows().map(|(id, icon, label, place, on)| {
            nav::row(id, nav::glyph(icon, on, cx), label, on, cx)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_place(place, window, cx)),
                )
                .test_support()
        });
        let library = LIBRARY.map(|(id, label, section)| {
            nav::row(id, nav::glyph(section.icon(), false, cx), label, false, cx)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_settings(section, None, window, cx)
                }))
                .test_support()
        });
        let recent = self.recent_folders(cx).into_iter().enumerate();
        let recent = recent.map(|(ix, (folder, age))| {
            let icon = nav::glyph(Lucide::Folder, false, cx);
            nav::row(
                ("home-nav-recent", ix),
                icon,
                folder_name(&folder),
                false,
                cx,
            )
            .children(age.map(|age| nav::note(age, cx)))
            .tooltip(campo::tip(&shown(&folder)))
            .on_click(
                cx.listener(move |this, _, window, cx| this.go_to_folder(&folder, window, cx)),
            )
            .test_support()
        });
        let recent: Vec<_> = recent.collect();
        let key = Kbd::binding_for_action(&OpenPalette, Some("Workspace"), window);
        let search = nav::row(
            "home-search",
            nav::glyph(Lucide::Search, false, cx),
            "Search",
            false,
            cx,
        )
        .children(key.map(|key| nav::note("", cx).flex().child(key.appearance(false))))
        .on_click(cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)))
        .test_support();
        let hide = campo::bar_button(
            "sidebar-hide",
            Lucide::PanelLeft,
            campo::keys("Hide sidebar (⌘B)", "Hide sidebar (Ctrl+B)"),
            30.,
            false,
            cx,
        )
        .on_click(
            cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx)),
        )
        .test_support();
        let body = v_flex()
            .id("home-nav")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(2.))
            .pt(px(8.))
            .children(places)
            .child(nav::heading("Library", cx))
            .children(library)
            .child(self.templates_row(cx))
            .when(!recent.is_empty(), |el| {
                el.child(nav::heading("Recent", cx)).children(recent)
            });
        let open = campo::button(Button::new("home-open-folder"), cx)
            .icon(Lucide::FolderOpen)
            .label("Open a project")
            .tooltip_with_action("Open a project", &OpenFolder, Some("Workspace"))
            .w_full()
            .h(px(36.))
            .rounded(px(10.))
            .on_click(cx.listener(|this, _, window, cx| this.open_folder(&OpenFolder, window, cx)));
        v_flex()
            .child(
                h_flex()
                    .gap(px(4.))
                    .child(search.flex_1().w_0())
                    .child(hide),
            )
            .child(body)
            .child(div().flex_none().pt(px(8.)).child(open))
    }

    /// `home_rows` folded: the same, without the last folders.
    fn home_icons(&self, cx: &Context<Self>) -> Div {
        let button = |id: &'static str, icon, label: &'static str, on| {
            campo::bar_button(id, icon, label, nav::ICON, on, cx)
        };
        let show = button(
            "sidebar-show",
            Lucide::PanelLeft,
            campo::keys("Show sidebar (⌘B)", "Show sidebar (Ctrl+B)"),
            false,
        )
        .on_click(
            cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx)),
        )
        .test_support();
        let search = button("home-search", Lucide::Search, "Search", false)
            .on_click(
                cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)),
            )
            .test_support();
        let places = self.place_rows().map(|(id, icon, label, place, on)| {
            button(id, icon, label, on)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_place(place, window, cx)),
                )
                .test_support()
        });
        let library = LIBRARY.map(|(id, label, section)| {
            button(id, section.icon(), label, false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_settings(section, None, window, cx)
                }))
                .test_support()
        });
        let open = button(
            "home-open-folder",
            Lucide::FolderPlus,
            campo::keys("Open a project (⌘O)", "Open a project (Ctrl+O)"),
            false,
        )
        .on_click(cx.listener(|this, _, window, cx| this.open_folder(&OpenFolder, window, cx)))
        .test_support();
        let line = || {
            let line = div().flex_none().h(px(1.)).w(px(20.)).my(px(6.));
            line.bg(aurora::borda(cx))
        };
        let body = v_flex()
            .id("home-nav")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .gap(px(2.))
            .child(search)
            .children(places)
            .child(line())
            .children(library)
            .child(self.templates_icon(cx));
        v_flex()
            .items_center()
            .gap(px(2.))
            .child(show)
            .child(body)
            .child(open)
    }

    /// "Templates": each starts a session of its own.
    fn templates_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let content = h_flex()
            .w_full()
            .gap(px(10.))
            .child(nav::glyph(Lucide::LayoutTemplate, false, cx))
            .child(div().flex_1().child("Templates"))
            .child(
                Icon::new(Lucide::ChevronRight)
                    .size(px(12.))
                    .text_color(aurora::nevoa(cx)),
            );
        let row = Button::new("home-nav-templates")
            .ghost()
            .accessibility_label("Templates")
            .w_full()
            .h(px(34.))
            .px(px(9.))
            .rounded(px(10.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta_2(cx))
            .child(content);
        self.templates_from(row, cx)
    }

    fn templates_icon(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let button = Button::new("home-nav-templates")
            .ghost()
            .tooltip("Templates")
            .accessibility_label("Templates")
            .icon(Icon::new(Lucide::LayoutTemplate).size(px(17.)))
            .size(px(nav::ICON))
            .rounded(px(10.))
            .text_color(aurora::nevoa(cx));
        self.templates_from(button, cx)
    }

    /// `button` opens the templates' menu.
    fn templates_from(&self, button: Button, cx: &Context<Self>) -> impl IntoElement + use<> {
        let names: Vec<_> = (self.all_templates(cx).iter())
            .map(|t| wai_ext::panel::clamp(&t.name, crate::palette::TITLE_CHARS))
            .collect();
        let workspace = cx.weak_entity();
        button.dropdown_menu(move |menu, _, _| {
            if names.is_empty() {
                return menu
                    .dressed()
                    .row(PopupMenuItem::new("No templates yet").disabled(true));
            }
            names
                .iter()
                .enumerate()
                .fold(menu.dressed(), |menu, (ix, name)| {
                    let workspace = workspace.clone();
                    menu.row(
                        PopupMenuItem::new(name.clone()).on_click(move |_, window, cx| {
                            let start = |w: &mut Self, cx: &mut Context<Self>| {
                                w.start_template(ix, window, cx)
                            };
                            workspace.update(cx, start).ok();
                        }),
                    )
                })
        })
    }

    /// The default agent when its program is not there, and the program its command names.
    fn agent_missing(&self, cx: &App) -> Option<(String, String)> {
        let id = self.default_agent()?;
        let registry = self.registry.read(cx);
        // One that runs is there: no look on the disk at each draw.
        if matches!(registry.status(&id), Some(AgentStatus::Ready(_))) {
            return None;
        }
        let command = registry.command(&id)?.to_string();
        let program = wai_agent::program_name(&command)?;
        let missing = wai_agent::program(&command).is_none();
        missing.then(|| (id, program.display().to_string()))
    }

    /// Nothing to resume and no session open, the agent listing its history already: wai has
    /// not been used here yet.
    fn first_run(&self, cx: &App) -> bool {
        let ready = self
            .default_agent()
            .and_then(|a| self.registry.read(cx).status(&a).cloned())
            .is_some_and(|status| matches!(status, AgentStatus::Ready(_)));
        ready && self.history.is_empty() && self.visible_sessions().next().is_none()
    }

    /// What an empty pane says is wrong with the default agent, if anything.
    pub(crate) fn agent_problem(&self, cx: &App) -> Option<String> {
        let agent = self.default_agent()?;
        match self.registry.read(cx).status(&agent)? {
            AgentStatus::SignedOut => Some(signed_out(&agent)),
            AgentStatus::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }

    /// Why there is no session here and what to do about it: the agent's problem, the first run,
    /// or the start hint. In a pane the hint shows only while no session is open.
    fn no_session(&self, ix: usize, error: Option<&String>, home: bool, cx: &Context<Self>) -> Div {
        let problem = error.cloned().or_else(|| self.agent_problem(cx));
        let agent = self.default_agent().map(|a| agent_label(&a));
        let new_session = Button::new(("new-session", ix))
            .label("New session")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focused_pane = ix;
                this.new_session(&NewSession, window, cx);
            }));
        // The default agent's CLI is missing: its card says so (`states.html`, "Agent not
        // installed"), with the way to install it.
        let missing = match error {
            None => self.agent_missing(cx),
            Some(_) => None,
        };
        let first_run = self.first_run(cx);
        // Of this project: those of the others are not in its list.
        let none = !self.visible_sessions().any(|s| self.in_tab(s, cx));
        match (problem, none) {
            _ if let Some((id, program)) = missing
                && (none || home) =>
            {
                let label = agent_label(&id);
                let install = wai_settings::builtin(&id).map(|agent| agent.install);
                // A name is looked for on PATH. A path is where it says, on a line of its own:
                // it would break at its first slash.
                let (find, end) = match Path::new(&program).components().count() {
                    1 => ("and could not find ", " on your PATH."),
                    _ => ("and there is no program at\n", ""),
                };
                let start = format!("wai runs {label} through its CLI {find}");
                let code = start.len()..start.len() + program.len();
                let why = campo::code_text(
                    format!("{start}{program}{end}"),
                    vec![code],
                    fonts::editor_family(cx),
                    HighlightStyle::color(cx.theme().foreground),
                );
                let how = campo::primary(
                    Button::new(("empty-install", ix))
                        .label("How to install")
                        .on_click(cx.listener(move |this, _, window, cx| match install {
                            Some(url) if url.starts_with("https://") => cx.open_url(url),
                            _ => this.open_settings(Section::Ai, None, window, cx),
                        })),
                    cx,
                );
                campo::empty(
                    Lucide::Bot,
                    format!("{label} is not installed"),
                    Some(why.into_any_element()),
                    vec![how.into_any_element()],
                    cx,
                )
            }
            (Some(text), _) => {
                let signed_out = matches!(
                    (error, self.default_agent()),
                    (None, Some(a)) if matches!(self.registry.read(cx).status(&a), Some(AgentStatus::SignedOut))
                );
                let title = match (error, &agent) {
                    (None, Some(agent)) if signed_out => format!("{agent} is signed out"),
                    (None, Some(agent)) => format!("{agent} failed to start"),
                    _ => "Could not open the session".to_string(),
                };
                let settings = Button::new(("empty-settings", ix))
                    .label("Open settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings(Section::Ai, None, window, cx)
                    }));
                // Signed out, it needs the user, and the text says how; the rest failed.
                if signed_out {
                    let settings = campo::primary(settings, cx).into_any_element();
                    let how = Some(text.into_any_element());
                    campo::empty(Lucide::LogIn, title, how, vec![settings], cx)
                } else {
                    let again = match error {
                        // This pane's session did not open: another may.
                        Some(_) => new_session,
                        None => Button::new(("empty-retry", ix))
                            .label("Try again")
                            .on_click(cx.listener(|this, _, _, cx| this.start_agent(cx))),
                    };
                    let actions = vec![
                        campo::primary(again, cx).into_any_element(),
                        campo::button(settings, cx).into_any_element(),
                    ];
                    campo::failed(title, text, actions, cx)
                }
            }
            // The first run: nothing started and nothing to resume yet.
            (None, true) if first_run => {
                let open =
                    Button::new(("open-folder", ix))
                        .label("Open folder…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_folder(&OpenFolder, window, cx)
                        }));
                // wai opened in a folder of the user's: it can start there. Opened from the
                // Finder it is in their home, which is no project.
                let folder = match self.home.as_ref().filter(|_| home) {
                    Some((form, _)) => form.read(cx).folder.clone(),
                    None => self.start_folder(),
                };
                let (text, actions) = match dirs::home_dir().is_some_and(|home| home == folder) {
                    true => (
                        "Pick a folder to start your first session. Nothing runs until you send a message."
                            .to_string(),
                        vec![campo::primary(open, cx)],
                    ),
                    false => (
                        format!(
                            "Your first session starts in {}, or in another folder you open. Nothing runs until you send a message.",
                            folder_name(&folder)
                        ),
                        // In Home the message box starts it.
                        (!home)
                            .then(|| campo::primary(new_session, cx))
                            .into_iter()
                            .chain([campo::button(open, cx)])
                            .collect(),
                    ),
                };
                campo::empty(
                    Lucide::FolderOpen,
                    "Welcome to wai",
                    Some(text.into_any_element()),
                    actions.into_iter().map(|b| b.into_any_element()).collect(),
                    cx,
                )
            }
            (None, none) if none || home => {
                let recent = campo::button(
                    Button::new(("open-recent", ix))
                        .label("Show history")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.show_place(Place::History, window, cx)
                        })),
                    cx,
                );
                let (title, text) = match none {
                    true => (
                        "No session open",
                        "Start one, or pick up where you left off.",
                    ),
                    false => ("Start a session", "Or pick up where you left off."),
                };
                campo::empty(
                    Lucide::MessageSquarePlus,
                    title,
                    Some(text.into_any_element()),
                    vec![
                        campo::primary(new_session, cx).into_any_element(),
                        recent.into_any_element(),
                    ],
                    cx,
                )
            }
            (None, _) => div().size_full(),
        }
    }

    pub(super) fn empty_pane(
        &self,
        ix: usize,
        error: Option<&String>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .size_full()
            .child(self.no_session(ix, error, false, cx))
            // In a split its × drops it, and one that failed to open is dismissed. A lone empty
            // pane has nothing to close.
            .when(self.panes.len() > 1 || error.is_some(), |el| {
                let close = Button::new("pane-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Close pane")
                    .accessibility_label("Close pane")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // The panes may have changed since this frame drew.
                        if matches!(this.panes.get(ix), Some(Pane::Empty(_))) {
                            this.close_pane(ix, window, cx);
                        }
                    }));
                // Shown on hover: the mockup's empty pane has no ×.
                el.relative().group("empty-pane").child(
                    div()
                        .absolute()
                        .top_2()
                        .right_2()
                        .opacity(0.)
                        .group_hover("empty-pane", |s| s.opacity(1.))
                        .child(close),
                )
            })
    }
}
