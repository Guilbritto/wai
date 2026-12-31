use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{Icon, IconName, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::panel::Tone;
use wai_settings::{SeenModel, SeenModes, agent_label, builtin, canonical, shown};

use super::choices::{self, Choice, Choices, Kind};
use super::composer;
use super::input::{
    Go, Message, go_button, insert_files, joined, paste_into, pick_paths, trimmed, type_sign,
};
use super::mentions::{self, Mentions};
use super::render::pane_title;
use super::view::ChatSession;
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::campo::menu::Menu as _;
use crate::faces::{self, Mood};
use crate::git::{self, Repo};
use crate::workspace::{Dragged, DraggedSession, folder_name};

pub enum DraftEvent {
    Send,
    Changed,
    Choices(bool),
}

/// What the workspace tells a draft for its menus; `Workspace::draft_data` builds it.
#[derive(Clone, Default)]
pub struct DraftData {
    /// The project, the open sessions' folders and History's, without duplicates.
    pub known: Vec<PathBuf>,
    /// The open projects', in their tabs' order.
    pub(crate) open: Vec<PathBuf>,
    /// Agent ids in the menu's order.
    pub agents: Vec<String>,
    /// Agent id -> its command, for the installed check.
    pub commands: BTreeMap<String, String>,
    /// Agent id -> the models its last session offered.
    pub models: BTreeMap<String, Vec<SeenModel>>,
    /// Agent id -> the model Settings starts it with.
    pub default_models: BTreeMap<String, String>,
    /// Agent id -> the modes its last session reported, and the one it was in.
    pub modes: BTreeMap<String, SeenModes>,
    /// Agent id -> the model its last draft sent with.
    pub last_models: BTreeMap<String, String>,
    /// Repository root -> the base its last worktree draft sent from.
    pub last_bases: BTreeMap<PathBuf, String>,
}

impl DraftData {
    fn start_model(&self, agent: &str) -> Option<String> {
        let last = self.last_models.get(agent);
        last.or_else(|| self.default_models.get(agent)).cloned()
    }

    fn start_mode(&self, agent: &str) -> Option<String> {
        self.modes.get(agent)?.current.clone()
    }

    fn base(&self, repo: &Repo) -> String {
        let last = self.last_bases.get(&repo.root);
        last.unwrap_or(&repo.default).clone()
    }
}

const OPEN_FOLDER: &str = "\0open-folder";
const CLONE: &str = "\0clone";
const FOOTER: &str = "\0footer";
const CURRENT: &str = "\0current";
const LOCAL: &str = "local";
const WORKTREE: &str = "worktree";

#[derive(Clone)]
enum Lead {
    None,
    Folder,
    Glyph(&'static str),
    Icon(Lucide),
}

/// A row of any of the three menus.
#[derive(Clone)]
struct Pick {
    value: String,
    title: SharedString,
    detail: Option<SharedString>,
    /// Its row's mark; the closed chip has its own.
    lead: Lead,
    tag: Option<&'static str>,
    /// What the closed chip reads, when it differs from the row's title.
    chip: Option<SharedString>,
    disabled: bool,
    tones: Tones,
}

/// The palette colors a row draws with; a menu has no `cx` when it draws its closed chip.
#[derive(Clone, Copy, PartialEq)]
struct Tones {
    nevoa: Hsla,
    /// The chat's 12 px text.
    small: Pixels,
}

impl Tones {
    fn of(cx: &App) -> Self {
        Self {
            nevoa: aurora::nevoa(cx),
            small: fonts::chat(cx, 12.),
        }
    }

    fn on(self, mut items: Vec<Pick>) -> Vec<Pick> {
        for item in &mut items {
            item.tones = self;
        }
        items
    }
}

impl Pick {
    fn new(value: impl Into<String>, title: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
            detail: None,
            lead: Lead::None,
            tag: None,
            chip: None,
            disabled: false,
            tones: Tones {
                nevoa: gpui_kit::transparent_black(),
                small: px(0.),
            },
        }
    }

    fn section(text: &str) -> Self {
        Self {
            disabled: true,
            ..Self::new(format!("\0{text}"), text.to_string())
        }
    }

    fn footer(text: String) -> Self {
        Self {
            disabled: true,
            ..Self::new(FOOTER, text)
        }
    }

    fn folder(path: &Path) -> Self {
        let name = path
            .file_name()
            .map_or_else(|| shown(path), |name| name.to_string_lossy().into_owned());
        Self {
            detail: path.parent().map(|parent| shown(parent).into()),
            lead: Lead::Folder,
            ..Self::new(path.to_string_lossy(), name)
        }
    }

    fn row(&self) -> Div {
        let row = h_flex().gap_2().items_center().min_w_0();
        let row = match self.lead {
            Lead::Folder => row.child(Icon::new(IconName::Folder).with_size(px(12.))),
            Lead::Glyph(glyph) => row.child(glyph),
            Lead::Icon(icon) => row.child(Icon::new(icon).with_size(px(12.))),
            Lead::None => row,
        };
        row.child(div().truncate().child(self.title.clone()))
            .when(self.disabled, |el| {
                el.text_size(self.tones.small).text_color(self.tones.nevoa)
            })
            .when_some(self.detail.clone(), |el, detail| {
                let text = div()
                    .truncate()
                    .text_size(self.tones.small)
                    .text_color(self.tones.nevoa);
                el.child(text.child(detail))
            })
            .when_some(self.tag, |el, tag| {
                el.child(
                    div()
                        .text_size(self.tones.small)
                        .text_color(self.tones.nevoa)
                        .child(tag),
                )
            })
    }
}

impl SelectItem for Pick {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        let chip = self.chip.as_ref().unwrap_or(&self.title);
        Some(chip.clone().into_any_element())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.row()
    }

    fn value(&self) -> &String {
        &self.value
    }

    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        let detail = self.detail.as_deref().unwrap_or_default();
        self.title.to_lowercase().contains(&query) || detail.to_lowercase().contains(&query)
    }

    fn disabled(&self) -> bool {
        self.disabled
    }
}

// `Vec` ignores the search box; `SearchableVec` filters with `Pick::matches`.
type Picks = SearchableVec<Pick>;
type Menu = Entity<SelectState<Picks>>;

/// The agent's mark, as the mockup draws it; an agent without one shows none.
fn glyph(agent: &str) -> Lead {
    match agent {
        "claude" => Lead::Glyph("✳"),
        "codex" => Lead::Glyph("◎"),
        "copilot" => Lead::Glyph("◉"),
        "antigravity" => Lead::Glyph("▲"),
        _ => Lead::None,
    }
}

