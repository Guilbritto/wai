//! The search over everything (⌘K, ⌘⇧P): wai's own actions, the templates, the enabled extensions'
//! commands, a new session per agent, the sessions, the projects and, once something is typed, the
//! files of the project on screen.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, IndexPath, Sizable as _, Size, WindowExt as _, h_flex};
use gpui_kit::*;
use wai_ext::panel::clamp;
use wai_ext::{CommandSpec, ExtId};
use wai_project::Entry as File;
use wai_settings::{agent_label, shown};

use crate::app::{
    NewSession, OpenFolder, OpenPalette, SearchProject, ToggleSidebar, ToggleTerminal,
};
use crate::appearance::fonts;
use crate::aurora;
use crate::chat::ChatSession;
use crate::faces::{Mood, face};
use crate::settings_view::Section;
use crate::sidebar::session_title;
use crate::tools::Tool;
use crate::topbar::state_word;
use crate::workspace::{Place, Workspace, folder_name};

/// The most files read from a project, and the most listed.
const FILES: usize = 20_000;
const FOUND: usize = 50;

/// How well `label` answers `query` (lowercase), 0 the best: it is it, it starts with it, a word
/// of it does, it holds it, or `detail` holds it. `None`: not at all.
fn rank(label: &str, detail: &str, query: &str) -> Option<u8> {
    let label = label.to_lowercase();
    if label == query {
        return Some(0);
    }
    let mut at = label.match_indices(query).map(|(at, _)| at).peekable();
    match at.peek() {
        Some(0) => Some(1),
        Some(_) => {
            let word = |at: usize| !label[..at].ends_with(char::is_alphanumeric);
            Some(if at.any(word) { 2 } else { 3 })
        }
        None => detail.to_lowercase().contains(query).then_some(4),
    }
}

/// The rows that answer `query` (lowercase), the best first, under their headings, the one with
/// the best row first; as they are when nothing was typed.
fn ranked(groups: Vec<Group>, query: &str) -> Vec<Group> {
    if query.is_empty() {
        return groups;
    }
    let mut found: Vec<(u8, Group)> = (groups.into_iter())
        .filter_map(|(heading, rows)| {
            let mut rows: Vec<_> = (rows.into_iter())
                .filter_map(|row| Some((rank(&row.label, &row.detail, query)?, row)))
                .collect();
            rows.sort_by_key(|(rank, _)| *rank);
            let best = rows.first()?.0;
            Some((
                best,
                (heading, rows.into_iter().map(|(_, row)| row).collect()),
            ))
        })
        .collect();
    found.sort_by_key(|(best, _)| *best);
    found.into_iter().map(|(_, group)| group).collect()
}

/// The files of `files`, below `root`, that answer `query`, the best first, `FOUND` at most.
fn files_for(files: &[File], root: &Path, query: &str) -> Vec<Row> {
    let mut found: Vec<_> = (files.iter())
        .filter_map(|file| {
            let folder = file.path.parent()?.strip_prefix(root).ok()?;
            let folder = folder.to_string_lossy();
            Some((rank(&file.name, &folder, query)?, file, folder))
        })
        .collect();
    found.sort_by_key(|(rank, ..)| *rank);
    (found.into_iter().take(FOUND))
        .map(|(_, file, folder)| Row {
            detail: folder.into_owned().into(),
            ..Row::new(file.name.clone(), Entry::File(file.path.clone()))
        })
        .collect()
}

/// The project's files, read and searched off the UI thread.
#[derive(Default)]
struct Files {
    all: Arc<Vec<File>>,
    root: PathBuf,
    query: String,
    found: Vec<Row>,
    _read: Option<Task<()>>,
    _search: Option<Task<()>>,
}

impl Files {
    fn read(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = root.clone();
        let read = cx.background_spawn(async move {
            let mut files = wai_project::list_all(&folder, true, FILES);
            files.retain(|file| !file.is_dir);
            files
        });
        let read = cx.spawn_in(window, async move |this, cx| {
            let files = read.await;
            this.update_in(cx, |this, window, cx| {
                this.all = Arc::new(files);
                this.search(this.query.clone(), window, cx);
            })
            .ok();
        });
        Self {
            root,
            _read: Some(read),
            ..Self::default()
        }
    }

    /// Finds the files for `query`; the ones found before stay until then.
    fn search(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        self.query = query.clone();
        if query.is_empty() {
            self.found.clear();
            self._search = None;
            return;
        }
        let (all, root) = (self.all.clone(), self.root.clone());
        let found = cx.background_spawn(async move { files_for(&all, &root, &query) });
        self._search = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, _| {
                this.found = found;
                window.refresh();
            })
            .ok();
        }));
    }
}

