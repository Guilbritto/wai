mod home;
mod pages;
mod projects;
mod sessions;
mod settings;
mod shell;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use wai_agent::{SessionEvent, SessionSummary};
use wai_ext::{ExtId, HostEvent};
use wai_project::ProjectWatcher;
use wai_settings::{
    AppState, Approval, OpenSession, SeenModel, SeenModes, Settings, Template, config_dir,
    seed_approved, shown,
};
use wai_settings::{SessionGroup, WorkArea};

use crate::agents::AgentRegistry;
use crate::app::{ClosePane, FocusNextPane, FocusPane, FocusPrevPane, Quit, Save, ToggleTerminal};
use crate::browser::BrowserPane;
use crate::chat::{ChatSession, DraftView, ExtMentions, PromptSlots, TurnState};
use crate::editor::{self, EditorPane, Emptied, FileEditor, Saved, TabsChanged, recovery};
use crate::ext_host::{ExtHost, ExtMention, ExtStatus, ItemChanged, SessionCall};
use crate::ext_panel::ExtPanel;
use crate::ext_sessions::Feed;
use crate::extensions_view::ExtensionsView;
use crate::files::{FileTree, OpenFile};
use crate::layout::Zone;
use crate::lifecycle::{self, Lifecycle, unix_now};
use crate::room::{Room, ShowSession};
use crate::search_view::{OpenMatch, SearchView};
use crate::settings_view::SettingsView;
use crate::sidebar::{GROUP_COLORS, KeyedMenu, canonical};
use crate::source_control::SourceControl;
use crate::terminals::TerminalTab;
use crate::tools::{Tool, Tools};
use crate::update::UpdateStatus;
use crate::{aurora, campo};

use projects::{Tabs, editor_of, title};
use settings::approved_configs;

pub(crate) use pages::BROWSER_MIN;
pub(crate) use projects::{Home, Leave, folder_name};
pub(crate) use sessions::{claude_command, mcp_config_dir, write_mcp_config};
#[cfg(test)]
pub(crate) use shell::FOLDED_WIDTH;
pub(crate) use shell::{EDGE, FOOTER, LIST_WIDTH, Place, TOP_BAR, WIDE};

pub(crate) const CHOOSE_AI: &str = "Choose an agent to start a session.";
const WAKE_EVERY: std::time::Duration = std::time::Duration::from_secs(30);
pub const MAX_PANES: usize = 4;

pub enum Pane {
    /// The start hint, and why the last start failed, if it did.
    Empty(Option<String>),
    /// Reserved while `new_session` runs; `ticket` tells this request's placeholder apart.
    /// `by_extension`: the extension whose `sessions/open` this is; it gives way to the user's
    /// own start.
    Preparing {
        agent: String,
        ticket: u64,
        by_extension: Option<ExtId>,
    },
    Session(Entity<ChatSession>),
    /// Open files in tabs; one pane at most. Not kept between runs.
    Editor(Entity<EditorPane>),
    /// A session that starts when sent; its view is also in `Workspace::drafts`.
    Draft(Entity<DraftView>),
    /// An extension's `main` panel: the view `ExtHost` owns. At most one pane per panel; not
    /// kept between runs, not part of a work area.
    Extension(Entity<ExtPanel>),
    /// A session's browser page; its view is also in `Workspace::browsers`. Not kept between
    /// runs.
    Browser(Entity<BrowserPane>),
    /// The changes of the session in focus; one pane at most. Not kept between runs.
    Review(Entity<crate::review::ReviewPane>),
}

impl Pane {
    pub fn session(&self) -> Option<&Entity<ChatSession>> {
        match self {
            Pane::Session(session) => Some(session),
            _ => None,
        }
    }

    pub fn draft(&self) -> Option<&Entity<DraftView>> {
        match self {
            Pane::Draft(draft) => Some(draft),
            _ => None,
        }
    }
}

/// R89: a session dragged from an Open row, a pane's header or a History row onto a pane.
#[derive(Clone)]
pub(crate) struct DraggedSession {
    pub(crate) title: SharedString,
    pub(crate) source: Dragged,
}

#[derive(Clone)]
pub(crate) enum Dragged {
    Open(Entity<ChatSession>),
    /// A draft in the Open list, moved as an open session is.
    Draft(Entity<DraftView>),
    /// Resumed where it drops, as a click on its row resumes it.
    History(SessionSummary),
}

impl DraggedSession {
    /// The `on_drag` preview: a pill with the title.
    pub(crate) fn preview(
        &self,
        offset: Point<Pixels>,
        _: &mut Window,
        cx: &mut App,
    ) -> Entity<Preview> {
        cx.new(|_| Preview(self.title.clone(), offset))
    }
}

/// GPUI draws a drag's view where its source was grabbed: the padding brings the pill under
/// the pointer.
pub(crate) struct Preview(pub(crate) SharedString, pub(crate) Point<Pixels>);

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pill = aurora::pill(cx).child(self.0.clone());
        div().pl(self.1.x).pt(self.1.y).child(pill)
    }
}

/// What the Open list renames in place.
#[derive(Clone, PartialEq)]
pub(crate) enum Renamed {
    Session(Entity<ChatSession>),
    Group(usize),
    Area(usize),
}