/// A session that has not started: where, with whom, and what to ask. Nothing runs until Send.
pub struct DraftView {
    pub agent: String,
    pub folder: PathBuf,
    pub model: Option<String>,
    pub mode: Option<String>,
    /// The folder's repository; `None` while it is read, or when the folder is not one.
    pub(crate) repo: Option<Repo>,
    /// A `read_repo` is running.
    pub(crate) reading: bool,
    /// Work in a new worktree instead of the folder itself.
    pub(crate) worktree: bool,
    /// Local: the branch to check out (`None` stays on the current one). Worktree: the base.
    pub(crate) branch: Option<String>,
    pub notice: Option<String>,
    /// The URL being cloned.
    pub(crate) cloning: Option<String>,
    /// The chat of a send in flight: the draft shows it until the session starts.
    pub starting: Option<Entity<ChatSession>>,
    /// The session that opened this draft with `open_session`: the draft has no pane and answers
    /// it once the session starts.
    pub(crate) by: Option<crate::agent_tools::Opener>,
    /// Whether the folder, workspace, branch and agent pickers are shown under the summary line.
    pub(crate) choices_open: bool,
    /// It is Home's message box: the box alone, with the project it works in in its row.
    pub(crate) home: bool,
    pub(super) input: Entity<TextareaState>,
    /// The `@` menu over the prompt box.
    mentions: Entity<Mentions>,
    /// A worktree is being created for this draft: the next send waits for it to be recorded.
    pub(crate) creating: bool,
    pub(crate) data: DraftData,
    /// Agent id -> its program is on PATH; empty until the check ends.
    installed: HashMap<String, bool>,
    show_install: bool,
    /// The workspace shows more than one pane: the draft draws its header.
    pub(crate) in_split: bool,
    /// Its pane has the focus: in a split the header's title says so.
    pub(crate) in_front: bool,
    /// The pane's width last frame: whether its prompt panels fit.
    prompt_width: Pixels,
    folders: Menu,
    agents: Menu,
    mode_panel: Entity<Choices>,
    model_panel: Entity<Choices>,
    places: Menu,
    branches: Menu,
    _read: Option<Task<()>>,
    /// The menus' items and selections are rebuilt at the next frame (it has the window).
    menus_stale: bool,
    /// What the menus' rows draw with; another theme or text size rebuilds them.
    tones: Option<Tones>,
    _check: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DraftEvent> for DraftView {}

impl DraftView {
    pub(crate) fn prompt_typed(&self, cx: &App) -> bool {
        !self.input.read(cx).value().is_empty()
    }