/// A label an extension wrote (a title, a template or agent name), one line.
pub(crate) const TITLE_CHARS: usize = 80;

#[derive(Clone)]
pub(crate) enum Entry {
    NewSession,
    ToggleTerminal,
    ToggleSidebar,
    OpenFolder,
    Search,
    Tool(Tool),
    Place(Place),
    Extensions,
    Settings,
    CopyDiagnostics,
    Template(usize),
    Command(ExtId, CommandSpec),
    NewSessionWith(String),
    Session(Entity<ChatSession>),
    Project(PathBuf),
    File(PathBuf),
}

impl Entry {
    /// The icon at the start of the row.
    fn icon(&self) -> Lucide {
        match self {
            Entry::NewSession => Lucide::Plus,
            Entry::ToggleTerminal => Lucide::Terminal,
            Entry::ToggleSidebar => Lucide::PanelLeft,
            Entry::OpenFolder => Lucide::FolderOpen,
            Entry::Search => Lucide::Search,
            Entry::Place(Place::Home) => Lucide::House,
            Entry::Place(Place::Room) => Lucide::LayoutGrid,
            Entry::Place(_) => Lucide::RotateCcwClock,
            Entry::Tool(Tool::Files) => Lucide::FolderTree,
            Entry::Tool(Tool::Summary) => Lucide::ListChecks,
            Entry::Tool(_) => Lucide::Diff,
            Entry::Extensions => Lucide::Blocks,
            Entry::Settings => Lucide::Settings,
            Entry::CopyDiagnostics => Lucide::Copy,
            Entry::Template(_) => Lucide::LayoutTemplate,
            Entry::Command(..) => Lucide::Zap,
            Entry::NewSessionWith(_) | Entry::Session(_) => Lucide::Bot,
            Entry::Project(_) => Lucide::Folder,
            Entry::File(_) => Lucide::File,
        }
    }

    /// The shortcut shown at the right of the row, when the entry has one.
    fn keys(&self) -> Option<&'static str> {
        let mac = cfg!(target_os = "macos");
        let pick = |mac_keys, other| Some(if mac { mac_keys } else { other });
        match self {
            Entry::NewSession => pick("⌘N", "Ctrl+N"),
            Entry::ToggleTerminal => pick("⌃`", "Ctrl+`"),
            Entry::ToggleSidebar => pick("⌘B", "Ctrl+B"),
            Entry::OpenFolder => pick("⌘O", "Ctrl+O"),
            Entry::Settings => pick("⌘,", "Ctrl+,"),
            _ => None,
        }
    }
}

/// A row: its words, what it runs, and for what is not a command, where it is and how it stands.
#[derive(Clone)]
pub(crate) struct Row {
    pub(crate) label: SharedString,
    detail: SharedString,
    face: Option<(SharedString, Mood)>,
    state: Option<(&'static str, Hsla)>,
    entry: Entry,
}

impl Row {
    fn new(label: impl Into<SharedString>, entry: Entry) -> Self {
        Self {
            label: label.into(),
            detail: SharedString::default(),
            face: None,
            state: None,
            entry,
        }
    }