/// The window's root view: the top bar, the list, the tools and the footer on the frame, the
/// panes over the terminal on one sheet, the status bar under it all.
pub struct Workspace {
    /// The folder of the session in focus (a worktree included), else the tab's. Canonical (R3).
    pub project: PathBuf,
    /// The open projects; the one on screen has its panes, focus and work area in `panes`,
    /// `focused_pane` and `shown_area`.
    pub(crate) tabs: Tabs,
    /// The project's checked-out branch, for the toolbar when no session is focused.
    pub(crate) project_branch: Option<String>,
    pub settings: Settings,
    /// Why `settings.toml` did not load; Settings shows it and stays read-only.
    pub settings_error: Option<String>,
    /// What the update check found, staged or announced; Settings shows it.
    pub(crate) update: UpdateStatus,
    /// Why this copy cannot install an update, for Settings. Refreshed when Settings opens and on
    /// Check now: finding it writes a probe file, so it is not done per render.
    pub(crate) update_blocker: Option<String>,
    /// The "New from template" menu's entries; empty hides the menu.
    pub templates: Vec<Template>,
    /// The config dir: the user's `templates.toml` (re-read on a project switch) and `scratch/`,
    /// where tool outputs open from (R21; cleared at launch).
    pub user_dir: PathBuf,
    /// Whose `~/.claude` the Claude pages of Settings read.
    pub(crate) claude_home: PathBuf,
    /// Ids this wai ended, and when: their transcript's fresh write is ours.
    pub(crate) ended: HashMap<String, std::time::Instant>,
    pub(crate) claude_task: Option<Task<()>>,
    /// The last `claude mcp list`, for the bottom bar and the MCP page.
    pub(crate) mcp: crate::settings_view::claude::McpCheck,
    pub(crate) mcp_task: Option<Task<()>>,
    /// The account's limits as the agent last reported them.
    pub(crate) usage: crate::usage::Usage,
    /// The `claude` that `mcp list` runs; none means the one on PATH.
    pub(crate) claude_program: Option<PathBuf>,
    /// The `gh` that creates and reads pull requests; none when PATH has no such program.
    pub(crate) gh: Option<PathBuf>,
    /// What Settings > This Project > Worktrees shows.
    pub(crate) worktrees: crate::settings_view::worktrees::WorktreesPage,
    /// The pull request watch's schedule (`pr_watch`).
    pub(crate) pr_watch: crate::pr_watch::Watch,
    pub registry: Entity<AgentRegistry>,
    /// Every open session, shown in a pane or not, in the order they opened.
    pub sessions: Vec<Entity<ChatSession>>,
    pub panes: Vec<Pane>,
    pub focused_pane: usize,
    pub terminal_visible: bool,
    /// Created on the first toggle, in the project folder.
    pub(crate) terminals: Vec<TerminalTab>,
    pub(crate) active_terminal: usize,
    /// The terminals' tabs, which scroll when they do not fit.
    pub(crate) terminal_scroll: ScrollHandle,
    pub(crate) next_terminal: u32,
    /// The default agent's sessions, each with its cwd canonicalized for the project filter.
    pub history: Vec<(PathBuf, SessionSummary)>,
    /// History ids whose Claude conversation was open in another process at the last refresh.
    pub(crate) elsewhere: std::collections::HashSet<String>,
    pub all_projects: bool,
    pub(crate) history_task: Option<Task<()>>,
    pub(crate) tools: Tools,
    pub files: Entity<FileTree>,
    pub search: Entity<SearchView>,
    pub(crate) agents: Entity<Room>,
    /// What the `PromptSlots` global was last set to.
    prompt_slots: PromptSlots,
    /// What the `ExtMentions` global was last set to.
    ext_mentions: Vec<ExtMention>,
    /// Created on first use (the sidebar's Extensions button, a project's suggestion): it reads
    /// `user_dir`'s extensions.
    pub(crate) extensions: Option<Entity<ExtensionsView>>,
    /// The enabled extensions' processes.
    pub(crate) ext_host: Entity<ExtHost>,
    /// Every working glyph's spinner: see `Spinning`.
    pub(crate) spinning: Entity<crate::sidebar::Spinning>,
    /// The sidebar's lines per section, planned once and kept until the workspace notifies: a
    /// subagent's chunk repaints its own row and never plans them again (see `session_lines`).
    pub(crate) lines: crate::sidebar::LineCache,
    /// The list, a view of its own.
    pub(crate) session_list: Entity<crate::sidebar::SessionList>,
    /// The menu a group's or a work area's heading has open from the keyboard.
    pub(crate) heading_menu: Option<crate::sidebar::HeldMenu>,
    /// The session whose card shows beside its row.
    pub(crate) row_hover: Entity<crate::sidebar::RowHover>,
    /// When a question was last answered in the list.
    pub(crate) answered_at: Option<std::time::Instant>,
    /// The wai account (Settings > Account).
    pub(crate) account: Entity<crate::account::Account>,
    /// This wai holds the instance lock: it alone runs the settings sync (one owner per install).
    pub(crate) sync_owner: bool,
    /// The sync's first download is out: extensions that declare synced files start after it.
    sync_waiting: bool,
    /// The folder watched, its one watcher and the task that hands its changes out; `None` until
    /// it starts, and when the folder cannot be watched.
    pub(crate) watch: Option<(PathBuf, ProjectWatcher, Task<()>)>,
    /// What a new project reads from the disk, and starts again once it stays on screen.
    arriving: Option<Task<()>>,
    settings_watch: Option<(ProjectWatcher, Task<()>)>,
    /// Reads the branches again once Git's `HEAD` stops moving.
    branch_task: Option<Task<()>>,
    /// Removes the project's merged worktrees at launch and every hour.
    cleanup_task: Option<Task<()>>,
    /// The open Settings page: it replaces the list, the panes and the tools.
    settings_view: Option<Entity<SettingsView>>,
    /// The Extensions manager fills the stage.
    pub(crate) extensions_open: bool,
    /// What the sheet shows.
    pub(crate) place: Place,
    /// The load notices already shown: a reload pushes only new ones.
    load_notices: Vec<String>,
    /// The enabled extensions' theme files, as the last `appearance::apply` got them.
    theme_files: Vec<(String, PathBuf)>,
    pub(crate) window: AnyWindowHandle,
    /// The last run's sessions `restore` could not reopen (their agent is not in the settings, or
    /// its command waits for an answer): saved again, for a launch that can.
    unrestored: Vec<OpenSession>,
    #[cfg(test)]
    pub(crate) applied: usize,
    /// Folders `Show in Finder` asked the OS to reveal.
    #[cfg(test)]
    pub(crate) revealed: Vec<PathBuf>,
    next_ticket: u64,
    /// `new_session` calls in flight, per agent.
    pub(crate) starting: HashMap<String, usize>,
    /// Events for session ids not open yet, per agent: an agent may describe a session (title,
    /// usage, commands) before `new_session` returns. Kept, `EARLY_EVENTS` per id, only while a
    /// session of that agent is starting.
    early: HashMap<(String, String), Vec<SessionEvent>>,
    /// The last session each extension opened: its next one takes that one's pane (R57).
    ext_sessions: HashMap<ExtId, EntityId>,
    /// Each session's browser page (by the session entity's id), shown in a pane or not.
    pub(crate) browsers: HashMap<EntityId, Entity<BrowserPane>>,
    /// Sessions whose page shares their pane, the panes being too narrow for it beside them:
    /// true while the page's tab shows.
    pub(crate) stacked: HashMap<EntityId, bool>,
    /// Sessions whose page the user hid (its pane's × or ⌘⇧B, or its tab's ×): it stays hidden
    /// when the session shows again, until the page is opened again.
    pub(crate) browser_hidden: std::collections::HashSet<EntityId>,
    /// The sessions the owner focused, the newest last: Review shows the newest one still open.
    pub(crate) focus_history: Vec<WeakEntity<ChatSession>>,
    /// The pane a dragged session is over, and the part of it that it would take, lit.
    drop_at: Option<(usize, Zone)>,
    /// The panes' row width at its last draw; zero before the first.
    pub(crate) panes_width: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// The sessions an extension opened in the background and the owner has not been shown: out
    /// of the sidebar, the topbar counts and notifications. Each maps to its opener.
    pub(crate) hidden: HashMap<EntityId, ExtId>,
    /// The hidden asks in flight (a commit or pull request draft), by session id.
    pub(crate) hidden_asks: HashMap<String, crate::hidden_ask::HiddenAsk>,
    /// The sessions that answered a hidden ask, last 200: out of History, out of the transcript.
    pub(crate) hidden_sessions: Vec<String>,
    /// The sessions an extension opened in the background, shown or not: their opener may hide
    /// them again (`sessions/hide`).
    // ponytail: not saved, so a session shown before a restart stays shown; save an `opened_by`
    // beside `hidden_by` if an extension needs that.
    opened: HashMap<EntityId, ExtId>,
    /// The sessions' changed transcript items, sent to extensions at most 10 times a second.
    feed: Feed<EntityId>,
    /// Where the open sessions, the project and the terminal's visibility are kept between runs;
    /// `None` keeps nothing (tests). Unsaved edits are kept beside it, in `recovery/`.
    state_path: Option<PathBuf>,
    /// Agent id -> the models its last Test saw; kept in `state.json`.
    pub models_seen: BTreeMap<String, Vec<SeenModel>>,
    /// Agent id -> the modes its last session reported; kept in `state.json`.
    pub modes_seen: BTreeMap<String, SeenModes>,
    /// Agent id -> the model its last draft sent with; kept in `state.json`.
    pub last_models: BTreeMap<String, String>,
    /// Repository root -> the base its last worktree draft sent from; kept in `state.json`.
    pub last_bases: BTreeMap<PathBuf, String>,
    /// The Open list's drafts, in the order opened; never saved.
    pub drafts: Vec<Entity<DraftView>>,
    /// The Open list's groups, each with its sessions' ids; kept in `state.json`.
    pub groups: Vec<SessionGroup>,
    /// The work areas, each with its sessions' ids; kept in `state.json`.
    pub work_areas: Vec<WorkArea>,
    /// The area on screen: its truth is `panes` (see `area_now`).
    pub(crate) shown_area: Option<usize>,
    /// The Open row or group being renamed, with its input.
    pub(crate) renaming: Option<(Renamed, Entity<InputState>, Subscription)>,
    /// The Sessions and History panels' filter; its text narrows their rows.
    pub(crate) sessions_filter: Entity<InputState>,
    /// The menu Shift+F10 opened on a row of History, by its session's id.
    pub(crate) history_menu: Option<(String, KeyedMenu)>,
    /// The Sessions panel's folded sections (`AppState::folded_sections`).
    pub(crate) folded: BTreeSet<String>,
    /// The bar items the user hid, and the rail's order; kept in `state.json`.
    pub(crate) hidden_items: BTreeSet<String>,
    pub(crate) rail_order: Vec<String>,
    /// The tools the user moved, by key: beside the chat (`true`) or over it.
    pub(crate) beside: BTreeMap<String, bool>,
    /// The tools' panel is widened.
    pub(crate) tool_wide: bool,
    /// The session list is folded to its faces (⌘B).
    pub(crate) list_folded: bool,
    /// The session list's rows are one line high.
    pub(crate) compact_rows: bool,
    /// The New session page shows its folder, workspace, branch and agent pickers.
    pub(crate) draft_choices: bool,
    /// Home's message box, and the folder new sessions started in when it last took it.
    pub(crate) home: Option<(Entity<DraftView>, PathBuf)>,
    /// Ids of the Claude sessions at 1M (see `context_meta`); kept in `state.json`.
    pub(crate) long_context: BTreeSet<String>,
    /// The agent commands and shells the user allowed; kept in `state.json`, never in
    /// `settings.toml`.
    pub approved: BTreeSet<String>,
    /// Script commands the user approved, by the repository's main checkout.
    pub(crate) approved_scripts: BTreeMap<PathBuf, BTreeSet<String>>,
    /// How each worktree wai prepared was made, by the worktree's root.
    pub(crate) worktree_records: BTreeMap<PathBuf, wai_settings::WorktreeRecord>,
    /// The shell the terminal runs: the settings' once approved, else the last approved one.
    pub shell: Option<String>,
    /// The values waiting for an answer, the first one's dialog open.
    pub(crate) asking: Vec<Approval>,
    /// Those of `asking` the screen edited: Allow writes them to `settings.toml`.
    edits: Vec<Approval>,
    /// The values declined this run: a reload does not ask about them again.
    declined: BTreeSet<String>,
    /// The next recovery file number to try (`recovery::next_file`).
    next_recovery: u64,
    pub(crate) focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        project: PathBuf,
        settings: Settings,
        state_path: Option<PathBuf>,
        global_ignores: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = state_path.as_deref().map(AppState::read);
        let approved = match &state {
            // Missing or corrupt: breaking the file must not approve what settings.toml says.
            Some(None) => BTreeSet::new(),
            Some(Some(AppState {
                approved: Some(approved),
                ..
            })) => approved.clone(),
            // A state from before approvals, or none kept (tests): today's values are approved.
            _ => seed_approved(&settings),
        };
        let remembered = state.flatten();
        let (approved_scripts, worktree_records) = remembered
            .as_ref()
            .map(|s| (s.approved_scripts.clone(), s.worktrees.clone()))
            .unwrap_or_default();
        let configs = approved_configs(&Settings::default().agents, &settings, &approved);
        let registry = cx.new(|_| AgentRegistry::new(configs));
        let shell = settings
            .terminal
            .shell
            .clone()
            .filter(|s| approved.contains(s));
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.appearance_changed(window, cx)
        });
        let routing = cx.subscribe(&registry, |this, _, event, cx| this.route(event, cx));
        // The process ends ~200 ms after the quit hooks: nothing it started may outlive it. The
        // agents are signalled and the extensions killed first: stopping a shell that ignores
        // SIGHUP blocks for 200 ms.
        // Hot-exit: every quit runs these, the ones that never ask too (Dock, logout), so the
        // unsaved edits are kept here; their next launch reopens them.
        let quit = cx.on_app_quit(|this, cx| {
            let agents = this.registry.read(cx).shutdown_all();
            this.ext_host.update(cx, |host, _| host.stop_all());
            for tab in this.dirty_tabs(cx) {
                // Logged; no notice can show now.
                tab.read(cx).keep_edits(cx).ok();
            }
            this.save_state(cx);
            for tab in &this.terminals {
                tab.view.update(cx, |t, _| t.stop());
            }
            crate::browser::shutdown(cx);
            agents
        });
        // R28: quitting or closing the window asks about unsaved edits first. Deferred: a key
        // dispatch holds the window until it ends.
        let (this, handle) = (cx.weak_entity(), window.window_handle());
        App::on_action(cx, move |_: &Quit, cx| {
            let this = this.clone();
            cx.defer(move |cx| {
                let leave = |_: AnyView, window: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| this.leave(Leave::Quit, window, cx))
                };
                if !matches!(handle.update(cx, leave), Ok(Ok(()))) {
                    cx.quit();
                }
            });
        });
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let ask = |this: &mut Self, cx: &mut Context<Self>| {
                let ask = !this.dirty_tabs(cx).is_empty() || this.busy_sessions(cx) > 0;
                if ask {
                    this.leave(Leave::Close, window, cx);
                }
                !ask
            };
            this.update(cx, ask).unwrap_or(true)
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        window.set_window_title(&title(&project));
        let project = canonical(&project);
        let tabs = Tabs::new(&project);
        let ext_host = cx.new(|_| ExtHost::new(project.clone()));
        let stored = wai_account::store::Stored::load(crate::ext_host::secrets(cx));
        let backend: std::sync::Arc<dyn crate::account::Backend> =
            std::sync::Arc::new(crate::account::Live);
        let account = cx.new(|cx| crate::account::Account::new(backend, stored, cx));
        let account_events = cx.subscribe(&account, |this: &mut Self, _, event, cx| {
            this.account_event(event, cx)
        });
        // A secret changed in any window: this window's extensions get it too.
        let secrets = cx.observe_global::<crate::ext_host::ExtSecrets>(|this: &mut Self, cx| {
            let values = this.settings.extensions.settings.clone();
            (this.ext_host).update(cx, |h, cx| h.set_ext_settings(values, cx));
        });
        // Its panels are tools of the right bar, or panes: those of one that goes close. Its agents
        // and MCP servers follow the enabled extensions.
        let panels = cx.observe_in(&ext_host, window, |this: &mut Self, host, window, cx| {
            let live: Vec<_> = (host.read(cx).panels().iter())
                .map(|p| p.view.entity_id())
                .collect();
            this.close_gone_panels(&live, window, cx);
            this.sync_contributions(cx);
            // A dynamic select's options came, or an extension stopped: its page follows.
            this.sync_settings_view(cx);
            this.unhide_orphans(cx);
            let mentions = host.read(cx).mentions();
            if mentions != this.ext_mentions {
                this.ext_mentions = mentions.clone();
                cx.set_global(ExtMentions(mentions));
            }
            cx.notify();
        });
        let calls = cx.subscribe_in(
            &ext_host,
            window,
            |this, _, call: &SessionCall, window, cx| {
                if let Some((ext, call)) = call.take() {
                    this.session_call(ext, call, window, cx);
                }
            },
        );
        let items = cx.subscribe(&ext_host, |_, _, _: &ItemChanged, cx| cx.notify());
        let files = cx.new(|cx| FileTree::new(project.clone(), global_ignores, cx));
        let open_file = cx.subscribe_in(&files, window, |this, _, OpenFile(path), window, cx| {
            this.open_file(path.clone(), None, window, cx)
        });
        let search = cx.new(|cx| SearchView::new(project.clone(), global_ignores, window, cx));
        let open_match = cx.subscribe_in(
            &search,
            window,
            |this, _, OpenMatch { path, line }, window, cx| {
                this.open_file(path.clone(), Some(*line), window, cx)
            },
        );
        let workspace = cx.weak_entity();
        let agents = cx.new(|cx| Room::new(workspace, cx));
        let open_session = cx.subscribe_in(
            &agents,
            window,
            |this, _, ShowSession(session), window, cx| {
                this.show(session.clone(), false, window, cx)
            },
        );
        // Every pane change notifies: a session it hid closes its drawer.
        let drawers = cx.observe_self(|this, cx| this.close_hidden_drawers(cx));
        let lines = cx.observe_self(|this, _| this.lines.clear());
        let tools = Tools::new(cx);
        let peek = cx.observe(&tools.peek, |_, _, cx| cx.notify());
        // What held the focus left the screen (a field of the sidebar, the prompt behind
        // Extensions). In Settings or a dialog the nearest thing around it takes it.
        let focus_lost = cx.on_focus_lost(window, |this, window, cx| {
            match window.focus_lost_restore_target(cx) {
                Some(near) if near != this.focus => window.focus(&near, cx),
                _ => this.regain_focus(window, cx),
            }
        });
        Self::watch_loop(cx);
        // A snoozed session wakes within WAKE_EVERY of its time, by the wall clock.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WAKE_EVERY).await;
                if this.update(cx, |this, cx| this.wake_due(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            project,
            project_branch: None,
            settings,
            templates: Vec::new(),
            user_dir: config_dir(),
            claude_home: wai_settings::claude::claude_home(),
            ended: HashMap::new(),
            claude_task: None,
            mcp: Default::default(),
            mcp_task: None,
            usage: Default::default(),
            claude_program: None,
            gh: wai_settings::find_program(Path::new("gh")),
            worktrees: Default::default(),
            pr_watch: Default::default(),
            registry,
            agents,
            prompt_slots: PromptSlots::default(),
            ext_mentions: Vec::new(),
            sessions: Vec::new(),
            panes: vec![Pane::Empty(None)],
            focused_pane: 0,
            terminal_visible: false,
            terminals: Vec::new(),
            active_terminal: 0,
            terminal_scroll: ScrollHandle::new(),
            next_terminal: 1,
            history: Vec::new(),
            elsewhere: Default::default(),
            all_projects: false,
            history_task: None,
            tools,
            files,
            search,
            tabs,
            extensions: None,
            ext_host,
            spinning: cx.new(|_| crate::sidebar::Spinning),
            lines: Default::default(),
            session_list: {
                let workspace = cx.weak_entity();
                cx.new(|_| crate::sidebar::SessionList(workspace))
            },
            heading_menu: None,
            row_hover: cx.new(|_| crate::hover::Hover::new(crate::sidebar::CARD_WAITS)),
            answered_at: None,
            watch: None,
            arriving: None,
            settings_watch: None,
            branch_task: None,
            cleanup_task: None,
            settings_view: None,
            extensions_open: false,
            place: Place::default(),
            load_notices: Vec::new(),
            theme_files: Vec::new(),
            window: window.window_handle(),
            unrestored: Vec::new(),
            #[cfg(test)]
            applied: 0,
            #[cfg(test)]
            revealed: Vec::new(),
            next_ticket: 0,
            starting: HashMap::new(),
            early: HashMap::new(),
            ext_sessions: HashMap::new(),
            browsers: HashMap::new(),
            stacked: HashMap::new(),
            browser_hidden: Default::default(),
            focus_history: Vec::new(),
            drop_at: None,
            panes_width: Default::default(),
            hidden: HashMap::new(),
            hidden_asks: HashMap::new(),
            hidden_sessions: remembered
                .as_ref()
                .map(|s| s.hidden_sessions.clone())
                .unwrap_or_default(),
            opened: HashMap::new(),
            feed: Feed::default(),
            modes_seen: remembered
                .as_ref()
                .map(|s| s.modes_seen.clone())
                .unwrap_or_default(),
            last_models: remembered
                .as_ref()
                .map(|s| s.last_models.clone())
                .unwrap_or_default(),
            last_bases: remembered
                .as_ref()
                .map(|s| s.last_bases.clone())
                .unwrap_or_default(),
            models_seen: remembered.map(|s| s.models_seen).unwrap_or_default(),
            drafts: Vec::new(),
            groups: Vec::new(),
            work_areas: Vec::new(),
            shown_area: None,
            renaming: None,
            sessions_filter: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(crate::sidebar::SEARCH)
                    .clean_on_escape()
            }),
            history_menu: None,
            folded: BTreeSet::new(),
            hidden_items: BTreeSet::new(),
            long_context: BTreeSet::new(),
            rail_order: Vec::new(),
            beside: BTreeMap::new(),
            tool_wide: false,
            list_folded: false,
            compact_rows: false,
            draft_choices: false,
            home: None,
            approved,
            approved_scripts,
            worktree_records,
            shell,
            asking: Vec::new(),
            edits: Vec::new(),
            declined: BTreeSet::new(),
            state_path,
            next_recovery: 0,
            settings_error: None,
            update: UpdateStatus::Idle,
            update_blocker: None,
            account,
            sync_owner: false,
            sync_waiting: false,
            focus,
            _subscriptions: vec![
                account_events,
                secrets,
                appearance,
                routing,
                quit,
                open_file,
                open_match,
                open_session,
                panels,
                calls,
                items,
                drawers,
                lines,
                peek,
                focus_lost,
            ],
        }
    }

    /// What is on screen of Git: the session in focus, in its header and in Summary, and the one in
    /// Review.
    fn shown_source_controls(&self, cx: &App) -> Vec<Entity<SourceControl>> {
        let in_focus = self.stage_shown(cx) || self.tool_shown(Tool::Summary, cx);
        let focused = self.inspector_session(cx).filter(|_| in_focus);
        let focused = focused.and_then(|s| s.read(cx).source_control.clone());
        let review = self.review().filter(|_| self.tool_shown(Tool::Review, cx));
        let reviewed = review.and_then(|r| r.read(cx).source_control().cloned());
        let reviewed = reviewed.filter(|sc| focused.as_ref() != Some(sc));
        focused.into_iter().chain(reviewed).collect()
    }

    /// What is on screen changed, or the session in focus did: what shows reads git again.
    pub(crate) fn refresh_source_control(&self, cx: &mut Context<Self>) {
        // Deferred: a click in one of them may be what opened the other.
        for sc in self.shown_source_controls(cx) {
            cx.defer(move |cx| sc.update(cx, |sc, cx| sc.refresh(cx)));
        }
        if self.tool_shown(Tool::Review, cx)
            && let Some(review) = self.review().cloned()
        {
            cx.defer(move |cx| review.update(cx, |review, cx| review.refresh(cx)));
        }
    }

    /// The agent a new session uses; `None` until the user chooses one.
    pub fn default_agent(&self) -> Option<String> {
        self.settings.default_agent.clone()
    }

    /// Starts the default agent, so the history fills in once it is ready. Not while its command
    /// waits for an answer: `answer` starts it then.
    pub fn start_agent(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.default_agent() else {
            return;
        };
        if !self.default_asked() {
            self.registry.update(cx, |r, cx| r.handle(&agent, cx));
        }
    }

    /// Reopens the last run's tabs, its sessions, which `load_session` replays, and its terminal. A
    /// session goes back to its pane in its own tab (`restore_panes`), and one saved in no pane
    /// only joins the open list. A state from before the tabs opens one for each session's
    /// project. Sessions of agents the settings do not have (or whose command waits for an answer)
    /// stay in the state for a launch that has them.
    pub fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = &self.state_path else {
            return;
        };
        let state = AppState::load(path);
        self.groups = state.groups.clone();
        self.work_areas = state.work_areas.clone();
        self.restore_tabs(&state);
        // Groups saved before swatches all load as colour 0: spread them over the cycle once.
        if self.groups.len() > 1 && self.groups.iter().all(|g| g.color == 0) {
            for (ix, group) in self.groups.iter_mut().enumerate() {
                group.color = (ix % GROUP_COLORS.len()) as u8;
            }
        }
        // Before the loads: each one's `_meta` follows it.
        self.long_context = state.long_context;
        let mut panes = Vec::new();
        for saved in state.open_sessions {
            let (agent, id, cwd) = (&saved.agent, &saved.session_id, &saved.cwd);
            let loading = self.loading_session(agent.clone(), id.clone(), cwd.clone(), window, cx);
            let Some(session) = loading else {
                self.unrestored.push(saved);
                continue;
            };
            panes.push((saved.pane, session.clone()));
            let opener = saved.hidden_by.as_deref().and_then(|e| ExtId::new(e).ok());
            if let Some(opener) = opener.filter(|e| self.ext_host.read(cx).is_enabled(e)) {
                self.opened.insert(session.entity_id(), opener.clone());
                self.hidden.insert(session.entity_id(), opener);
            }
            let shell = self.shell.clone();
            // A new session in the terminal that never got a message has no conversation yet.
            let resume = saved.terminal && crate::elsewhere::has_transcript(&self.claude_home, id);
            let lifecycle = match (saved.snoozed_until, saved.done) {
                (Some(until), _) => Lifecycle::Snoozed {
                    until,
                    at: saved.snoozed_at.unwrap_or(until),
                },
                (None, true) => Lifecycle::Done,
                (None, false) => Lifecycle::Active,
            };
            session.update(cx, |s, cx| {
                s.model.name = saved.name;
                s.review_comments = saved.review_comments;
                s.pr = saved.pr;
                s.opened_by = saved.opened_by;
                s.model.lifecycle = lifecycle::restored(lifecycle, unix_now());
                if saved.terminal {
                    // Never loaded, so nothing to close in the agent: `claude --resume` takes it
                    // over. ponytail: starts now, not when shown; make it lazy like a chat if
                    // many sessions in the terminal ever slow the launch.
                    s.model.title = saved.title;
                    s.open_terminal(shell, resume, cx)
                } else {
                    // Loaded when it shows or an extension prompts it.
                    s.unloaded = true;
                }
            });
        }
        if state.projects.is_none() {
            for session in self.visible_sessions().cloned().collect::<Vec<_>>() {
                self.give_tab(&session, cx);
            }
        }
        self.restore_panes(&panes, cx);
        self.beside = state.beside;
        self.tool_wide = state.tool_wide;
        // A state from before the list folded says it was hidden.
        self.list_folded = state.list_folded || state.sidebar_hidden;
        self.compact_rows = state.compact_rows;
        if state.terminal_visible && state.open_tool.as_deref() != Some(crate::tools::TERMINAL) {
            self.toggle_terminal(&ToggleTerminal, window, cx);
        }
        self.folded = state.folded_sections;
        self.hidden_items = state.hidden;
        if let Some(view) = &self.extensions {
            let hidden = self.hidden_items.clone();
            view.update(cx, |v, cx| v.set_hidden(hidden, cx));
        }
        self.rail_order = state.rail_order;
        self.draft_choices = state.draft_choices;
        if let Some(ix) = self.tabs.shown().and_then(|tab| tab.area) {
            self.focused_pane = self.lay_out_area(ix, None, cx);
        }
        for session in self.panes.iter().filter_map(Pane::session) {
            session.update(cx, |s, cx| s.load_restored(window, cx));
        }
        self.restore_tools(state.open_tool, state.column_tool, window, cx);
        self.focus_pane(self.focused_pane, window, cx);
        self.unhide_orphans(cx);
        self.save_state(cx);
        self.recover(window, cx);
    }

    /// Where unsaved edits are kept: beside the state file.
    fn recovery_dir(&self) -> Option<PathBuf> {
        Some(self.state_path.as_ref()?.parent()?.join("recovery"))
    }

    /// Hot-exit: reopens the last run's unsaved edits (read on the background executor), each as
    /// an edited file with the banner, in the project that had it, on screen or not; then the
    /// files of the one on screen.
    fn recover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = self.recovery_dir() else {
            return self.open_kept(window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move { recovery::load(&dir) })
                .await;
            this.update_in(cx, |this, window, cx| {
                for found in found {
                    // Its name is never handed out again, even once the tab drops it (saved).
                    let after = recovery::number(&found.file).map_or(0, |n| n + 1);
                    this.next_recovery = this.next_recovery.max(after);
                    // ponytail: a second entry for one file (two runs of wai) waits for a launch
                    // without the first.
                    if this.reveal(&found.entry.path, None, window, cx) {
                        continue;
                    }
                    let hidden = this.tab_for(&found.entry.path);
                    let tab = cx.new(|cx| FileEditor::recovered(found, window, cx));
                    this.add_tab(tab, None, hidden, window, cx);
                }
                this.open_kept(window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Reopens the editor tabs of the last run, or of a closed project, in their order, the same
    /// one showing and the pane that had focus keeping it. Until they are read they wait in their
    /// project's tab, so a switch, a close or a quit meanwhile loses none. A path that has a tab already (a
    /// recovered one) is skipped; a file that cannot be read is dropped, quietly.
    fn open_kept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((folder, files)) = self.kept_files() else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    let load = |path: PathBuf| match editor::load(&path) {
                        Ok(loaded) => Some((path, loaded)),
                        Err(e) => {
                            eprintln!("wai: could not reopen {}: {e}", path.display());
                            None
                        }
                    };
                    files.into_iter().map(load).collect::<Vec<_>>()
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                let Some(active) = this.take_kept(&folder) else {
                    return;
                };
                let focused = this.focused_pane;
                for (path, loaded) in loaded.into_iter().flatten() {
                    if !this.has_tab(&path, cx) {
                        let tab = this.file_tab(path, loaded, false, window, cx);
                        this.add_tab(tab, None, None, window, cx);
                    }
                }
                if let Some(active) = active {
                    this.reveal(&active, None, window, cx);
                }
                this.focus_pane(focused.min(this.panes.len() - 1), window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn has_tab(&self, path: &Path, cx: &App) -> bool {
        editor_of(&self.panes).is_some_and(|pane| pane.read(cx).find(path, cx).is_some())
    }

    /// Writes what the next launch restores: on each structural change and at quit, never on a
    /// timer. A session in no pane of its own tab is saved with pane `MAX_PANES`.
    pub(crate) fn save_state(&self, cx: &App) {
        let Some(path) = &self.state_path else {
            return;
        };
        let open_sessions = self.sessions.iter().map(|session| {
            let s = session.read(cx);
            OpenSession {
                agent: s.agent.clone(),
                session_id: s.id.clone(),
                cwd: s.cwd.clone(),
                pane: self.saved_pane(session, cx).unwrap_or(MAX_PANES),
                name: s.model.name.clone(),
                hidden_by: self
                    .hidden
                    .get(&session.entity_id())
                    .map(|e| e.as_str().to_string()),
                terminal: s.in_terminal(),
                title: (s.in_terminal())
                    .then(|| s.model.shown_title().map(str::to_string))
                    .flatten(),
                done: s.model.lifecycle == Lifecycle::Done,
                snoozed_until: match s.model.lifecycle {
                    Lifecycle::Snoozed { until, .. } => Some(until),
                    _ => None,
                },
                snoozed_at: match s.model.lifecycle {
                    Lifecycle::Snoozed { at, .. } => Some(at),
                    _ => None,
                },
                review_comments: s.review_comments.clone(),
                pr: s.pr.clone(),
                opened_by: s.opened_by.clone(),
            }
        });
        let unrestored = self.unrestored.iter().cloned();
        let (open_files, active_file) = self.shown_files(cx);
        let (projects, other_tabs) = self.saved_tabs(cx);
        let state = AppState {
            project: Some(self.saved_project()),
            open_sessions: open_sessions.chain(unrestored).collect(),
            terminal_visible: self.terminal_visible,
            // ponytail: the sidebar does not resize yet; save its width once it does.
            sidebar_width: LIST_WIDTH,
            sidebar_hidden: false,
            approved: Some(self.approved.clone()),
            models_seen: self.models_seen.clone(),
            groups: self.groups.clone(),
            work_areas: (0..self.work_areas.len())
                .map(|ix| self.area_now(ix, cx))
                .collect(),
            shown_area: self.shown_area,
            last_models: self.last_models.clone(),
            last_bases: self.last_bases.clone(),
            modes_seen: self.modes_seen.clone(),
            open_files,
            active_file,
            folded_sections: self.folded.clone(),
            hidden: self.hidden_items.clone(),
            long_context: self.long_context.clone(),
            rail_order: self.rail_order.clone(),
            projects: Some(projects),
            other_tabs,
            beside: self.beside.clone(),
            tool_wide: self.tool_wide,
            open_tool: self.saved_over(cx),
            column_tool: self.tools.column.clone(),
            list_folded: self.list_folded,
            compact_rows: self.compact_rows,
            draft_choices: self.draft_choices,
            hidden_sessions: self.hidden_sessions.clone(),
            approved_scripts: self.approved_scripts.clone(),
            worktrees: self.worktree_records.clone(),
        };
        // ponytail: a few hundred bytes on the UI thread; move to the background executor if
        // it ever shows in a frame.
        if let Err(e) = state.save(path) {
            eprintln!("wai: could not save {}: {e}", path.display());
        }
    }

    /// The open session the agent bound to `id` last.
    pub(crate) fn session(&self, agent: &str, id: &str, cx: &App) -> Option<Entity<ChatSession>> {
        self.sessions
            .iter()
            .filter(|session| {
                let session = session.read(cx);
                session.agent == agent && session.id == id
            })
            .max_by_key(|session| session.read(cx).bound)
            .cloned()
    }

    /// Room follows the open sessions.
    pub(crate) fn sync_agents(&self, cx: &mut Context<Self>) {
        let visible: Vec<_> = self.visible_sessions().cloned().collect();
        self.agents.update(cx, |a, cx| a.set(&visible, cx));
    }

    /// Whether an extension opened `session` in the background and it was not shown yet.
    pub(crate) fn is_hidden(&self, session: &Entity<ChatSession>) -> bool {
        self.hidden.contains_key(&session.entity_id())
    }

    /// A session hidden by an extension that is gone, disabled, failed or crashed would stay hidden for good:
    /// the owner sees it again.
    pub(crate) fn unhide_orphans(&mut self, cx: &mut Context<Self>) {
        let host = self.ext_host.read(cx);
        let were: Vec<_> = self.hidden.keys().copied().collect();
        let stopped = |opener: &ExtId| {
            matches!(
                host.status(opener),
                Some(ExtStatus::Failed(_) | ExtStatus::Crashed(_))
            )
        };
        self.hidden
            .retain(|_, opener| host.is_enabled(opener) && !stopped(opener));
        if self.hidden.len() != were.len() {
            let back = |s: &&Entity<ChatSession>| were.contains(&s.entity_id());
            for session in self
                .visible_sessions()
                .filter(back)
                .cloned()
                .collect::<Vec<_>>()
            {
                self.give_tab(&session, cx);
            }
            self.sync_agents(cx);
            self.save_state(cx);
            cx.notify();
        }
    }

    /// The open sessions the owner sees: all but the hidden ones, in order.
    pub(crate) fn visible_sessions(&self) -> impl Iterator<Item = &Entity<ChatSession>> {
        self.sessions.iter().filter(|s| !self.is_hidden(s))
    }

    /// Focuses pane `ix`: its prompt box, or the workspace when it has no session. While the
    /// panes are not on screen the keys stay where they are.
    pub(crate) fn focus_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_pane = ix;
        self.refresh_source_control(cx);
        if let Pane::Session(session) = &self.panes[ix] {
            self.focus_history
                .retain(|s| s.entity_id() != session.entity_id());
            self.focus_history.push(session.downgrade());
        }
        if !self.stage_shown(cx) {
            self.sync_review(cx);
            return cx.notify();
        }
        match &self.panes[ix] {
            Pane::Session(session) => match self.stacked_browser(ix) {
                Some(browser) => browser.update(cx, |b, cx| b.focus(window, cx)),
                None => session.update(cx, |s, cx| s.focus(window, cx)),
            },
            Pane::Editor(pane) => pane.update(cx, |p, cx| p.focus(window, cx)),
            Pane::Draft(draft) => draft.update(cx, |d, cx| d.focus(window, cx)),
            Pane::Browser(browser) => browser.update(cx, |b, cx| b.focus(window, cx)),
            Pane::Review(review) => review.update(cx, |r, cx| r.focus(window, cx)),
            _ => window.focus(&self.focus, cx),
        }
        self.sync_review(cx);
        cx.notify();
    }

    /// The focus goes to the focused pane, to Home's message box or Room's cards, or to the window
    /// while something else stands in the panes' place: left on what is not on screen, no key works until a click.
    pub(crate) fn regain_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.extensions_open || self.settings_view.is_some();
        match (self.shown_place(), &self.home) {
            _ if self.stage_shown(cx) => self.focus_pane(self.focused_pane, window, cx),
            (Place::Home, Some((home, _))) if !page => {
                home.clone().update(cx, |d, cx| d.focus(window, cx))
            }
            (Place::Room, _) if !page => window.focus(&self.agents.read(cx).focus.clone(), cx),
            _ => window.focus(&self.focus, cx),
        }
    }

    /// A session in no pane of any tab closes its subagent drawer.
    fn close_hidden_drawers(&self, cx: &mut Context<Self>) {
        for session in &self.sessions {
            let id = &session.read(cx).id;
            let mut panes = (self.panes.iter()).chain(self.tabs.hidden().flat_map(|t| &t.panes));
            if self.area_of(id).is_none() && !panes.any(|p| p.session() == Some(session)) {
                session.update(cx, |s, cx| s.open_drawer(None, cx));
            }
        }
    }

    /// Goes to `session`'s tab (not with `side` when a work area of two projects has it on screen
    /// here) and shows it alone (`show_alone`), even when it is in an area or already in a pane:
    /// only the area's row shows the area. With `side` it goes in a new pane while there are fewer than
    /// `MAX_PANES` (an empty focused pane is used instead), else in the focused one (beside the
    /// editor pane, see `session_pane`); a session already in a pane is focused there, and a
    /// session of an area that is not shown shows that area (`show_area`).
    pub fn show(
        &mut self,
        session: Entity<ChatSession>,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = |w: &Self| w.panes.iter().any(|p| p.session() == Some(&session));
        if !self.in_tab(&session, cx) && !(side && here(self)) {
            self.go_to(&session, window, cx);
        }
        if !side {
            return self.show_alone(Pane::Session(session), window, cx);
        }
        self.enter_project(cx);
        let on_screen = here(self);
        if let Some(area) = self.area_of(&session.read(cx).id)
            && !(self.shown_area == Some(area) && on_screen)
        {
            return self.show_area(area, Some(&session), window, cx);
        }
        let ix = match self
            .panes
            .iter()
            .position(|p| p.session() == Some(&session))
        {
            Some(ix) => ix,
            None => {
                let empty = matches!(self.panes[self.focused_pane], Pane::Empty(_));
                let ix = if !empty && self.panes.len() < MAX_PANES {
                    self.panes.push(Pane::Empty(None));
                    self.panes.len() - 1
                } else {
                    self.session_pane()
                };
                self.panes[ix] = Pane::Session(session.clone());
                ix
            }
        };
        self.adopt(&session, cx);
        self.focus_pane(ix, window, cx);
        self.follow_session(window, cx);
        self.save_state(cx);
    }

    /// A click on `draft`'s row: it shows alone, as a session does (`show_alone`).
    pub(crate) fn show_draft(
        &mut self,
        draft: Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Written in another project's pane, it leaves it: a draft is in one place.
        self.drop_hidden(|p| p.draft() == Some(&draft));
        self.show_alone(Pane::Draft(draft), window, cx);
    }

    /// The pane a session takes: the focused one, unless it is the editor pane (its unsaved edits
    /// would go with it); then a new pane to the right, or at `MAX_PANES` the next pane.
    pub(crate) fn session_pane(&mut self) -> usize {
        if !matches!(self.panes[self.focused_pane], Pane::Editor(_)) {
            self.focused_pane
        } else if self.panes.len() < MAX_PANES {
            self.panes.push(Pane::Empty(None));
            self.panes.len() - 1
        } else {
            (self.focused_pane + 1) % self.panes.len()
        }
    }

    /// ⌘W: closes the tool or the pane with the focus, or what covers the panes.
    fn close_focused_pane(&mut self, _: &ClosePane, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tool) = self.focused_tool(window, cx) {
            return self.close_tool(tool, window, cx);
        }
        if self.clear_stage(window, cx) {
            return cx.notify();
        }
        self.close_pane(self.focused_pane, window, cx);
    }

    /// Takes pane `ix` off the screen. A session in it stays open, in the sidebar; a "Preparing…"
    /// one still opens there. R20: in an editor pane it closes the
    /// active tab instead (the pane goes with the last one). R87: a pane's × runs it on its own
    /// pane, focused or not.
    pub(crate) fn close_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A lone empty pane is what is left when nothing is open: there is nothing to close.
        if matches!(self.panes[..], [Pane::Empty(None)]) {
            return;
        }
        if let Pane::Editor(pane) = &self.panes[ix] {
            return pane.update(cx, |p, cx| p.close(p.active, window, cx));
        }
        if self.stacked_browser(ix).is_some() {
            return self.unstack(ix, window, cx);
        }
        if let Pane::Browser(browser) = &self.panes[ix]
            && let Some((&id, _)) = self.browsers.iter().find(|(_, b)| *b == browser)
        {
            self.browser_hidden.insert(id);
        }
        // A draft never sent was no session: it goes, not to the Open list.
        if let Some(draft) = self.panes[ix].draft().cloned()
            && draft.read(cx).starting.is_none()
        {
            return self.close_draft(&draft, window, cx);
        }
        if let Some(session) = self.panes[ix].session() {
            self.stacked.remove(&session.entity_id());
            let id = session.read(cx).id.clone();
            if let Some(area) = self.shown_area
                && self.area_of(&id) == Some(area)
            {
                self.work_areas[area] = self.area_now(area, cx);
                self.ungroup(&id);
            }
        }
        self.drop_pane(ix, window, cx);
        self.follow_session(window, cx);
    }

    /// Removes pane `ix` (empties it when it is the only one) and focuses its neighbour.
    fn drop_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.len() > 1 {
            self.panes.remove(ix);
        } else {
            self.panes[ix] = Pane::Empty(None);
        }
        self.focus_pane(ix.min(self.panes.len() - 1), window, cx);
        self.save_state(cx);
    }

    /// How many open sessions have a turn running or waiting on the user.
    pub(crate) fn busy_sessions(&self, cx: &App) -> usize {
        let starting = self.drafts.iter().filter(|d| d.read(cx).starting.is_some());
        self.sessions.iter().filter(|s| s.read(cx).busy()).count() + starting.count()
    }

    /// A dialog asking `body`; Confirm closes it, then runs `then`.
    pub(crate) fn confirm(
        &mut self,
        title: String,
        body: impl Into<String>,
        confirm: &'static str,
        then: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body: String = body.into();
        let this = cx.entity().downgrade();
        let then = std::rc::Rc::new(then);
        // Cancel takes the focus once, when the dialog opens: Return never destroys anything by
        // itself.
        let (focus, focused) = (cx.focus_handle(), std::cell::Cell::new(false));
        window.open_dialog(cx, move |dialog, window, cx| {
            if !focused.replace(true) {
                focus.focus(window, cx);
            }
            let (this, then) = (this.clone(), then.clone());
            let heading = div()
                .id("confirm-heading")
                .debug_selector(|| "confirm-title".into())
                .aria_label(title.clone())
                .test_support()
                .child(title.clone());
            let icon = match confirm {
                "Close terminal" => Lucide::SquareTerminal,
                "Discard" => Lucide::Undo2,
                _ => Lucide::TriangleAlert,
            };
            let confirm = campo::danger(Button::new("confirm").label(confirm), cx).on_click(
                move |_, window, cx| {
                    window.close_dialog(cx);
                    this.update(cx, |this, cx| then(this, window, cx)).ok();
                },
            );
            let cancel = campo::button(Button::new("cancel").label("Cancel"), cx)
                .track_focus(&focus)
                .on_click(|_, window, cx| window.close_dialog(cx));
            let body = div()
                .id("confirm-body")
                .aria_label(body.clone())
                .test_support()
                .child(body.clone());
            campo::alert(dialog, icon, heading, body, cx)
                .footer(campo::alert_actions([confirm, cancel], cx))
        });
    }

    /// ⌘S: saves the focused editor pane's active tab.
    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        if let Pane::Editor(pane) = &self.panes[self.focused_pane] {
            pane.update(cx, |p, cx| p.save(window, cx));
        }
    }

    /// Opens `path` with the caret at `line` (1-based), in the editor pane: its tab when the
    /// file has one, else a new tab. Without an editor pane, the first empty pane becomes one,
    /// else a new pane to the right; at `MAX_PANES` the last pane does. The file is read on the
    /// background executor; one that cannot open says why in a notice.
    pub fn open_file(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(path, line, false, window, cx)
    }

    /// R21: writes a tool call's output to `<config dir>/scratch/<session>-<tool>.txt`, off the
    /// main thread, and opens it read-only. The ids come from the agent: only their letters,
    /// digits, `-` and `_` name the file, so it stays in `scratch/`.
    fn open_output(
        &mut self,
        session: &str,
        tool: &str,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let safe = |id: &str| -> String {
            let ok = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            id.chars().map(|c| if ok(c) { c } else { '_' }).collect()
        };
        let dir = self.user_dir.join("scratch");
        let path = dir.join(format!("{}-{}.txt", safe(session), safe(tool)));
        cx.spawn_in(window, async move |this, cx| {
            let target = path.clone();
            let written = cx
                .background_spawn(async move {
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(&target, text)
                })
                .await;
            this.update_in(cx, |this, window, cx| match written {
                Ok(()) => this.open(path, None, true, window, cx),
                Err(e) => {
                    let notice = format!("Could not write {}: {e}", shown(&path));
                    window.push_notification(campo::toast::fail(notice, cx), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// `open_file`; a `scratch` file (a tool's output) is read-only whatever its size.
    pub(crate) fn open(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        scratch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enter_project(cx);
        self.need_tab(window, cx);
        // One tab per file, named as the watcher reports it (`/private/var`, not `/var`).
        let path = canonical(&path);
        if self.reveal(&path, line, window, cx) {
            return self.clear_over(window, cx);
        }
        let project = self.tabs.shown().map(|tab| tab.folder.clone());
        cx.spawn_in(window, async move |this, cx| {
            let read = path.clone();
            let loaded = cx
                .background_spawn(async move { editor::load(&read) })
                .await;
            this.update_in(cx, |this, window, cx| {
                let loaded = match loaded {
                    Ok(loaded) => loaded,
                    Err(e) => {
                        let name = folder_name(&path);
                        let notice = campo::toast::fail(format!("Could not open {name}"), cx)
                            .message(e.to_string());
                        return window.push_notification(notice, cx);
                    }
                };
                // They went to another project meanwhile: it opens where they asked for it, and
                // not at all when that one closed.
                if project.as_ref().is_some_and(|f| this.tabs.at(f).is_none()) {
                    return;
                }
                let hidden = project.and_then(|folder| this.hidden_at(&folder));
                // Opened meanwhile (a double click): one tab per file.
                if hidden.is_some() || !this.reveal(&path, line, window, cx) {
                    let tab = this.file_tab(path, loaded, scratch, window, cx);
                    this.add_tab(tab, line, hidden, window, cx);
                }
                this.clear_over(window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The tab of a file `editor::load` read.
    fn file_tab(
        &mut self,
        path: PathBuf,
        loaded: editor::Loaded,
        scratch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FileEditor> {
        #[cfg(feature = "demo")]
        let started = std::time::Instant::now();
        let keep = self.recovery_dir().filter(|_| !scratch);
        let keep = keep.map(|dir| recovery::next_file(&dir, &mut self.next_recovery));
        let tab = cx.new(|cx| FileEditor::new(path.clone(), loaded, scratch, keep, window, cx));
        #[cfg(feature = "demo")]
        eprintln!(
            "wai: {} took {:?} on the main thread",
            path.display(),
            started.elapsed()
        );
        tab
    }

    /// Adds `tab` to the editor pane and focuses it, at `line`; in the `hidden` project tab, it
    /// waits there.
    fn add_tab(
        &mut self,
        tab: Entity<FileEditor>,
        line: Option<u32>,
        hidden: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(&tab, window, |this, tab, _: &Saved, window, cx| {
            let path = tab.read(cx).path.clone();
            this.templates_saved(&path, window, cx);
            this.ext_host
                .read(cx)
                .broadcast(HostEvent::FileSaved { path });
        })
        .detach();
        let root = hidden.map_or(&self.project, |ix| &self.tabs.list[ix].folder);
        tab.update(cx, |tab, _| tab.root = root.clone());
        let path = tab.read(cx).path.clone();
        let (pane, focus) = (self.editor_pane(hidden, window, cx), window.focused(cx));
        pane.update(cx, |p, cx| p.add(tab.clone(), window, cx));
        if hidden.is_none() {
            self.reveal(&path, line, window, cx);
            return;
        }
        if let Some(line) = line {
            tab.update(cx, |tab, cx| tab.go_to(line, window, cx));
        }
        // The file took the focus, and is not on screen.
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
    }

    /// Focuses `path`'s tab, at `line`, if a pane has one.
    fn reveal(
        &mut self,
        path: &Path,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let found = self
            .panes
            .iter()
            .enumerate()
            .find_map(|(ix, pane)| match pane {
                Pane::Editor(pane) => Some((ix, pane.clone(), pane.read(cx).find(path, cx)?)),
                _ => None,
            });
        let Some((ix, pane, tab)) = found else {
            return false;
        };
        pane.update(cx, |p, cx| p.activate(tab, window, cx));
        self.focus_pane(ix, window, cx);
        if let Some(line) = line {
            let tab = pane.read(cx).tabs[tab].clone();
            tab.update(cx, |tab, cx| tab.go_to(line, window, cx));
        }
        true
    }

    /// The editor pane, of the `hidden` project tab when given: made from the first empty pane,
    /// else a new pane to the right, else (at `MAX_PANES`) the last pane, whose session stays in
    /// the open list.
    fn editor_pane(
        &mut self,
        hidden: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<EditorPane> {
        let panes = match hidden {
            Some(ix) => &mut self.tabs.list[ix].panes,
            None => &mut self.panes,
        };
        if let Some(pane) = editor_of(panes) {
            return pane.clone();
        }
        let pane = cx.new(|_| EditorPane::new());
        // Any change of the tabs (open, switch, close) tells the tree which file is open.
        cx.observe(&pane, |this, _, cx| this.sync_open_file(cx))
            .detach();
        cx.subscribe_in(&pane, window, |this, pane, _: &Emptied, window, cx| {
            let is = |p: &Pane| matches!(p, Pane::Editor(e) if e == pane);
            this.drop_hidden(is);
            if let Some(ix) = this.panes.iter().position(is) {
                this.drop_pane(ix, window, cx);
            }
            this.sync_open_file(cx);
        })
        .detach();
        cx.subscribe(&pane, |this, _, _: &TabsChanged, cx| this.save_state(cx))
            .detach();
        let ix = match panes.iter().position(|p| matches!(p, Pane::Empty(_))) {
            Some(ix) => ix,
            None if panes.len() < MAX_PANES => {
                panes.push(Pane::Empty(None));
                panes.len() - 1
            }
            None => panes.len() - 1,
        };
        panes[ix] = Pane::Editor(pane.clone());
        self.save_state(cx);
        pane
    }

    fn focus_next_pane(&mut self, _: &FocusNextPane, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_stage(window, cx);
        self.focus_pane((self.focused_pane + 1) % self.panes.len(), window, cx);
        self.follow_session(window, cx);
    }

    fn focus_prev_pane(&mut self, _: &FocusPrevPane, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_stage(window, cx);
        let len = self.panes.len();
        self.focus_pane((self.focused_pane + len - 1) % len, window, cx);
        self.follow_session(window, cx);
    }

    fn focus_pane_action(&mut self, pane: &FocusPane, window: &mut Window, cx: &mut Context<Self>) {
        if pane.0 < self.panes.len() {
            self.clear_stage(window, cx);
            self.focus_pane(pane.0, window, cx);
            self.follow_session(window, cx);
        }
    }
}

fn seen_models(config: &[wai_agent::ConfigOption]) -> Vec<SeenModel> {
    (config.iter())
        .filter(|o| o.category == wai_agent::ConfigCategory::Model)
        .flat_map(|o| o.values.iter())
        .map(|v| SeenModel {
            id: v.id.clone(),
            name: v.name.clone(),
        })
        .collect()
}

fn mode_values(
    modes: &[wai_agent::ModeInfo],
    config: &[wai_agent::ConfigOption],
    current: Option<String>,
) -> Option<SeenModes> {
    if !modes.is_empty() {
        let modes = modes.iter().map(|m| SeenModel {
            id: m.id.clone(),
            name: m.name.clone(),
        });
        return Some(SeenModes {
            modes: modes.collect(),
            current,
        });
    }
    let option = (config.iter()).find(|o| o.category == wai_agent::ConfigCategory::Mode)?;
    let modes = (option.values.iter())
        .map(|v| SeenModel {
            id: v.id.clone(),
            name: v.name.clone(),
        })
        .collect::<Vec<_>>();
    (!modes.is_empty()).then(|| SeenModes {
        modes,
        current: Some(option.current.clone()),
    })
}

/// The modes a session offers, from `modes` or else the Mode config option.
fn seen_modes(session: &ChatSession) -> Option<SeenModes> {
    let m = &session.model;
    mode_values(&m.modes, &m.config, m.current_mode.clone())
}

pub(crate) fn started_modes(started: &wai_agent::SessionStarted) -> Option<SeenModes> {
    mode_values(
        &started.modes,
        &started.config,
        started.current_mode.clone(),
    )
}

/// A session's state as extensions see it.
pub(crate) fn state_name(state: &TurnState) -> &'static str {
    match state {
        TurnState::Idle => "idle",
        TurnState::Working => "working",
        TurnState::NeedsYou => "needs_you",
        TurnState::Error(_) => "error",
    }
}

#[cfg(test)]
pub(crate) mod tests;