    pub fn new(
        agent: String,
        folder: PathBuf,
        data: DraftData,
        prompt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx)
                .auto_grow(2, 7)
                .placeholder("Describe the task");
            input.set_submit_on_enter(true, cx);
            if let Some(prompt) = prompt {
                input.set_value(prompt, window, cx);
            }
            input
        });
        let menu = |searchable, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                SelectState::new(Picks::from(Vec::new()), None, window, cx).searchable(searchable)
            })
        };
        let (folders, agents) = (menu(true, window, cx), menu(false, window, cx));
        let (places, branches) = (menu(false, window, cx), menu(true, window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
                match event {
                    // Shift+Enter inserted a newline already.
                    InputEvent::PressEnter { shift: false, .. } => cx.emit(DraftEvent::Send),
                    InputEvent::Change => {
                        composer::set_typing(cx.entity_id(), this.prompt_typed(cx), cx);
                        this.mentions
                            .update(cx, |m, cx| m.changed(&this.folder, cx));
                        cx.emit(DraftEvent::Changed);
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(
                &folders,
                window,
                |this, _, event: &SelectEvent<Picks>, window, cx| {
                    let SelectEvent::Confirm(Some(value)) = event else {
                        return;
                    };
                    match value.as_str() {
                        OPEN_FOLDER => this.open_folder(cx),
                        CLONE => this.clone_dialog(window, cx),
                        _ => this.set_folder(PathBuf::from(value), cx),
                    }
                },
            ),
            cx.subscribe(&agents, |this, _, event: &SelectEvent<Picks>, cx| {
                if let SelectEvent::Confirm(Some(agent)) = event {
                    this.set_agent(agent.clone(), cx);
                }
            }),
            cx.subscribe(&places, |this, _, event: &SelectEvent<Picks>, cx| {
                if let SelectEvent::Confirm(Some(place)) = event {
                    this.set_worktree(place == WORKTREE, cx);
                }
            }),
            cx.subscribe(&branches, |this, _, event: &SelectEvent<Picks>, cx| {
                let SelectEvent::Confirm(Some(value)) = event else {
                    return;
                };
                let current = this.repo.as_ref().and_then(|r| r.current.as_ref());
                let stay = value == CURRENT || (!this.worktree && Some(value) == current);
                this.set_branch((!stay).then(|| value.clone()), cx);
            }),
        ];
        let mut this = Self {
            model: data.start_model(&agent),
            mode: data.start_mode(&agent),
            agent,
            folder,
            repo: None,
            reading: false,
            worktree: false,
            branch: None,
            notice: None,
            cloning: None,
            starting: None,
            by: None,
            choices_open: false,
            home: false,
            mentions: cx.new(|_| Mentions::new(input.clone())),
            input,
            creating: false,
            data,
            installed: HashMap::new(),
            show_install: false,
            in_split: false,
            in_front: true,
            prompt_width: px(0.),
            folders,
            agents,
            mode_panel: Choices::new(
                ("draft-mode", Kind::Mode),
                Self::mode_choice,
                |this, _, value, _, cx| this.set_mode(Some(value), cx),
                Self::focus,
                window,
                cx,
            ),
            model_panel: Choices::new(
                ("draft-model", Kind::Model),
                Self::model_choices,
                |this, _, value, _, cx| this.set_model(Some(value), cx),
                Self::focus,
                window,
                cx,
            ),
            places,
            branches,
            _read: None,
            menus_stale: true,
            tones: None,
            _check: None,
            _subscriptions: subscriptions,
        };
        this.check_installed(cx);
        this.read_repo(cx);
        this
    }

    /// New menu data; the installed check runs again.
    pub fn set_data(&mut self, data: DraftData, cx: &mut Context<Self>) {
        self.data = data;
        if self.mode.is_none() {
            self.mode = self.data.start_mode(&self.agent);
        }
        self.menus_stale = true;
        self.check_installed(cx);
        cx.notify();
    }

    /// Where the session will work. The workspace's project does not follow.
    pub fn set_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let folder = canonical(&folder);
        self.menus_stale = true;
        if folder != self.folder {
            self.folder = folder;
            self.read_repo(cx);
            cx.emit(DraftEvent::Changed);
        }
        cx.notify();
    }

    /// Reads the folder's repository off the UI thread; the chips wait for it.
    pub fn read_repo(&mut self, cx: &mut Context<Self>) {
        self.repo = None;
        self.reading = true;
        self.menus_stale = true;
        let folder = self.folder.clone();
        let read = cx.background_spawn(async move { git::repo(&folder) });
        // A newer read replaces this one: dropping the task cancels it.
        self._read = Some(cx.spawn(async move |this, cx| {
            let repo = read.await;
            this.update(cx, |this, cx| {
                this.reading = false;
                this.menus_stale = true;
                let blocked = repo
                    .as_ref()
                    .is_none_or(|r| git::worktree_blocked(r).is_some());
                if blocked {
                    this.worktree = false;
                }
                this.branch = match &repo {
                    Some(repo) if this.worktree => Some(this.data.base(repo)),
                    _ => None,
                };
                this.repo = repo;
                cx.emit(DraftEvent::Changed);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The folder's branch was switched outside wai: a draft that starts on it names the new one. A
    /// branch picked here stays.
    pub(crate) fn branch_moved(&mut self, cx: &mut Context<Self>) {
        if self.branch.is_none() && !self.worktree && self.starting.is_none() {
            self.read_repo(cx);
        }
    }

    /// Why New worktree is off in this folder.
    pub fn worktree_blocked(&self) -> Option<&'static str> {
        self.repo.as_ref().and_then(git::worktree_blocked)
    }

    /// Refused while the repository is unknown or blocks worktrees.
    pub fn set_worktree(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && (self.repo.is_none() || self.worktree_blocked().is_some()) {
            return;
        }
        self.worktree = on;
        self.branch = (self.repo.as_ref().filter(|_| on)).map(|r| self.data.base(r));
        self.menus_stale = true;
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    /// `set_worktree` for a draft just opened: while its repository is being read it waits for it.
    pub(crate) fn start_in_worktree(&mut self, cx: &mut Context<Self>) {
        match self.reading {
            true => self.worktree = true,
            false => self.set_worktree(true, cx),
        }
    }

    pub fn set_branch(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        self.branch = branch;
        self.menus_stale = true;
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    /// A send created the worktree at `cwd` for the draft's `from` folder: the draft moves
    /// there, so a retry reuses it.
    pub(crate) fn use_worktree(&mut self, from: &Path, cwd: PathBuf, cx: &mut Context<Self>) {
        if self.folder != from || !self.worktree {
            return;
        }
        self.folder = cwd;
        self.worktree = false;
        self.read_repo(cx);
        cx.emit(DraftEvent::Changed);
    }

    /// The model goes back to the last one used with the agent, else what Settings starts it with.
    pub fn set_agent(&mut self, agent: String, cx: &mut Context<Self>) {
        self.model = self.data.start_model(&agent);
        self.mode = self.data.start_mode(&agent);
        self.agent = agent;
        self.show_install = false;
        self.menus_stale = true;
        self.check_installed(cx);
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    pub fn set_model(&mut self, model: Option<String>, cx: &mut Context<Self>) {
        self.model = model;
        self.menus_stale = true;
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: Option<String>, cx: &mut Context<Self>) {
        self.mode = mode;
        self.menus_stale = true;
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    /// Whether the chosen agent's program is on PATH; `None` until the check ends.
    pub fn installed(&self) -> Option<bool> {
        self.installed.get(&self.agent).copied()
    }

    fn check_installed(&mut self, cx: &mut Context<Self>) {
        let commands = self.data.commands.clone();
        let found = cx.background_spawn(async move {
            let found = commands.into_iter();
            let found = found.map(|(id, command)| (id, wai_agent::program(&command).is_some()));
            found.collect::<HashMap<_, _>>()
        });
        self._check = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.installed = found;
                this.menus_stale = true;
                cx.emit(DraftEvent::Changed);
                cx.notify();
            })
            .ok();
        }));
    }

    fn open_folder(&mut self, cx: &mut Context<Self>) {
        // The menu shows "Open folder…" as picked until it is rebuilt.
        self.menus_stale = true;
        cx.notify();
        let picked = pick_folder(cx);
        cx.spawn(async move |this, cx| {
            if let Some(folder) = picked.await {
                this.update(cx, |this, cx| this.set_folder(folder, cx)).ok();
            }
        })
        .detach();
    }

    pub(crate) fn clone_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus_stale = true;
        cx.notify();
        let this = cx.entity().downgrade();
        let then = move |url, parent, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.clone_into(url, parent, cx))
                .ok();
        };
        clone_dialog(then, window, cx);
    }

    /// Clones `url` into `parent` off the UI thread; the draft then works in the clone.
    pub fn clone_into(&mut self, url: String, parent: PathBuf, cx: &mut Context<Self>) {
        self.cloning = Some(url.clone());
        self.notice = None;
        cx.emit(DraftEvent::Changed);
        cx.notify();
        let job = {
            let url = url.clone();
            cx.background_spawn(async move { git::clone(&url, &parent) })
        };
        cx.spawn(async move |this, cx| {
            let done = job.await;
            this.update(cx, |this, cx| {
                this.cloning = None;
                match done {
                    Ok(dest) => this.set_folder(dest, cx),
                    Err(why) => this.notice = Some(format!("Could not clone {url}: {why}")),
                }
                cx.emit(DraftEvent::Changed);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sync_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tones = Tones::of(cx);
        let restyled = self.tones.replace(tones) != Some(tones);
        if !std::mem::take(&mut self.menus_stale) && !restyled {
            return;
        }
        let mut known = self.data.known.clone();
        if !known.contains(&self.folder) {
            known.insert(0, self.folder.clone());
        }
        let mut items: Vec<Pick> = known.iter().map(|path| Pick::folder(path)).collect();
        items.push(Pick::new(OPEN_FOLDER, "Open folder…"));
        items.push(Pick::new(CLONE, "Clone repository…"));
        let current = self.folder.to_string_lossy().into_owned();
        self.folders.update(cx, |select, cx| {
            select.set_items(tones.on(items).into(), window, cx);
            select.set_selected_value(&current, window, cx);
        });

        let mut items: Vec<Pick> = (self.data.agents.iter())
            .map(|id| Pick {
                lead: glyph(id),
                tag: (self.installed.get(id) == Some(&false)).then_some("Not installed"),
                ..Pick::new(id.clone(), agent_label(id))
            })
            .collect();
        items.push(Pick::footer(
            "The default agent is set in Settings, AI.".into(),
        ));
        let current = self.agent.clone();
        self.agents.update(cx, |select, cx| {
            select.set_items(tones.on(items).into(), window, cx);
            select.set_selected_value(&current, window, cx);
        });

        self.sync_git_menus(window, cx);
    }

    fn model_choices(&self) -> Vec<Choice> {
        let Some(seen) = self.data.models.get(&self.agent) else {
            return Vec::new();
        };
        if seen.is_empty() {
            return Vec::new();
        }
        let values = seen
            .iter()
            .map(|m| (m.id.clone(), m.name.clone().into()))
            .collect();
        vec![Choice {
            id: "model".into(),
            name: "Model".into(),
            values,
            current: self.model.clone(),
            locked: None,
            note: Some(
                format!(
                    "Last used for {}. The list refreshes when the session starts.",
                    agent_label(&self.agent)
                )
                .into(),
            ),
            quiet: false,
        }]
    }

    fn mode_choice(&self) -> Vec<Choice> {
        let Some(seen) = self.data.modes.get(&self.agent) else {
            return Vec::new();
        };
        Choice::mode(
            seen.modes.iter().map(|m| (&m.id, &m.name)),
            self.mode.clone(),
        )
        .into_iter()
        .collect()
    }

    fn plus_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let draft = cx.weak_entity();
        let build = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            type Act = fn(&mut DraftView, &mut Window, &mut Context<DraftView>);
            let item = |item: PopupMenuItem, act: Act| {
                let draft = draft.clone();
                item.on_click(move |_, window, cx| {
                    draft.update(cx, |this, cx| act(this, window, cx)).ok();
                })
            };
            menu.row(item(composer::attach_item(cx), Self::pick_files))
                .row(item(composer::mention_item(cx), |this, window, cx| {
                    type_sign(&this.input, "@", window, cx)
                }))
        };
        composer::plus_menu(build, cx)
    }

    /// Home's: the project the session will work in, and the menu to change it.
    fn project_pill(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name: SharedString = folder_name(&self.folder).into();
        let label = format!("Project: {name}");
        let (open, folder) = (self.data.open.clone(), self.folder.clone());
        let draft = cx.weak_entity();
        composer::pill("home-project-pill", None, vec![name], label, cx)
            .max_w(px(220.))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, cx| {
                let menu = open.iter().fold(menu.dressed(), |menu, path| {
                    let (draft, path) = (draft.clone(), path.clone());
                    let item = PopupMenuItem::new(folder_name(&path));
                    let item = match path == folder {
                        true => item.checked(true),
                        false => campo::menu::unchecked(item),
                    };
                    menu.row(item.on_click(move |_, _, cx| {
                        let set = |this: &mut Self, cx: &mut Context<Self>| {
                            this.set_folder(path.clone(), cx)
                        };
                        draft.update(cx, set).ok();
                    }))
                });
                let draft = draft.clone();
                let choose = PopupMenuItem::new("Choose a folder…")
                    .icon(campo::menu::glyph(Lucide::FolderOpen, cx));
                menu.separator().row(choose.on_click(move |_, _, cx| {
                    draft.update(cx, |this, cx| this.open_folder(cx)).ok();
                }))
            })
    }

    /// The branch menu's rows for `repo`.
    fn branch_picks(&self, repo: &Repo) -> Vec<Pick> {
        let worktree = self.worktree;
        let pick = |branch: &str| Pick {
            chip: worktree.then(|| format!("from {branch}").into()),
            ..Pick::new(branch, branch.to_string())
        };
        let mut items = Vec::new();
        if !worktree {
            let title = repo
                .current
                .clone()
                .unwrap_or_else(|| "Detached HEAD".into());
            let detail = match repo.dirty {
                0 => "Current".to_string(),
                n => format!("Current, {}", uncommitted(n)),
            };
            items.push(Pick {
                detail: Some(detail.into()),
                ..Pick::new(CURRENT, title)
            });
        }
        if worktree || repo.current.as_ref() != Some(&repo.default) {
            items.push(Pick::section("Default branch"));
            items.push(pick(&repo.default));
        }
        let rest: Vec<_> = (repo.branches.iter())
            .filter(|b| **b != repo.default && (worktree || Some(*b) != repo.current.as_ref()))
            .collect();
        if !rest.is_empty() {
            items.push(Pick::section("Branches"));
            items.extend(rest.into_iter().map(|b| pick(b)));
        }
        items.push(Pick::footer(
            match worktree {
                true => "The new worktree starts from this branch.",
                false => "Picking another branch checks it out when the session starts.",
            }
            .into(),
        ));
        items
    }

    fn sync_git_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tones = Tones::of(cx);
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let blocked = self.worktree_blocked();
        let place = |value: &str, icon, title: &str, detail: &str| Pick {
            lead: Lead::Icon(icon),
            detail: Some(detail.to_string().into()),
            ..Pick::new(value, title.to_string())
        };
        let local = place(
            LOCAL,
            Lucide::Monitor,
            "Local",
            "Works in the folder already on this computer",
        );
        let new = Pick {
            disabled: blocked.is_some(),
            ..place(
                WORKTREE,
                Lucide::GitFork,
                "New worktree",
                blocked.unwrap_or("Creates a separate copy for this session, on send"),
            )
        };
        let current = if self.worktree { WORKTREE } else { LOCAL };
        self.places.update(cx, |select, cx| {
            select.set_items(tones.on(vec![local, new]).into(), window, cx);
            select.set_selected_value(&current.to_string(), window, cx);
        });

        let items = self.branch_picks(&repo);
        let worktree = self.worktree;
        let selected = match (&self.branch, worktree) {
            (Some(branch), _) => branch.clone(),
            (None, true) => repo.default.clone(),
            (None, false) => CURRENT.to_string(),
        };
        self.branches.update(cx, |select, cx| {
            select.set_items(tones.on(items).into(), window, cx);
            select.set_selected_value(&selected, window, cx);
        });
    }

    /// Puts the caret in the prompt box.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chat) = &self.starting {
            return chat.update(cx, |chat, cx| chat.focus(window, cx));
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_string()
    }

    pub fn can_send(&self, cx: &App) -> bool {
        self.starting.is_none()
            && !self.creating
            && !(self.worktree && self.repo.is_none())
            && self.cloning.is_none()
            && self.installed() != Some(false)
            && !self.text(cx).is_empty()
    }

    /// What goes out, its files in place: the draft keeps it, in case the start fails.
    pub(crate) fn message(&self, cx: &App) -> Message {
        trimmed(&self.input.read(cx).content())
    }

    /// Empties the box.
    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    /// Back to editing, with `error` (if any) shown above the prompt and what was typed in the
    /// chat meanwhile (`leftover`) after the draft's own text.
    pub fn fail(
        &mut self,
        error: Option<String>,
        leftover: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.starting = None;
        if !leftover.text().is_empty() {
            let text = joined([self.input.read(cx).content(), leftover]);
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
            super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
        }
        self.notice = error;
        cx.emit(DraftEvent::Changed);
        cx.notify();
    }

    /// Dropped or picked files go in at the caret.
    pub(crate) fn attach(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        insert_files(&self.input, paths, &self.folder, window, cx);
    }

    fn summary(&self) -> String {
        let folder = folder_name(&self.folder);
        let agent = agent_label(&self.agent);
        match &self.repo {
            Some(repo) if self.worktree => {
                let base = self.branch.as_deref().unwrap_or(&repo.default);
                format!("{folder} in a new worktree from {base}, with {agent}")
            }
            Some(repo) => {
                let branch = self
                    .branch
                    .as_deref()
                    .or(repo.current.as_deref())
                    .unwrap_or("detached HEAD");
                format!("{folder} on {branch}, with {agent}")
            }
            None => format!("{folder}, with {agent}"),
        }
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = pick_paths(cx);
        cx.spawn_in(window, async move |this, cx| {
            if let Some(paths) = picked.await {
                this.update_in(cx, |this, window, cx| {
                    this.attach(&paths, window, cx);
                    this.focus(window, cx);
                })
                .ok();
            }
        })
        .detach();
    }
}