    fn draw(&self, cx: &App) -> Div {
        let faint = aurora::nevoa(cx);
        let small = |color: Hsla| {
            div()
                .flex_none()
                .text_size(fonts::ui(cx, 12.))
                .text_color(color)
        };
        let mark = match &self.face {
            Some((id, mood)) => face(id, *mood, 20., cx),
            None => Icon::new(self.entry.icon())
                .with_size(px(16.))
                .text_color(faint)
                .into_any_element(),
        };
        let mark = h_flex().flex_none().w(px(20.)).justify_center().child(mark);
        let label = div().min_w_0().truncate().child(self.label.clone());
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .text_size(fonts::ui(cx, 14.))
            .child(mark)
            .child(label)
            .child(
                small(faint)
                    .flex_1()
                    .min_w(px(40.))
                    .truncate()
                    .child(self.detail.clone()),
            )
            .children(self.state.map(|(word, color)| small(color).child(word)))
            .children(self.entry.keys().map(|keys| small(faint).child(keys)))
    }
}

/// A heading and its rows.
pub(crate) type Group = (&'static str, Vec<Row>);

fn query_of(field: &Entity<InputState>, cx: &App) -> String {
    field.read(cx).value().trim().to_lowercase()
}

impl Workspace {
    /// The palette's groups in order; empty ones are left out.
    pub(crate) fn palette(&self, cx: &App) -> Vec<Group> {
        let wai = vec![
            Row::new("New session", Entry::NewSession),
            Row::new("Toggle terminal", Entry::ToggleTerminal),
            Row::new("Toggle sidebar", Entry::ToggleSidebar),
            Row::new("Open folder…", Entry::OpenFolder),
            Row::new("Search", Entry::Search),
            Row::new("Home", Entry::Place(Place::Home)),
            Row::new("Room", Entry::Place(Place::Room)),
            Row::new("History", Entry::Place(Place::History)),
            Row::new("Files", Entry::Tool(Tool::Files)),
            Row::new("Summary", Entry::Tool(Tool::Summary)),
            Row::new("Review", Entry::Tool(Tool::Review)),
            Row::new("Extensions", Entry::Extensions),
            Row::new("Settings", Entry::Settings),
            Row::new("Copy diagnostics", Entry::CopyDiagnostics),
        ];
        let templates = (self.all_templates(cx).into_iter().enumerate())
            .map(|(ix, t)| Row::new(clamp(&t.name, TITLE_CHARS), Entry::Template(ix)));
        let commands = (self.ext_host.read(cx).commands().into_iter()).map(|(ext, command)| {
            let label = clamp(&command.title, TITLE_CHARS);
            Row::new(label, Entry::Command(ext, command))
        });
        let agents = (self.registry.read(cx).names().into_iter()).map(|a| {
            let label = clamp(
                &format!("New session with {}", agent_label(&a)),
                TITLE_CHARS,
            );
            Row::new(label, Entry::NewSessionWith(a))
        });
        let sessions = self.visible_sessions().map(|session| {
            let s = session.read(cx);
            Row {
                detail: folder_name(&self.tab_of(session, cx)).into(),
                face: Some((s.id.clone().into(), Mood::of(s))),
                state: Some(state_word(s, cx)),
                ..Row::new(
                    session_title(s).to_string(),
                    Entry::Session(session.clone()),
                )
            }
        });
        let projects = self.recent_projects(cx).into_iter().map(|folder| Row {
            detail: folder.parent().map(shown).unwrap_or_default().into(),
            ..Row::new(folder_name(&folder), Entry::Project(folder))
        });
        let groups = [
            ("wai", wai),
            ("Templates", templates.collect()),
            ("Commands", commands.collect()),
            ("New session", agents.collect()),
            ("Sessions", sessions.collect()),
            ("Projects", projects.collect()),
        ];
        groups.into_iter().filter(|(_, g)| !g.is_empty()).collect()
    }

    /// Opens the palette over the window; Enter (or a click) runs the row and closes it,
    /// Escape closes it.
    pub(crate) fn open_palette(
        &mut self,
        _: &OpenPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let all = self.palette(cx);
        let state = cx.new(|cx| CommandState::new(window, cx));
        // The capsule field is ours (the command's own search row is a plain line), so the
        // palette filters too: the command shows the rows that hold what was typed.
        let field = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search sessions, projects, files and commands")
        });
        let files = cx.new(|cx| Files::read(self.project.clone(), window, cx));
        let typed = {
            let (files, state) = (files.clone(), state.clone());
            cx.subscribe_in(&field, window, move |_, field, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = query_of(field, cx);
                    files.update(cx, |files, cx| files.search(query, window, cx));
                    // Enter runs the best one, wherever the arrows were.
                    state.update(cx, |state, cx| {
                        if state.matched_count() > 0 {
                            state.set_selected_index(Some(IndexPath::default()), window, cx);
                        }
                    });
                    window.refresh();
                }
            })
        };
        let (this, palette) = (cx.entity().downgrade(), state.clone());
        let input = field.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let _typed = &typed;
            let query = query_of(&input, cx);
            let found = ("Files", files.read(cx).found.clone());
            let groups = all.iter().cloned().chain([found]);
            let groups = groups.filter(|(_, rows)| !rows.is_empty()).collect();
            let groups = Rc::new(ranked(groups, &query));
            let this = this.clone();
            let input = input.clone();
            let command =
                (groups.iter()).fold(Command::new(&palette), |command, (heading, rows)| {
                    let items = rows.iter().cloned().map(|row| {
                        let item = CommandItem::new().label(row.label.clone());
                        item.child(move |_, cx| row.draw(cx))
                    });
                    command.group(CommandGroup::new().label(*heading).items(items))
                });
            let command = command
                .bordered(false)
                .searchable(false)
                // Room for the extensions' groups below wai's own.
                .max_h(px(480.))
                .bg(gpui_kit::transparent_black())
                .header(move |_, _, cx| {
                    let faint = aurora::nevoa(cx);
                    // `.p-input`: 60 px, a rule under it, a 22 px query.
                    h_flex()
                        .h(px(60.))
                        .px(px(24.))
                        .gap_3()
                        .items_center()
                        .border_b_1()
                        .border_color(aurora::borda_forte(cx))
                        .child(
                            Icon::new(Lucide::Search)
                                .with_size(px(22.))
                                .text_color(faint),
                        )
                        .child(
                            Input::new(&input)
                                .appearance(false)
                                .with_size(Size::Size(px(22. / 0.875)))
                                .flex_1(),
                        )
                })
                .footer(|_, _, cx| {
                    h_flex()
                        .px(px(24.))
                        .py_2()
                        .gap_4()
                        .border_t_1()
                        .border_color(aurora::borda_forte(cx))
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(aurora::nevoa(cx))
                        .child("\u{2191}\u{2193} to move")
                        .child("Return to run")
                        .child("Esc to close")
                })
                .on_confirm(move |ix, window, cx| {
                    let entry = (groups.get(ix.section))
                        .and_then(|(_, rows)| rows.get(ix.row))
                        .map(|row| row.entry.clone());
                    window.close_dialog(cx);
                    if let Some(entry) = entry {
                        this.update(cx, |this, cx| this.run_entry(entry, window, cx))
                            .ok();
                    }
                });
            dialog
                .close_button(false)
                .w(px(680.))
                .margin_top(px(72.))
                .rounded(px(22.))
                .p_0()
                .bg(aurora::noite_2(cx))
                .border_color(aurora::borda_forte(cx))
                .child(command)
        });
        field.update(cx, |f, cx| f.focus(window, cx));
    }

    fn run_entry(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        // Settings covers what these show; the toggles leave it themselves.
        if matches!(
            entry,
            Entry::Search
                | Entry::Tool(_)
                | Entry::Template(_)
                | Entry::Command(..)
                | Entry::NewSessionWith(_)
        ) {
            self.close_settings(window, cx);
        }
        match entry {
            Entry::NewSession => self.new_session(&NewSession, window, cx),
            Entry::ToggleTerminal => self.toggle_terminal(&ToggleTerminal, window, cx),
            Entry::ToggleSidebar => self.toggle_sidebar(&ToggleSidebar, window, cx),
            Entry::OpenFolder => self.open_folder(&OpenFolder, window, cx),
            Entry::Search => self.search_project(&SearchProject, window, cx),
            Entry::Tool(tool) => {
                if tool == Tool::Files {
                    self.tools.searching = false;
                }
                self.open_tool(tool, window, cx);
            }
            Entry::Place(place) => self.show_place(place, window, cx),
            Entry::Extensions => {
                self.show_extensions(window, cx);
            }
            Entry::Settings => self.open_settings(Section::Ai, None, window, cx),
            Entry::CopyDiagnostics => self.copy_diagnostics(window, cx),
            Entry::Template(ix) => self.start_template(ix, window, cx),
            Entry::Command(ext, command) => self.run_ext_command(&ext, command, window, cx),
            Entry::NewSessionWith(agent) => self.open_draft(agent, None, window, cx),
            Entry::Session(session) => {
                self.uncover(window, cx);
                self.show(session, false, window, cx);
            }
            Entry::Project(folder) => self.visit(&folder, window, cx),
            Entry::File(path) => {
                self.uncover(window, cx);
                self.open_file(path, None, window, cx);
            }
        }
    }
}