/// The clone sheet's URL field: with `invalid`, a red edge and "Enter a repository URL" under it.
struct CloneUrl {
    input: Entity<InputState>,
    invalid: bool,
    _typing: Subscription,
}

impl CloneUrl {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("e.g. https://github.com/owner/repo.git")
        });
        let typing = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.invalid {
                this.invalid = false;
                cx.notify();
            }
        });
        Self {
            input,
            invalid: false,
            _typing: typing,
        }
    }
}

impl Render for CloneUrl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.input.focus_handle(cx).contains_focused(window, cx);
        let field = campo::field(h_flex(), focused, cx)
            .px_3()
            .items_center()
            .when(self.invalid, |el| el.border_color(aurora::erro(cx)))
            .child(Input::new(&self.input).appearance(false).px_0().flex_1());
        v_flex().gap_1().child(field).when(self.invalid, |el| {
            el.child(
                div()
                    .id("clone-error")
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(aurora::erro(cx))
                    .child("Enter a repository URL")
                    .test_support(),
            )
        })
    }
}

fn uncommitted(files: usize) -> String {
    match files {
        1 => "1 uncommitted file".into(),
        n => format!("{n} uncommitted files"),
    }
}

/// Asks for a repository's URL, then for the folder to clone into, and gives both to `then`.
pub(crate) fn clone_dialog(
    then: impl Fn(String, PathBuf, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let form = cx.new(|cx| CloneUrl::new(window, cx));
    let then = Rc::new(then);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (form, then) = (form.clone(), then.clone());
        let choose = {
            let form = form.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let text = form.read(cx).input.read(cx).value().trim().to_string();
                if text.is_empty() {
                    // The field says what is missing instead of ignoring the click.
                    form.update(cx, |form, cx| {
                        form.invalid = true;
                        cx.notify();
                    });
                    return;
                }
                window.close_dialog(cx);
                let picked = pick_folder(cx);
                let then = then.clone();
                window
                    .spawn(cx, async move |cx| {
                        if let Some(parent) = picked.await {
                            cx.update(|window, cx| then(text, parent, window, cx)).ok();
                        }
                    })
                    .detach();
            }
        };
        let cancel = campo::button(
            Button::new("clone-cancel")
                .label("Cancel")
                .on_click(|_, window, cx| window.close_dialog(cx)),
            cx,
        );
        let choose = campo::primary(
            Button::new("clone-choose")
                .label("Choose folder…")
                .on_click(choose),
            cx,
        );
        campo::sheet(dialog, Lucide::GitFork, "Clone repository", cx)
            .child(div().id("clone-url").child(form).test_support())
            .footer(DialogFooter::new().child(cancel).child(choose))
    });
}

fn pick_folder(cx: &mut App) -> impl Future<Output = Option<PathBuf>> + use<> {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: None,
    });
    async move { picked.await.ok()?.ok()??.into_iter().next() }
}

impl Render for DraftView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_menus(window, cx);
        if let Some(chat) = &self.starting {
            return chat.clone().into_any_element();
        }
        let muted = aurora::nevoa(cx);
        let dragged = DraggedSession {
            title: "New session".into(),
            source: Dragged::Draft(cx.entity()),
        };
        // A split's panes are told apart by their headers; alone, the page says what it is.
        let header = self.in_split.then(|| {
            h_flex().flex_none().h(px(40.)).px_3().child(
                pane_title("draft-title", "New session".into(), self.in_front, cx)
                    .on_drag(dragged, DraggedSession::preview)
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
        });
        let missing = (self.installed() == Some(false)).then(|| {
            let label = agent_label(&self.agent);
            let command = self.data.commands.get(&self.agent);
            let program = command.and_then(|command| wai_agent::program_name(command));
            let (why, code) = missing_program(&label, program.as_deref());
            let why = campo::code_text(
                why,
                code.into_iter().collect(),
                fonts::chat_code_family(cx),
                HighlightStyle::color(aurora::tinta(cx)),
            );
            let install = builtin(&self.agent).map(|agent| agent.install);
            v_flex()
                .id("draft-notice")
                .gap_1()
                .text_size(fonts::chat(cx, 13.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(aurora::erro(cx))
                        .child(format!("{label} is not installed")),
                )
                .child(div().text_color(muted).child(why))
                .when_some(install, |el, text| {
                    let button = Button::new("draft-install")
                        .ghost()
                        .small()
                        .label("How to install")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if text.starts_with("https://") {
                                cx.open_url(text);
                            } else {
                                this.show_install = true;
                                cx.notify();
                            }
                        }));
                    el.child(h_flex().child(button))
                })
                .when_some(install.filter(|_| self.show_install), |el, text| {
                    el.child(div().text_color(muted).child(text))
                })
                // Registers the id so tests can find it.
                .test_support()
                .into_any_element()
        });
        // A spinner while it clones, a cross when something failed.
        let cloning = (self.cloning.as_ref()).map(|url| (Tone::Info, format!("Cloning {url}…")));
        let failed = || Some((Tone::Danger, self.notice.clone()?));
        let notice = missing.or_else(|| {
            cloning.or_else(failed).map(|(tone, text)| {
                campo::status(tone, tone == Tone::Info, text.clone(), cx)
                    .id("draft-notice")
                    .text_size(fonts::chat(cx, 13.))
                    .aria_label(text)
                    // Registers the id so tests can find it.
                    .test_support()
                    .into_any_element()
            })
        });
        let send = go_button(Go::Send, !self.can_send(cx), cx)
            .tooltip("Start with Return, Shift+Return for a new line")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(DraftEvent::Send)));
        let max_h = window.viewport_size().height * 0.5;
        let margin = composer::margin(self.prompt_width);
        // In a narrow pane the icon stands for the label.
        let labelled = !composer::narrow(self.prompt_width);
        // The narrowest has no room for a value and its tag in one chip: the tag goes after it.
        let tagged = labelled || self.prompt_width >= px(224.);
        // The mockup's `.popup.is-field`: a labelled capsule above the composer. A long value is
        // cut before the chip leaves the pane.
        let chip = |id: &'static str,
                    icon: Lucide,
                    label: &'static str,
                    menu: &Menu,
                    width: f32,
                    search: Option<&'static str>,
                    tag: Option<AnyElement>| {
            let (tag, after) = match tagged {
                true => (tag, None),
                false => (None, tag),
            };
            let select = Select::new(menu)
                .accessibility_label(label)
                .appearance(false)
                .small()
                // The chip's own gap is enough.
                .pl(px(0.))
                .text_size(fonts::chat(cx, 13.))
                .menu_width(px(width + 80.))
                .menu_max_h(max_h)
                .when_some(search, |select, text| select.search_placeholder(text));
            let capsule = h_flex()
                .id(id)
                .min_w(px(48.))
                .max_w_full()
                .overflow_hidden()
                .h(px(28.))
                .pl(px(12.))
                .pr(px(4.))
                .gap(px(8.))
                .rounded_full()
                .bg(aurora::vidro(cx))
                .text_size(fonts::chat(cx, 13.))
                .text_color(aurora::tinta(cx))
                .child(
                    Icon::new(icon)
                        .with_size(px(13.))
                        .flex_none()
                        .text_color(aurora::nevoa(cx)),
                )
                .when(labelled, |el| {
                    el.child(div().flex_none().text_color(aurora::nevoa(cx)).child(label))
                })
                // The select draws its value at the top of its box: one as tall as the value, at
                // any interface size, keeps it on the label's line.
                .child(div().h_6().min_w_0().child(select))
                .children(tag)
                // Registers the id so tests can find it.
                .test_support();
            [Some(capsule.into_any_element()), after]
                .into_iter()
                .flatten()
        };
        let not_installed = (self.installed() == Some(false))
            .then(|| campo::tag(None, "Not installed", Tone::Danger, cx).into_any_element());
        // Beside the branch the folder is on, not one picked to check out or to start from.
        let dirty = (self.repo.as_ref().map(|r| r.dirty))
            .filter(|&n| n > 0 && self.branch.is_none() && !self.worktree);
        let changed = dirty.map(|n| {
            campo::tag(None, format!("{n} changed"), Tone::Warning, cx)
                .id("draft-changed")
                .aria_label(format!("{n} changed"))
                .tooltip(campo::tip(&uncommitted(n)))
                // Registers the id so tests can find it.
                .test_support()
                .into_any_element()
        });
        let (summary_changed, branch_changed) = match self.choices_open {
            true => (None, changed),
            false => (changed, None),
        };
        let strip = self.choices_open.then(|| {
            h_flex()
                .id("draft-strip")
                .w_full()
                .max_w(px(composer::DRAFT_WIDTH) + margin * 2.)
                .px(margin)
                .justify_center()
                .flex_wrap()
                .gap_2()
                .mt(px(12.))
                .children(chip(
                    "draft-folder",
                    Lucide::Folder,
                    "Folder",
                    &self.folders,
                    220.,
                    Some("Search projects"),
                    None,
                ))
                .when(self.repo.is_some(), |el| {
                    let place = match self.worktree {
                        true => Lucide::GitFork,
                        false => Lucide::Monitor,
                    };
                    let places = chip(
                        "draft-workspace",
                        place,
                        "Workspace",
                        &self.places,
                        150.,
                        None,
                        None,
                    );
                    let branches = chip(
                        "draft-branch",
                        Lucide::GitBranch,
                        "Branch",
                        &self.branches,
                        260.,
                        Some("Filter branches"),
                        branch_changed,
                    );
                    el.children(places).children(branches)
                })
                .children(chip(
                    "draft-agent",
                    Lucide::Bot,
                    "Agent",
                    &self.agents,
                    130.,
                    None,
                    not_installed,
                ))
                .test_support()
        });
        let narrow = composer::narrow(self.prompt_width);
        let mode = choices::pill(&self.mode_panel, &self.mode_choice(), narrow, cx);
        let model = choices::pill(&self.model_panel, &self.model_choices(), narrow, cx);
        let this = cx.entity().downgrade();
        let text = composer::text(
            &self.input,
            move |item, window, cx| {
                let Some((input, folder)) = (this.upgrade())
                    .map(|this| (this.read(cx).input.clone(), this.read(cx).folder.clone()))
                else {
                    return false;
                };
                paste_into(&input, &folder, item, window, cx)
            },
            cx,
        );
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let plus = h_flex()
            .gap(px(2.))
            .child(self.plus_menu(cx))
            .children(self.home.then(|| self.project_pill(cx)));
        let prompt = v_flex()
            .id("draft-composer")
            .max_w(px(composer::DRAFT_WIDTH))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.focus(window, cx)),
            );
        let prompt = composer::frame(prompt, focused, cx);
        let content = v_flex()
            // A taller prompt panel: the text takes the height, the bar stays at the bottom.
            .flex_grow(1.)
            .gap_2()
            // On the text's left edge.
            .children(notice.map(|notice| div().px(px(9.)).child(notice)))
            .child(text)
            .child(composer::bar(
                plus,
                mode,
                model,
                send,
                composer::tiny(self.prompt_width),
            ));
        let view = cx.entity().downgrade();
        let measured = move |width, cx: &mut App| {
            let set = |this: &mut Self, cx: &mut Context<Self>| {
                if this.prompt_width != width {
                    this.prompt_width = width;
                    cx.notify();
                }
            };
            view.update(cx, set).ok();
        };
        let row = composer::prompt_row(
            cx.entity_id(),
            None,
            prompt,
            content,
            self.prompt_width,
            measured,
            cx,
        );
        let menus = composer::column(
            cx.entity_id(),
            self.prompt_width,
            composer::DRAFT_WIDTH,
            div().relative().child(self.mentions.clone()),
            cx,
        );
        let attach = cx.listener(|this, paths: &ExternalPaths, window, cx| {
            this.attach(paths.paths(), window, cx)
        });
        let prompt = mentions::keys(
            v_flex()
                .w_full()
                .font_family(fonts::chat_family(cx))
                .child(menus)
                .child(row),
            &self.mentions,
        );
        if self.home {
            return v_flex()
                .key_context("DraftView")
                .on_drop(attach)
                .w_full()
                .child(prompt)
                .into_any_element();
        }
        let choose_label = match self.choices_open {
            true => "Hide choices",
            false => "Choose it myself",
        };
        let choose = Button::new("draft-choose")
            .ghost()
            .label(choose_label)
            .accessibility_label(choose_label)
            .h(px(30.))
            .px(px(9.))
            .rounded(px(campo::RADIUS))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::nevoa(cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.choices_open = !this.choices_open;
                cx.emit(DraftEvent::Choices(this.choices_open));
                cx.notify();
            }));
        let summary_text = self.summary();
        let summary = h_flex()
            .id("draft-summary")
            .w_full()
            .max_w(px(composer::DRAFT_WIDTH) + margin * 2.)
            .px(margin)
            .mt(px(12.))
            .flex_wrap()
            .justify_center()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(4.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::nevoa(cx))
            .child(div().min_w_0().text_center().child(summary_text))
            .children(summary_changed)
            .child(choose)
            // Registers the id so tests can find it.
            .test_support();
        // jade, atlas, violeta (FNV-1a indices 1, 0, 2 in faces::LOOKS).
        let faces = h_flex()
            .id("draft-faces")
            .gap(px(2.))
            .items_center()
            .child(faces::face("new-3", Mood::Idle, 40., cx))
            .child(faces::face("e", Mood::Idle, 52., cx))
            .child(faces::face("g", Mood::Idle, 40., cx))
            .test_support();
        // In the middle of the pane; one too short for it scrolls from its top.
        let body = v_flex()
            .flex_none()
            .w_full()
            .min_h_full()
            .justify_center()
            .items_center()
            .pt(px(24.))
            .pb(px(60.))
            .child(faces)
            .child(
                div()
                    .id("draft-heading")
                    .w_full()
                    .px(margin)
                    .text_center()
                    .text_size(fonts::ui(cx, 26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mt(px(14.))
                    .mb(px(24.))
                    .child("What are we working on?")
                    // Registers the id so tests can find it.
                    .test_support(),
            )
            .child(prompt)
            .child(summary)
            .children(strip);
        v_flex()
            .key_context("DraftView")
            .on_drop(attach)
            .size_full()
            .children(header)
            .child(
                div()
                    .id("draft-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .items_start()
                    .child(body)
                    // Registers the id so tests can find it.
                    .test_support(),
            )
            .into_any_element()
    }
}

/// Why agent `label` cannot start, and where in that text the program its command names is. A
/// name is looked for on PATH. A path is where it says, on a line of its own: it would break at
/// its first slash.
pub(crate) fn missing_program(
    label: &str,
    program: Option<&Path>,
) -> (String, Option<std::ops::Range<usize>>) {
    let Some(program) = program else {
        return (
            format!("wai cannot read {label}'s command in Settings."),
            None,
        );
    };
    let (find, end) = match program.components().count() {
        1 => ("and could not find ", " on your PATH."),
        _ => ("and there is no program at\n", ""),
    };
    let start = format!("wai runs {label} through its CLI {find}");
    let program = program.display().to_string();
    let code = start.len()..start.len() + program.len();
    (format!("{start}{program}{end}"), Some(code))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui_kit::component::select::SelectDelegate as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, point, px, size};
    use wai_settings::{SeenModel, SeenModes};

    use super::{DraftView, Pick, Picks, missing_program};
    use crate::app::NewSession;
    use crate::git::Repo;
    use crate::workspace::tests::{fake_settings, open};

    /// ⌘N in a new window.
    fn new_draft(cx: &mut TestAppContext) -> (Entity<DraftView>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.new_session(&NewSession, window, cx))
        });
        let draft = workspace.read_with(cx, |w, _| w.panes[0].draft().cloned());
        (draft.expect("the draft"), cx)
    }

    /// Puts the draft's folder in a repository on `branch`, with `dirty` uncommitted files.
    fn in_repo(draft: &Entity<DraftView>, branch: &str, dirty: usize, cx: &mut VisualTestContext) {
        draft.update(cx, |d, cx| {
            d.repo = Some(Repo {
                root: d.folder.clone(),
                current: Some(branch.into()),
                default: "main".into(),
                branches: vec!["main".into()],
                dirty,
                submodules: false,
                origin: false,
            });
            d.menus_stale = true;
            cx.notify();
        });
    }

    /// A name is looked for on PATH, a path where it says.
    #[test]
    fn missing_program_says_where_wai_looked() {
        let said = |program: Option<&str>| {
            let (text, code) = missing_program("Claude", program.map(Path::new));
            (code.map(|r| text[r].to_string()), text)
        };
        let (code, text) = said(Some("claude"));
        assert_eq!(code.as_deref(), Some("claude"));
        assert_eq!(
            text,
            "wai runs Claude through its CLI and could not find claude on your PATH."
        );
        let (code, text) = said(Some("/opt/claude"));
        assert_eq!(code.as_deref(), Some("/opt/claude"));
        assert_eq!(
            text,
            "wai runs Claude through its CLI and there is no program at\n/opt/claude"
        );
        assert_eq!(said(None).0, None);
    }

    /// Beside the branch the folder is on, how many of its files changed; not beside the base
    /// of a new worktree.
    #[gpui_kit::test]
    fn branch_chip_counts_the_changed_files(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        let changed = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let tag = window.try_find("draft-changed")?;
                tag.label().map(str::to_owned)
            })
        };
        in_repo(&draft, "main", 3, cx);
        // Uncommitted changes show beside the summary line even before opening the choices.
        assert_eq!(changed(cx).as_deref(), Some("3 changed"));
        draft.update(cx, |d, cx| {
            d.choices_open = true;
            cx.notify();
        });
        assert_eq!(changed(cx).as_deref(), Some("3 changed"));
        // The narrowest pane keeps the branch's name whole: the tag leaves the chip.
        cx.simulate_resize(size(px(458.), px(640.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let strip = window.find("draft-strip").bounds();
            let chip = window.find("draft-branch").bounds();
            let value = window.within("draft-branch").find("input").bounds();
            let tag = window.find("draft-changed").bounds();
            assert!(value.size.width >= px(40.), "{value:?}");
            assert!(!chip.contains(&tag.center()), "{tag:?} in {chip:?}");
            assert!(tag.left() >= strip.left() && tag.right() <= strip.right());
        });
        draft.update(cx, |d, cx| {
            d.worktree = true;
            cx.notify();
        });
        assert_eq!(changed(cx), None);
        draft.update(cx, |d, _| d.worktree = false);
        in_repo(&draft, "main", 0, cx);
        assert_eq!(changed(cx), None);
    }

    /// The heading is centred in a narrow pane too, and a short one scrolls to the prompt box.
    #[gpui_kit::test]
    fn small_panes_centre_and_scroll_the_draft(cx: &mut TestAppContext) {
        let (_draft, cx) = new_draft(cx);
        cx.simulate_resize(size(px(1200.), px(900.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let body = window.find("draft-body").bounds();
            let above = window.find("draft-faces").bounds().top() - body.top();
            let under = body.bottom() - window.find("draft-summary").bounds().bottom();
            // 24 px over it, 60 under.
            let off = (under - above - px(36.)).abs();
            assert!(off <= px(1.), "{above:?} over, {under:?} under");
        });
        cx.simulate_resize(size(px(760.), px(320.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let (body, heading) = (
                window.find("draft-body").bounds(),
                window.find("draft-heading").bounds(),
            );
            let off = (heading.center().x - body.center().x).abs();
            assert!(off <= px(1.), "{heading:?} in {body:?}");
            let send = window.find("send").bounds();
            assert!(send.bottom() > body.bottom(), "all of it fits: {send:?}");
            let delta = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-2000.)));
            window.scroll("draft-body", delta, cx);
            window.render_frame(cx);
            let send = window.find("send").bounds();
            assert!(send.bottom() <= body.bottom(), "{send:?} in {body:?}");
        });
    }

    /// What is wrong starts on the prompt text's own left edge, whatever it is.
    #[gpui_kit::test]
    fn the_notice_starts_where_the_prompt_does(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        cx.simulate_input("x");
        let edges = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let text = draft.read(cx).input.read(cx).range_to_bounds(&(0..1));
                let notice = window.find("draft-notice").bounds().left();
                (notice, text.expect("the prompt's text").left())
            })
        };
        draft.update(cx, |d, cx| {
            d.notice = Some("Could not clone it".into());
            cx.notify();
        });
        let (notice, text) = edges(cx);
        assert!((notice - text).abs() <= px(0.5), "{notice:?}, {text:?}");
        draft.update(cx, |d, cx| {
            d.installed.insert(d.agent.clone(), false);
            cx.notify();
        });
        let (notice, text) = edges(cx);
        draft.read_with(cx, |d, _| assert_eq!(d.installed(), Some(false)));
        assert!((notice - text).abs() <= px(0.5), "{notice:?}, {text:?}");
    }

    /// The menus' search box filters their rows.
    /// Another theme or text size reaches the rows of menus already built.
    #[gpui_kit::test]
    fn a_new_text_size_rebuilds_the_menus(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        cx.update(|window, cx| window.render_frame(cx));
        let late = std::path::PathBuf::from("/p/late");
        let value = late.to_string_lossy().into_owned();
        draft.update(cx, |d, _| {
            assert!(!d.menus_stale);
            d.data.known.push(late);
        });
        let listed = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let folders = draft.read(cx).folders.clone();
                folders.update(cx, |f, cx| {
                    f.set_selected_value(&value, window, cx);
                    f.selected_value() == Some(&value)
                })
            })
        };
        assert!(!listed(cx), "built once, not each frame");
        let mut settings = fake_settings("");
        settings.conversation.font_size = Some(22.);
        cx.update(|window, cx| {
            crate::appearance::apply(&settings, None, &[], Some(window), cx);
        });
        assert!(listed(cx));
    }

    /// Files picked from "+" land in the box, and what is typed next goes after them.
    #[gpui_kit::test]
    fn picked_files_leave_the_caret_after_them(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.md");
        std::fs::write(&file, "x").unwrap();
        cx.update(|window, cx| {
            window.blur(cx);
            window.render_frame(cx);
            window.click("plus", cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("attach", cx);
        });
        cx.run_until_parked();
        cx.simulate_path_prompt_response(move |_| Some(vec![file]));
        cx.run_until_parked();
        cx.simulate_input("sum it up");
        assert_eq!(
            draft.read_with(cx, |d, cx| d.text(cx)),
            "@notes.md sum it up"
        );
    }

    #[gpui_kit::test]
    fn search_filters_the_menu(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let rows = ["/p/alpha", "/p/beta"].map(|p| Pick::folder(Path::new(p)));
            let mut picks = Picks::from(rows.to_vec());
            picks.perform_search("bet", window, cx).detach();
            assert_eq!(picks.items_count(0), 1);
        });
    }

    /// The toolbar names a lone draft; beside another pane it has its own header, as a session's.
    #[gpui_kit::test]
    fn header_shows_only_in_a_split(cx: &mut TestAppContext) {
        use crate::workspace::tests::{history_settings, load_history};
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(1));
        let rows = load_history(&workspace, 1, cx);
        let shown = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find("draft-title").is_some()
            })
        };
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.new_session(&NewSession, window, cx))
        });
        assert!(!shown(cx), "a lone draft has no header");
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], true, window, cx)));
        assert_eq!(workspace.read_with(cx, |w, _| w.panes.len()), 2);
        assert!(shown(cx), "a split's draft has one");
    }

    /// A chip's value sits on its label's line, and the bar's chips on Send's, at any interface
    /// size.
    #[gpui_kit::test]
    fn chip_values_are_centred(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        in_repo(&draft, "main", 0, cx);
        draft.update(cx, |d, _| {
            d.choices_open = true;
            let seen = vec![SeenModel {
                id: "plan".into(),
                name: "Plan".into(),
            }];
            let modes = SeenModes {
                modes: seen.clone(),
                current: Some("plan".into()),
            };
            d.data.models.insert(d.agent.clone(), seen);
            d.data.modes.insert(d.agent.clone(), modes);
        });
        for size in [12., 16., 24.] {
            let mut settings = fake_settings("");
            settings.interface.font_size = Some(size);
            cx.update(|window, cx| {
                crate::appearance::apply(&settings, None, &[], Some(window), cx);
                window.render_frame(cx);
                window.render_frame(cx);
                let line = window.find("send").bounds().center().y;
                for (id, bar) in [
                    ("draft-folder", false),
                    ("draft-workspace", false),
                    ("draft-branch", false),
                    ("draft-agent", false),
                    ("draft-mode", true),
                    ("draft-model", true),
                ] {
                    let chip = window.find(id).bounds().center().y;
                    if !bar {
                        let value = window.within(id).find("input").bounds().center().y;
                        let off = (value - chip).abs();
                        assert!(off <= px(0.5), "{size}, {id}: {value:?} in {chip:?}");
                    } else {
                        let off = (chip - line).abs();
                        assert!(off <= px(0.5), "{size}, {id}: {chip:?}, {line:?}");
                    }
                }
            });
        }
    }

    /// In a narrow pane a long branch name shrinks its chip: no chip leaves the composer.
    #[gpui_kit::test]
    fn chips_stay_inside_the_composer_in_a_narrow_pane(cx: &mut TestAppContext) {
        narrow_pane(cx);
    }

    #[gpui_kit::test]
    fn current_default_branch_is_listed_once(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.new_session(&NewSession, window, cx))
        });
        let draft = workspace.read_with(cx, |w, _| w.panes[0].draft().cloned());
        let draft = draft.expect("the draft");
        let repo = Repo {
            root: draft.read_with(cx, |d, _| d.folder.clone()),
            current: Some("main".into()),
            default: "main".into(),
            branches: vec!["main".into(), "dev".into()],
            dirty: 0,
            submodules: false,
            origin: false,
        };
        let mains = |d: &DraftView| {
            d.branch_picks(&repo)
                .iter()
                .filter(|p| p.value == "main")
                .count()
        };
        assert_eq!(draft.read_with(cx, |d, _| mains(d)), 0);
        draft.update(cx, |d, _| d.worktree = true);
        assert_eq!(draft.read_with(cx, |d, _| mains(d)), 1);
    }

    fn narrow_pane(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        draft.update(cx, |d, _| d.choices_open = true);
        cx.simulate_resize(size(px(860.), px(700.)));
        let branch = "chore/ec-9688-energy-dashboard-with-a-very-long-name";
        in_repo(&draft, branch, 3, cx);
        let right = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().right()
            })
        };
        let composer = right("draft-composer", cx);
        for id in [
            "draft-folder",
            "draft-workspace",
            "draft-branch",
            "draft-agent",
        ] {
            let edge = right(id, cx);
            assert!(
                edge <= composer + px(0.5),
                "{id} ends at {edge:?} > {composer:?}"
            );
        }
    }

    /// The New session page starts folded: three faces, the heading, a box at most 640 px wide
    /// with text at least 46 px high, the summary line, and "Choose it myself" which saves its
    /// open state for every new session.
    #[gpui_kit::test]
    fn choose_it_myself_persists_across_new_sessions(cx: &mut TestAppContext) {
        use crate::workspace::tests::{open_at, wait_until};
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        // Home's box is there from before.
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show_place(crate::workspace::Place::Home, window, cx)
            })
        });
        cx.update(|window, cx| window.render_frame(cx));
        let home = workspace.read_with(cx, |w, _| w.home.clone().expect("Home's box").0);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.new_session(&NewSession, window, cx))
        });
        let draft = workspace.read_with(cx, |w, _| w.panes[0].draft().cloned().unwrap());
        in_repo(&draft, "main", 2, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            assert!(window.try_find("draft-faces").is_some());
            assert!(window.try_find("draft-heading").is_some());
            assert!(window.try_find("draft-summary").is_some());
            assert!(window.try_find("draft-changed").is_some());
            assert!(window.try_find("draft-strip").is_none());
            let composer = window.find("draft-composer").bounds();
            let input = window.within("draft-composer").find("input-state").bounds();
            assert!(composer.size.width <= px(640.), "{composer:?}");
            assert!(input.size.height >= px(46.), "{input:?}");
        });
        let folder = crate::workspace::folder_name(&draft.read_with(cx, |d, _| d.folder.clone()));
        assert_eq!(
            draft.read_with(cx, |d, _| d.summary()),
            format!("{folder} on main, with fake")
        );
        // Opening the choices saves it and opens them in every new session.
        cx.update(|window, cx| window.click("draft-choose", cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("draft-strip").is_some());
        });
        assert!(wai_settings::AppState::load(&path).draft_choices);
        assert!(
            home.read_with(cx, |d, _| d.choices_open),
            "a send from Home that fails shows them too"
        );
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.new_session(&NewSession, window, cx))
        });
        wait_until(cx, "the second draft", |cx| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find("draft-strip").is_some()
            })
        });
        // Folding it again saves false.
        cx.update(|window, cx| window.click("draft-choose", cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("draft-strip").is_none());
        });
        assert!(!wai_settings::AppState::load(&path).draft_choices);
    }

    /// Open choices are open again after a restart.
    #[gpui_kit::test]
    fn open_choices_come_back_after_a_restart(cx: &mut TestAppContext) {
        use crate::workspace::tests::open_at;
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = wai_settings::AppState {
            draft_choices: true,
            ..Default::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.restore(window, cx);
                w.new_session(&NewSession, window, cx)
            });
            window.render_frame(cx);
            assert!(window.try_find("draft-strip").is_some());
        });
    }

    /// Even in a 290 px pane, the New session box and its summary and unfolded choices stay
    /// inside the pane.
    #[gpui_kit::test]
    fn draft_fits_in_290_px_pane(cx: &mut TestAppContext) {
        let (draft, cx) = new_draft(cx);
        in_repo(
            &draft,
            "feature/very-long-branch-name-for-narrow-pane",
            3,
            cx,
        );
        // Narrow the window until the pane is ~290 px wide (244 list + 10 frame + 290 pane).
        cx.simulate_resize(size(px(554.), px(700.)));
        for open in [false, true] {
            draft.update(cx, |d, cx| {
                d.choices_open = open;
                cx.notify();
            });
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let body = window.find("draft-body").bounds();
                for id in [
                    "draft-composer",
                    "draft-summary",
                    "draft-choose",
                    "plus",
                    "send",
                ] {
                    let b = window.find(id).bounds();
                    assert!(
                        b.left() >= body.left() - px(0.5) && b.right() <= body.right() + px(0.5),
                        "open={open} {id}: {b:?} not in {body:?}"
                    );
                }
                if open {
                    for id in [
                        "draft-folder",
                        "draft-workspace",
                        "draft-branch",
                        "draft-agent",
                    ] {
                        let b = window.find(id).bounds();
                        assert!(
                            b.left() >= body.left() - px(0.5)
                                && b.right() <= body.right() + px(0.5),
                            "{id}: {b:?} not in {body:?}"
                        );
                    }
                }
            });
        }
    }
}