/// The real-process tests: extensions are `/bin/sh` scripts.
#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;

    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use serde_json::json;
    use wai_settings::{Settings, Template};

    use crate::ext_host::tests::{bodies, install, log_path, logged, workspace_at};
    use crate::tools::Tool;
    use crate::workspace::tests::{
        fake_live, fake_settings, open, pane_session, start_now, wait_until,
    };
    use crate::workspace::{Pane, Workspace};

    const MANIFEST: &str = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.0.0\"\n\
        permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n\
        [[contributes.templates]]\nname = \"Triage\"\nprompt = \"Triage the new issues\"\n\
        [[contributes.commands]]\nid = \"review\"\ntitle = \"Review the diff\"\n\
        prompt = \"Review the open diff\"\n\
        [[contributes.commands]]\nid = \"sync\"\ntitle = \"Sync cards\"\n\
        [[contributes.agents]]\nname = \"echo\"\ncommand = \"bin/agent\"\n";

    fn labels(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, Vec<String>)> {
        workspace.read_with(cx, |w, cx| {
            let groups = w.palette(cx).into_iter();
            let label = |(heading, rows): super::Group| {
                let rows = rows.into_iter().map(|row| row.label.to_string());
                (heading.to_string(), rows.collect())
            };
            groups.map(label).collect()
        })
    }

    fn dialog(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    /// ⌘⇧P, `query`, Enter: runs the first row that matches.
    fn run(query: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("secondary-shift-p");
        assert!(dialog(cx), "the palette opens");
        cx.simulate_input(query);
        cx.simulate_keystrokes("enter");
        assert!(!dialog(cx), "Enter closes the palette");
    }

    /// Built-ins, then the user's and the extensions' templates, the extensions' commands, and a
    /// new session per agent (the settings' and the extensions').
    #[gpui_kit::test]
    fn palette_lists_builtin_templates_and_ext_commands(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install(tmp.path(), &config, MANIFEST, "", "");
        let (workspace, cx) = workspace_at(&config, fake_settings(""), cx);
        workspace.update(cx, |w, _| {
            w.templates = vec![Template {
                name: "Release notes".into(),
                agent: None,
                prompt: "Write them".into(),
            }]
        });

        let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let commands: Vec<_> = labels(&workspace, cx).into_iter().take(4).collect();
        assert_eq!(
            commands,
            [
                (
                    "wai".into(),
                    strings(&[
                        "New session",
                        "Toggle terminal",
                        "Toggle sidebar",
                        "Open folder…",
                        "Search",
                        "Home",
                        "Room",
                        "History",
                        "Files",
                        "Summary",
                        "Review",
                        "Extensions",
                        "Settings",
                        "Copy diagnostics"
                    ])
                ),
                ("Templates".into(), strings(&["Release notes", "Triage"])),
                (
                    "Commands".into(),
                    strings(&["Review the diff", "Sync cards"])
                ),
                (
                    "New session".into(),
                    strings(&["New session with fake", "New session with sample/echo"])
                ),
            ]
        );

        run("files", cx);
        assert!(workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)));
        cx.simulate_keystrokes("secondary-shift-p");
        cx.simulate_input("extensions");
        cx.simulate_keystrokes("enter");
        workspace.read_with(cx, |w, _| {
            assert!(w.extensions_open && w.settings_view().is_none());
        });
        cx.simulate_keystrokes("escape");
        assert!(!dialog(cx));
        run("summary", cx);
        assert!(workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Summary, cx)));
        // Run from Settings, which covers the window, each goes back and shows what it names.
        for (query, tool) in [("summary", Tool::Summary), ("search", Tool::Files)] {
            cx.simulate_keystrokes("secondary-,");
            assert!(workspace.read_with(cx, |w, _| w.settings_view().is_some()));
            run(query, cx);
            workspace.read_with(cx, |w, cx| {
                assert!(w.settings_view().is_none(), "{query}");
                assert!(w.tool_shown(tool, cx), "{query}");
            });
        }
        cx.simulate_keystrokes("secondary-shift-p");
        cx.simulate_keystrokes("escape");
        assert!(!dialog(cx), "Escape closes it");
    }

    #[test]
    fn the_best_match_comes_first() {
        let rank = |label| super::rank(label, "~/Developer/wai", "sum");
        let ranks = ["Sum", "Summary", "The sum", "Resume", "Consume", "Total"].map(rank);
        assert_eq!(ranks, [Some(0), Some(1), Some(2), Some(3), Some(3), None]);
        assert_eq!(super::rank("Total", "~/Developer/wai", "wai"), Some(4));
    }

    /// ⌘K finds a session of any project, a project and a file, the best match first, wherever
    /// it was: Enter runs it.
    #[gpui_kit::test]
    fn palette_finds_sessions_projects_and_files(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the project is read from the disk
        let (workspace, cx, _user) = fake_live(cx, "");
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let [ours, other] = ["ours", "elsewhere"].map(|name| root.join(name));
        for folder in [&ours, &other] {
            std::fs::create_dir_all(folder.join("deep")).unwrap();
        }
        std::fs::write(ours.join("deep/zebra.rs"), "").unwrap();
        let visit = |folder: &Path, cx: &mut VisualTestContext| {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.visit(folder, window, cx)));
            cx.run_until_parked();
        };
        visit(&other, cx);
        let session = start_now(&workspace, cx);
        session.update(cx, |s, _| s.model.title = Some("Quagga stripes".into()));
        visit(&ours, cx);
        let shown = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.tabs.shown().unwrap().folder.clone())
        };

        let search = |query: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("secondary-k");
            assert!(dialog(cx), "the palette opens");
            cx.simulate_input(query);
            cx.run_until_parked();
        };
        search("quagga", cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(shown(cx), other);
        assert_eq!(pane_session(&workspace, 0, cx), session);

        // From another place, and from the last row of what was there before.
        cx.simulate_keystrokes("secondary-k down down down");
        cx.simulate_input("ours");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(shown(cx), ours);

        search("zebra", cx);
        wait_until(cx, "the file", |cx| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                !window.find_all_by_label("zebra.rs").is_empty()
            })
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| {
            let editor = w.panes.iter().find_map(|pane| match pane {
                Pane::Editor(editor) => Some(editor.read(cx)),
                _ => None,
            });
            let editor = editor.expect("the editor");
            let file = editor.tabs[editor.active].read(cx);
            assert_eq!(file.path, ours.join("deep/zebra.rs"));
        });
    }

    #[gpui_kit::test]
    fn palette_lists_copy_diagnostics(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let (_, wai) = labels(&workspace, cx).remove(0);
        assert!(wai.contains(&"Copy diagnostics".to_string()));
    }

    /// A built-in shows its name, not its id.
    #[gpui_kit::test]
    fn palette_names_builtin_agents(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let groups = labels(&workspace, cx);
        let (_, agents) = groups.iter().find(|(h, _)| h == "New session").unwrap();
        assert_eq!(
            agents,
            &[
                "New session with Antigravity",
                "New session with Claude",
                "New session with Codex",
                "New session with Copilot"
            ]
        );
    }

    /// A command without a prompt goes to the extension's process as `command/run`.
    #[gpui_kit::test]
    fn process_command_sends_command_run(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install(tmp.path(), &config, MANIFEST, "", "");
        let (_, cx) = workspace_at(&config, fake_settings(""), cx);
        let log = log_path(tmp.path(), "sample");
        logged(&log, "initialize", cx, |l| {
            !bodies(l, "initialize").is_empty()
        });

        run("sync cards", cx);
        let lines = logged(&log, "command/run", cx, |l| {
            !bodies(l, "command/run").is_empty()
        });
        assert_eq!(bodies(&lines, "command/run"), [json!({"id": "sync"})]);
    }

    /// A prompt-only command (no process needed) starts a session with its prompt pre-filled,
    /// not sent, like a template.
    #[gpui_kit::test]
    fn prompt_only_command_prefills(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"prompts\"\nname = \"Prompts\"\nversion = \"1.0.0\"\n\
            [[contributes.commands]]\nid = \"review\"\ntitle = \"Review the diff\"\n\
            prompt = \"Review the open diff\"\n";
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join(wai_ext::MANIFEST_FILE), manifest).unwrap();
        let mut store = wai_ext::ExtStore::open(&config);
        let staged = store.stage(&wai_ext::Source::Folder(src)).unwrap();
        store.commit(staged, vec![]).unwrap();
        let (workspace, cx) = workspace_at(&config, fake_settings(""), cx);

        run("review the diff", cx);
        let draft = workspace.read_with(cx, |w, _| w.panes[0].draft().cloned().unwrap());
        assert_eq!(
            draft.read_with(cx, |d, cx| d.text(cx)),
            "Review the open diff"
        );
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    }

    /// "New session with X" opens a draft of X; nothing starts.
    #[gpui_kit::test]
    fn palette_new_session_with_opens_a_draft(cx: &mut TestAppContext) {
        let mut settings = fake_settings("");
        let agent = settings.agents["fake"].clone();
        settings.agents.insert("b".into(), agent);
        let (workspace, cx) = open(cx, settings);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.run_entry(super::Entry::NewSessionWith("b".into()), window, cx)
            })
        });
        workspace.read_with(cx, |w, cx| {
            let draft = w.panes[0].draft().expect("a draft");
            assert_eq!(draft.read(cx).agent, "b");
            assert!(w.sessions.is_empty());
            assert!(w.registry.read(cx).status("b").is_none());
        });
    }
}
