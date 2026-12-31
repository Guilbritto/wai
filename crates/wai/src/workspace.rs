use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::campo::toast::Below as _;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, h_resizable, resizable_panel, v_flex,
    v_resizable,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory as _};
use wai_agent::{
    AgentError, AgentHandle, BrokerError, QuestionAnswer, SessionEvent, SessionStarted,
    SessionSummary, StopReason,
};
use wai_ext::{CommandSpec, ExtEvent, ExtId, HostEvent, PROMPT_WIDTH, PanelLocation, Reply};
use wai_project::{FsChange, ProjectWatcher};
use wai_settings::{
    AgentConfig, AppState, Approval, Change, OpenSession, SeenModel, SeenModes, Settings, Template,
    ThemeChoice, agent_label, config_dir, is_approved, load_templates, seed_approved, shown,
    unapproved, write_change,
};
use wai_settings::{SessionGroup, WorkArea};

use crate::agents::{AgentRegistry, AgentStatus, RegistryEvent};
use crate::agents_view::{AgentsView, ShowSession};
use crate::app::{
    ClosePane, FocusNextPane, FocusPane, FocusPrevPane, NewSession, OpenFolder, OpenSettings, Quit,
    Save, ToggleBrowser, ToggleDevTools, ToggleDone, ToggleReview, ToggleTerminal,
};
use crate::appearance::colors::Palette;
use crate::appearance::{self, fonts};
use crate::browser::{AgentMouse, AgentState, BrowserPane};
use crate::chat::model::ScriptKind;
use crate::chat::{
    ChatEvent, ChatSession, DraftView, ExtMentions, PromptSlot, PromptSlots, PromptTyping,
    TurnState, signed_out,
};
use crate::editor::{self, EditorPane, Emptied, FileEditor, Saved, TabsChanged, recovery};
use crate::ext_host::{ExtHost, ExtMention, ExtStatus, ItemChanged, PanelIcon, SessionCall};
use crate::ext_panel::ExtPanel;
use crate::ext_sessions::{self, Feed};
use crate::extensions_view::{ExtensionsView, InstallPlugin, ToggleRail};
use crate::files::{FileTree, OpenFile};
use crate::git;
use crate::icon_theme::ActiveIcons;
use crate::layout::{self, Slot, Zone};
use crate::lifecycle::{self, Lifecycle, unix_now};
use crate::notify::{self, NotifyKind, should_notify};
use crate::review::{ReviewEvent, ReviewPane};
use crate::search_view::{OpenMatch, SearchView};
use crate::settings_view::{
    AgentRow, RowStatus, Section, SettingsData, SettingsEvent, SettingsView,
};
use crate::sidebar::{self, GROUP_COLORS, SidebarTab, canonical};
use crate::source_control::SourceControl;
use crate::terminal_view;
use crate::terminals::TerminalTab;
use crate::update::{self, Outcome, UpdateStatus};
use crate::{aurora, campo};

pub(crate) const CHOOSE_AI: &str = "Choose an AI to start a session.";
const WAKE_EVERY: std::time::Duration = std::time::Duration::from_secs(30);
const SIDEBAR_WIDTH: f32 = 264.;
const TERMINAL_HEIGHT: f32 = 288.;
pub const MAX_PANES: usize = 4;
/// The narrowest page the browser opens beside its session at: below it many sites switch to
/// their phone layout, so the page takes the session's pane as a second tab instead.
const BROWSER_MIN: f32 = 768.;
/// Events kept per session id that is not open yet (see `Workspace::early`).
const EARLY_EVENTS: usize = 1_000;
pub(crate) const START_KEY: &str = if cfg!(target_os = "macos") {
    "⌘N"
} else {
    "Ctrl+N"
};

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

/// What waits on the question about unsaved edits.
#[derive(Clone)]
pub(crate) enum Leave {
    Quit,
    Close,
    Open(PathBuf),
    /// Quit to install the staged update (asked about like a quit).
    Update,
}

/// The title of the dialog that asks before quitting or closing with `n` busy sessions.
pub(crate) fn still_working(n: usize) -> String {
    match n {
        1 => "1 session is still working".into(),
        n => format!("{n} sessions are still working"),
    }
}

/// What the terminal runs to open Claude Code session `id` again, or with no `resume` to start
/// it; the shell may be anywhere. `mcp` is the file `write_mcp_config` wrote: the chat's MCP
/// servers.
pub(crate) fn claude_command(cwd: &Path, id: &str, resume: bool, mcp: Option<&Path>) -> String {
    let flag = if resume { "--resume" } else { "--session-id" };
    let mut command = format!(
        "cd {} && claude {flag} {}",
        wai_agent::quote(cwd),
        wai_agent::quote(id)
    );
    if let Some(mcp) = mcp {
        // Last: `--mcp-config` takes every argument after it.
        command += &format!(" --mcp-config {}", wai_agent::quote(mcp));
    }
    command
}

/// Where `write_mcp_config` writes.
pub(crate) fn mcp_config_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("wai-mcp")
}

/// Writes `servers` into `dir` as Claude Code's `--mcp-config` for session `id`, readable only
/// by the user: the browser's token and the extensions' env stay off the screen and out of the
/// shell's history.
// ponytail: never removed, one small file per session that went to the terminal, rewritten each
// time it does; remove it with the session if the folder ever grows.
pub(crate) fn write_mcp_config(
    dir: &Path,
    id: &str,
    servers: &[wai_agent::McpServer],
) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let servers: serde_json::Map<String, serde_json::Value> = (servers.iter())
        .map(|s| {
            let env: serde_json::Map<String, serde_json::Value> = (s.env.iter())
                .map(|(k, v)| (k.clone(), v.clone().into()))
                .collect();
            let server = serde_json::json!({
                "command": s.command.to_string_lossy(),
                "args": s.args,
                "env": env,
            });
            (s.name.clone(), server)
        })
        .collect();
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(dir)?;
    let name: String = (id.chars())
        .filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c))
        .collect();
    let path = dir.join(format!("{name}.json"));
    let mut file = std::fs::File::options();
    file.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let text = serde_json::json!({ "mcpServers": servers }).to_string();
    file.open(&path)?.write_all(text.as_bytes())?;
    Ok(path)
}

/// Whether the batch names `path`, or lost track of what changed.
fn touches(batch: &[FsChange], path: &Path) -> bool {
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| p == path),
    })
}

/// Whether the batch names something inside `dir`, or lost track of what changed.
fn touches_under(batch: &[FsChange], dir: &Path) -> bool {
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| p.starts_with(dir)),
    })
}

/// Whether the batch changes something Review shows of `dir`: its files, or Git's `HEAD`,
/// `refs/` and `packed-refs`. Git's other files (`index`, `objects/`, locks) change under every
/// Git run, Review's own included.
fn touches_review(batch: &[FsChange], dir: &Path) -> bool {
    let relevant = |path: &Path| {
        let Ok(inside) = path.strip_prefix(dir) else {
            return false;
        };
        let mut parts = inside.components();
        match parts.next() {
            Some(first) if first.as_os_str() == ".git" => match parts.next() {
                Some(next) => matches!(
                    next.as_os_str().to_str(),
                    Some("HEAD" | "refs" | "packed-refs")
                ),
                None => false,
            },
            _ => true,
        }
    };
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| relevant(p)),
    })
}

/// Whether the batch changes something Source Control shows of `dir`: what `touches_review`
/// counts, and Git's `index`, which `git add` from a terminal moves alone.
fn touches_source_control(batch: &[FsChange], dir: &Path) -> bool {
    let index = dir.join(".git").join("index");
    touches_review(batch, dir)
        || batch.iter().any(|change| match change {
            FsChange::Rescan => false,
            FsChange::Changed(paths) => paths.contains(&index),
        })
}

/// The window's root view: the top bar over sidebar | chat panes over the terminal panel, each a
/// card on the aurora.
pub struct Workspace {
    /// Canonical, so history cwds compare with it (R3).
    pub project: PathBuf,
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
    /// The account's usage limit as the agent last reported it, until its reset.
    pub(crate) rate_limit: Option<crate::bars::RateLimit>,
    pub(crate) rate_wake: Option<Task<()>>,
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
    pub(crate) next_terminal: u32,
    /// The default agent's sessions, each with its cwd canonicalized for the project filter.
    pub history: Vec<(PathBuf, SessionSummary)>,
    /// History ids whose Claude conversation was open in another process at the last refresh.
    pub(crate) elsewhere: std::collections::HashSet<String>,
    pub all_projects: bool,
    pub(crate) history_task: Option<Task<()>>,
    pub sidebar_tab: SidebarTab,
    pub files: Entity<FileTree>,
    pub search: Entity<SearchView>,
    pub(crate) agents: Entity<AgentsView>,
    /// The Agents view is its own panel right of the panes, not a sidebar tab.
    pub(crate) agents_right: bool,
    /// That panel is hidden.
    pub(crate) agents_collapsed: bool,
    /// ⌘B hid the sidebar; the rail stays.
    pub(crate) sidebar_hidden: bool,
    /// What the `PromptSlots` global was last set to.
    prompt_slots: PromptSlots,
    /// What the `ExtMentions` global was last set to.
    ext_mentions: Vec<ExtMention>,
    /// The user closed the lone empty pane: the main area is not drawn while that pane is all it
    /// has, and the sidebar takes its width (`main_shown`). Never with `sidebar_hidden`.
    pub(crate) main_closed: bool,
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
    /// The wai account (Settings > Account).
    pub(crate) account: Entity<crate::account::Account>,
    /// This wai holds the instance lock: it alone runs the settings sync (one owner per install).
    pub(crate) sync_owner: bool,
    /// The sync's first download is out: extensions that declare synced files start after it.
    sync_waiting: bool,
    /// The project's one watcher and the task that hands its changes out; `None` when the
    /// project cannot be watched.
    watch: Option<(ProjectWatcher, Task<()>)>,
    settings_watch: Option<(ProjectWatcher, Task<()>)>,
    /// Removes the project's merged worktrees at launch and every hour.
    cleanup_task: Option<Task<()>>,
    /// The open Settings modal; the dialog owns the view.
    /// The open Settings page: it replaces the rail, sidebar, panes and inspector.
    settings_view: Option<Entity<SettingsView>>,
    /// The Extensions manager fills the stage (the rail's Extensions item is selected).
    pub(crate) extensions_open: bool,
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
    focus_history: Vec<WeakEntity<ChatSession>>,
    /// The panes' row width at its last draw; zero before the first.
    panes_width: std::rc::Rc<std::cell::Cell<Pixels>>,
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
    /// The Sessions panel's folded sections (`AppState::folded_sections`).
    pub(crate) folded: BTreeSet<String>,
    /// ⌘K shows the Open filter, which is otherwise only there while it holds text.
    pub(crate) filter_open: bool,
    /// The bar items the user hid, and the rail's order; kept in `state.json`.
    pub(crate) hidden_items: BTreeSet<String>,
    pub(crate) rail_order: Vec<String>,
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
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// `event/session_state` for `s`: its status and lifecycle.
fn session_state_event(s: &ChatSession) -> HostEvent {
    HostEvent::SessionState {
        agent: s.agent.clone(),
        session: s.id.clone(),
        state: state_name(s.status()).into(),
        lifecycle: lifecycle::name(&s.model.lifecycle).into(),
        snoozed_until: match s.model.lifecycle {
            Lifecycle::Snoozed { until, .. } if until != i64::MAX => Some(until),
            _ => None,
        },
    }
}

/// How often merged worktrees are cleaned up.
const CLEANUP_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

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
        // Its panels are sidebar tabs or panes: a shown tab that goes leaves the sessions shown, a
        // pane closes. Its agents and MCP servers follow the enabled extensions.
        let panels = cx.observe_in(&ext_host, window, |this: &mut Self, host, window, cx| {
            let live: Vec<_> = (host.read(cx).panels().iter())
                .map(|p| p.view.entity_id())
                .collect();
            if let SidebarTab::Panel(shown) = this.sidebar_tab
                && !live.contains(&shown)
            {
                this.sidebar_tab = SidebarTab::Sessions;
            }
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
        let agents = cx.new(AgentsView::new);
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
            rate_limit: None,
            rate_wake: None,
            claude_program: None,
            gh: wai_settings::find_program(Path::new("gh")),
            worktrees: Default::default(),
            pr_watch: Default::default(),
            registry,
            agents,
            agents_right: true,
            agents_collapsed: false,
            sidebar_hidden: false,
            prompt_slots: PromptSlots::default(),
            ext_mentions: Vec::new(),
            main_closed: false,
            sessions: Vec::new(),
            panes: vec![Pane::Empty(None)],
            focused_pane: 0,
            terminal_visible: false,
            terminals: Vec::new(),
            active_terminal: 0,
            next_terminal: 1,
            history: Vec::new(),
            elsewhere: Default::default(),
            all_projects: false,
            history_task: None,
            sidebar_tab: SidebarTab::default(),
            files,
            search,
            extensions: None,
            ext_host,
            spinning: cx.new(|_| crate::sidebar::Spinning),
            lines: Default::default(),
            watch: None,
            settings_watch: None,
            cleanup_task: None,
            settings_view: None,
            extensions_open: false,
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
                    .placeholder("Filter")
                    .clean_on_escape()
            }),
            folded: BTreeSet::new(),
            filter_open: false,
            hidden_items: BTreeSet::new(),
            long_context: BTreeSet::new(),
            rail_order: Vec::new(),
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
            ],
        }
    }

    /// Starts the project's watcher, replacing the last project's: once the window is open, like
    /// the agent (tests that need it start it), and again on each new project. Its changes reach
    /// the open files and the tree in batches (at most one per 100 ms), each wake-up drained
    /// before one update.
    pub fn watch_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clean_merged(window, cx);
        let dir = self.project.clone();
        let head = cx.background_spawn(async move { git::head(&dir) });
        cx.spawn(async move |this, cx| {
            let branch = head.await.and_then(|h| h.branch);
            this.update(cx, |this, cx| {
                this.project_branch = branch;
                cx.notify();
            })
            .ok();
        })
        .detach();
        // ponytail: on Linux, inotify walks the whole tree here (node_modules too) on the UI
        // thread; move the start to the background executor if Linux matters.
        let (watcher, changes) = match ProjectWatcher::start(&self.project) {
            Ok(started) => started,
            Err(e) => {
                self.watch = None;
                return eprintln!("wai: cannot watch {}: {e}", self.project.display());
            }
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(change) = changes.recv().await {
                let mut batch = vec![change];
                while let Ok(more) = changes.try_recv() {
                    batch.push(more);
                }
                let applied = this.update_in(cx, |this, window, cx| {
                    this.disk_changed(&batch, window, cx);
                    this.files.update(cx, |files, cx| files.apply(batch, cx))
                });
                if applied.is_err() {
                    break;
                }
            }
        });
        self.watch = Some((watcher, task));
    }

    /// Watches the user's settings folder; `settings.toml` changing (the screen's write or a
    /// hand edit) reloads the settings. `state.json` shares the folder and never reloads.
    pub fn watch_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = std::fs::create_dir_all(&self.user_dir);
        let file = canonical(&self.user_dir).join("settings.toml");
        let themes = canonical(&self.user_dir).join("themes");
        // The installed list and the extensions' data: synced, not reloaded.
        let installed = canonical(&self.user_dir).join("extensions.json");
        let data = canonical(&self.user_dir).join("extension-data");
        let (watcher, changes) = match ProjectWatcher::start(&canonical(&self.user_dir)) {
            Ok(started) => started,
            Err(e) => {
                self.settings_watch = None;
                return eprintln!("wai: cannot watch {}: {e}", self.user_dir.display());
            }
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(change) = changes.recv().await {
                let mut batch = vec![change];
                while let Ok(more) = changes.try_recv() {
                    batch.push(more);
                }
                if touches(&batch, &installed) || touches_under(&batch, &data) {
                    let told = this.update(cx, |this, cx| {
                        this.account.update(cx, |a, cx| a.local_change(cx))
                    });
                    if told.is_err() {
                        break;
                    }
                }
                if !touches(&batch, &file) && !touches_under(&batch, &themes) {
                    continue;
                }
                let reloaded = this.update_in(cx, |this, window, cx| {
                    this.reload_settings(window, cx);
                });
                if reloaded.is_err() {
                    break;
                }
            }
        });
        self.settings_watch = Some((watcher, task));
    }

    /// Reads the layers again. A file that does not load keeps the settings in force.
    pub fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.account.update(cx, |a, cx| a.local_change(cx));
        match Settings::load(&self.user_dir, Some(&self.project)) {
            Ok((new, notices)) => self.apply_settings(new, notices, window, cx),
            Err(e) => {
                let text = e.to_string();
                window.push_notification(campo::toast::warn(text.clone(), cx), cx);
                self.settings_error = Some(text);
                self.sync_settings_view(cx);
            }
        }
    }

    /// Every reload ends here. Running sessions keep their agent: only the next start differs.
    pub fn apply_settings(
        &mut self,
        new: Settings,
        notices: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(test)]
        {
            self.applied += 1;
        }
        self.settings_error = None;
        let mut notices = notices;
        notices.extend(appearance::apply(
            &new,
            Some(&self.user_dir),
            &self.theme_files,
            Some(window),
            cx,
        ));
        window.refresh();
        let processing = new.conversation.processing;
        for session in &self.sessions {
            session.update(cx, |s, cx| s.set_processing(processing, cx));
        }
        // What runs now: the old values the questions show.
        let mut old = Settings {
            agents: self.registry.read(cx).configs().clone(),
            ..Settings::default()
        };
        old.terminal.shell = self.shell.clone();
        let chosen =
            new.default_agent.is_some() && new.default_agent != self.settings.default_agent;
        if let Some(links) = cx.try_global::<crate::links::Links>()
            && links.on != new.browser.open_links
        {
            cx.global_mut::<crate::links::Links>().on = new.browser.open_links;
        }
        if let Some(tools) = cx.try_global::<crate::agent_tools::AgentTools>()
            && tools.on != new.agent_tools
        {
            cx.global_mut::<crate::agent_tools::AgentTools>().on = new.agent_tools;
        }
        self.settings = new;
        let values = self.settings.extensions.settings.clone();
        self.ext_host
            .update(cx, |h, cx| h.set_ext_settings(values, cx));
        self.sync_icons(cx);
        self.enforce(cx);
        for notice in &notices {
            if !self.load_notices.contains(notice) {
                let shown = campo::toast::warn(notice.clone(), cx).autohide(false);
                window.push_notification(shown, cx);
            }
        }
        self.load_notices = notices;
        if chosen {
            // Picked again, its declined command is asked about again.
            let agent = self.default_agent();
            if let Some(config) = agent.and_then(|id| self.settings.agents.get(&id)) {
                self.declined.remove(&config.command);
            }
        }
        let declined = &self.declined;
        let mut pending = unapproved(&old, &self.settings, &self.approved);
        pending.retain(|a| !declined.contains(approval_value(a)));
        self.ask_approval(pending, window, cx);
        // Asked first: a default whose command waits for an answer starts after it.
        if chosen {
            // The old default's history: its rows would resume with the new one.
            self.history.clear();
            self.history_task = None;
            self.start_agent(cx);
            self.refresh_history(cx);
        }
        self.sync_drafts(cx);
        self.sync_settings_view(cx);
        cx.notify();
    }

    /// Loads the themes (the user folder's, the extensions') and applies the current settings
    /// again; notices not shown yet are pushed.
    pub(crate) fn reapply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notices = appearance::apply(
            &self.settings,
            Some(&self.user_dir),
            &self.theme_files,
            Some(window),
            cx,
        );
        window.refresh();
        for notice in &notices {
            if !self.load_notices.contains(notice) {
                let shown = campo::toast::warn(notice.clone(), cx).autohide(false);
                window.push_notification(shown, cx);
                self.load_notices.push(notice.clone());
            }
        }
        // The theme lists in Settings follow what loaded.
        self.sync_settings_view(cx);
        cx.notify();
    }

    /// The OS switched between light and dark: `System` mode follows it.
    fn appearance_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.theme.mode == ThemeChoice::System {
            self.reapply_appearance(window, cx);
        }
    }

    /// Shows the launch's load notices (R15) and records them: a reload pushes only new ones.
    pub fn show_load_notices(
        &mut self,
        notices: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for notice in &notices {
            let shown = campo::toast::warn(notice.clone(), cx).autohide(false);
            window.push_notification(shown, cx);
        }
        self.load_notices = notices;
    }

    /// The registry and the terminal get approved values only: an agent or the shell whose
    /// value is not approved keeps the last approved one (an agent never approved, none).
    fn enforce(&mut self, cx: &mut Context<Self>) {
        let (settings, approved) = (&self.settings, &self.approved);
        self.registry.update(cx, |r, _| {
            let configs = approved_configs(r.configs(), settings, approved);
            r.set_configs(configs)
        });
        let shell = &self.settings.terminal.shell;
        if shell.as_ref().is_none_or(|s| self.approved.contains(s)) {
            self.shell = shell.clone();
        }
        for tab in &self.terminals {
            let shell = self.shell.clone();
            tab.view.update(cx, |t, _| t.shell = shell);
        }
    }

    /// Asks whether to run each value, one dialog at a time and in order; a value already
    /// waiting is asked once.
    pub fn ask_approval(
        &mut self,
        pending: Vec<Approval>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let idle = self.asking.is_empty();
        for approval in pending {
            if !self.asking.contains(&approval) {
                self.asking.push(approval);
            }
        }
        if idle {
            self.ask_next(window, cx);
        }
    }

    /// Opens the dialog for the first value still waiting. Only its buttons close it.
    fn ask_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let approved = &self.approved;
        self.asking
            .retain(|a| !approved.contains(approval_value(a)));
        let Some(approval) = self.asking.first().cloned() else {
            return;
        };
        let text = approval_text(&approval);
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let answer = |allow: bool| {
                let (this, approval) = (this.clone(), approval.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    this.update(cx, |this, cx| this.answer(&approval, allow, window, cx))
                        .ok();
                }
            };
            let title = div()
                .debug_selector(|| "approval-title".into())
                .child("Run a new command?");
            let allow = campo::primary(
                Button::new("approval-allow")
                    .label("Allow")
                    .on_click(answer(true)),
                cx,
            );
            let deny = campo::button(
                Button::new("approval-deny")
                    .label("Don't allow")
                    .on_click(answer(false)),
                cx,
            );
            campo::alert(dialog, Lucide::Terminal, title, text.clone(), cx)
                .overlay_closable(false)
                .keyboard(false)
                .footer(campo::alert_actions([allow, deny], cx))
        });
    }

    /// Allow approves the value and puts it in force; Don't allow keeps what runs now, and a
    /// reload does not ask about it again this run. Only Allow of the screen's edit writes
    /// `settings.toml`. A default agent that waited for the answer starts then.
    fn answer(
        &mut self,
        approval: &Approval,
        allow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waited = self.default_asked();
        self.asking.retain(|a| a != approval);
        let value = approval_value(approval).clone();
        if allow {
            self.approved.insert(value.clone());
            self.save_state(cx);
            self.enforce(cx);
            // The reload of this write finds the value approved: no second question.
            let (write, keep) = (std::mem::take(&mut self.edits).into_iter())
                .partition::<Vec<_>, _>(|e| *approval_value(e) == value);
            self.edits = keep;
            for edit in write {
                self.write_setting(&edit_change(edit), window, cx);
            }
        } else if let Some(ix) = self.edits.iter().position(|e| e == approval) {
            self.edits.remove(ix);
        } else {
            self.declined.insert(value);
        }
        if waited && !self.default_asked() {
            self.start_agent(cx);
        }
        // A declined edit's field shows the value in force again.
        self.sync_settings_view(cx);
        self.ask_next(window, cx);
    }

    /// Whether a question about the default agent's command from the settings (not the screen,
    /// whose edits apply at the next start) is open.
    fn default_asked(&self) -> bool {
        let Some(agent) = self.default_agent() else {
            return false;
        };
        self.asking.iter().any(|a| match a {
            Approval::Agent { id, new, .. } => {
                *id == agent && !self.approved.contains(new) && !self.edits.contains(a)
            }
            Approval::Shell { .. } => false,
        })
    }

    /// Hands a watcher batch to the open files it touches, and the project's settings file to
    /// `reload_settings`.
    pub(crate) fn disk_changed(
        &mut self,
        batch: &[FsChange],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if touches(batch, &self.project.join(".wai").join("settings.toml")) {
            self.reload_settings(window, cx);
            self.reload_worktree_config(cx);
        }
        let touched = |path: &Path| touches(batch, path);
        for pane in &self.panes {
            if let Pane::Editor(pane) = pane {
                for tab in pane.read(cx).tabs.clone() {
                    if touched(&tab.read(cx).path) {
                        tab.update(cx, |tab, cx| tab.disk_event(window, cx));
                    }
                }
            }
        }
        if let Some(review) = self.review() {
            let dir = review.read(cx).session().map(|s| s.read(cx).cwd.clone());
            if dir.is_some_and(|dir| touches_review(batch, &dir)) {
                review.update(cx, |review, cx| review.refresh(cx));
            }
        }
        if let Some(sc) = self.inspector_source_control(cx) {
            let root = sc.read(cx).root.clone();
            if touches_source_control(batch, &root) {
                sc.update(cx, |sc, cx| sc.refresh(cx));
            }
        }
    }

    /// The Source Control the inspector shows: the focused session's, while the inspector is open.
    fn inspector_source_control(&self, cx: &App) -> Option<Entity<SourceControl>> {
        if !self.agents_right || self.agents_collapsed {
            return None;
        }
        let session = self.panes.get(self.focused_pane).and_then(Pane::session)?;
        session.read(cx).source_control.clone()
    }

    /// The inspector opened, or moved to another session: its status is read again.
    pub(crate) fn refresh_source_control(&self, cx: &mut Context<Self>) {
        if let Some(sc) = self.inspector_source_control(cx) {
            sc.update(cx, |sc, cx| sc.refresh(cx));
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

    /// Reopens the last run's sessions, which `load_session` replays, and its terminal. A session
    /// goes back to its pane: the first one saved for a pane takes it, panes left empty close, and
    /// one saved in no pane only joins the open list. Sessions of agents the settings do not have
    /// (or whose command waits for an answer) stay in the state for a launch that has them.
    pub fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = &self.state_path else {
            return;
        };
        let state = AppState::load(path);
        self.groups = state.groups;
        self.work_areas = state.work_areas;
        // Groups saved before swatches all load as colour 0: spread them over the cycle once.
        if self.groups.len() > 1 && self.groups.iter().all(|g| g.color == 0) {
            for (ix, group) in self.groups.iter_mut().enumerate() {
                group.color = (ix % GROUP_COLORS.len()) as u8;
            }
        }
        // Before the loads: each one's `_meta` follows it.
        self.long_context = state.long_context;
        let mut panes: [Option<Entity<ChatSession>>; MAX_PANES] = Default::default();
        for saved in state.open_sessions {
            let (agent, id, cwd) = (&saved.agent, &saved.session_id, &saved.cwd);
            let loading = self.loading_session(agent.clone(), id.clone(), cwd.clone(), window, cx);
            let Some(session) = loading else {
                self.unrestored.push(saved);
                continue;
            };
            if let Some(slot @ None) = panes.get_mut(saved.pane) {
                *slot = Some(session.clone());
            }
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
        let panes: Vec<_> = panes.into_iter().flatten().map(Pane::Session).collect();
        if !panes.is_empty() {
            self.panes = panes;
        }
        if state.terminal_visible {
            self.toggle_terminal(&ToggleTerminal, window, cx);
        }
        self.agents_right = state.agents_right;
        self.agents_collapsed = state.agents_collapsed;
        self.sidebar_hidden = state.sidebar_hidden;
        self.main_closed = state.main_closed && !state.sidebar_hidden;
        self.folded = state.folded_sections;
        self.hidden_items = state.hidden;
        if let Some(view) = &self.extensions {
            let hidden = self.hidden_items.clone();
            view.update(cx, |v, cx| v.set_hidden(hidden, cx));
        }
        self.rail_order = state.rail_order;
        if let Some(ix) = state.shown_area.filter(|&ix| ix < self.work_areas.len()) {
            self.focused_pane = self.lay_out_area(ix, None, cx);
        }
        for session in self.panes.iter().filter_map(Pane::session) {
            session.update(cx, |s, cx| s.load_restored(window, cx));
        }
        self.focus_pane(self.focused_pane, window, cx);
        self.unhide_orphans(cx);
        self.save_state(cx);
        let (files, active) = match state.project.as_deref() == Some(self.project.as_path()) {
            true => (state.open_files, state.active_file),
            false => (Vec::new(), None),
        };
        self.recover(files, active, window, cx);
    }

    /// Where unsaved edits are kept: beside the state file.
    fn recovery_dir(&self) -> Option<PathBuf> {
        Some(self.state_path.as_ref()?.parent()?.join("recovery"))
    }

    /// Hot-exit: reopens the last run's unsaved edits (read on the background executor), each as
    /// an edited tab with the banner.
    fn recover(
        &mut self,
        files: Vec<PathBuf>,
        active: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.recovery_dir() else {
            return self.restore_files(files, active, window, cx);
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
                    let tab = cx.new(|cx| FileEditor::recovered(found, window, cx));
                    tab.update(cx, |tab, _| tab.root = this.project.clone());
                    this.add_tab(tab, None, window, cx);
                }
                this.restore_files(files, active, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Reopens the last run's editor tabs in their order, `active` showing again and the pane
    /// that had focus keeping it. A path that has a tab already (a recovered one) is skipped; a
    /// file that cannot be read is dropped, quietly.
    fn restore_files(
        &mut self,
        files: Vec<PathBuf>,
        active: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        let focused = self.focused_pane;
        cx.spawn_in(window, async move |this, cx| {
            let read = files.clone();
            let loaded = cx
                .background_spawn(async move {
                    let load = |path: PathBuf| match editor::load(&path) {
                        Ok(loaded) => Some((path, loaded)),
                        Err(e) => {
                            eprintln!("wai: could not reopen {}: {e}", path.display());
                            None
                        }
                    };
                    read.into_iter().map(load).collect::<Vec<_>>()
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                for (path, loaded) in loaded.into_iter().flatten() {
                    if !this.has_tab(&path, cx) {
                        this.open_loaded(path, loaded, None, false, window, cx);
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
        self.panes.iter().any(|pane| match pane {
            Pane::Editor(pane) => pane.read(cx).find(path, cx).is_some(),
            _ => false,
        })
    }

    /// Writes what the next launch restores: on each structural change and at quit, never on a
    /// timer. A session in no pane is saved with pane `MAX_PANES`.
    pub(crate) fn save_state(&self, cx: &App) {
        let Some(path) = &self.state_path else {
            return;
        };
        let pane = |session| self.panes.iter().position(|p| p.session() == Some(session));
        let open_sessions = self.sessions.iter().map(|session| {
            let s = session.read(cx);
            OpenSession {
                agent: s.agent.clone(),
                session_id: s.id.clone(),
                cwd: s.cwd.clone(),
                pane: pane(session).unwrap_or(MAX_PANES),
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
        let editor = self.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => Some(pane.read(cx)),
            _ => None,
        });
        let tabs = editor.iter().flat_map(|p| &p.tabs).map(|t| t.read(cx));
        let open_files = tabs.filter(|t| !t.scratch).map(|t| t.path.clone());
        let active_file = editor
            .and_then(|p| p.tabs.get(p.active))
            .map(|t| t.read(cx))
            .filter(|t| !t.scratch)
            .map(|t| t.path.clone());
        let state = AppState {
            project: Some(self.project.clone()),
            open_sessions: open_sessions.chain(unrestored).collect(),
            terminal_visible: self.terminal_visible,
            // ponytail: the sidebar does not resize yet; save its width once it does.
            sidebar_width: SIDEBAR_WIDTH,
            agents_right: self.agents_right,
            agents_collapsed: self.agents_collapsed,
            sidebar_hidden: self.sidebar_hidden,
            main_closed: self.main_closed,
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
            open_files: open_files.collect(),
            active_file,
            folded_sections: self.folded.clone(),
            hidden: self.hidden_items.clone(),
            long_context: self.long_context.clone(),
            rail_order: self.rail_order.clone(),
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

    /// Every other open session with `session`'s agent and id loses the id to it.
    fn claim(&self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        if id.is_empty() {
            return;
        }
        for other in &self.sessions {
            let same = {
                let o = other.read(cx);
                o.agent == agent && o.id == id
            };
            if same && other != session {
                other.update(cx, |o, cx| o.lose_id(cx));
            }
        }
    }

    fn route(&mut self, event: &RegistryEvent, cx: &mut Context<Self>) {
        if self.route_hidden(event) {
            return;
        }
        match event {
            RegistryEvent::Session {
                agent,
                session,
                event,
            } => match self.session(agent, session, cx) {
                Some(s) => s.update(cx, |s, cx| s.handle_event(event, cx)),
                None if self.starting.get(agent).is_some_and(|n| *n > 0) => {
                    let early = (self.early)
                        .entry((agent.clone(), session.clone()))
                        .or_default();
                    if early.len() < EARLY_EVENTS {
                        early.push(event.clone());
                    }
                }
                None => {}
            },
            RegistryEvent::Permission { agent, request } => {
                match self.session(agent, &request.session, cx) {
                    Some(s) => s.update(cx, |s, cx| s.handle_permission(request.clone(), cx)),
                    None => self.unrouted(agent, cx, |h| h.answer_permission(request.id, None)),
                }
            }
            RegistryEvent::Question { agent, request } => {
                match self.session(agent, &request.session, cx) {
                    Some(s) => s.update(cx, |s, cx| s.handle_question(request.clone(), cx)),
                    None => self.unrouted(agent, cx, |h| {
                        h.answer_question(request.id, QuestionAnswer::Cancel)
                    }),
                }
            }
            RegistryEvent::TurnEnded {
                agent,
                session,
                reason,
            } => {
                self.ext_host.read(cx).broadcast(HostEvent::TurnEnded {
                    agent: agent.clone(),
                    session: session.clone(),
                    reason: stop_reason(reason),
                });
                if let Some(s) = self.session(agent, session, cx) {
                    s.update(cx, |s, cx| s.handle_turn_ended(reason, cx));
                }
                if !matches!(reason, StopReason::Other(r) if r == "auth_required") {
                    self.registry.update(cx, |r, cx| r.mark_ready(agent, cx));
                }
                self.refresh_history(cx);
            }
            // R7: carries no session id; the agent's sessions ignore ids they do not hold. R41:
            // ids restart at 1 per agent, so other agents' sessions never see it.
            RegistryEvent::PermissionResolved { agent, id } => {
                for s in &self.sessions {
                    if s.read(cx).agent == *agent {
                        s.update(cx, |s, cx| s.handle_permission_resolved(*id, cx));
                    }
                }
            }
            RegistryEvent::QuestionUnsupported { agent, session } => {
                if let Some(s) = self.session(agent, session, cx) {
                    s.update(cx, |s, cx| s.handle_question_unsupported(cx));
                }
            }
            RegistryEvent::QuestionResolved { agent, id } => {
                for s in &self.sessions {
                    if s.read(cx).agent == *agent {
                        s.update(cx, |s, cx| s.handle_question_resolved(*id, cx));
                    }
                }
            }
            RegistryEvent::StatusChanged(agent) => {
                match self.registry.read(cx).status(agent).cloned() {
                    Some(AgentStatus::Failed(error)) => {
                        for s in &self.sessions {
                            if s.read(cx).agent == *agent {
                                s.update(cx, |s, cx| s.handle_agent_exited(&error, cx));
                            }
                        }
                    }
                    Some(AgentStatus::Ready(_)) => self.refresh_history(cx),
                    _ => {}
                }
                // The AI rows show the status; empty panes, the default agent's problem.
                self.sync_settings_view(cx);
                cx.notify();
            }
        }
    }

    /// HOST-02: item `ix` of `session` changed; extensions hear of it within `FLUSH_GAP`.
    fn feed_session(&mut self, session: &Entity<ChatSession>, ix: usize, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        let Some(wait) = self.feed.mark(session.entity_id(), ix, now) else {
            return;
        };
        let session = session.downgrade();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                let id = session.entity_id();
                let changed = this.feed.flush(&id, std::time::Instant::now());
                match session.upgrade().filter(|s| this.sessions.contains(s)) {
                    Some(s) => {
                        let update = ext_sessions::session_update(s.read(cx), changed);
                        this.ext_host.read(cx).broadcast(update);
                    }
                    None => this.feed.forget(&id),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Cancels a request no open session can show, so the agent's turn goes on. A dead agent's
    /// requests died with it (and `handle` would respawn it).
    fn unrouted(
        &mut self,
        agent: &str,
        cx: &mut Context<Self>,
        cancel: impl FnOnce(&AgentHandle) -> Result<(), BrokerError>,
    ) {
        if matches!(
            self.registry.read(cx).status(agent),
            Some(AgentStatus::Failed(_))
        ) {
            return;
        }
        if let Some(handle) = self.registry.update(cx, |r, cx| r.handle(agent, cx)) {
            cancel(&handle).ok();
        }
    }

    /// Joins the open list; the sidebar follows its status and title. While the window is in the
    /// background, the session notifies when it needs the user or finishes a turn.
    fn add_session(
        &mut self,
        session: Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let processing = self.settings.conversation.processing;
        let owner = cx.weak_entity();
        let gh = self.gh.clone();
        session.update(cx, |s, cx| {
            if let Some(sc) = &s.source_control {
                sc.update(cx, |sc, _| {
                    sc.owner = Some(owner.clone());
                    sc.gh = gh.clone();
                });
            }
            s.owner = Some(owner);
            s.gh = gh;
            s.set_processing(processing, cx)
        });
        cx.subscribe_in(&session, window, |this, session, event, window, cx| {
            match event {
                // Its pane keeps the notice; the next launch does not try again.
                ChatEvent::RestoreFailed => {
                    this.sessions.retain(|s| s != session);
                    this.sync_review(cx);
                    this.hidden.remove(&session.entity_id());
                    this.opened.remove(&session.entity_id());
                    this.ungroup(&session.read(cx).id);
                    this.sync_agents(cx);
                    this.save_state(cx);
                }
                ChatEvent::Bound => return this.claim(session, cx),
                ChatEvent::ContinueInTerminal => {
                    return this.continue_in_terminal(session, window, cx);
                }
                ChatEvent::ContinueInChat => return this.continue_in_chat(session, window, cx),
                ChatEvent::Mention { ext, id, text } => {
                    let s = session.read(cx);
                    let bound = (!s.id.is_empty()).then_some(s.id.as_str());
                    let host = this.ext_host.read(cx);
                    return host.mention_message(ext, id, text, Some(&s.agent), bound);
                }
                ChatEvent::ContextChanged => {
                    let s = session.read(cx);
                    if s.long_context {
                        this.long_context.insert(s.id.clone());
                    } else {
                        this.long_context.remove(&s.id);
                    }
                    return this.save_state(cx);
                }
                ChatEvent::RateLimit(r) => return this.set_rate_limit(r.clone(), cx),
                ChatEvent::OpenFile { path, line } => {
                    return this.open_file(path.clone(), Some(*line), window, cx);
                }
                ChatEvent::TurnEnded(_) => {
                    this.send_held(session, window, cx);
                    this.settle(session, window, cx);
                    let settle =
                        session.read(cx).settle_at_end && Self::can_be_done(session.read(cx));
                    if settle {
                        session.update(cx, |s, _| s.settle_at_end = false);
                        this.mark_done(session, window, cx);
                    }
                    if let Some(sc) = session.read(cx).source_control.clone() {
                        sc.update(cx, |sc, cx| sc.refresh(cx));
                    }
                    if let Some(review) = this.review()
                        && review.read(cx).session() == Some(session)
                    {
                        review.update(cx, |review, cx| review.refresh(cx));
                    }
                }
                // The watcher may not see it (a file outside the project): tell the tabs now. A
                // tab the watcher reached first finds its stamp current and does nothing.
                ChatEvent::Reverted(path) => {
                    let changed = [FsChange::Changed(vec![path.clone()])];
                    return this.disk_changed(&changed, window, cx);
                }
                ChatEvent::OpenOutput { tool, text } => {
                    let session = session.read(cx).id.clone();
                    return this.open_output(&session, tool, text.clone(), window, cx);
                }
                ChatEvent::Hide => {
                    let pane = this.panes.iter().position(|p| p.session() == Some(session));
                    if let Some(ix) = pane {
                        this.close_pane(ix, window, cx);
                    }
                    return;
                }
                ChatEvent::Clear => return this.clear_session(session, window, cx),
                ChatEvent::StateChanged => {
                    let event = session_state_event(session.read(cx));
                    this.ext_host.read(cx).broadcast(event);
                }
                ChatEvent::LifecycleChanged => {
                    let event = session_state_event(session.read(cx));
                    this.ext_host.read(cx).broadcast(event);
                    this.save_state(cx);
                    return cx.notify();
                }
                ChatEvent::ItemsChanged(ix) => return this.feed_session(session, *ix, cx),
                // The sidebar's subagent rows follow; a text or tool chunk never gets here.
                ChatEvent::SubagentsChanged => return cx.notify(),
                ChatEvent::PrChanged => {
                    let s = session.read(cx);
                    let (id, now) = (session.entity_id(), s.pr.as_ref().map(crate::pr::ext_json));
                    let before = this.pr_watch.told.get(&id);
                    if now.as_ref() != before {
                        let event = HostEvent::SessionPr {
                            agent: s.agent.clone(),
                            session: s.id.clone(),
                            pr: now.clone().unwrap_or_default(),
                        };
                        this.ext_host.read(cx).broadcast(event);
                        match now {
                            Some(now) => this.pr_watch.told.insert(id, now),
                            None => this.pr_watch.told.remove(&id),
                        };
                    }
                    return this.save_state(cx);
                }
                ChatEvent::CommentsChanged => return this.save_state(cx),
                ChatEvent::PermissionAsked(_)
                | ChatEvent::PermissionAnswered { .. }
                | ChatEvent::QuestionAsked(_)
                | ChatEvent::QuestionAnswered { .. } => {
                    if let Some(event) = ext_sessions::card_event(event, session.read(cx)) {
                        this.ext_host.read(cx).broadcast(event);
                    }
                    return;
                }
                _ => {}
            }
            let model = &session.read(cx).model;
            if !this.is_hidden(session)
                && let Some(kind) = should_notify(event, &model.state, window.is_window_active())
            {
                let (title, body) = notify::message(kind, model);
                notify::notify(&title, &body);
            }
            // Settings covers the rail's badge: a session that needs the user says so in a toast.
            if this.settings_view.is_some()
                && !this.is_hidden(session)
                && matches!(event, ChatEvent::StateChanged)
                && model.state == TurnState::NeedsYou
            {
                let (title, body) = notify::message(NotifyKind::NeedsYou, model);
                let back = cx.entity().downgrade();
                let notice = campo::toast::needs_you(title, cx)
                    .message(body)
                    .autohide(false)
                    .below(move |_, _, cx| {
                        let (back, notice) = (back.clone(), cx.entity());
                        Button::new("needs-you-open").label("Open").on_click(
                            move |_, window, cx| {
                                notice.update(cx, |n, cx| n.dismiss(window, cx));
                                back.update(cx, |w, cx| w.close_settings(window, cx)).ok();
                            },
                        )
                    });
                window.push_notification(notice, cx);
            }
            cx.notify();
        })
        .detach();
        if session.read(cx).head.is_none() {
            let cwd = session.read(cx).cwd.clone();
            let head = cx.background_spawn(async move { git::head(&cwd) });
            let target = session.clone();
            cx.spawn(async move |_, cx| {
                let head = head.await;
                target.update(cx, |s, cx| {
                    s.set_home(head, cx);
                    cx.notify();
                });
            })
            .detach();
        }
        self.claim(&session, cx);
        self.sessions.push(session);
        self.sync_agents(cx);
        self.sync_drafts(cx);
    }

    /// A started session joins the Open list: its early events replay, `model` (else the
    /// settings' model for its agent) applies, and the models its agent reported are kept.
    pub(crate) fn land(
        &mut self,
        session: Entity<ChatSession>,
        early: Vec<SessionEvent>,
        model: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let agent = session.read(cx).agent.clone();
        session.update(cx, |s, cx| early.iter().for_each(|e| s.handle_event(e, cx)));
        let seen = seen_models(&session.read(cx).model.config);
        if !seen.is_empty() {
            self.models_seen.insert(agent.clone(), seen);
            self.sync_settings_view(cx);
        }
        if let Some(seen) = seen_modes(session.read(cx)) {
            self.modes_seen.insert(agent.clone(), seen);
        }
        if let Some(model) = model.or_else(|| self.settings.models.get(&agent).cloned()) {
            session.update(cx, |s, cx| s.apply_default_model(&model, cx));
        }
        self.add_session(session, window, cx);
        self.refresh_history(cx);
    }

    /// The Agents tab follows the open sessions.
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
        let before = self.hidden.len();
        let stopped = |opener: &ExtId| {
            matches!(
                host.status(opener),
                Some(ExtStatus::Failed(_) | ExtStatus::Crashed(_))
            )
        };
        self.hidden
            .retain(|_, opener| host.is_enabled(opener) && !stopped(opener));
        if self.hidden.len() != before {
            self.sync_agents(cx);
            self.save_state(cx);
            cx.notify();
        }
    }

    /// The open sessions the owner sees: all but the hidden ones, in order.
    pub(crate) fn visible_sessions(&self) -> impl Iterator<Item = &Entity<ChatSession>> {
        self.sessions.iter().filter(|s| !self.is_hidden(s))
    }

    /// Focuses pane `ix`: its prompt box, or the workspace when it has no session.
    pub(crate) fn focus_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_pane = ix;
        self.refresh_source_control(cx);
        if let Pane::Session(session) = &self.panes[ix] {
            self.focus_history
                .retain(|s| s.entity_id() != session.entity_id());
            self.focus_history.push(session.downgrade());
        }
        match &self.panes[ix] {
            Pane::Session(session) => match self.stacked_browser(ix) {
                Some(browser) => browser.update(cx, |b, cx| b.focus(window, cx)),
                None => session.update(cx, |s, cx| s.focus(window, cx)),
            },
            Pane::Editor(pane) => pane.update(cx, |p, cx| p.focus(window, cx)),
            Pane::Draft(draft) => draft.update(cx, |d, cx| d.focus(window, cx)),
            Pane::Browser(browser) => browser.update(cx, |b, cx| b.focus(window, cx)),
            _ => window.focus(&self.focus, cx),
        }
        self.sync_review(cx);
        cx.notify();
    }

    /// The session Review shows: the newest one focused that is still open, else the focused
    /// pane's.
    fn reviewed_session(&self) -> Option<Entity<ChatSession>> {
        let focused = self.panes.get(self.focused_pane).and_then(Pane::session);
        (self.focus_history.iter().rev())
            .filter_map(WeakEntity::upgrade)
            .find(|s| self.sessions.contains(s))
            .or_else(|| focused.filter(|s| self.sessions.contains(s)).cloned())
    }

    /// Tells an open Review which session it shows now.
    fn sync_review(&self, cx: &mut Context<Self>) {
        if let Some(review) = self.review().cloned() {
            let session = self.reviewed_session();
            review.update(cx, |r, cx| r.set_session(session, cx));
        }
    }

    /// The workspace follows the user to a session in another folder, as Open folder does. Run
    /// where the user moves the focus, not in `focus_pane`: `set_project` focuses too.
    pub(crate) fn follow_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.panes[self.focused_pane].session() else {
            return;
        };
        let cwd = session.read(cx).cwd.clone();
        if cwd.is_dir() {
            self.leave(Leave::Open(cwd), window, cx);
        }
    }

    /// A session in no pane closes its subagent drawer.
    fn close_hidden_drawers(&self, cx: &mut Context<Self>) {
        for session in &self.sessions {
            let id = &session.read(cx).id;
            if self.area_of(id).is_none()
                && !self.panes.iter().any(|p| p.session() == Some(session))
            {
                session.update(cx, |s, cx| s.open_drawer(None, cx));
            }
        }
    }

    /// Shows `session` alone (`show_alone`), even when it is in an area or already in a pane: only
    /// the area's row shows the area. With `side` it goes in a new pane while there are fewer than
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
        if !side {
            return self.show_alone(Pane::Session(session), window, cx);
        }
        let on_screen = self.panes.iter().any(|p| p.session() == Some(&session));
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
        self.show_alone(Pane::Draft(draft), window, cx);
    }

    /// A draft row's ×: discards `draft`, after asking when it holds text or files.
    pub(crate) fn close_draft(
        &mut self,
        draft: &Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = draft.read(cx);
        if d.text(cx).is_empty() {
            return self.discard_draft(draft, window, cx);
        }
        let draft = draft.clone();
        self.confirm(
            "Discard this draft?".into(),
            "What you typed is lost.",
            "Discard",
            move |this, window, cx| this.discard_draft(&draft, window, cx),
            window,
            cx,
        );
    }

    pub(crate) fn discard_draft(
        &mut self,
        draft: &Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drafts.retain(|d| d != draft);
        // A send in flight ends: its session is closed in the agent when it answers.
        draft.update(cx, |d, _| d.starting = None);
        match self.panes.iter().position(|p| p.draft() == Some(draft)) {
            Some(ix) => self.drop_pane(ix, window, cx),
            None => cx.notify(),
        }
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

    /// R57: the pane an extension's session takes: its last session's (or its start's), else an
    /// empty one, else a new one while there are fewer than `MAX_PANES`. `None` when no pane is
    /// free (each shows a user's session, the editor or another start): it opens in the open
    /// list only. R61: never the focused pane, its own session's or an empty one (the user is
    /// in it, maybe reading why their start failed).
    fn ext_pane(&mut self, ext: &ExtId) -> Option<usize> {
        let (last, focused) = (self.ext_sessions.get(ext), self.focused_pane);
        let theirs = self
            .panes
            .iter()
            .enumerate()
            .position(|(ix, pane)| match pane {
                Pane::Session(session) => ix != focused && Some(&session.entity_id()) == last,
                Pane::Preparing { by_extension, .. } => by_extension.as_ref() == Some(ext),
                _ => false,
            });
        let empty = || {
            (self.panes.iter().enumerate())
                .position(|(ix, p)| ix != focused && matches!(p, Pane::Empty(_)))
        };
        if let Some(ix) = theirs.or_else(empty) {
            return Some(ix);
        }
        (self.panes.len() < MAX_PANES).then(|| {
            self.panes.push(Pane::Empty(None));
            self.panes.len() - 1
        })
    }

    /// Opens a history row, after asking when a Claude conversation is open elsewhere.
    pub fn resume(
        &mut self,
        summary: &SessionSummary,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = summary.clone();
        self.check_elsewhere(
            summary,
            move |w, window, cx| w.resume_now(&row, side, window, cx),
            window,
            cx,
        );
    }

    /// Opens a history row: the open session with that id, else a new one that loads it.
    pub(crate) fn resume_now(
        &mut self,
        summary: &SessionSummary,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, fresh)) = self.resumed(summary, window, cx) else {
            return;
        };
        self.show(session.clone(), side, window, cx);
        if fresh {
            session.update(cx, |s, cx| s.load(false, window, cx));
        }
    }

    /// A history row's session: the open one with its id, else a new one titled like the row,
    /// which is `fresh`: it loads once its caller has put it in a pane.
    fn resumed(
        &mut self,
        summary: &SessionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Entity<ChatSession>, bool)> {
        let agent = self.default_agent()?;
        if let Some(session) = self.session(&agent, &summary.id, cx) {
            return Some((session, false));
        }
        let (id, cwd) = (summary.id.clone(), summary.cwd.clone());
        let session = self.loading_session(agent, id, cwd, window, cx)?;
        session.update(cx, |s, _| s.model.title = summary.title.clone());
        Some((session, true))
    }

    /// R89–R92: `dragged` lands on pane `ix`'s `zone` (`layout::place`) and its pane takes the
    /// focus. A session it replaces stays open, in no pane; a History row resumes as a click on
    /// it does.
    fn drop_session(
        &mut self,
        dragged: &DraggedSession,
        ix: usize,
        zone: Zone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The panes may have changed since the zones drew.
        if ix >= self.panes.len() {
            return;
        }
        let (session, draft, fresh) = match &dragged.source {
            Dragged::Open(open) if self.sessions.contains(open) => {
                (Some(open.clone()), None, false)
            }
            Dragged::Draft(d) if self.drafts.contains(d) => (None, Some(d.clone()), false),
            Dragged::Open(_) | Dragged::Draft(_) => return,
            Dragged::History(row) => match self.resumed(row, window, cx) {
                Some((resumed, fresh)) => (Some(resumed), None, fresh),
                None => return,
            },
        };
        let holds = |p: &Pane| match (&session, &draft) {
            (Some(session), _) => p.session() == Some(session),
            (_, Some(draft)) => p.draft() == Some(draft),
            _ => false,
        };
        let from = self.panes.iter().position(holds);
        let empty = matches!(self.panes[ix], Pane::Empty(_));
        let locked = matches!(self.panes[ix], Pane::Editor(_)) && !self.dirty_tabs(cx).is_empty();
        if let Some(slots) = layout::place(self.panes.len(), from, ix, zone, empty, locked) {
            let mut old: Vec<_> = self.panes.drain(..).map(Some).collect();
            self.panes = (slots.into_iter())
                .map(|slot| match slot {
                    Slot::Old(ix) => old[ix].take().expect("each pane lands once"),
                    Slot::Dropped => match (&session, &draft) {
                        (Some(session), _) => Pane::Session(session.clone()),
                        (_, Some(draft)) => Pane::Draft(draft.clone()),
                        _ => unreachable!("a dropped pane is a session or a draft"),
                    },
                })
                .collect();
            if let Some(session) = &session {
                self.adopt(session, cx);
            }
            self.save_state(cx);
        }
        let shown = self.panes.iter().position(holds);
        if let Some(ix) = shown {
            self.focus_pane(ix, window, cx);
            self.follow_session(window, cx);
        }
        if let (true, Some(session)) = (fresh, &session) {
            session.update(cx, |s, cx| s.load(false, window, cx));
        }
    }

    /// R92: what a session dragged over pane `ix` lights: the whole pane when each of its zones
    /// acts as the center (`Some(true)`), else the zone under the pointer (`Some(false)`); nothing
    /// over its own pane, where a drop changes nothing.
    fn lit(&self, dragged: &DraggedSession, ix: usize, cx: &App) -> Option<bool> {
        let session = match &dragged.source {
            Dragged::Open(session) => Some(session.clone()),
            Dragged::History(row) => self
                .default_agent()
                .and_then(|agent| self.session(&agent, &row.id, cx)),
            Dragged::Draft(_) => None,
        };
        let from = match &dragged.source {
            Dragged::Draft(draft) => (self.panes.iter()).position(|p| p.draft() == Some(draft)),
            _ => session.and_then(|s| self.panes.iter().position(|p| p.session() == Some(&s))),
        };
        let empty = matches!(self.panes.get(ix)?, Pane::Empty(_));
        (from != Some(ix)).then(|| layout::only_center(self.panes.len(), from, empty))
    }

    /// R89: while something is dragged, pane `ix`'s left and right quarters and its middle, each
    /// lit while a session is over it; or the whole pane, when every zone acts as the center (R92).
    fn drop_zones(ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let light = move |whole: bool| {
            let this = this.clone();
            move |style, dragged: &DraggedSession, _: &mut Window, cx: &mut App| {
                let lit = this.upgrade().and_then(|w| w.read(cx).lit(dragged, ix, cx));
                if lit == Some(whole) {
                    aurora::drop_target(style, cx)
                } else {
                    style
                }
            }
        };
        let zone = |zone: Zone| {
            div().h_full().drag_over(light(false)).on_drop(cx.listener(
                move |this, dragged: &DraggedSession, window, cx| match &dragged.source {
                    Dragged::History(row) => {
                        let dragged = dragged.clone();
                        this.check_elsewhere(
                            row,
                            move |w, window, cx| w.drop_session(&dragged, ix, zone, window, cx),
                            window,
                            cx,
                        )
                    }
                    _ => this.drop_session(dragged, ix, zone, window, cx),
                },
            ))
        };
        h_flex()
            .absolute()
            .inset_0()
            .drag_over(light(true))
            .child(zone(Zone::Left).w(relative(0.25)))
            .child(zone(Zone::Center).flex_1())
            .child(zone(Zone::Right).w(relative(0.25)))
    }

    /// Whether `agent` advertised `session/fork` and `session/load` (a fork loads to replay).
    pub(crate) fn can_fork(&self, agent: &str, cx: &App) -> bool {
        matches!(
            self.registry.read(cx).status(agent),
            Some(AgentStatus::Ready(caps)) if caps.fork && caps.load_session
        )
    }

    /// Copies session `id` into a new one that opens in a new pane to the side (the focused
    /// pane at `MAX_PANES`). It is titled like its source plus " (fork)" until the agent sends
    /// one. The fork's history comes from loading it, so it is routed before that load starts.
    pub fn fork(
        &mut self,
        agent: String,
        id: String,
        title: Option<String>,
        cwd: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            return;
        };
        let mut mcp = self.registry.read(cx).mcp_servers();
        let token = crate::browser::token();
        crate::browser::with_browser(&mut mcp, &token, cx);
        crate::agent_tools::with_tools(&mut mcp, &token, cx);
        let title = title.map(|t| format!("{t} (fork)"));
        let long = self.long_context.contains(&id);
        cx.spawn_in(window, async move |this, cx| {
            let meta = crate::chat::context_meta(long);
            let forked = handle.fork_session(id, cwd.clone(), mcp, meta).await;
            this.update_in(cx, |this, window, cx| match forked {
                Ok(started) => {
                    if long {
                        this.long_context.insert(started.id.clone());
                    }
                    let Some(session) = this.loading_session(agent, started.id, cwd, window, cx)
                    else {
                        return;
                    };
                    session.update(cx, |s, _| {
                        s.model.title = title;
                        s.browser_token = token;
                    });
                    this.show(session.clone(), true, window, cx);
                    session.update(cx, |s, cx| s.load(false, window, cx));
                }
                Err(e) => window.push_notification(
                    campo::toast::fail(fork_failure(&e), cx).autohide(false),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    /// A session about to load, in the open list and in no pane yet. Routed before it loads:
    /// the agent replays the conversation before it answers. `None` when no agent has that name
    /// in the settings.
    pub(crate) fn loading_session(
        &mut self,
        agent: String,
        id: String,
        cwd: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<ChatSession>> {
        let handle = self.registry.update(cx, |r, cx| r.handle(&agent, cx))?;
        let long = self.long_context.contains(&id);
        let started = SessionStarted {
            id,
            modes: Vec::new(),
            current_mode: None,
            config: Vec::new(),
        };
        let registry = self.registry.downgrade();
        let session = cx.new(|cx| {
            let mut s = ChatSession::new(agent, started, cwd, handle, registry, window, cx);
            s.long_context = long;
            s
        });
        self.add_session(session.clone(), window, cx);
        Some(session)
    }

    /// Opens a draft of a session with the default agent in the focused pane (beside the editor
    /// pane, see `session_pane`). Nothing starts until the draft is sent.
    pub(crate) fn new_session(
        &mut self,
        _: &NewSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.default_agent() else {
            return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
        };
        self.close_settings(window, cx);
        self.open_draft(agent, None, window, cx)
    }

    /// The user's and the project's templates, then the enabled extensions'.
    pub(crate) fn all_templates(&self, cx: &App) -> Vec<Template> {
        let extensions = self.ext_host.read(cx).templates().cloned();
        self.templates.iter().cloned().chain(extensions).collect()
    }

    /// `new_session` for template `ix`: its agent (the default one if it names none), its prompt
    /// pre-filled and not sent. An agent the settings do not define is an error in the pane.
    pub(crate) fn start_template(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(template) = self.all_templates(cx).get(ix).cloned() else {
            return;
        };
        let Some(agent) = template.agent.clone().or_else(|| self.default_agent()) else {
            return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
        };
        if !self.registry.read(cx).knows(&agent) {
            let pane = self.session_pane();
            if matches!(self.panes[pane], Pane::Preparing { .. }) {
                return;
            }
            self.panes[pane] = Pane::Empty(Some(format!(
                "Template \"{}\" uses unknown agent \"{agent}\"",
                template.name
            )));
            return cx.notify();
        }
        self.open_draft(agent, Some(template.prompt), window, cx)
    }

    /// A palette command: a prompt-only one starts a session with its prompt pre-filled, the
    /// others go to the extension's process as `command/run`.
    pub(crate) fn run_ext_command(
        &mut self,
        ext: &ExtId,
        command: CommandSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command.prompt {
            Some(prompt) => {
                let Some(agent) = self.default_agent() else {
                    return self.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
                };
                self.open_draft(agent, Some(prompt), window, cx)
            }
            None => self.ext_host.read(cx).run_command(ext, &command.id),
        }
    }

    /// The enabled extensions' agents and MCP servers, to the registry.
    /// The file icons follow the extensions and the `theme.icons` setting.
    fn sync_icons(&self, cx: &mut Context<Self>) {
        let pick = self.settings.theme.icons.as_deref();
        ActiveIcons::set(self.ext_host.read(cx).icon_theme_file(pick), cx);
    }

    fn sync_contributions(&self, cx: &mut Context<Self>) {
        let host = self.ext_host.read(cx);
        let (agents, mcp) = (host.agents(), host.mcp_servers());
        self.registry
            .update(cx, |r, _| r.set_extensions(agents, mcp));
        self.sync_drafts(cx);
    }

    /// `sessions/list`: one entry per open session.
    pub(crate) fn listed_sessions(&self, cx: &gpui_kit::App) -> Vec<serde_json::Value> {
        (self.sessions.iter())
            .map(|session| {
                let hidden = self.is_hidden(session);
                let s = session.read(cx);
                let mut entry = json!({
                    "agent": s.agent,
                    "session": s.id,
                    "title": s.model.named_title(),
                    "state": state_name(s.status()),
                    "hidden": hidden,
                    "lifecycle": lifecycle::name(&s.model.lifecycle),
                });
                // Until Checks Finish has no time: `pr.checks` says what it waits on.
                if let Lifecycle::Snoozed { until, .. } = s.model.lifecycle
                    && until != i64::MAX
                {
                    entry["snoozed_until"] = json!(until);
                }
                if let Some(pr) = &s.pr {
                    entry["pr"] = crate::pr::ext_json(pr);
                }
                entry
            })
            .collect()
    }

    /// R51: an extension's session request, already checked against its permissions.
    fn session_call(
        &mut self,
        ext: ExtId,
        call: ExtEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match call {
            ExtEvent::ListSessions { reply } => reply.send(Ok(self.listed_sessions(cx).into())),
            ExtEvent::OpenSession {
                agent,
                prompt,
                send,
                background,
                reply,
            } => {
                let Some(agent) = agent.or_else(|| self.default_agent()) else {
                    return reply.send(Err("No default AI is chosen".into()));
                };
                if !self.registry.read(cx).knows(&agent) {
                    return reply.send(Err(format!("No agent named {agent}")));
                }
                self.start_session(
                    agent,
                    prompt,
                    send,
                    Some((ext, Some(reply), background)),
                    window,
                    cx,
                );
            }
            ExtEvent::Prompt {
                agent,
                session,
                text,
            } => {
                let sent = (self.session(&agent, &session, cx))
                    .is_some_and(|s| s.update(cx, |s, cx| s.prompt_text(&text, window, cx)));
                if !sent {
                    eprintln!("wai: an extension's prompt for {agent} {session} was dropped");
                }
            }
            ExtEvent::ReadSession {
                agent,
                session,
                from,
                limit,
                reply,
            } => reply.send(self.read_session(&agent, &session, from, limit, cx)),
            ExtEvent::CancelSession {
                agent,
                session,
                reply,
            } => reply.send(self.cancel_session(&agent, &session, cx)),
            ExtEvent::ShowSession {
                agent,
                session,
                reply,
            } => match self.session(&agent, &session, cx) {
                Some(s) => {
                    if self.hidden.remove(&s.entity_id()).is_some() {
                        self.sync_agents(cx);
                        self.save_state(cx);
                    }
                    self.show(s, false, window, cx);
                    reply.send(Ok(serde_json::Value::Null));
                }
                None => reply.send(Err(format!("No session {agent} {session}"))),
            },
            ExtEvent::CloseSession {
                agent,
                session,
                reply,
            } => reply.send(self.close_hidden(&ext, &agent, &session, window, cx)),
            ExtEvent::HideSession {
                agent,
                session,
                reply,
            } => reply.send(self.hide_session(&ext, &agent, &session, window, cx)),
            ExtEvent::AnswerPermission {
                agent,
                session,
                request,
                option,
                reply,
            } => reply.send(self.answer_permission(&agent, &session, request, &option, cx)),
            ExtEvent::AnswerQuestion {
                agent,
                session,
                request,
                answer,
                values,
                reply,
            } => reply.send(self.answer_question(&agent, &session, request, &answer, values, cx)),
            ExtEvent::OpenPanel {
                ext: owner,
                panel,
                reply,
            } => {
                let owner = match owner.as_deref().map(ExtId::new) {
                    None => Some(ext.clone()),
                    Some(id) => id.ok(),
                };
                let host = self.ext_host.read(cx);
                let Some(p) = owner.and_then(|owner| host.panel_of(&owner, &panel)) else {
                    return reply.send(Err(format!("No panel named {panel}")));
                };
                // A docked panel is always on screen.
                let (view, location) = (p.view.clone(), p.location);
                match location {
                    PanelLocation::Main => self.open_panel(view, false, window, cx),
                    PanelLocation::Sidebar => {
                        self.show_tab(SidebarTab::Panel(view.entity_id()), cx)
                    }
                    PanelLocation::Prompt
                    | PanelLocation::PromptSide
                    | PanelLocation::SidebarFoot => {}
                }
                reply.send(Ok(serde_json::Value::Null));
            }
            ExtEvent::ListExtensions { reply } => {
                let installed = self.extensions(window, cx).read(cx).store().list();
                let host = self.ext_host.read(cx);
                let list = installed.iter().map(|i| {
                    let id = &i.manifest.id;
                    let (status, error) = match host.status(id) {
                        None => (None, None),
                        Some(ExtStatus::Starting) => (Some("starting"), None),
                        Some(ExtStatus::Ready) => (Some("ready"), None),
                        Some(ExtStatus::Failed(e)) => (Some("failed"), Some(e)),
                        Some(ExtStatus::Crashed(e)) => (Some("crashed"), Some(e)),
                    };
                    let panels = (host.panels().iter())
                        .filter(|p| p.ext == *id)
                        .map(|p| json!({"id": p.id, "title": p.title}))
                        .collect::<Vec<_>>();
                    json!({
                        "id": id.as_str(),
                        "name": i.manifest.name,
                        "version": i.manifest.version,
                        "enabled": i.enabled,
                        "status": status,
                        "error": error,
                        "panels": panels,
                    })
                });
                reply.send(Ok(list.collect()))
            }
            ExtEvent::ShowExtension { ext: target, reply } => {
                let Ok(id) = ExtId::new(&target) else {
                    return reply.send(Err(format!("No extension {target}")));
                };
                let view = self.show_extensions(window, cx);
                let installed = view.read(cx).store().list();
                let spec = match installed.iter().any(|i| i.manifest.id == id) {
                    true => target,
                    // The user installs it from its listing, through the consent sheet.
                    false => format!("{target}@available"),
                };
                view.update(cx, |view, cx| view.pick(&spec, cx));
                reply.send(Ok(serde_json::Value::Null))
            }
            ExtEvent::EnableExtension {
                ext: target,
                enabled,
                reply,
            } => {
                let Ok(id) = ExtId::new(&target) else {
                    return reply.send(Err(format!("No extension {target}")));
                };
                if id == ext {
                    return reply.send(Err("An extension cannot turn itself on or off".into()));
                }
                let view = self.extensions(window, cx);
                let changed = view.update(cx, |view, cx| view.enable(&id, enabled, cx));
                reply.send(
                    changed
                        .map(|()| serde_json::Value::Null)
                        .map_err(|e| e.to_string()),
                )
            }
            _ => {}
        }
    }

    /// The open session `agent` `session`, else the error an extension gets (HOST-03).
    fn open_session(
        &self,
        agent: &str,
        session: &str,
        cx: &App,
    ) -> Result<Entity<ChatSession>, String> {
        (self.session(agent, session, cx))
            .ok_or_else(|| format!("No open session {agent} {session}"))
    }

    /// `sessions/read`: a page of the session's transcript (HOST-01).
    pub(crate) fn read_session(
        &self,
        agent: &str,
        session: &str,
        from: Option<usize>,
        limit: Option<usize>,
        cx: &App,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?.read(cx);
        // ponytail: no load on read, or a reader of every session (the Familiar's dream) would
        // load them all; it keeps its place on an error.
        if session.unloaded {
            return Err(format!(
                "Session {agent} {} is not loaded yet: it loads when shown or prompted",
                session.id
            ));
        }
        let items = ext_sessions::transcript(&session.model);
        Ok(ext_sessions::page(&items, from, limit))
    }

    /// `sessions/cancel`: as wai's Stop (HOST-08).
    fn cancel_session(
        &self,
        agent: &str,
        session: &str,
        cx: &App,
    ) -> Result<serde_json::Value, String> {
        self.open_session(agent, session, cx)?.read(cx).stop();
        Ok(serde_json::Value::Null)
    }

    /// `sessions/close`: ends a hidden, idle session `ext` opened.
    fn close_hidden(
        &mut self,
        ext: &ExtId,
        agent: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let Some(s) = self.session(agent, session, cx) else {
            return Err(format!("No session {agent} {session}"));
        };
        match self.hidden.get(&s.entity_id()) {
            Some(opener) if opener != ext => Err(format!(
                "Session {agent} {session} was not opened by {}",
                ext.as_str()
            )),
            None => Err(format!("Session {agent} {session} is not hidden")),
            Some(_) if s.read(cx).busy() => Err(format!("Session {agent} {session} is busy")),
            Some(_) => {
                self.archive_session(&s, window, cx);
                Ok(serde_json::Value::Null)
            }
        }
    }

    /// `sessions/hide`: hides again a session `ext` opened in the background, as before its
    /// `sessions/show`. It keeps running; its pane and its page's pane close (the page comes back
    /// with the session).
    fn hide_session(
        &mut self,
        ext: &ExtId,
        agent: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let Some(s) = self.session(agent, session, cx) else {
            return Err(format!("No session {agent} {session}"));
        };
        let id = s.entity_id();
        if self.opened.get(&id) != Some(ext) {
            return Err(format!(
                "Session {agent} {session} was not opened by {}",
                ext.as_str()
            ));
        }
        if self.hidden.insert(id, ext.clone()).is_some() {
            return Ok(serde_json::Value::Null);
        }
        self.stacked.remove(&id);
        if let Some(browser) = self.browsers.get(&id)
            && let Some(ix) =
                (self.panes.iter()).position(|p| matches!(p, Pane::Browser(b) if b == browser))
        {
            self.drop_pane(ix, window, cx);
        }
        match self.panes.iter().position(|p| p.session() == Some(&s)) {
            Some(ix) => self.close_pane(ix, window, cx),
            None => {
                self.save_state(cx);
                cx.notify();
            }
        }
        self.sync_agents(cx);
        Ok(serde_json::Value::Null)
    }

    /// `permission/answer`, as a click on the option: the first answer wins (HOST-05, HOST-07).
    fn answer_permission(
        &mut self,
        agent: &str,
        session: &str,
        request: u64,
        option: &str,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?;
        let pending = ext_sessions::waiting_permission(&session.read(cx).model, request);
        let pending = pending.ok_or_else(|| not_pending(request))?;
        let choice = (pending.options.iter()).find(|o| o.id == option).cloned();
        let choice = choice.ok_or_else(|| format!("No option {option} in request {request}"))?;
        match session.update(cx, |s, cx| s.answer(request, &choice, cx)) {
            true => Ok(serde_json::Value::Null),
            false => Err(not_pending(request)),
        }
    }

    /// `question/answer`, as the card's Submit, Decline or Cancel (QST-02, QST-04, QST-05).
    fn answer_question(
        &mut self,
        agent: &str,
        session: &str,
        request: u64,
        answer: &str,
        values: Option<serde_json::Map<String, serde_json::Value>>,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, String> {
        let session = self.open_session(agent, session, cx)?;
        let pending = session.read(cx).model.waiting_question(request);
        let pending = pending.ok_or_else(|| not_pending(request))?;
        let (answer, summary) = ext_sessions::question_answer(pending, answer, values)?;
        match session.update(cx, |s, cx| s.answer_question(request, answer, summary, cx)) {
            true => Ok(serde_json::Value::Null),
            false => Err(not_pending(request)),
        }
    }

    /// Shows `view`, a main panel. `focus`: the user clicked it, and it shows alone
    /// (`show_alone`). An extension's `panel/open` never takes the keyboard: the panel goes in the
    /// pane that shows it, else in the session pane (`session_pane`), and a session there stays
    /// open in the sidebar.
    pub(crate) fn open_panel(
        &mut self,
        view: Entity<ExtPanel>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_wide(cx);
        if focus {
            return self.show_alone(Pane::Extension(view), window, cx);
        }
        if !(self.panes.iter()).any(|p| matches!(p, Pane::Extension(v) if *v == view)) {
            let ix = self.session_pane();
            self.panes[ix] = Pane::Extension(view);
        }
        self.save_state(cx);
        cx.notify();
    }

    /// Closes the panes of main panels that are gone (`live`: the views still shown), as when
    /// their extension stops, crashes or is disabled. The focus stays where it was unless it
    /// was on such a pane; then it lands on its neighbour.
    fn close_gone_panels(
        &mut self,
        live: &[EntityId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gone = |p: &Pane| matches!(p, Pane::Extension(v) if !live.contains(&v.entity_id()));
        let mut closed = false;
        while let Some(ix) = self.panes.iter().position(gone) {
            closed = true;
            if ix == self.focused_pane || self.panes.len() == 1 {
                self.drop_pane(ix, window, cx);
            } else {
                self.panes.remove(ix);
                if self.focused_pane > ix {
                    self.focused_pane -= 1;
                }
            }
        }
        if closed {
            self.save_state(cx);
        }
    }

    /// Starts a session of `agent` in the session pane with `prompt` pre-filled, or sent with
    /// `send`. `by`: the extension whose `sessions/open` this is, and its reply, which gets
    /// `{agent, session}` or why not.
    ///
    /// R56: an extension's session never takes the keyboard: the user may be typing elsewhere
    /// (its pane shows it all the same). And it never holds up the user: a start of theirs takes
    /// over the pane where an extension's session prepares, which then opens in no pane. R57:
    /// nor does it take the user's pane (`ext_pane`).
    pub(crate) fn start_session(
        &mut self,
        agent: String,
        prompt: Option<String>,
        send: bool,
        by: Option<(ExtId, Option<Reply>, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_wide(cx);
        let (ext, reply, background) = by.map_or((None, None, false), |(ext, reply, bg)| {
            (Some(ext), reply, bg)
        });
        let refuse = |reply: Option<Reply>, why: &str| {
            if let Some(reply) = reply {
                reply.send(Err(why.into()));
            }
        };
        let by_extension = ext.is_some();
        let ix = match &ext {
            Some(_) if background => None,
            Some(ext) => self.ext_pane(ext),
            None => Some(self.session_pane()),
        };
        if let Some(ix) = ix
            && let Pane::Preparing {
                by_extension: theirs,
                ..
            } = &self.panes[ix]
            && (by_extension || theirs.is_none())
        {
            return refuse(reply, "A session is already starting there");
        }
        if let Some(ix) = ix
            && ix != self.focused_pane
            && !by_extension
        {
            self.focus_pane(ix, window, cx);
        }
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            let error = format!("No agent named {agent}");
            refuse(reply, &error);
            if let Some(ix) = ix {
                let error = format!("{error} in the settings or extensions.");
                self.panes[ix] = Pane::Empty(Some(error));
            }
            return cx.notify();
        };
        let mut mcp = self.registry.read(cx).mcp_servers();
        if let Some(ext) = &ext {
            mcp.extend(self.ext_host.read(cx).own_mcp_servers(ext));
        }
        let token = crate::browser::token();
        crate::browser::with_browser(&mut mcp, &token, cx);
        crate::agent_tools::with_tools(&mut mcp, &token, cx);
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        if let Some(ix) = ix {
            self.panes[ix] = Pane::Preparing {
                agent: agent.clone(),
                ticket,
                by_extension: ext.clone(),
            };
        }
        *self.starting.entry(agent.clone()).or_default() += 1;
        cx.notify();
        let cwd = self.project.clone();
        let registry = self.registry.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let started = handle.new_session(cwd.clone(), mcp).await;
            this.update_in(cx, |this, window, cx| {
                let early = this.landed(&agent, started.as_ref().ok().map(|s| s.id.as_str()));
                // Replaced or closed meanwhile, the placeholder is gone: the session still opens,
                // in the sidebar.
                let pane = this
                    .panes
                    .iter()
                    .position(|p| matches!(p, Pane::Preparing { ticket: t, .. } if *t == ticket));
                let shown = match started {
                    Ok(started) => {
                        // A session that starts proves the agent works (signed in again, say).
                        this.registry.update(cx, |r, cx| r.mark_ready(&agent, cx));
                        let id = started.id.clone();
                        let session = cx.new(|cx| {
                            let mut s = ChatSession::new(
                                agent.clone(),
                                started,
                                cwd,
                                handle,
                                registry,
                                window,
                                cx,
                            );
                            s.browser_token = token;
                            s
                        });
                        // Routed and followed before a sent prompt changes its state.
                        this.land(session.clone(), early, None, window, cx);
                        if let Some(text) = prompt {
                            session.update(cx, |s, cx| {
                                if !(send && s.send_settled(&text, cx)) {
                                    s.prefill(&text, window, cx)
                                }
                            });
                        }
                        if let Some(reply) = reply {
                            reply.send(Ok(json!({"agent": agent, "session": id})));
                        }
                        if let Some(ext) = ext {
                            // API 1.16 hides; an older extension's background session stays visible.
                            let hides = this.ext_host.read(cx).api_at_least(&ext, (1, 16));
                            if background && hides {
                                this.hidden.insert(session.entity_id(), ext.clone());
                                this.opened.insert(session.entity_id(), ext.clone());
                            }
                            this.ext_sessions.insert(ext, session.entity_id());
                        }
                        Pane::Session(session)
                    }
                    // The empty pane shows the sign-in message.
                    Err(AgentError::AuthRequired) => {
                        refuse(reply, &signed_out(&agent));
                        this.registry
                            .update(cx, |r, cx| r.set_status(&agent, AgentStatus::SignedOut, cx));
                        Pane::Empty(None)
                    }
                    Err(e) => {
                        let error = format!("Could not start a {agent} session: {e}");
                        refuse(reply, &error);
                        Pane::Empty(Some(error))
                    }
                };
                if let Some(ix) = pane {
                    this.panes[ix] = shown;
                    // Only the focused pane takes the caret: elsewhere it would pull focus away
                    // from the pane the user is in.
                    if ix == this.focused_pane && !by_extension {
                        this.focus_pane(ix, window, cx);
                    }
                }
                this.save_state(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// ⌘W: `close_pane` on the focused pane.
    fn close_focused_pane(&mut self, _: &ClosePane, window: &mut Window, cx: &mut Context<Self>) {
        self.close_pane(self.focused_pane, window, cx);
    }

    /// Snoozes `session` until `until`, replacing any snooze it had.
    pub(crate) fn snooze(
        &mut self,
        session: &Entity<ChatSession>,
        until: i64,
        cx: &mut Context<Self>,
    ) {
        let at = unix_now();
        session.update(cx, |s, cx| {
            s.set_lifecycle(Lifecycle::Snoozed { until, at }, cx)
        });
    }

    /// Until Checks Finish: snoozed with no time, ended by the watch's reads (`pr::step`). A
    /// stopped watch starts again, or nothing would end it.
    pub(crate) fn snooze_until_checks(
        &mut self,
        session: &Entity<ChatSession>,
        cx: &mut Context<Self>,
    ) {
        let Some(pr) = session.read(cx).pr.clone() else {
            return;
        };
        let pr = match pr.watching {
            true => pr,
            false => crate::pr::restart(&pr),
        };
        self.snooze(session, i64::MAX, cx);
        let next = wai_settings::PullRequest {
            until_checks: true,
            ..pr
        };
        self.set_pr(session, Some(next), cx);
    }

    /// Custom…: a dialog with one date-and-time field (tomorrow 9:00 to start); Snooze applies
    /// the moment once it is a minute ahead, Cancel and Escape change nothing.
    pub(crate) fn custom_snooze(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = chrono::Local::now();
        let start = lifecycle::preset_until(lifecycle::Preset::Tomorrow, now)
            .unwrap_or(now + chrono::Duration::days(1));
        self.custom_snooze_from(session, start, window, cx);
    }

    /// `custom_snooze` starting the field at `start`.
    fn custom_snooze_from(
        &mut self,
        session: &Entity<ChatSession>,
        start: chrono::DateTime<chrono::Local>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::component::Disableable as _;
        use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
        use gpui_kit::component::time_field::TimePrecision;
        let picker =
            cx.new(|cx| DatePickerState::new(window, cx).time_precision(TimePrecision::Minute));
        picker.update(cx, |p, cx| p.set_date_time(start.naive_local(), window, cx));
        // The field changing redraws the dialog, so Snooze follows the moment.
        window
            .observe(&picker, cx, |_, window, _| window.refresh())
            .detach();
        let (this, session) = (cx.entity().downgrade(), session.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let moment = picker
                .read(cx)
                .date_time()
                .start()
                .and_then(|t| t.and_local_timezone(chrono::Local).single());
            let ok = moment.is_some_and(|at| lifecycle::custom_ok(at, chrono::Local::now()));
            let shown = moment.map_or(String::new(), |at| at.format("%Y-%m-%d %H:%M").to_string());
            let field = div()
                .id("custom-snooze-moment")
                .aria_label(shown)
                .test_support()
                .w_full()
                .child(DatePicker::new(&picker));
            let (this, session) = (this.clone(), session.clone());
            let snooze = campo::primary(
                Button::new("custom-snooze-apply")
                    .label("Snooze")
                    .disabled(!ok)
                    .on_click(move |_, window, cx| {
                        let Some(at) = moment else { return };
                        window.close_dialog(cx);
                        this.update(cx, |this, cx| this.snooze(&session, at.timestamp(), cx))
                            .ok();
                    }),
                cx,
            );
            let cancel = campo::flat(
                campo::button(
                    Button::new("custom-snooze-cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                    cx,
                ),
                cx,
            );
            let heading = div()
                .id("custom-snooze-title")
                .aria_label("Snooze until")
                .test_support()
                .child("Snooze until");
            campo::alert(dialog, Lucide::Clock, heading, field, cx)
                .footer(campo::alert_actions([snooze, cancel], cx))
        });
    }

    /// Makes `session` active again.
    pub(crate) fn wake(&mut self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx));
        let ended = session.read(cx).pr.clone().filter(|p| p.until_checks);
        if let Some(pr) = ended {
            let next = wai_settings::PullRequest {
                until_checks: false,
                ..pr
            };
            self.set_pr(session, Some(next), cx);
        }
    }

    /// Wakes every session whose snooze time has passed.
    fn wake_due(&mut self, cx: &mut Context<Self>) {
        let now = unix_now();
        let due: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| {
                matches!(s.read(cx).model.lifecycle, Lifecycle::Snoozed { until, .. } if until <= now)
            })
            .cloned()
            .collect();
        for session in due {
            self.wake(&session, cx);
        }
    }

    /// Done says the session is finished for now: not while it works or waits on an answer.
    pub(crate) fn can_be_done(session: &ChatSession) -> bool {
        !matches!(
            session.model.state,
            TurnState::Working | TurnState::NeedsYou
        )
    }

    /// Puts `session` in Done and offers Undo in a toast, which restores the lifecycle it had
    /// unless that changed again since.
    pub(crate) fn mark_done(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (before, title) = {
            let s = session.read(cx);
            (s.model.lifecycle, sidebar::session_title(s).to_string())
        };
        session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
        let rev = session.read(cx).model.lifecycle_rev;
        let session = session.downgrade();
        let ok = Palette::global(cx).ok;
        let heading = format!("Marked as done: {title}");
        let notice = Notification::new()
            .icon(Icon::new(Lucide::CircleCheck).text_color(ok))
            .rounded(px(16.))
            .content(move |_notice, _, cx| {
                let (session, notice) = (session.clone(), cx.entity());
                let heading = heading.clone();
                let note = "A new message makes it active again.";
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .id("undo-heading")
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .aria_label(heading.clone())
                            .test_support()
                            .child(heading),
                    )
                    .child(
                        div()
                            .id("undo-note")
                            .text_sm()
                            .aria_label(note)
                            .test_support()
                            .child(note),
                    )
                    .child(h_flex().pt(px(8.)).child(
                        campo::button(Button::new("undo").label("Undo").small(), cx).on_click(
                            move |_, window, cx| {
                                session
                                    .update(cx, |s, cx| {
                                        if s.model.lifecycle_rev == rev {
                                            s.set_lifecycle(before, cx);
                                        }
                                    })
                                    .ok();
                                notice.update(cx, |n, cx| n.dismiss(window, cx));
                            },
                        ),
                    ))
                    .into_any_element()
            });
        window.push_notification(notice, cx);
    }

    /// ⌘E: the focused pane's session goes to Done, or from Done back to Active; one that works
    /// or waits on the user stays as it is.
    fn toggle_done(&mut self, _: &ToggleDone, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.panes[self.focused_pane].session().cloned() else {
            return;
        };
        let (lifecycle, can) = {
            let s = session.read(cx);
            (s.model.lifecycle, Self::can_be_done(s))
        };
        match lifecycle {
            Lifecycle::Done => session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx)),
            _ if can => self.mark_done(&session, window, cx),
            _ => {}
        }
    }

    /// ⌘⇧B: hides the focused browser, or the focused session's; else shows that session's
    /// browser (made on first use) in an empty pane, a new one to the right, or at `MAX_PANES`
    /// the next pane that is not the editor's (its tabs would go). The page stays open hidden.
    /// Where it would get less than `BROWSER_MIN` it takes the session's pane as a second tab,
    /// and ⌘⇧B then switches between the two.
    pub(crate) fn toggle_browser(
        &mut self,
        _: &ToggleBrowser,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.focused_pane;
        if matches!(self.panes[focused], Pane::Browser(_)) {
            return self.close_pane(focused, window, cx);
        }
        let Some(session) = self.panes[focused].session().cloned() else {
            return;
        };
        if let Some(shown) = self.stacked.get(&session.entity_id()).copied() {
            return self.show_stacked(focused, !shown, window, cx);
        }
        if let Some(ix) = self.browser_pane_of(&session) {
            return self.close_pane(ix, window, cx);
        }
        if !self.browser_fits(focused) {
            self.browser_of(&session, window, cx);
            self.stacked.insert(session.entity_id(), true);
            return self.focus_pane(focused, window, cx);
        }
        let ix = self.show_browser(&session, focused, window, cx);
        self.focus_pane(ix, window, cx);
    }

    /// ⌘⌥R: closes Review when it is open, else opens it.
    pub(crate) fn toggle_review(
        &mut self,
        _: &ToggleReview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.review_pane() {
            Some(ix) => self.close_pane(ix, window, cx),
            None => {
                self.open_review(window, cx);
            }
        }
    }

    /// The Review pane, if one is open.
    pub(crate) fn review(&self) -> Option<&Entity<crate::review::ReviewPane>> {
        self.panes.iter().find_map(|pane| match pane {
            Pane::Review(review) => Some(review),
            _ => None,
        })
    }

    fn review_pane(&self) -> Option<usize> {
        (self.panes.iter()).position(|pane| matches!(pane, Pane::Review(_)))
    }

    /// The Review pane, made on first use in the first empty pane, else a new one to the right
    /// while there are fewer than `MAX_PANES`, else the last pane that is not focused (and is not
    /// the editor's, whose tabs would go). The focus stays where it was.
    pub(crate) fn open_review(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::review::ReviewPane> {
        if let Some(review) = self.review() {
            return review.clone();
        }
        let session = self.reviewed_session();
        let review = cx.new(|cx| ReviewPane::new(session, window, cx));
        cx.subscribe_in(
            &review,
            window,
            |this, review, event: &ReviewEvent, window, cx| {
                let ix =
                    (this.panes.iter()).position(|p| matches!(p, Pane::Review(r) if r == review));
                match (event, ix) {
                    (ReviewEvent::Close, Some(ix)) => this.close_pane(ix, window, cx),
                    (ReviewEvent::OpenFile { path, line }, _) => {
                        this.open_file(path.clone(), Some(*line), window, cx)
                    }
                    (ReviewEvent::Discard, _) => {
                        let Some(session) = review.read(cx).session().cloned() else {
                            return;
                        };
                        let n = session.read(cx).review_comments.len();
                        this.confirm(
                            crate::review::diff::discard_question(n),
                            "They are deleted and not sent.",
                            "Discard",
                            move |_, _, cx| {
                                session.update(cx, |s, cx| s.set_comments(Vec::new(), cx))
                            },
                            window,
                            cx,
                        )
                    }
                    _ => {}
                }
            },
        )
        .detach();
        let (len, focused) = (self.panes.len(), self.focused_pane);
        let empty = (self.panes.iter()).position(|p| matches!(p, Pane::Empty(_)));
        let ix = empty.unwrap_or_else(|| {
            if len < MAX_PANES {
                self.panes.push(Pane::Empty(None));
                len
            } else {
                (0..len)
                    .rev()
                    .find(|&ix| ix != focused && !matches!(self.panes[ix], Pane::Editor(_)))
                    .unwrap_or(len - 1)
            }
        });
        self.panes[ix] = Pane::Review(review.clone());
        cx.notify();
        review
    }

    /// Review on its Uncommitted tab with `file` at the top (SC-21).
    pub(crate) fn open_review_at(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let review = self.open_review(window, cx);
        review.update(cx, |r, cx| {
            r.show(crate::review::diff::Tab::Uncommitted, file, cx)
        });
    }

    /// ⌥⌘I: the DevTools of the focused browser, or of the focused session's shown browser.
    fn toggle_devtools(&mut self, _: &ToggleDevTools, window: &mut Window, cx: &mut Context<Self>) {
        let browser = match &self.panes[self.focused_pane] {
            Pane::Browser(browser) => Some(browser.clone()),
            pane => (pane.session())
                .and_then(|s| self.browser_pane_of(s))
                .and_then(|ix| match &self.panes[ix] {
                    Pane::Browser(browser) => Some(browser.clone()),
                    _ => None,
                })
                .or_else(|| self.stacked_browser(self.focused_pane).cloned()),
        };
        if let Some(browser) = browser {
            browser.update(cx, |b, cx| b.toggle_devtools(window, cx));
        }
    }

    /// Puts `session`'s browser (made on first use) in a pane beside pane `beside`: an empty one,
    /// a new one to the right, or at `MAX_PANES` the next that is neither the focused pane nor
    /// the editor's. Returns its pane.
    fn show_browser(
        &mut self,
        session: &Entity<ChatSession>,
        beside: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let browser = self.browser_of(session, window, cx);
        let (len, focused) = (self.panes.len(), self.focused_pane);
        let empty = (self.panes.iter().enumerate())
            .position(|(ix, p)| ix != beside && matches!(p, Pane::Empty(_)));
        let ix = empty.unwrap_or_else(|| {
            if len < MAX_PANES {
                self.panes.push(Pane::Empty(None));
                len
            } else {
                (1..len)
                    .map(|step| (beside + step) % len)
                    .find(|&ix| ix != focused && !matches!(self.panes[ix], Pane::Editor(_)))
                    .unwrap_or((beside + 1) % len)
            }
        });
        self.panes[ix] = Pane::Browser(browser);
        cx.notify();
        ix
    }

    /// `session`'s browser, made on first use (the page lives while it is hidden).
    fn browser_of(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserPane> {
        self.browser_hidden.remove(&session.entity_id());
        (self.browsers.entry(session.entity_id()))
            .or_insert_with(|| cx.new(|cx| BrowserPane::new(session.downgrade(), window, cx)))
            .clone()
    }

    /// The proxy asks for `token`'s page: its session's browser, made if needed and shown beside
    /// the session when the session is in a pane (a session in no pane takes none), gives CEF's debug port and the page's target id once CEF knows them.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn resolve_browser(
        &mut self,
        token: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<(u16, String)>, String> {
        let session = (self.sessions.iter())
            .find(|s| s.read(cx).browser_token == token)
            .cloned()
            .ok_or_else(|| "No session has this token".to_string())?;
        self.reveal_browser(&session, false, window, cx);
        let browser = self.browsers[&session.entity_id()].clone();
        if let Some(why) = browser.read(cx).unavailable() {
            return Err(why.to_string());
        }
        let upstream = browser.read(cx).upstream(cx);
        if upstream.is_some() {
            browser.update(cx, |b, cx| {
                if b.agent == AgentState::Away {
                    b.agent = AgentState::Driving;
                    cx.notify();
                }
            });
        }
        Ok(upstream)
    }

    /// `session`'s browser, made if needed and shown beside the session when the session is in
    /// a pane (a session in no pane takes none). Too narrow beside it, the page takes a tab in
    /// the session's pane, in front when `front`.
    fn reveal_browser(
        &mut self,
        session: &Entity<ChatSession>,
        front: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = session.entity_id();
        let pane = (self.panes.iter()).position(|p| p.session() == Some(session));
        if self.browser_pane_of(session).is_some() {
            return;
        }
        if self.stacked.contains_key(&id) {
            if let Some(ix) = pane.filter(|_| front) {
                self.show_stacked(ix, true, window, cx);
            }
            return;
        }
        match pane {
            Some(beside) if self.browser_fits(beside) => {
                _ = self.show_browser(session, beside, window, cx)
            }
            // Too narrow beside it: the page waits in a tab, the chat it works in stays.
            Some(ix) => {
                self.browser_of(session, window, cx);
                self.stacked.insert(id, false);
                match front {
                    true => self.show_stacked(ix, true, window, cx),
                    false => cx.notify(),
                }
            }
            None => _ = self.browser_of(session, window, cx),
        }
    }

    /// Starts the server `BROWSER` calls from agents and terminals reach (links.rs), before
    /// they start. Without the browser in the build, links keep to the system browser.
    pub fn serve_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::browser::BUILT {
            return;
        }
        let (addr, links) = match crate::links::serve(crate::browser::token()) {
            Ok(served) => served,
            Err(e) => return eprintln!("wai: links cannot reach wai's browser: {e}"),
        };
        cx.set_global(crate::links::Links {
            addr,
            on: self.settings.browser.open_links,
            workspace: cx.entity().downgrade(),
            window: window.window_handle(),
        });
        cx.spawn(async move |this, cx| {
            while let Ok(url) = links.recv().await {
                if (this.update(cx, |_, cx| crate::links::open(url, cx))).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A link opened in wai: in the focused session's page, shown beside it. False when no page
    /// can take it.
    pub(crate) fn open_link(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let session = match &self.panes[self.focused_pane] {
            Pane::Browser(browser) => browser.read(cx).session.upgrade(),
            pane => pane.session().cloned(),
        };
        let Some(session) = session else {
            return false;
        };
        let browser = self.browser_of(&session, window, cx);
        if browser.read(cx).unavailable().is_some() {
            return false;
        }
        browser.update(cx, |b, cx| b.open(url, cx));
        // Settings and the extensions page cover the panes.
        self.close_settings(window, cx);
        self.leave_wide(cx);
        self.reveal_browser(&session, true, window, cx);
        true
    }

    /// `token`'s agent disconnected from its page.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn agent_left(&mut self, token: &str, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser_of_token(token, cx) {
            browser.update(cx, |b, cx| b.agent_left(cx));
        }
    }

    /// `token`'s agent moved its mouse on its page.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn agent_mouse(&mut self, token: &str, event: AgentMouse, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser_of_token(token, cx) {
            browser.update(cx, |b, cx| b.agent_mouse(event, cx));
        }
    }

    fn browser_of_token(&self, token: &str, cx: &App) -> Option<Entity<BrowserPane>> {
        let session = (self.sessions.iter()).find(|s| s.read(cx).browser_token == token)?;
        self.browsers.get(&session.entity_id()).cloned()
    }

    /// Starts the agents' browser proxy (`browser` builds) and answers its connections.
    pub fn serve_browser(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        #[cfg(browser)]
        {
            let (window, cx) = (_window, _cx);
            let (proxy, events) = match wai_browser::Proxy::start() {
                Ok(started) => started,
                Err(e) => return eprintln!("wai: the browser proxy cannot start: {e}"),
            };
            cx.set_global(crate::browser::BrowserProxy(proxy));
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(event) = events.recv().await {
                    let routed =
                        this.update_in(cx, |this, window, cx| this.on_proxy(event, window, cx));
                    if routed.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    #[cfg(browser)]
    fn on_proxy(
        &mut self,
        event: wai_browser::ProxyEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use wai_browser::{Pointer, ProxyEvent, Upstream};
        let (token, reply) = match event {
            ProxyEvent::Connect { token, reply } => (token, reply),
            ProxyEvent::Closed { token } => return self.agent_left(&token, cx),
            ProxyEvent::Pointer { token, pointer } => {
                let event = match pointer {
                    Pointer::Move { x, y } => AgentMouse::Move(point(px(x), px(y))),
                    Pointer::Ring {
                        x,
                        y,
                        width,
                        height,
                    } => AgentMouse::Ring(Bounds::new(
                        point(px(x), px(y)),
                        size(px(width), px(height)),
                    )),
                };
                return self.agent_mouse(&token, event, cx);
            }
        };
        // CEF may still be starting, and the page tells its target id a moment later.
        cx.spawn_in(window, async move |this, cx| {
            for _ in 0..200 {
                let found = this.update_in(cx, |this, window, cx| {
                    this.resolve_browser(&token, window, cx)
                });
                let answer = match found {
                    Ok(Ok(None)) => None,
                    Ok(Ok(Some((debug_port, target)))) => Some(Ok(Upstream { debug_port, target })),
                    Ok(Err(why)) => Some(Err(why)),
                    Err(_) => return,
                };
                if let Some(answer) = answer {
                    let _ = reply.send(answer);
                    return;
                }
                (cx.background_executor())
                    .timer(std::time::Duration::from_millis(50))
                    .await;
            }
            let _ = reply.send(Err("The page did not start".into()));
        })
        .detach();
    }

    /// The pane showing `session`'s browser.
    fn browser_pane_of(&self, session: &Entity<ChatSession>) -> Option<usize> {
        let browser = self.browsers.get(&session.entity_id())?;
        (self.panes.iter()).position(|p| matches!(p, Pane::Browser(b) if b == browser))
    }

    /// Whether ⌘⇧B would hide a browser: the focused pane is one, shows one in its session's
    /// place, or shows a session whose browser is in a pane.
    pub(crate) fn browser_shown(&self) -> bool {
        match &self.panes[self.focused_pane] {
            Pane::Browser(_) => true,
            Pane::Session(session) => {
                self.browser_pane_of(session).is_some()
                    || self.stacked_browser(self.focused_pane).is_some()
            }
            _ => false,
        }
    }

    /// Whether a browser beside pane `beside` would get `BROWSER_MIN` (a split's panes start
    /// equal). Before the first draw the width is unknown, and it fits.
    pub(crate) fn browser_fits(&self, beside: usize) -> bool {
        let width = f32::from(self.panes_width.get());
        let empty = (self.panes.iter().enumerate())
            .any(|(ix, p)| ix != beside && matches!(p, Pane::Empty(_)));
        let count = self.panes.len() + usize::from(!empty && self.panes.len() < MAX_PANES);
        width == 0. || width / count as f32 >= BROWSER_MIN
    }

    /// The browser pane `ix` shows in its session's place.
    fn stacked_browser(&self, ix: usize) -> Option<&Entity<BrowserPane>> {
        let id = self.panes.get(ix)?.session()?.entity_id();
        self.stacked.get(&id).copied().filter(|shown| *shown)?;
        self.browsers.get(&id)
    }

    /// Shows the page's tab (`browser`) or the session's in pane `ix`, when they share it.
    fn show_stacked(
        &mut self,
        ix: usize,
        browser: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = (self.panes.get(ix).and_then(Pane::session)).map(|s| s.entity_id()) else {
            return;
        };
        if let Some(shown) = self.stacked.get_mut(&id) {
            *shown = browser;
            self.focus_pane(ix, window, cx);
        }
    }

    /// Drops the page's tab from pane `ix`: the session has it alone again (the page stays open).
    fn unstack(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = (self.panes.get(ix).and_then(Pane::session)).map(|s| s.entity_id())
            && self.stacked.remove(&id).is_some()
        {
            self.browser_hidden.insert(id);
            match ix == self.focused_pane {
                true => self.focus_pane(ix, window, cx),
                false => cx.notify(),
            }
        }
    }

    /// Takes pane `ix` off the screen. A session in it stays open, in the sidebar; a "Preparing…"
    /// one still opens there. R20: in an editor pane it closes the
    /// active tab instead (the pane goes with the last one). R87: a pane's × runs it on its own
    /// pane, focused or not.
    pub(crate) fn close_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.panes[..], [Pane::Empty(_)]) {
            return self.close_main(window, cx);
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

    /// Frees session `id` in its agent, when the agent can.
    pub(crate) fn close_in_agent(&mut self, agent: String, id: String, cx: &mut Context<Self>) {
        let closable = matches!(
            self.registry.read(cx).status(&agent),
            Some(AgentStatus::Ready(caps)) if caps.close
        );
        if closable && let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) {
            cx.background_spawn(async move {
                if let Err(e) = handle.close_session(id).await {
                    eprintln!("could not close the {agent} session: {e}");
                }
            })
            .detach();
        }
    }

    /// An Open row's ×: drops `session` from the open list and from its pane, if one shows it
    /// (the agent keeps it in its history).
    pub(crate) fn end_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        session.update(cx, |s, cx| s.take_terminal(cx));
        session.read(cx).stop();
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        self.ended.insert(id.clone(), std::time::Instant::now());
        self.close_in_agent(agent, id, cx);
        self.sessions.retain(|s| s != session);
        self.sync_review(cx);
        self.hidden.remove(&session.entity_id());
        self.opened.remove(&session.entity_id());
        self.stacked.remove(&session.entity_id());
        self.ungroup(&session.read(cx).id);
        self.sync_agents(cx);
        if let Some(browser) = self.browsers.remove(&session.entity_id())
            && let Some(ix) =
                (self.panes.iter()).position(|p| matches!(p, Pane::Browser(b) if *b == browser))
        {
            self.drop_pane(ix, window, cx);
        }
        match self.panes.iter().position(|p| p.session() == Some(session)) {
            Some(ix) => self.drop_pane(ix, window, cx),
            None => {
                self.save_state(cx);
                cx.notify();
            }
        }
    }

    /// Resumes `session` in Claude Code in a terminal in the chat's place, after asking when its
    /// turn is still going.
    pub(crate) fn continue_in_terminal(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let busy = session.read(cx).busy();
        let session = session.clone();
        let run = move |w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            w.switch_to_terminal(&session, window, cx)
        };
        if busy {
            self.confirm(
                "This session is still working".into(),
                "Ending it stops its turn. End it anyway?",
                "Continue in terminal",
                run,
                window,
                cx,
            )
        } else {
            run(self, window, cx)
        }
    }

    /// Closes `session`'s chat in the agent, as `end_session` does, and shows Claude Code on it
    /// in the same pane: the session stays open.
    fn switch_to_terminal(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Already there: a second terminal would kill the running Claude.
        if session.read(cx).in_terminal() {
            return;
        }
        session.read(cx).stop();
        let (agent, id) = {
            let s = session.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        self.ended.insert(id.clone(), std::time::Instant::now());
        self.close_in_agent(agent, id, cx);
        let shell = self.shell.clone();
        session.update(cx, |s, cx| s.open_terminal(shell, true, cx));
        self.save_state(cx);
        if self.panes.get(self.focused_pane).and_then(Pane::session) == Some(session) {
            self.focus_pane(self.focused_pane, window, cx);
        }
        cx.notify();
    }

    /// Ends `session`'s terminal, which ends its Claude Code (the shell's hangup reaches it), and
    /// loads the conversation in its chat once no `claude` process names it: two writers fork it.
    // ponytail: no question when Claude is mid-turn in the terminal (the pty can't tell idle
    // from working); read its title spinner if a lost turn ever bites.
    pub(crate) fn continue_in_chat(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !session.update(cx, |s, cx| s.take_terminal(cx)) {
            return;
        }
        let id = session.read(cx).id.clone();
        let session = session.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            // Up to 3 s; a Claude that outlives it is left to the chat's own load.
            for _ in 0..30 {
                let id = id.clone();
                let alive = cx
                    .background_spawn(async move {
                        crate::elsewhere::named_by(&crate::elsewhere::processes(), &id)
                    })
                    .await;
                if !alive {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
            }
            this.update_in(cx, |w, window, cx| {
                // Closed, or back in the terminal, while it waited: nothing to load.
                let session = session.upgrade().filter(|s| w.sessions.contains(s));
                if let Some(session) = session.filter(|s| !s.read(cx).in_terminal()) {
                    session.update(cx, |s, cx| s.load(false, window, cx));
                    w.save_state(cx);
                }
            })
            .ok();
        })
        .detach();
        self.save_state(cx);
    }

    /// A `new_session` of `agent` returned (`id`: the session it started): the events that came
    /// for that session before. None are kept once no session of the agent is starting.
    pub(crate) fn landed(&mut self, agent: &str, id: Option<&str>) -> Vec<SessionEvent> {
        let early = id.and_then(|id| self.early.remove(&(agent.into(), id.into())));
        let starting = self.starting.entry(agent.into()).or_default();
        *starting = starting.saturating_sub(1);
        if *starting == 0 {
            self.early.retain(|(a, _), _| a != agent);
        }
        early.unwrap_or_default()
    }

    /// Removes pane `ix` (empties it when it is the only one) and focuses its neighbour. A lone
    /// pane that empties shows, even in a closed main area: closing that is the empty pane's ×.
    fn drop_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.len() > 1 {
            self.panes.remove(ix);
        } else {
            self.panes[ix] = Pane::Empty(None);
            self.main_closed = false;
        }
        self.focus_pane(ix.min(self.panes.len() - 1), window, cx);
        self.save_state(cx);
    }

    /// The lone empty pane's ×: the main area goes, its terminal with it (the shells keep
    /// running), and the sidebar, shown, takes its width until something opens in a pane.
    fn close_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panes[0] = Pane::Empty(None);
        self.main_closed = true;
        self.sidebar_hidden = false;
        self.terminal_visible = false;
        self.focus_pane(0, window, cx);
        self.save_state(cx);
    }

    /// The prompt panels (API 1.6) go to the focused pane's session or draft, the first of each
    /// location in the extensions' order; extensions hear which session that is. The global
    /// changes only when they do: the sessions' prompt boxes read it.
    /// Toasts sit at the bottom right above the status bar (the mockup's `.toasts`). Over a
    /// session or a draft that is where the prompt box and its send button are. Beside the
    /// inspector the toasts narrow to its (empty) column; with no inspector they go to the top
    /// right, under the toolbar.
    fn place_toasts(&self, cx: &mut Context<Self>) {
        use gpui_kit::Anchor;
        let composer = !self.extensions_open
            && matches!(
                self.panes.get(self.focused_pane),
                Some(Pane::Session(_) | Pane::Draft(_))
            );
        let inspector = self.agents_right && !self.agents_collapsed;
        let want = match (composer, inspector) {
            (true, false) => Anchor::TopRight,
            _ => Anchor::BottomRight,
        };
        let width = px(340.);
        let now = &cx.theme().notification;
        if now.placement != want || now.width != width {
            gpui_kit::component::Theme::update(cx, |theme| {
                theme.notification.placement = want;
                theme.notification.width = width;
            });
        }
    }

    fn sync_prompt_slots(&mut self, cx: &mut Context<Self>) {
        let pane = (self.main_shown(cx))
            .then(|| self.panes.get(self.focused_pane))
            .flatten();
        let owner = pane.and_then(|pane| match pane {
            Pane::Session(session) => Some(session.entity_id()),
            Pane::Draft(draft) => Some(draft.entity_id()),
            _ => None,
        });
        let focused = pane.and_then(Pane::session).map(|session| {
            let session = session.read(cx);
            (session.agent.clone(), session.id.clone())
        });
        let host = self.ext_host.read(cx);
        let slot = |location, width: u16| {
            host.panel_at(location).map(|p| PromptSlot {
                view: p.view.clone(),
                frame: p.frame,
                width: px(f32::from(
                    p.width
                        .unwrap_or(width)
                        .clamp(*PROMPT_WIDTH.start(), *PROMPT_WIDTH.end()),
                )),
            })
        };
        let slots = PromptSlots {
            owner,
            inside: slot(PanelLocation::Prompt, 160),
            side: slot(PanelLocation::PromptSide, 200),
        };
        let (agent, session) = focused.unzip();
        host.focus(agent, session);
        if self.prompt_slots != slots {
            let owner_changed = self.prompt_slots.owner != slots.owner;
            self.prompt_slots = slots.clone();
            cx.set_global(slots);
            if owner_changed {
                let typed = match pane {
                    Some(Pane::Session(session)) => session.read(cx).prompt_typed(cx),
                    Some(Pane::Draft(draft)) => draft.read(cx).prompt_typed(cx),
                    _ => false,
                };
                if cx.try_global::<PromptTyping>().copied().unwrap_or_default()
                    != PromptTyping(typed)
                {
                    cx.set_global(PromptTyping(typed));
                }
            }
        }
    }

    /// Whether the main area (panes and terminal) is drawn: not while it is closed with only the
    /// empty pane, nor while the sidebar shows a wide panel.
    pub(crate) fn main_shown(&self, cx: &App) -> bool {
        !(self.main_closed && matches!(self.panes[..], [Pane::Empty(None)])) && !self.wide_shown(cx)
    }

    /// Whether the sidebar shows a wide panel, which takes the main area's place.
    pub(crate) fn wide_shown(&self, cx: &App) -> bool {
        !self.sidebar_hidden && self.wide_tab(self.sidebar_tab, cx)
    }

    fn wide_tab(&self, tab: SidebarTab, cx: &App) -> bool {
        (self.ext_host.read(cx).panels().iter())
            .any(|p| p.wide && tab == SidebarTab::Panel(p.view.entity_id()))
    }

    /// Something opens in the main area (a session, a main panel, a file, the terminal): a wide
    /// panel gives way to the Sessions tab.
    pub(crate) fn leave_wide(&mut self, cx: &App) {
        self.extensions_open = false;
        if self.wide_shown(cx) {
            self.sidebar_tab = SidebarTab::Sessions;
        }
    }

    fn dirty_tabs(&self, cx: &App) -> Vec<Entity<FileEditor>> {
        let tabs = self.panes.iter().flat_map(|pane| match pane {
            Pane::Editor(pane) => pane.read(cx).tabs.clone(),
            _ => Vec::new(),
        });
        tabs.filter(|tab| tab.read(cx).dirty).collect()
    }

    /// Quits, closes the window or opens another project (R28, R29): at once when no tab holds
    /// unsaved edits, else after asking "Save all / Discard / Cancel". Save all stops, and
    /// everything stays, at the first save that fails.
    pub(crate) fn leave(&mut self, then: Leave, window: &mut Window, cx: &mut Context<Self>) {
        // R41: opening the folder already open changes nothing.
        if let Leave::Open(project) = &then
            && canonical(project) == self.project
        {
            return;
        }
        let dirty = self.dirty_tabs(cx);
        if dirty.is_empty() {
            return self.proceed(then, window, cx);
        }
        let title = match dirty.len() {
            1 => format!("Save changes to {}?", dirty[0].read(cx).name()),
            n => format!("Save changes to {n} files?"),
        };
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let answer = |save: bool| {
                let (this, then, dirty) = (this.clone(), then.clone(), dirty.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    let saved =
                        |tab: &Entity<FileEditor>| tab.update(cx, |t, cx| t.save(window, cx));
                    if save && !dirty.iter().all(saved) {
                        return;
                    }
                    if !save {
                        dirty
                            .iter()
                            .for_each(|tab| tab.update(cx, |t, _| t.discard()));
                    }
                    this.update(cx, |this, cx| this.proceed(then.clone(), window, cx))
                        .ok();
                }
            };
            let actions = [
                campo::primary(
                    Button::new("save-all")
                        .label("Save all")
                        .on_click(answer(true)),
                    cx,
                ),
                campo::button(
                    Button::new("discard")
                        .label("Discard")
                        .on_click(answer(false)),
                    cx,
                ),
                campo::button(
                    Button::new("cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                    cx,
                ),
            ];
            let body = "Your changes are lost if you don't save them.";
            campo::alert(dialog, Lucide::Save, title.clone(), body, cx)
                .footer(campo::alert_actions(actions, cx))
        });
    }

    fn proceed(&mut self, then: Leave, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.busy_sessions(cx);
        match then {
            Leave::Open(project) => self.set_project(project, window, cx),
            Leave::Quit if busy == 0 => cx.quit(),
            Leave::Close if busy == 0 => window.remove_window(),
            Leave::Quit => self.confirm(
                still_working(busy),
                "Quitting ends their turns. End them anyway?",
                "Quit anyway",
                |_, _, cx| cx.quit(),
                window,
                cx,
            ),
            Leave::Close => self.confirm(
                still_working(busy),
                "Closing the window ends their turns. End them anyway?",
                "Close anyway",
                |_, window, _| window.remove_window(),
                window,
                cx,
            ),
            Leave::Update if busy == 0 => self.install_update(window, cx),
            Leave::Update => self.confirm(
                still_working(busy),
                "Restarting ends their turns. End them anyway?",
                "Restart anyway",
                |this, window, cx| this.install_update(window, cx),
                window,
                cx,
            ),
        }
    }

    /// Stores the update status and shows it in an open Settings.
    pub(crate) fn set_update(&mut self, status: UpdateStatus, cx: &mut Context<Self>) {
        self.update = status;
        self.sync_settings_view(cx);
    }

    /// Looks for a newer wai and, when this copy can install it, stages it (see `update::run`),
    /// off the main thread. On launch a result worth acting on is a notice and a failure only a
    /// log line; from Settings everything shows in its status row and nothing pops up.
    pub(crate) fn check_updates(
        &mut self,
        from_launch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.update == UpdateStatus::Checking {
            return;
        }
        // Checking is off: nothing runs, not even the blocker's probe file.
        if from_launch && !self.settings.updates.check {
            return;
        }
        let mut settings = self.settings.updates.clone();
        // ponytail: "Check now" is an explicit ask, so it ignores the automatic-updates switch.
        settings.check |= !from_launch;
        if settings.check {
            self.check_adapter(cx);
        }
        if !from_launch {
            self.update_blocker = update::blocker();
        }
        self.set_update(UpdateStatus::Checking, cx);
        let found = cx.background_spawn(async move { update::check_and_stage(&settings) });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| {
                this.checked(found, from_launch, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Asks npm, once per distinct package, whether a newer adapter than the pinned one exists.
    /// Independent of the wai update status; a failure is only logged.
    fn check_adapter(&mut self, cx: &mut Context<Self>) {
        let mut pinned = std::collections::BTreeMap::new();
        for id in self.registry.read(cx).names() {
            let command = self.registry.read(cx).command(&id).map(str::to_string);
            if let Some((pkg, version)) = command.as_deref().and_then(update::adapter::pinned) {
                pinned.entry(pkg).or_insert(version);
            }
        }
        for (pkg, version) in pinned {
            let task = {
                let pkg = pkg.clone();
                cx.background_spawn(async move { update::adapter::run(&pkg, &version) })
            };
            cx.spawn(async move |this, cx| {
                let latest = task.await;
                this.update(cx, |this, cx| {
                    let latest = latest.unwrap_or_else(|e| {
                        eprintln!("wai: adapter version check failed: {}", update::logged(&e));
                        None
                    });
                    this.registry
                        .update(cx, |registry, _| registry.set_latest(pkg, latest));
                    this.sync_settings_view(cx);
                })
                .ok();
            })
            .detach();
        }
    }

    fn checked(
        &mut self,
        found: anyhow::Result<Outcome>,
        from_launch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let status = match found {
            Ok(Outcome::Off) if from_launch => UpdateStatus::Idle,
            Ok(Outcome::Off) => {
                UpdateStatus::Failed("Set a repository to check for updates.".into())
            }
            Ok(Outcome::UpToDate) => UpdateStatus::UpToDate,
            Ok(Outcome::Available { release, why }) => UpdateStatus::Available { release, why },
            Ok(Outcome::Ready(staged)) => UpdateStatus::Ready(staged),
            Err(e) => {
                if from_launch {
                    eprintln!("wai: update check failed: {}", update::logged(&e));
                }
                UpdateStatus::Failed(update::logged(&e))
            }
        };
        if from_launch {
            self.announce_update(&status, window, cx);
        }
        self.set_update(status, cx);
    }

    /// The launch notice: Restart now for a staged build, Open release page for one this copy
    /// will not install.
    fn announce_update(&self, status: &UpdateStatus, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let notice = match status {
            UpdateStatus::Ready(staged) => campo::toast::info(staged.text(), cx)
                .autohide(false)
                .below(move |_, _, cx| {
                    let (this, notice) = (this.clone(), cx.entity());
                    Button::new("update-restart").label("Restart now").on_click(
                        move |_, window, cx| {
                            notice.update(cx, |n, cx| n.dismiss(window, cx));
                            this.update(cx, |w, cx| w.leave(Leave::Update, window, cx))
                                .ok();
                        },
                    )
                }),
            UpdateStatus::Available { release, .. } => {
                let page = release.page.clone();
                campo::toast::info(release.text(), cx).below(move |_, _, cx| {
                    let (page, notice) = (page.clone(), cx.entity());
                    Button::new("update-open")
                        .label("Open release page")
                        .on_click(move |_, window, cx| {
                            cx.open_url(&page);
                            notice.update(cx, |n, cx| n.dismiss(window, cx));
                        })
                })
            }
            _ => return,
        };
        window.push_notification(notice, cx);
    }

    /// Installs the staged update and quits so it starts; any failure leaves wai open.
    pub(crate) fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let UpdateStatus::Ready(staged) = self.update.clone() else {
            return;
        };
        match update::install(&staged) {
            Ok(()) => cx.quit(),
            Err(e) => {
                let message = format!("{e:#}");
                window.push_notification(campo::toast::fail(message.clone(), cx), cx);
                self.set_update(UpdateStatus::Failed(message), cx);
            }
        }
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
        // Confirm takes the focus once, when the dialog opens.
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
            let confirm = campo::flat(campo::danger(Button::new("confirm").label(confirm), cx), cx)
                .track_focus(&focus)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    this.update(cx, |this, cx| then(this, window, cx)).ok();
                });
            let cancel = campo::flat(
                campo::button(
                    Button::new("cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                    cx,
                ),
                cx,
            );
            let body = div()
                .id("confirm-body")
                .aria_label(body.clone())
                .test_support()
                .child(body.clone());
            campo::alert(dialog, icon, heading, body, cx)
                .footer(campo::alert_actions([confirm, cancel], cx))
        });
    }

    /// An Open row's ×: ends `session`, after asking when its turn is still going.
    pub(crate) fn close_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !session.read(cx).busy() {
            return self.archive_session(session, window, cx);
        }
        let session = session.clone();
        self.confirm(
            "This session is still working".into(),
            "Archiving it stops its turn. Archive it anyway?",
            "Archive",
            move |this, window, cx| this.archive_session(&session, window, cx),
            window,
            cx,
        );
    }

    /// Ends `session` (it leaves at once); as the last open one in its linked worktree, the
    /// project's `on_archive` runs there in the background, then `remove_on_archive` removes it.
    pub(crate) fn archive_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = session.read(cx).head.clone();
        self.end_session(session, window, cx);
        let Some(head) = head.filter(|h| h.worktree) else {
            return;
        };
        let used = (self.sessions.iter()).any(|s| {
            s.read(cx)
                .head
                .as_ref()
                .is_some_and(|h| h.root == head.root)
        });
        let config = match wai_settings::worktree::read(&head.folder) {
            Ok(config) => config,
            Err(e) => {
                let text = format!("Could not read settings: {e}");
                let toast = campo::toast::warn(text.clone(), cx);
                window.push_notification(campo::toast::said(toast, text), cx);
                return;
            }
        };
        if used || (config.on_archive.is_none() && !config.remove_on_archive) {
            return;
        }
        let remove = config.remove_on_archive;
        match config.on_archive {
            Some(command) if !self.script_approved(&head.folder, &command) => {
                self.ask_archive(head, command, remove, window, cx)
            }
            script => self.archive_worktree(head, script, remove, window, cx),
        }
    }

    /// Asks before running a command the repository has not approved; the answers act as on
    /// the setup card, and "Don't Run" still removes the worktree when `remove`.
    fn ask_archive(
        &mut self,
        head: git::Head,
        command: String,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            // `None` runs nothing, `Some(true)` approves the command first.
            let pick = |id: &'static str, label: &'static str, run: Option<bool>| {
                let (this, head, command) = (this.clone(), head.clone(), command.clone());
                let button = Button::new(id).label(label).on_click(
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        window.close_dialog(cx);
                        let (head, command) = (head.clone(), command.clone());
                        this.update(cx, |this, cx| {
                            if run == Some(true) {
                                this.approve_script(&head.folder, &command, cx);
                            }
                            let script = run.map(|_| command);
                            this.archive_worktree(head, script, remove, window, cx)
                        })
                        .ok();
                    },
                );
                match run {
                    Some(false) => campo::primary(button, cx),
                    _ => campo::button(button, cx),
                }
            };
            let title = ScriptKind::Archive.title();
            let title = div()
                .id("archive-title")
                .aria_label(title.clone())
                .test_support()
                .child(title);
            let block = div()
                .id("archive-command")
                .aria_label(command.clone())
                .test_support()
                .mt_2()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .bg(aurora::vidro(cx))
                .font_family(fonts::chat_code_family(cx))
                .text_size(fonts::chat(cx, 12.))
                .text_color(aurora::tinta(cx))
                .whitespace_normal()
                .child(command.clone());
            let body = div()
                .id("archive-body")
                .aria_label(
                    "The repository asks wai to run this when a session's worktree is archived.",
                )
                .test_support()
                .child("The repository asks wai to run this when a session's worktree is archived.")
                .child(block);
            campo::alert(dialog, Lucide::Terminal, title, body, cx)
                .overlay_closable(false)
                .keyboard(false)
                .footer(campo::alert_actions(
                    [
                        pick("archive-dont-run", "Don't Run", None),
                        pick("archive-always", "Always Run This Command", Some(true)),
                        pick("archive-run-once", "Run Once", Some(false)),
                    ],
                    cx,
                ))
        });
    }

    /// Now and every hour: with `remove_merged_after_days` set, removes the project's clean,
    /// unused worktrees whose pull request merged that long ago, off the UI thread, and says
    /// which went.
    fn clean_merged(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cleanup_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok((project, gh, used)) = this.update(cx, |this, cx| {
                    let used: Vec<PathBuf> = (this.sessions.iter())
                        .filter_map(|s| s.read(cx).head.as_ref().map(|h| h.root.clone()))
                        .collect();
                    (this.project.clone(), this.gh.clone(), used)
                }) else {
                    return;
                };
                let removed = cx
                    .background_spawn(async move {
                        let main = crate::git::head(&project).map_or(project.clone(), |h| h.folder);
                        let days = wai_settings::worktree::read(&main)
                            .ok()
                            .and_then(|c| c.remove_merged_after_days);
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs() as i64);
                        crate::worktrees::cleanup_merged(&project, gh.as_deref(), days, &used, now)
                    })
                    .await;
                let said = this.update_in(cx, |this, window, cx| {
                    if removed.is_empty() {
                        return;
                    }
                    let gone: Vec<PathBuf> = (this.worktree_records.keys())
                        .filter(|p| !p.exists())
                        .cloned()
                        .collect();
                    for path in gone {
                        this.drop_record(&path, cx);
                    }
                    let names = removed.join(", ");
                    let toast =
                        campo::toast::warn("Removed merged worktrees", cx).message(names.clone());
                    window.push_notification(
                        campo::toast::said(toast, format!("Removed merged worktrees. {names}")),
                        cx,
                    );
                    this.read_worktrees(cx);
                });
                if said.is_err() {
                    return;
                }
                cx.background_executor().timer(CLEANUP_EVERY).await;
            }
        }));
    }

    /// Runs `script` in the worktree, then removes it when `remove` and it is clean and inside
    /// `.worktrees/`. A failed script keeps the worktree and says why.
    fn archive_worktree(
        &mut self,
        head: git::Head,
        script: Option<String>,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shell, gh) = (self.shell.clone(), self.gh.clone());
        cx.spawn_in(window, async move |this, cx| {
            let name = head
                .root
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            if let Some(command) = script {
                // A real thread outside the executor: the script may run for minutes.
                let outcome = smol::unblock({
                    let head = head.clone();
                    move || {
                        crate::worktrees::run_script(
                            &command,
                            &head.root,
                            &head.folder,
                            shell.as_deref(),
                            &[],
                            crate::worktrees::SCRIPT_TIMEOUT,
                            &std::sync::atomic::AtomicBool::new(false),
                        )
                    }
                })
                .await;
                if let crate::worktrees::ScriptOutcome::Failed(text) = outcome {
                    let first = text.lines().next().unwrap_or_default().to_string();
                    let title = format!("Archive script failed in {name}");
                    this.update_in(cx, |_, window, cx| {
                        let toast = campo::toast::warn(title.clone(), cx).message(first.clone());
                        window.push_notification(
                            campo::toast::said(toast, format!("{title}. {first}")),
                            cx,
                        );
                    })
                    .ok();
                    return;
                }
            }
            if !remove {
                return;
            }
            let root = head.folder.clone();
            let removed = cx
                .background_spawn(async move {
                    let crate::worktrees::Page::Listed { default, rows, .. } =
                        crate::worktrees::read_page(&root, gh.as_deref())
                    else {
                        return None;
                    };
                    let row =
                        (rows.into_iter()).find(|r| canonical(&r.path) == canonical(&head.root))?;
                    let inside =
                        canonical(&row.path).starts_with(canonical(&root.join(".worktrees")));
                    if row.main || row.uncommitted > 0 || !inside {
                        return None;
                    }
                    Some((
                        row.path.clone(),
                        crate::worktrees::remove(&root, &row, &default),
                    ))
                })
                .await;
            let Some((path, result)) = removed else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(()) => this.drop_record(&path, cx),
                    Err(e) => {
                        let first = e.lines().next().unwrap_or_default().to_string();
                        let toast = campo::toast::fail(format!("Could not delete {name}"), cx)
                            .message(first);
                        window.push_notification(toast, cx);
                    }
                }
                this.read_worktrees(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `/clear`: a draft of the same agent and folder takes the session's pane and the session
    /// ends (its agent keeps it in the History), after asking when its turn is still going.
    pub(crate) fn clear_session(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = session.clone();
        let busy = session.read(cx).busy();
        let clear =
            move |this: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                let (agent, cwd) = {
                    let s = session.read(cx);
                    (s.agent.clone(), s.cwd.clone())
                };
                let pane = this
                    .panes
                    .iter()
                    .position(|p| p.session() == Some(&session));
                let ix = pane.unwrap_or_else(|| this.session_pane());
                this.open_draft_in(agent, cwd, None, ix, window, cx);
                this.end_session(&session, window, cx);
            };
        if !busy {
            return clear(self, window, cx);
        }
        self.confirm(
            "This session is still working".into(),
            "Clearing stops its turn. Clear anyway?",
            "Clear",
            clear,
            window,
            cx,
        );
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
        self.leave_wide(cx);
        // One tab per file, named as the watcher reports it (`/private/var`, not `/var`).
        let path = canonical(&path);
        if self.reveal(&path, line, window, cx) {
            return;
        }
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
                        let notice = campo::toast::fail(e.to_string(), cx).title(name);
                        return window.push_notification(notice, cx);
                    }
                };
                // Opened meanwhile (a double click): one tab per file.
                if !this.reveal(&path, line, window, cx) {
                    this.open_loaded(path, loaded, line, scratch, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Adds the tab of a file `editor::load` read.
    fn open_loaded(
        &mut self,
        path: PathBuf,
        loaded: editor::Loaded,
        line: Option<u32>,
        scratch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(feature = "demo")]
        let started = std::time::Instant::now();
        let keep = self.recovery_dir().filter(|_| !scratch);
        let keep = keep.map(|dir| recovery::next_file(&dir, &mut self.next_recovery));
        let tab = cx.new(|cx| FileEditor::new(path.clone(), loaded, scratch, keep, window, cx));
        tab.update(cx, |tab, _| tab.root = self.project.clone());
        self.add_tab(tab, line, window, cx);
        #[cfg(feature = "demo")]
        eprintln!(
            "wai: {} took {:?} on the main thread",
            path.display(),
            started.elapsed()
        );
    }

    /// Adds `tab` to the editor pane and focuses it, at `line`.
    fn add_tab(
        &mut self,
        tab: Entity<FileEditor>,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe(&tab, |this, tab, _: &Saved, cx| {
            let path = tab.read(cx).path.clone();
            this.ext_host
                .read(cx)
                .broadcast(HostEvent::FileSaved { path });
        })
        .detach();
        let path = tab.read(cx).path.clone();
        let pane = self.editor_pane(window, cx);
        pane.update(cx, |p, cx| p.add(tab, window, cx));
        self.reveal(&path, line, window, cx);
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

    /// The editor pane, made from the first empty pane, else a new pane to the right, else
    /// (at `MAX_PANES`) the last pane, whose session stays in the open list.
    fn editor_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<EditorPane> {
        let found = self.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => Some(pane.clone()),
            _ => None,
        });
        if let Some(pane) = found {
            return pane;
        }
        let pane = cx.new(|_| EditorPane::new());
        // Any change of the tabs (open, switch, close) tells the tree which file is open.
        cx.observe(&pane, |this, pane, cx| {
            let path = {
                let pane = pane.read(cx);
                pane.tabs
                    .get(pane.active)
                    .map(|tab| tab.read(cx).path.clone())
            };
            this.files
                .update(cx, |files, cx| files.set_active(path, cx));
        })
        .detach();
        cx.subscribe_in(&pane, window, |this, pane, _: &Emptied, window, cx| {
            this.files
                .update(cx, |files, cx| files.set_active(None, cx));
            let ix = (this.panes.iter()).position(|p| matches!(p, Pane::Editor(e) if e == pane));
            if let Some(ix) = ix {
                this.drop_pane(ix, window, cx);
            }
        })
        .detach();
        cx.subscribe(&pane, |this, _, _: &TabsChanged, cx| this.save_state(cx))
            .detach();
        let ix = match self.panes.iter().position(|p| matches!(p, Pane::Empty(_))) {
            Some(ix) => ix,
            None if self.panes.len() < MAX_PANES => {
                self.panes.push(Pane::Empty(None));
                self.panes.len() - 1
            }
            None => self.panes.len() - 1,
        };
        self.panes[ix] = Pane::Editor(pane.clone());
        self.save_state(cx);
        pane
    }

    fn settings_data(&self, notice: Option<SharedString>, cx: &App) -> SettingsData {
        SettingsData {
            settings: self.settings.clone(),
            error: self.settings_error.clone(),
            notice,
            extensions: self.extensions.clone(),
            home: self.claude_home.clone(),
            update: self.update.clone(),
            update_blocker: self.update_blocker.clone(),
            themes_dir: self.user_dir.join("themes"),
            icon_themes: self.ext_host.read(cx).icon_theme_choices(),
            ext_pages: (self.ext_host.read(cx)).setting_pages(crate::ext_host::secrets(cx)),
            agents: self.agent_rows(cx),
            project_default: wai_settings::project_default_agent(&self.project)
                .filter(|p| Some(p) == self.settings.default_agent.as_ref()),
            account: Some(self.account.clone()),
            worktrees: self.worktrees.clone(),
        }
    }

    pub fn agent_rows(&self, cx: &App) -> Vec<AgentRow> {
        let registry = self.registry.read(cx);
        registry
            .names()
            .into_iter()
            .map(|id| {
                let command = registry.command(&id).unwrap_or_default().to_string();
                let status = if wai_agent::program(&command).is_none() {
                    RowStatus::CliNotFound
                } else {
                    match registry.status(&id) {
                        None => RowStatus::NotChecked,
                        Some(AgentStatus::Starting) => RowStatus::Starting,
                        Some(AgentStatus::Ready(_)) => RowStatus::Ready,
                        Some(AgentStatus::SignedOut) => RowStatus::SignedOut,
                        Some(AgentStatus::Failed(e)) => RowStatus::Failed(e.clone()),
                    }
                };
                let (extension, label) = match id.split_once('/') {
                    Some((ext, name)) => (Some(ext.to_string()), name.to_string()),
                    None => (None, wai_settings::agent_label(&id)),
                };
                AgentRow {
                    label,
                    extension,
                    status,
                    adapter: registry.adapter(&id).map(|(n, v)| format!("{n} {v}")),
                    adapter_note: registry.newer_adapter(&id).and_then(|latest| {
                        let (_, pinned) = update::adapter::pinned(&command)?;
                        Some(format!("{latest} is out (wai runs {pinned})"))
                    }),
                    command,
                    models: self.models_seen.get(&id).cloned().unwrap_or_default(),
                    default_model: self.settings.models.get(&id).cloned(),
                    is_default: self.settings.default_agent.as_deref() == Some(&id),
                    id,
                }
            })
            .collect()
    }

    /// Starts the agent and a session in the scratch folder: that tells whether it runs and
    /// whether the user is signed in, and which models it offers.
    // ponytail: the agent stays running after Test. Stop it when idle if the memory matters.
    pub fn test_agent(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(id, cx)) else {
            return;
        };
        self.sync_settings_view(cx);
        let (id, dir) = (id.to_string(), self.user_dir.join("scratch"));
        cx.spawn_in(window, async move |this, cx| {
            let _ = std::fs::create_dir_all(&dir);
            let started = handle.new_session(dir, vec![]).await;
            this.update(cx, |this, cx| {
                match started {
                    Ok(started) => {
                        this.registry.update(cx, |r, cx| r.mark_ready(&id, cx));
                        if let Some(seen) = started_modes(&started) {
                            this.modes_seen.insert(id.clone(), seen);
                        }
                        this.models_seen.insert(id, seen_models(&started.config));
                        this.sync_drafts(cx);
                        this.save_state(cx);
                    }
                    Err(AgentError::AuthRequired) => this
                        .registry
                        .update(cx, |r, cx| r.set_status(&id, AgentStatus::SignedOut, cx)),
                    Err(e) => this.registry.update(cx, |r, cx| {
                        r.set_status(&id, AgentStatus::Failed(e.to_string()), cx)
                    }),
                }
                this.sync_settings_view(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The open Settings page, if any.
    /// Reads the project's worktrees off the UI thread and shows them on the page.
    fn read_worktrees(&mut self, cx: &mut Context<Self>) {
        let used: Vec<PathBuf> = (self.sessions.iter())
            .filter_map(|s| s.read(cx).head.as_ref().map(|h| h.root.clone()))
            .collect();
        let (project, gh) = (self.project.clone(), self.gh.clone());
        cx.spawn(async move |this, cx| {
            let page = cx
                .background_spawn(async move {
                    let mut page = crate::worktrees::read_page(&project, gh.as_deref());
                    if let crate::worktrees::Page::Listed { rows, .. } = &mut page {
                        for row in rows {
                            row.used = used.contains(&row.path);
                        }
                    }
                    page
                })
                .await;
            this.update(cx, |this, cx| {
                this.worktrees.page = Some(page);
                // The main checkout is known now: its project file is the one to show.
                this.reload_worktree_config(cx);
            })
            .ok();
        })
        .detach();
    }

    fn worktree_action(
        &mut self,
        action: crate::settings_view::worktrees::WorktreeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::settings_view::worktrees::WorktreeAction as A;
        match action {
            A::Reveal(path) => {
                // the test platform does not implement reveal_path
                #[cfg(not(test))]
                cx.reveal_path(&path);
                #[cfg(test)]
                self.revealed.push(path);
            }
            A::Terminal(path) => {
                self.close_settings(window, cx);
                self.open_terminal_in(path, window, cx);
            }
            A::GoToSession(path) => {
                // the session on that worktree that changed state last
                let session = (self.sessions.iter())
                    .filter(|s| s.read(cx).head.as_ref().is_some_and(|h| h.root == path))
                    .max_by_key(|s| s.read(cx).since)
                    .cloned();
                if let Some(session) = session {
                    self.close_settings(window, cx);
                    self.show(session, false, window, cx);
                }
            }
            A::Delete(path) => self.ask_delete_worktree(path, window, cx),
            A::Save(change) => self.save_worktree_setting(change, window, cx),
        }
    }

    /// The repository's main checkout: the key of its approved scripts.
    fn main_checkout(&self) -> PathBuf {
        match &self.worktrees.page {
            Some(crate::worktrees::Page::Listed { rows, .. }) => {
                rows.iter().find(|r| r.main).map(|r| r.path.clone())
            }
            _ => None,
        }
        .unwrap_or_else(|| self.project.clone())
    }

    pub(crate) fn script_approved(&self, main: &Path, command: &str) -> bool {
        self.approved_scripts
            .get(main)
            .is_some_and(|set| set.contains(command))
    }

    pub(crate) fn approve_script(&mut self, main: &Path, command: &str, cx: &mut Context<Self>) {
        self.approved_scripts
            .entry(main.into())
            .or_default()
            .insert(command.into());
        self.save_state(cx);
    }

    pub(crate) fn record_worktree(
        &mut self,
        root: PathBuf,
        record: wai_settings::WorktreeRecord,
        cx: &mut Context<Self>,
    ) {
        self.worktree_records.insert(root, record);
        self.save_state(cx);
    }

    /// "Always Run This Command" also answers the other starting sessions of the same
    /// repository that wait on the same setup command.
    pub(crate) fn answer_waiting_setups(
        &mut self,
        main: &Path,
        command: &str,
        cx: &mut Context<Self>,
    ) {
        let waiting: Vec<_> = (self.drafts.iter())
            .filter(|d| d.read(cx).folder.starts_with(main.join(".worktrees")))
            .filter_map(|d| d.read(cx).starting.clone())
            .filter(|chat| {
                (chat.read(cx).model.waiting.iter()).any(|i| {
                    matches!(i, crate::chat::model::ChatItem::ScriptAsk(a) if a.command == command)
                })
            })
            .collect();
        for chat in waiting {
            chat.update(cx, |chat, cx| {
                chat.answer_script(crate::chat::model::ScriptChoice::Always, cx)
            });
        }
    }

    pub(crate) fn drop_record(&mut self, root: &Path, cx: &mut Context<Self>) {
        if self.worktree_records.remove(root).is_some() {
            self.save_state(cx);
        }
    }

    /// Puts the project file's `[worktree]` table, and which of its scripts are approved, on
    /// the page.
    fn reload_worktree_config(&mut self, cx: &mut Context<Self>) {
        let main = self.main_checkout();
        let config = wai_settings::worktree::read(&main);
        let approved =
            |c: &Option<String>| c.as_deref().is_some_and(|c| self.script_approved(&main, c));
        let flags = config
            .as_ref()
            .map(|c| (approved(&c.setup), approved(&c.on_archive)))
            .unwrap_or_default();
        self.worktrees.config = config;
        self.worktrees.approved = flags;
        self.sync_settings_view(cx);
    }

    /// Writes one change to `.wai/settings.toml` of the main checkout, the file start and archive
    /// read. What the user typed there is
    /// approved for this repository; the page shows what the file holds afterwards.
    fn save_worktree_setting(
        &mut self,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let main = self.main_checkout();
        match write_change(&main.join(".wai"), &change) {
            Ok(()) => {
                if let Change::WorktreeSetup(Some(c)) | Change::WorktreeOnArchive(Some(c)) = &change
                {
                    self.approve_script(&main, c, cx);
                }
            }
            Err(e) => {
                let text = format!("Could not save settings: {e}");
                let toast = campo::toast::warn(text.clone(), cx);
                window.push_notification(campo::toast::said(toast, text), cx);
            }
        }
        self.reload_worktree_config(cx);
    }

    fn ask_delete_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(crate::worktrees::Page::Listed { default, rows, .. }) = &self.worktrees.page
        else {
            return;
        };
        let Some(row) = rows.iter().find(|r| r.path == path).cloned() else {
            return;
        };
        if crate::worktrees::delete_block(&row).is_some() {
            return;
        }
        let default = default.clone();
        let title = crate::worktrees::delete_title(&row.name);
        let body = crate::worktrees::DELETE_BODY;
        self.confirm(
            title,
            body,
            "Delete",
            move |this, window, cx| {
                let (root, row, default) = (this.project.clone(), row.clone(), default.clone());
                cx.spawn_in(window, async move |this, cx| {
                    let (name, path) = (row.name.clone(), row.path.clone());
                    let result = cx
                        .background_spawn(
                            async move { crate::worktrees::remove(&root, &row, &default) },
                        )
                        .await;
                    this.update_in(cx, |this, window, cx| {
                        if result.is_ok() {
                            this.drop_record(&path, cx);
                        }
                        if let Err(e) = result {
                            let first = e.lines().next().unwrap_or_default().to_string();
                            let toast = campo::toast::fail(format!("Could not delete {name}"), cx)
                                .message(first);
                            window.push_notification(toast, cx);
                        }
                        this.read_worktrees(cx);
                    })
                    .ok();
                })
                .detach();
            },
            window,
            cx,
        );
    }

    pub(crate) fn settings_view(&self) -> Option<Entity<SettingsView>> {
        self.settings_view.clone()
    }

    /// Goes back from Settings to the workspace when it is open.
    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_view.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Shows the settings page at `section`, with `notice` in it; one already open follows.
    pub fn open_settings(
        &mut self,
        section: Section,
        notice: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if section == Section::Extensions {
            self.show_extensions(window, cx);
            return;
        }
        let notice = notice.map(|n| SharedString::from(n.to_string()));
        self.update_blocker = update::blocker();
        self.extensions(window, cx);
        let data = self.settings_data(notice, cx);
        self.refresh_claude(cx);
        if let Some(view) = self.settings_view() {
            view.update(cx, |v, cx| {
                v.show(section, window, cx);
                v.set(data, cx);
            });
            return;
        }
        let view = cx.new(|cx| SettingsView::new(section, data, window, cx));
        view.update(cx, |v, cx| v.set_mcp_check(self.mcp.clone(), cx));
        cx.subscribe_in(
            &view,
            window,
            |this, _, event: &SettingsEvent, window, cx| match event {
                SettingsEvent::Close => this.close_settings(window, cx),
                SettingsEvent::OpenExtensions => {
                    this.show_extensions(window, cx);
                }
                SettingsEvent::Change(change) => this.change_setting(change.clone(), window, cx),
                SettingsEvent::OpenFile => {
                    let path = this.user_dir.join("settings.toml");
                    // Created when missing (a first run): the editor opens only files
                    // that exist. If this fails, `open_file` reports why.
                    std::fs::create_dir_all(&this.user_dir).ok();
                    (std::fs::OpenOptions::new().create(true).append(true))
                        .open(&path)
                        .ok();
                    this.close_settings(window, cx);
                    this.open_file(path, None, window, cx)
                }
                SettingsEvent::OpenThemes => {
                    let folder = this.user_dir.join("themes");
                    std::fs::create_dir_all(&folder).ok();
                    // the test platform does not implement reveal_path
                    #[cfg(not(test))]
                    cx.reveal_path(&folder);
                }
                SettingsEvent::Test(id) => this.test_agent(id, window, cx),
                SettingsEvent::CheckMcp => this.check_mcp(cx),
                SettingsEvent::CheckUpdates => this.check_updates(false, window, cx),
                SettingsEvent::RestartToUpdate => this.leave(Leave::Update, window, cx),
                SettingsEvent::CopyDiagnostics => this.copy_diagnostics(window, cx),
                SettingsEvent::Open { path, read_only } => {
                    this.close_settings(window, cx);
                    this.open(path.clone(), None, *read_only, window, cx)
                }
                SettingsEvent::TogglePlugin { id, on, seen } => {
                    this.toggle_plugin(id.clone(), *on, *seen, window, cx)
                }
                SettingsEvent::ToggleMcp { name, on } => {
                    this.toggle_mcp(name.clone(), *on, window, cx)
                }
                SettingsEvent::ExtSetting { ext, key, value } => {
                    this.set_ext_setting(ext, key, value.clone(), window, cx)
                }
                SettingsEvent::ShowWorktrees => {
                    this.reload_worktree_config(cx);
                    this.read_worktrees(cx)
                }
                SettingsEvent::Worktree(action) => this.worktree_action(action.clone(), window, cx),
            },
        )
        .detach();
        let focus = view.read(cx).focus.clone();
        focus.focus(window, cx);
        self.settings_view = Some(view);
        cx.notify();
    }

    /// Writes `change` to the user's file; the watcher applies it. A command or shell not
    /// approved yet is asked about first, and written only on Allow.
    pub fn change_setting(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let asked = match &change {
            Change::AgentCommand { agent, command } if !is_approved(command, &self.approved) => {
                let old = self.registry.read(cx).configs().get(agent);
                Some(Approval::Agent {
                    id: agent.clone(),
                    old: old.map(|c| c.command.clone()),
                    new: command.clone(),
                })
            }
            Change::Shell(Some(shell)) if !self.approved.contains(shell) => Some(Approval::Shell {
                old: self.shell.clone(),
                new: shell.clone(),
            }),
            _ => None,
        };
        match asked {
            Some(approval) => {
                self.edits.push(approval.clone());
                self.ask_approval(vec![approval], window, cx);
            }
            None => {
                self.write_setting(&change, window, cx);
            }
        }
    }

    /// Whether it was written.
    fn write_setting(&self, change: &Change, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let written = write_change(&self.user_dir, change);
        if let Err(e) = &written {
            let text = format!("Could not save settings: {e}");
            window.push_notification(campo::toast::warn(text, cx), cx);
        }
        written.is_ok()
    }

    /// API 1.20: a secret goes to the credential store, any other declared key to settings.toml;
    /// a key the enabled extension does not declare is dropped. The extension gets the new values.
    fn set_ext_setting(
        &mut self,
        ext: &ExtId,
        key: &str,
        value: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(secret) = self.ext_host.read(cx).is_secret(ext, key) else {
            return;
        };
        if secret {
            let store = crate::ext_host::secrets(cx);
            let done = match &value {
                Some(v) => store.set(ext.as_str(), key, v),
                None => store.delete(ext.as_str(), key),
            };
            if let Err(e) = done {
                let text = format!("Could not save the secret: {e}");
                window.push_notification(campo::toast::warn(text, cx), cx);
                return;
            }
            // Every window's extensions follow (`observe_global` in `new`).
            cx.update_global::<crate::ext_host::ExtSecrets, _>(|_, _| ());
        } else {
            let change = Change::ExtSetting {
                ext: ext.as_str().into(),
                key: key.into(),
                value: value.clone(),
            };
            if !self.write_setting(&change, window, cx) {
                return;
            }
            // The watcher reloads the file later; the extension and the page follow now.
            let saved = &mut self.settings.extensions.settings;
            let table = saved.entry(ext.as_str().into()).or_default();
            match value {
                Some(v) => table.insert(key.into(), v),
                None => table.remove(key),
            };
            if table.is_empty() {
                saved.remove(ext.as_str());
            }
        }
        let values = self.settings.extensions.settings.clone();
        (self.ext_host).update(cx, |h, cx| h.set_ext_settings(values, cx));
        self.sync_settings_view(cx);
    }

    /// The settings screen follows `self.settings`. Its "Choose an AI" notice goes once one is
    /// chosen.
    pub fn sync_settings_view(&self, cx: &mut Context<Self>) {
        if let Some(view) = self.settings_view() {
            let notice = (view.read(cx).notice()).filter(|_| self.default_agent().is_none());
            let data = self.settings_data(notice, cx);
            view.update(cx, |v, cx| v.set(data, cx));
        }
    }

    fn focus_next_pane(&mut self, _: &FocusNextPane, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_pane((self.focused_pane + 1) % self.panes.len(), window, cx);
        self.follow_session(window, cx);
    }

    fn focus_prev_pane(&mut self, _: &FocusPrevPane, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.panes.len();
        self.focus_pane((self.focused_pane + len - 1) % len, window, cx);
        self.follow_session(window, cx);
    }

    fn focus_pane_action(&mut self, pane: &FocusPane, window: &mut Window, cx: &mut Context<Self>) {
        if pane.0 < self.panes.len() {
            self.focus_pane(pane.0, window, cx);
            self.follow_session(window, cx);
        }
    }

    /// Shows `project`, closing the old project's files: callers ask about unsaved edits first
    /// (`leave`).
    pub fn set_project(&mut self, project: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.panes.iter().position(|p| matches!(p, Pane::Editor(_))) {
            // A focused session (the one `follow_session` came for) keeps the focus.
            let focused = self.panes[self.focused_pane].session().cloned();
            self.drop_pane(ix, window, cx);
            if let Some(ix) =
                focused.and_then(|s| self.panes.iter().position(|p| p.session() == Some(&s)))
            {
                self.focus_pane(ix, window, cx);
            }
        }
        window.set_window_title(&title(&project));
        self.project = canonical(&project);
        // The next shell starts there; a running one stays where it is.
        for tab in &self.terminals {
            tab.view.update(cx, |t, _| t.cwd = self.project.clone());
        }
        let root = self.project.clone();
        self.search
            .update(cx, |search, cx| search.set_root(root.clone(), cx));
        self.files.update(cx, |files, cx| files.set_root(root, cx));
        self.watch_project(window, cx);
        let (templates, notices) = load_templates(&self.user_dir, Some(&self.project));
        self.templates = templates;
        for notice in notices {
            window.push_notification(campo::toast::warn(notice, cx).autohide(false), cx);
        }
        self.reload_settings(window, cx);
        self.suggest_extensions(window, cx);
        let project = self.project.clone();
        self.ext_host
            .update(cx, |host, cx| host.set_project(project, cx));
        self.save_state(cx);
        self.auto_check_mcp(cx);
        cx.notify();
    }

    pub(crate) fn extensions(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ExtensionsView> {
        if let Some(view) = &self.extensions {
            return view.clone();
        }
        let (dir, host) = (self.user_dir.clone(), self.ext_host.clone());
        let view = cx.new(|cx| ExtensionsView::new(&dir, host, window, cx));
        cx.subscribe_in(
            &view,
            window,
            |this, _, InstallPlugin(command), window, cx| {
                this.close_settings(window, cx);
                this.extensions_open = false;
                this.type_in_terminal(command, window, cx)
            },
        )
        .detach();
        cx.subscribe(&view, |this, _, ToggleRail(keys, show), cx| {
            for key in keys {
                if this.shown(key) != *show {
                    this.toggle_hidden(key, cx);
                }
            }
        })
        .detach();
        let (hidden, account) = (self.hidden_items.clone(), self.account.clone());
        view.update(cx, |v, cx| {
            v.set_hidden(hidden, cx);
            v.set_account(account, cx);
        });
        self.extensions = Some(view.clone());
        view
    }

    /// Starts the enabled extensions' processes and takes their agents and MCP servers: once the
    /// window is open, like the agent, and before the last run's sessions load.
    pub fn start_extensions(&mut self, cx: &mut Context<Self>) {
        let mut list = match &self.extensions {
            Some(view) => view.read(cx).store().list(),
            None => wai_ext::ExtStore::open(&self.user_dir).list(),
        };
        // EXT-04: their downloaded data is written before they start.
        if self.sync_waiting {
            list.retain(|i| i.manifest.sync.is_empty());
        }
        let values = self.settings.extensions.settings.clone();
        self.ext_host.update(cx, |host, cx| {
            host.set_ext_settings(values, cx);
            host.sync(&list, cx);
        });
        self.sync_contributions(cx);
        self.sync_icons(cx);
        let files = self.ext_host.read(cx).theme_files();
        if files != self.theme_files {
            self.theme_files = files;
            // No window here: the apply runs once this update ends.
            let (this, window) = (cx.entity(), self.window);
            cx.defer(move |cx| {
                window
                    .update(cx, |_, window, cx| {
                        this.update(cx, |w, cx| w.reapply_appearance(window, cx))
                    })
                    .ok();
            });
        }
    }

    /// Starts the settings sync when this wai holds the instance lock and is signed in. Call it
    /// before `start_extensions`: the extensions that declare synced files wait for the download.
    pub fn start_sync(&mut self, cx: &mut Context<Self>) {
        self.begin_sync(true, cx);
    }

    /// `hold`: the extensions have not started yet and those with synced data wait for it. Once
    /// they run (a later sign-in), the ones whose data is applied start again instead.
    fn begin_sync(&mut self, hold: bool, cx: &mut Context<Self>) {
        if !self.sync_owner || !self.account.read(cx).signed_in() {
            return;
        }
        self.sync_waiting = hold;
        let config = self.user_dir.clone();
        self.account.update(cx, |a, cx| a.start_sync(config, cx));
    }

    fn account_event(&mut self, event: &crate::account::AccountEvent, cx: &mut Context<Self>) {
        use crate::account::AccountEvent;
        match event {
            AccountEvent::SignedIn => self.begin_sync(false, cx),
            AccountEvent::SignedOut => {
                if std::mem::take(&mut self.sync_waiting) {
                    self.start_extensions(cx);
                }
            }
            AccountEvent::Synced { applied } => {
                // A running extension whose data changed starts again to read it.
                let running: Vec<ExtId> = (applied.iter())
                    .filter_map(|id| ExtId::new(id).ok())
                    .filter(|id| self.ext_host.read(cx).status(id).is_some())
                    .collect();
                for id in &running {
                    self.ext_host.update(cx, |host, cx| host.stop(id, cx));
                }
                if std::mem::take(&mut self.sync_waiting) || !running.is_empty() {
                    self.start_extensions(cx);
                }
            }
        }
    }

    /// Opens the Extensions manager in the stage, leaving Settings when it is open.
    pub(crate) fn show_extensions(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ExtensionsView> {
        self.settings_view = None;
        self.extensions_open = true;
        if self.sidebar_hidden {
            self.sidebar_hidden = false;
            self.save_state(cx);
        }
        let view = self.extensions(window, cx);
        cx.notify();
        view
    }

    /// R15: the project's `.wai/extensions.toml` only suggests. Each extension not installed yet
    /// gets a notice whose Review stages it and asks for consent.
    pub(crate) fn suggest_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (suggestions, notices) = wai_ext::load_suggestions(&self.project);
        for notice in notices {
            window.push_notification(campo::toast::warn(notice, cx).autohide(false), cx);
        }
        if suggestions.is_empty() {
            return;
        }
        let view = self.extensions(window, cx);
        let installed = view.read(cx).store().list();
        let new = suggestions
            .into_iter()
            .filter(|s| !installed.iter().any(|i| i.manifest.id == s.id));
        for (ix, suggestion) in new.enumerate() {
            let view = view.clone();
            let text = format!("This project suggests extension {}", suggestion.id.as_str());
            let notice = campo::toast::info(text, cx).below(move |_, _, cx| {
                let (view, suggestion, notice) = (view.clone(), suggestion.clone(), cx.entity());
                Button::new(("suggest-review", ix))
                    .label("Review")
                    .on_click(move |_, window, cx| {
                        notice.update(cx, |n, cx| n.dismiss(window, cx));
                        let (source, id) = (suggestion.source.clone(), suggestion.id.clone());
                        view.update(cx, |v, cx| v.review(source, Some(id), window, cx));
                    })
            });
            window.push_notification(notice, cx);
        }
    }

    pub(crate) fn open_folder(
        &mut self,
        _: &OpenFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = picked.await else {
                return;
            };
            let Some(project) = paths.pop() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.leave(Leave::Open(project), window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// What an empty pane says is wrong with the default agent, if anything.
    /// Nothing to resume and no session open, the agent listing its history already: wai has
    /// not been used here yet.
    fn first_run(&self, cx: &App) -> bool {
        let ready = self
            .default_agent()
            .and_then(|a| self.registry.read(cx).status(&a).cloned())
            .is_some_and(|status| matches!(status, AgentStatus::Ready(_)));
        ready && self.history.is_empty() && self.visible_sessions().next().is_none()
    }

    fn agent_problem(&self, cx: &App) -> Option<String> {
        let agent = self.default_agent()?;
        match self.registry.read(cx).status(&agent)? {
            AgentStatus::SignedOut => Some(signed_out(&agent)),
            AgentStatus::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }

    fn empty_pane(
        &self,
        ix: usize,
        error: Option<&String>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let problem = error.cloned().or_else(|| self.agent_problem(cx));
        let agent = self.default_agent().map(|a| agent_label(&a));
        let new_session = Button::new(("new-session", ix))
            .label("New Session")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focused_pane = ix;
                this.new_session(&NewSession, window, cx);
            }));
        // The default agent's CLI is missing: its card says so (`states.html`, "Agent not
        // installed"), with the way to install it.
        let missing = self
            .default_agent()
            .filter(|_| error.is_none())
            .and_then(|id| {
                let command = self.registry.read(cx).command(&id)?.to_string();
                let program = wai_agent::program_name(&command)?;
                wai_agent::program(&command)
                    .is_none()
                    .then(|| (id, program.display().to_string()))
            });
        let first_run = self.first_run(cx);
        let state = match (problem, self.visible_sessions().next().is_none()) {
            _ if let Some((id, program)) = missing
                && self.visible_sessions().next().is_none() =>
            {
                let label = agent_label(&id);
                let install = wai_settings::builtin(&id).map(|agent| agent.install);
                let how = campo::primary(
                    Button::new(("empty-install", ix))
                        .label("How to Install")
                        .on_click(cx.listener(move |this, _, window, cx| match install {
                            Some(url) if url.starts_with("https://") => cx.open_url(url),
                            _ => this.open_settings(Section::Ai, None, window, cx),
                        })),
                    cx,
                );
                campo::empty(
                    Lucide::Bot,
                    format!("{label} is not installed"),
                    Some(
                        gpui_kit::component::h_flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_x(px(4.))
                            .child(format!(
                                "wai runs {label} through its CLI and could not find"
                            ))
                            .child(
                                div()
                                    .font_family(fonts::editor_family(cx))
                                    .text_size(fonts::editor(cx, 12.))
                                    .text_color(cx.theme().foreground)
                                    .child(program),
                            )
                            .child("on your PATH.")
                            .into_any_element(),
                    ),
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
                let settings = campo::primary(
                    Button::new(("empty-settings", ix))
                        .label("Open settings")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_settings(Section::Ai, None, window, cx)
                        })),
                    cx,
                );
                campo::empty(
                    Lucide::CircleAlert,
                    title,
                    Some(text.into_any_element()),
                    vec![settings.into_any_element()],
                    cx,
                )
            }
            // The first run: nothing started and nothing to resume yet.
            (None, true) if first_run => {
                let open = campo::primary(
                    Button::new(("open-folder", ix))
                        .label("Open Folder…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_folder(&OpenFolder, window, cx)
                        })),
                    cx,
                );
                campo::empty(
                    Lucide::FolderOpen,
                    "Welcome to wai",
                    Some(
                        "Pick a folder to start your first session. Nothing runs until you send a message."
                            .into_any_element(),
                    ),
                    vec![open.into_any_element()],
                    cx,
                )
            }
            // The start hint only while no session is open; then an empty pane stays blank.
            (None, true) => {
                let recent = campo::button(
                    Button::new(("open-recent", ix))
                        .label("Open Recent")
                        .on_click(
                            cx.listener(|this, _, _, cx| this.show_tab(SidebarTab::History, cx)),
                        ),
                    cx,
                );
                campo::empty(
                    Lucide::MessageSquarePlus,
                    "No session open",
                    Some("Start one, or pick up where you left off.".into_any_element()),
                    vec![
                        campo::primary(new_session, cx).into_any_element(),
                        recent.into_any_element(),
                    ],
                    cx,
                )
            }
            (None, false) => div().size_full(),
        };
        v_flex()
            .size_full()
            .child(state)
            // In a split, its × drops it; a lone one's closes the main area.
            .map(|el| {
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

impl Workspace {
    /// A main panel's pane: a slim header (its icon or initials, title, extension, ×) above the
    /// panel.
    fn extension_pane(
        &self,
        ix: usize,
        view: &Entity<ExtPanel>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let panel = (self.ext_host.read(cx).panels().iter()).find(|p| p.view == *view);
        let title: SharedString = panel.map_or("".into(), |p| p.title.clone().into());
        let ext_name = panel.map_or("".into(), |p| p.ext_name.clone());
        let mark = match panel.and_then(|p| p.icon.as_ref()) {
            Some(PanelIcon::Lucide(icon)) => Icon::new(*icon).size(px(15.)).into_any_element(),
            Some(PanelIcon::Svg(path)) => svg()
                .external_path(path.clone())
                .size(px(15.))
                .text_color(theme.foreground)
                .into_any_element(),
            None => div()
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(crate::sidebar::initials(&title))
                .into_any_element(),
        };
        let close = Button::new(("extension-pane-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Close pane (the extension keeps running)")
            .accessibility_label("Close pane")
            .on_click(cx.listener(move |this, _, window, cx| {
                // The panes may have changed since this frame drew.
                if matches!(this.panes.get(ix), Some(Pane::Extension(_))) {
                    this.close_pane(ix, window, cx);
                }
            }));
        let header = aurora::card_bar(cx)
            .gap_2()
            .px_3()
            .py_2()
            .child(mark)
            .child(
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(theme.muted_foreground)
                    .child(ext_name),
            )
            .child(div().flex_1())
            .child(close);
        v_flex()
            .debug_selector(move || format!("extension-pane-{ix}"))
            .size_full()
            .child(header)
            .child(v_flex().flex_1().min_h_0().child(view.clone()))
    }

    /// A browser's pane: a slim header (globe, "Browser", its session's title, ×) above the page.
    fn browser_pane(
        &self,
        ix: usize,
        browser: &Entity<BrowserPane>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let session = browser.read(cx).session.upgrade();
        let title = session.map(|s| crate::sidebar::session_title(s.read(cx)).to_string());
        let close = Button::new(("browser-pane-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Hide browser (the page stays open)")
            .accessibility_label("Hide browser")
            .on_click(cx.listener(move |this, _, window, cx| {
                // The panes may have changed since this frame drew.
                if matches!(this.panes.get(ix), Some(Pane::Browser(_))) {
                    this.close_pane(ix, window, cx);
                }
            }));
        let header = aurora::card_bar(cx)
            .gap_2()
            .px_3()
            .py_2()
            .child(Icon::new(Lucide::Globe).size(px(15.)))
            .child(
                div()
                    .text_size(fonts::ui(cx, 14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Browser"),
            )
            .children(title.map(|t| {
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .overflow_hidden()
                    .child(campo::tag(None, t, wai_ext::panel::Tone::Neutral, cx))
            }))
            .child(div().flex_1())
            .child(close);
        v_flex()
            .debug_selector(move || format!("browser-pane-{ix}"))
            .size_full()
            .child(header)
            .child(v_flex().flex_1().min_h_0().child(browser.clone()))
    }

    /// A session and its page sharing pane `ix`: a tab for each, then the one shown.
    fn stacked_pane(
        &self,
        ix: usize,
        session: &Entity<ChatSession>,
        browser: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let page = self.browsers.get(&session.entity_id()).cloned();
        let title = crate::sidebar::session_title(session.read(cx)).to_string();
        let tab = |id: &'static str, page: bool, icon: Lucide, label: SharedString| {
            aurora::capsule_tab(page == browser, cx)
                .id((id, ix))
                .role(Role::Tab)
                .aria_selected(page == browser)
                .aria_label(label.clone())
                .min_w_0()
                .px_3()
                .gap_1p5()
                .child(Icon::new(icon).size(px(13.)).flex_none())
                .child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_stacked(ix, page, window, cx)),
                )
        };
        let close = Button::new(("stacked-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Hide browser (the page stays open)")
            .accessibility_label("Hide browser")
            .on_click(cx.listener(move |this, _, window, cx| this.unstack(ix, window, cx)));
        let tabs = h_flex()
            .w_full()
            .flex_none()
            .px_3()
            .py_2()
            .gap_1()
            .child(tab("stacked-session", false, Lucide::Bot, title.into()))
            .child(tab(
                "stacked-browser",
                true,
                Lucide::Globe,
                "Browser".into(),
            ))
            .child(div().flex_1())
            .child(close);
        let shown = match (browser, page) {
            (true, Some(page)) => page.into_any_element(),
            _ => session.clone().into_any_element(),
        };
        v_flex()
            .debug_selector(move || format!("stacked-pane-{ix}"))
            .size_full()
            .child(tabs)
            .child(v_flex().flex_1().min_h_0().child(shown))
    }
}

pub(crate) fn folder_name(project: &Path) -> String {
    project
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| shown(project))
}

fn title(project: &Path) -> String {
    format!("wai — {}", folder_name(project))
}

/// Each agent's config while its command is approved, else its `last` one while that is, else
/// none.
fn approved_configs(
    last: &BTreeMap<String, AgentConfig>,
    settings: &Settings,
    approved: &BTreeSet<String>,
) -> BTreeMap<String, AgentConfig> {
    let ok = |c: &&AgentConfig| is_approved(&c.command, approved);
    let config = |id: &String, c| Some(c).filter(ok).or_else(|| last.get(id).filter(ok));
    (settings.agents.iter())
        .filter_map(|(id, c)| Some((id.clone(), config(id, c)?.clone())))
        .collect()
}

fn approval_value(approval: &Approval) -> &String {
    let (Approval::Agent { new, .. } | Approval::Shell { new, .. }) = approval;
    new
}

/// The screen's edit that `approval` asks about.
fn edit_change(approval: Approval) -> Change {
    match approval {
        Approval::Agent { id, new, .. } => Change::AgentCommand {
            agent: id,
            command: new,
        },
        Approval::Shell { new, .. } => Change::Shell(Some(new)),
    }
}

/// Control and format characters show escaped: a value cannot hide its end behind line breaks,
/// bidi overrides or zero-width characters.
pub(crate) fn approval_text(approval: &Approval) -> String {
    let text = match approval {
        Approval::Agent {
            id,
            old: Some(old),
            new,
        } => format!("{}: {old} → {new}", agent_label(id)),
        Approval::Agent { id, old: None, new } => format!("{} (new): {new}", agent_label(id)),
        Approval::Shell { old, new } => {
            let old = old.as_deref().unwrap_or("system default");
            format!("Terminal shell: {old} → {new}")
        }
    };
    let hidden = |c: char| c.is_control() || c.general_category() == GeneralCategory::Format;
    let visible = |c: char| match hidden(c) {
        true => c.escape_default().to_string(),
        false => c.into(),
    };
    text.chars().map(visible).collect()
}

/// A glass card with its `shadow-panel`; `inset` is the wrapper's padding.
fn on_glass(card: Div, content: impl IntoElement, inset: [f32; 4], cx: &App) -> Div {
    div()
        .size_full()
        .p(px(4.))
        .relative()
        .child(aurora::panel_shadow(inset, cx))
        .child(aurora::glass_edge(card.size_full(), cx).child(content))
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_prompt_slots(cx);
        if !window.has_active_dialog(cx) && !crate::sidebar::menu_open(cx) {
            crate::palette::restore_accent(cx);
        }
        self.place_toasts(cx);
        let top_bar = self.render_top_bar(cx);
        // In the stage column, under the content, when the main area shows; else full width.
        let mut bottom_bar = Some(self.render_bottom_bar(window, cx).into_any_element());
        let sidebar = self.render_sidebar(cx);
        let terminal_panel = self.render_terminal_panel(window, cx);
        let rail = self.render_rail(window, cx);
        let split = self.panes.len() > 1;
        for pane in &self.panes {
            if let Pane::Session(session) = pane
                && session.read(cx).in_split != split
            {
                session.update(cx, |s, cx| {
                    s.in_split = split;
                    cx.notify();
                });
            }
        }
        let theme = cx.theme();
        let dragging = cx.has_active_drag();
        let panes = self.panes.iter().enumerate().map(|(ix, pane)| {
            let content = v_flex()
                .debug_selector(move || format!("pane-{ix}"))
                .size_full()
                // Clicking into a pane focuses it, caret included, whatever the click lands
                // on; in the focused pane, a click on nothing focusable (the workspace root
                // took the focus) gives the caret back too. Deferred past the click, which
                // may also close a pane.
                .capture_any_mouse_down(cx.listener(move |_, _, window, cx| {
                    cx.defer_in(window, move |this, window, cx| {
                        let away = this.focused_pane != ix || this.focus.is_focused(window);
                        if ix < this.panes.len() && away {
                            this.focus_pane(ix, window, cx);
                            this.follow_session(window, cx);
                        }
                    });
                }))
                .child(match pane {
                    Pane::Session(session) => match self.stacked.get(&session.entity_id()) {
                        Some(&browser) => self
                            .stacked_pane(ix, session, browser, cx)
                            .into_any_element(),
                        None => session.clone().into_any_element(),
                    },
                    Pane::Editor(pane) => pane.clone().into_any_element(),
                    Pane::Draft(draft) => draft.clone().into_any_element(),
                    Pane::Preparing { agent, .. } => v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .text_color(theme.muted_foreground)
                        .child(format!("Preparing {agent}…"))
                        .into_any_element(),
                    Pane::Empty(error) => {
                        self.empty_pane(ix, error.as_ref(), cx).into_any_element()
                    }
                    Pane::Extension(view) => self.extension_pane(ix, view, cx).into_any_element(),
                    Pane::Browser(browser) => self.browser_pane(ix, browser, cx).into_any_element(),
                    Pane::Review(review) => review.clone().into_any_element(),
                })
                .when(dragging, |el| el.relative().child(Self::drop_zones(ix, cx)));
            // Flat paper; a split's panes are told apart by a rule (the mockup's `.pane`).
            let flat = div()
                .size_full()
                .overflow_hidden()
                .bg(theme.background)
                .when(ix > 0, |el| el.border_l_1().border_color(aurora::borda(cx)))
                .child(content);
            resizable_panel().child(flat)
        });
        // A flat strip on the recessed fill under a top rule (the mockup's `.terminal`).
        let terminal = div()
            .size_full()
            .bg(terminal_view::ground(cx))
            .border_t_1()
            .border_color(aurora::borda(cx))
            .child(terminal_panel)
            .debug_selector(|| "terminal".into());
        // ponytail: fixed at the sidebar's width, which does not resize either.
        let stage_extensions = self
            .extensions_open
            .then(|| self.extensions.clone())
            .flatten();
        let agents = (self.agents_right && !self.agents_collapsed && stage_extensions.is_none())
            .then(|| {
                on_glass(
                    aurora::card(false, cx).bg(aurora::glass(cx)),
                    self.render_agents(cx),
                    [4.; 4],
                    cx,
                )
                .debug_selector(|| "agents-panel".into())
            });
        // `close_main` and `toggle_sidebar` keep one of the two.
        let settings = self.settings_view.clone();
        let main_shown = self.main_shown(cx);
        let sidebar_shown = !self.sidebar_hidden || !main_shown;
        // Every pane change renders the workspace, so each page learns here whether it is drawn.
        let panes_drawn = main_shown && stage_extensions.is_none() && settings.is_none();
        for (id, browser) in &self.browsers {
            let shown = panes_drawn
                && self.panes.iter().any(|pane| match pane {
                    Pane::Browser(b) => b == browser,
                    Pane::Session(s) => s.entity_id() == *id && self.stacked.get(id) == Some(&true),
                    _ => false,
                });
            browser.read(cx).set_shown(shown, cx);
        }
        // One glass panel: the rail's column, a hairline, then the sidebar's content.
        let shell = {
            let content = sidebar_shown.then(|| {
                div()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "sidebar".into())
                    .child(sidebar)
            });
            let card = aurora::card(false, cx).bg(aurora::glass(cx));
            on_glass(
                card,
                h_flex().size_full().child(rail).children(content),
                [4.; 4],
                cx,
            )
        };
        let main = main_shown.then(|| {
            if let Some(view) = stage_extensions {
                return resizable_panel().child(div().size_full().child(view));
            }
            // Keyed by count: each split starts with equal widths.
            let panes = h_resizable(("panes", self.panes.len()))
                .with_handle_appearance(aurora::handle())
                .children(panes);
            // The row's width: whether a browser fits beside its session.
            let width = self.panes_width.clone();
            let probe = canvas(|b, _, _| b.size.width, move |_, w, _, _| width.set(w))
                .absolute()
                .size_full();
            let panes = div().relative().size_full().child(panes).child(probe);
            let terminal = resizable_panel()
                .size(px(TERMINAL_HEIGHT))
                .fixed()
                .visible(self.terminal_visible)
                .child(terminal);
            let center = v_resizable("center")
                .with_handle_appearance(aurora::handle())
                .child(resizable_panel().child(panes))
                .child(terminal);
            resizable_panel().child(center)
        });
        // With the main area, the toolbar spans it and the inspector, beside the full-height
        // shell (the card's border and the panel's inset take 10 px of the shell's width).
        // Alone, the sidebar takes the main area's width. Both are the same row, so the rail
        // keeps its focus when a wide panel comes and goes.
        let columns = match main {
            Some(main) => {
                let width = match sidebar_shown {
                    true => crate::sidebar::RAIL_WIDTH + SIDEBAR_WIDTH + 10.,
                    false => crate::sidebar::RAIL_WIDTH + 10.,
                };
                let agents = resizable_panel()
                    .size(px(SIDEBAR_WIDTH))
                    .fixed()
                    .visible(agents.is_some())
                    .child(div().size_full().children(agents));
                let bar = (self.settings_view.is_none())
                    .then(|| bottom_bar.take())
                    .flatten();
                let stage = v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(top_bar)
                    .child(
                        div().flex_1().min_h_0().child(
                            h_resizable("stage")
                                .with_handle_appearance(aurora::handle())
                                .children([main, agents]),
                        ),
                    )
                    // The window's 4 px padding is the bar's too: it ends at the window's edge.
                    .children(bar.map(|bar| div().flex_none().mb(px(-4.)).child(bar)));
                h_flex()
                    .size_full()
                    .child(div().flex_none().h_full().w(px(width)).child(shell))
                    .child(stage)
            }
            None => h_flex()
                .size_full()
                .child(div().flex_1().min_w_0().h_full().child(shell))
                .children(agents.map(|agents| {
                    div()
                        .flex_none()
                        .h_full()
                        .w(px(SIDEBAR_WIDTH))
                        .child(agents)
                })),
        };

        div()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::new_session))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(Self::new_terminal))
            .on_action(cx.listener(Self::close_terminal_action))
            .on_action(cx.listener(Self::next_terminal_action))
            .on_action(cx.listener(Self::prev_terminal_action))
            .on_action(cx.listener(Self::toggle_agents))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::close_focused_pane))
            .on_action(cx.listener(Self::toggle_browser))
            .on_action(cx.listener(Self::toggle_review))
            .on_action(cx.listener(Self::toggle_devtools))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::toggle_done))
            .on_action(cx.listener(Self::focus_next_pane))
            .on_action(cx.listener(Self::focus_prev_pane))
            .on_action(cx.listener(Self::focus_pane_action))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::open_palette))
            .on_action(cx.listener(Self::filter_sessions))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings(Section::Ai, None, window, cx)
            }))
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .size_full()
                    .child(match settings {
                        Some(view) => div().flex_1().min_h_0().child(view).into_any_element(),
                        None => div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .p(px(4.))
                            .child(columns)
                            .into_any_element(),
                    })
                    .children(bottom_bar),
            )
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

fn fork_failure(error: &AgentError) -> String {
    format!("Could not fork session: {error}")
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

/// An extension's answer to a request that no longer waits, or never did (HOST-07, QST-04).
fn not_pending(request: u64) -> String {
    format!("Request {request} is already answered or unknown")
}

/// ACP's names: `end_turn`, `cancelled`, `max_tokens`, `refusal`, or the agent's own.
fn stop_reason(reason: &StopReason) -> String {
    match reason {
        StopReason::EndTurn => "end_turn".into(),
        StopReason::Cancelled => "cancelled".into(),
        StopReason::MaxTokens => "max_tokens".into(),
        StopReason::Refusal => "refusal".into(),
        StopReason::Other(other) => other.clone(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext as _, ElementId, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
        VisualTestContext, point, px, size,
    };
    use wai_agent::{AgentError, PromptBlock, SessionEvent, SessionSummary};
    use wai_settings::{
        AgentConfig, AppState, Change, OpenSession, Settings, ThemeChoice, ThemeSettings, shown,
        unapproved,
    };

    use serde_json::{Value, json};
    use wai_ext::HostEvent;

    use super::{Pane, Workspace};
    use crate::agents::{AgentStatus, RegistryEvent};
    use crate::app::{self, ToggleTerminal};
    use crate::chat::{ChatEvent, ChatItem, ChatSession, NoticeKind, TurnState, signed_out};
    use crate::ext_sessions;
    use crate::notify;
    use crate::sidebar::canonical;
    use crate::sidebar::tests::label;

    pub(crate) fn open(
        cx: &mut TestAppContext,
        settings: Settings,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        open_at(cx, settings, None)
    }

    /// `open`, keeping the state in `state_path` (never the real `~/.config/wai/state.json`).
    pub(crate) fn open_at(
        cx: &mut TestAppContext,
        mut settings: Settings,
        state_path: Option<PathBuf>,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        // The terminal never loads the developer's shell or its rc files.
        let shell = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
        settings.terminal.shell = Some(shell.into());
        cx.update(|cx| app::init(&settings, cx));
        let project = std::env::temp_dir();
        let fresh = state_path.is_none();
        // Under a `Root`, like the app's window: notifications need its state.
        let (_, workspace) = cx
            .update(|cx| {
                gpui_kit::open_window(Default::default(), cx, |window, cx| {
                    // No global git excludes: they come from the developer's ~/.gitconfig.
                    cx.new(|cx| Workspace::new(project, settings, state_path, false, window, cx))
                })
            })
            .expect("open window");
        // set_project re-reads the user's templates: never the developer's.
        workspace.update(cx, |w, _| {
            w.user_dir = std::env::temp_dir().join("wai-no-config");
            w.claude_home = std::env::temp_dir().join("wai-no-claude");
            w.claude_program = Some(std::env::temp_dir().join("wai-no-claude/claude"));
            w.gh = None; // never the developer's `gh`: a test that needs one sets the fake
            // The inspector is on by default; most tests look at the sidebar's Agents tab.
            if fresh {
                w.agents_right = false;
            }
        });
        let window = cx.update(|cx| cx.windows()[0]);
        let cx = Box::leak(Box::new(VisualTestContext::from_window(window, cx)));
        (workspace, cx)
    }

    /// Settings whose default agent `fake` is `wai-fake-agent <flag>`.
    pub(crate) fn fake_settings(flag: &str) -> Settings {
        // `target/<profile>/wai-fake-agent`, next to the test binary's `deps/`.
        let name = format!("wai-fake-agent{}", std::env::consts::EXE_SUFFIX);
        let fake: PathBuf = std::env::current_exe()
            .unwrap()
            .ancestors()
            .map(|dir| dir.join(&name))
            .find(|path| path.is_file())
            .expect("run `cargo build -p wai-agent --bin wai-fake-agent` first");
        let command = format!("{} {flag}", wai_agent::quote(&fake));
        Settings {
            default_agent: Some("fake".into()),
            agents: [("fake".into(), AgentConfig { command })].into(),
            ..Default::default()
        }
    }

    /// `fake_settings` whose `session/new` waits for the returned gate file to exist.
    pub(crate) fn gated(flags: &str, dir: &Path) -> (Settings, PathBuf) {
        let gate = dir.join("gate");
        let flags = format!("{flags} --new-session-gate {}", wai_agent::quote(&gate));
        (fake_settings(&flags), gate)
    }

    /// Starts a session with the default agent, without the ⌘N entry point or any wait.
    pub(crate) fn start_unwaited(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                let agent = w.default_agent().unwrap();
                w.start_session(agent, None, false, None, window, cx)
            })
        });
    }

    /// Starts a session with the default agent, without the ⌘N entry point, and waits for it.
    pub(crate) fn start_now(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<ChatSession> {
        let before = workspace.read_with(cx, |w, _| w.sessions.len());
        start_unwaited(workspace, cx);
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() > before)
        });
        workspace.read_with(cx, |w, _| w.sessions[before].clone())
    }

    /// Real agent I/O runs outside the test scheduler: sleep, run, check, for up to 10 s
    /// (30 s on Windows, whose runner starts the fake agents slower under the full suite's load).
    pub(crate) fn wait_until(
        cx: &mut VisualTestContext,
        what: &str,
        mut done: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(if cfg!(windows) { 30 } else { 10 });
        while !done(cx) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
            // Test timers run on a fake clock: keep it in step with the real one.
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
    }

    /// The fake agent with `n` history sessions, all in the test project (the temp dir).
    pub(crate) fn history_settings(n: usize) -> Settings {
        let cwd = std::env::temp_dir();
        fake_settings(&format!(
            "--sessions {n} --sessions-cwd {}",
            wai_agent::quote(&cwd)
        ))
    }

    fn history_rows(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
        workspace.read_with(cx, |w, _| w.history_rows().len())
    }

    /// Starts the agent and waits for its `n` history rows; returns them.
    pub(crate) fn load_history(
        workspace: &Entity<Workspace>,
        n: usize,
        cx: &mut VisualTestContext,
    ) -> Vec<SessionSummary> {
        workspace.update(cx, |w, cx| w.start_agent(cx));
        wait_until(cx, "the history", |cx| history_rows(workspace, cx) == n);
        workspace.read_with(cx, |w, _| w.history_rows().into_iter().cloned().collect())
    }

    #[gpui_kit::test]
    fn no_default_opens_settings_on_new_session(cx: &mut TestAppContext) {
        let settings = Settings {
            default_agent: None,
            ..fake_settings("")
        };
        let (workspace, cx) = open(cx, settings);
        cx.simulate_keystrokes("secondary-n");
        workspace.read_with(cx, |w, cx| {
            let view = w.settings_view().expect("the settings modal");
            assert_eq!(view.read(cx).section(), crate::settings_view::Section::Ai);
            assert_eq!(view.read(cx).notice().as_deref(), Some(super::CHOOSE_AI));
            assert!(matches!(w.panes.as_slice(), [Pane::Empty(_)]));
            assert!(w.registry.read(cx).status("fake").is_none());
        });
    }

    #[gpui_kit::test]
    fn new_session_opens_a_draft_without_starting_anything(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("pid");
        let flag = format!("--pid-file {}", wai_agent::quote(&pid));
        let (workspace, cx) = open(cx, fake_settings(&flag));

        cx.simulate_keystrokes("secondary-n");
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| {
            assert!(matches!(w.panes[0], Pane::Draft(_)));
            assert_eq!(w.drafts.len(), 1);
            assert!(w.sessions.is_empty());
            assert!(w.registry.read(cx).status("fake").is_none());
        });
        assert!(!pid.exists(), "no agent process started");
    }

    #[gpui_kit::test]
    fn every_entry_point_opens_a_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        workspace.update(cx, |w, _| {
            w.templates = vec![template("t", Some("fake"), "Write tests")]
        });
        let drafts = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.drafts.len());
        let last = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.drafts.last().unwrap().read(cx).text(cx))
        };
        let untouched = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.sessions.is_empty() && w.registry.read(cx).status("fake").is_none()
            })
        };

        click("sessions-new", cx);
        assert_eq!(drafts(cx), 1);
        assert!(untouched(cx));

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click("tab-sessions", cx);
        });
        assert_eq!(drafts(cx), 2);
        assert!(untouched(cx));

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.start_template(0, window, cx)));
        assert_eq!(drafts(cx), 3);
        assert_eq!(last(cx), "Write tests");
        assert!(untouched(cx));

        let ext = wai_ext::ExtId::new("opener").unwrap();
        let command = wai_ext::CommandSpec {
            id: "review".into(),
            title: "Review".into(),
            prompt: Some("Review".into()),
        };
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.run_ext_command(&ext, command, window, cx))
        });
        assert_eq!(drafts(cx), 4);
        assert_eq!(last(cx), "Review");
        assert!(untouched(cx));
    }

    /// ⌘W on a draft never sent discards it: no session, nothing left in the Open list.
    #[gpui_kit::test]
    fn closing_a_blank_draft_discards_it(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_keystrokes("secondary-n secondary-w");
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert!(matches!(w.panes[..], [Pane::Empty(None)]));
        });
    }

    /// The start hint shows only while no session is open; then an empty pane is blank.
    #[gpui_kit::test]
    fn empty_pane_hint_only_without_sessions(cx: &mut TestAppContext) {
        use crate::sidebar::tests::label;
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        assert!(label(("new-session", 0usize), cx).is_some());
        start_now(&workspace, cx);
        workspace.update(cx, |w, cx| {
            w.panes.push(Pane::Empty(None));
            cx.notify();
        });
        assert!(label(("new-session", 1usize), cx).is_none());
    }

    #[gpui_kit::test]
    fn new_session_twice_gives_two_drafts(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_keystrokes("secondary-n secondary-n");
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.drafts.len(), 2);
            assert_eq!(w.panes[0].draft(), Some(&w.drafts[1]));
        });
    }

    #[gpui_kit::test]
    fn sending_a_draft_starts_one_session_in_its_folder(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("hello");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 1)
        });
        let session = workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert_eq!(w.panes[0].session(), w.sessions.first());
            w.sessions[0].clone()
        });
        session.read_with(cx, |s, _| {
            assert_eq!(canonical(&s.cwd), canonical(&std::env::temp_dir()));
            assert_eq!(
                s.model.items[0],
                ChatItem::User {
                    text: "hello".into()
                }
            );
        });
        wait_until(cx, "the reply", |cx| {
            session.read_with(cx, |s, _| {
                s.model.items.iter().any(
                    |i| matches!(i, ChatItem::Agent { text } if text.contains("Hello from fake agent")),
                )
            })
        });
    }

    #[gpui_kit::test]
    fn failed_start_keeps_the_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a").unwrap();
        let (workspace, cx) = open(cx, fake_settings("--require-auth"));
        cx.simulate_keystrokes("secondary-n");
        let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
        cx.update(|window, cx| draft.update(cx, |d, cx| d.attach(&[file], window, cx)));
        cx.simulate_input("hello");
        cx.simulate_keystrokes("enter");

        wait_until(cx, "the notice", |cx| {
            draft.read_with(cx, |d, _| d.notice == Some(signed_out("fake")))
        });
        draft.read_with(cx, |d, cx| {
            assert!(d.starting.is_none());
            assert_eq!(d.text(cx), "@a.txt hello");
        });
        workspace.read_with(cx, |w, _| {
            assert!(w.sessions.is_empty());
            assert_eq!(w.panes[0].draft(), Some(&draft));
        });
    }

    #[gpui_kit::test]
    fn send_to_a_missing_folder_keeps_the_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_keystrokes("secondary-n");
        let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
        draft.update(cx, |d, _| d.folder = gone.clone());
        cx.simulate_input("hello");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        draft.read_with(cx, |d, cx| {
            let want = format!("The folder {} no longer exists.", shown(&gone));
            assert_eq!(d.notice.as_deref(), Some(want.as_str()));
            assert!(d.starting.is_none());
            assert_eq!(d.text(cx), "hello");
        });
        workspace.read_with(cx, |w, cx| {
            assert!(w.registry.read(cx).status("fake").is_none());
        });
    }

    /// A draft is never saved: the state has no session for it and a relaunch has none.
    #[gpui_kit::test]
    fn drafts_are_not_saved(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("x");
        workspace.read_with(cx, |w, cx| w.save_state(cx));
        assert!(AppState::load(&path).open_sessions.is_empty());

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert!(matches!(w.panes[..], [Pane::Empty(None)]));
        });
    }

    #[gpui_kit::test]
    fn choosing_a_default_clears_the_notice(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let settings = Settings {
            default_agent: None,
            ..fake_settings("")
        };
        let (workspace, cx) = open(cx, settings);
        cx.simulate_keystrokes("secondary-n");
        let view = workspace.read_with(cx, |w, _| w.settings_view().expect("the settings modal"));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.apply_settings(fake_settings(""), vec![], window, cx)
            })
        });
        assert_eq!(view.read_with(cx, |v, _| v.notice()), None);
    }

    #[gpui_kit::test]
    fn choosing_a_default_starts_it(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let fake = Settings {
            default_agent: None,
            ..fake_settings("")
        };
        let file = format!(
            "[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
            fake.agents["fake"].command
        );
        let (workspace, cx, _dir) = live(cx, fake, Some(&file));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.change_setting(Change::DefaultAgent("fake".into()), window, cx)
            })
        });
        wait_until(cx, "the agent", |cx| {
            workspace.read_with(cx, |w, cx| {
                matches!(
                    w.registry.read(cx).status("fake"),
                    Some(AgentStatus::Ready(_))
                )
            })
        });
        cx.simulate_keystrokes("secondary-n");
        workspace.read_with(cx, |w, cx| {
            let draft = w.panes[0].draft().expect("a draft");
            assert_eq!(draft.read(cx).agent, "fake");
        });
    }

    #[gpui_kit::test]
    fn new_session_appears_in_open_list(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        let start = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.start_session("fake".into(), None, false, None, window, cx)
                })
            })
        };

        start(cx);
        workspace.read_with(cx, |w, _| {
            assert!(
                matches!(&w.panes[0], Pane::Preparing { agent, .. } if agent == "fake"),
                "the pane is reserved while the agent prepares the session"
            )
        });
        // Ignored: the pane is already waiting for a session.
        start(cx);
        workspace.read_with(cx, |w, _| assert_eq!(w.starting.get("fake"), Some(&1)));

        std::fs::write(&gate, "").unwrap();
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1);
            assert_eq!(w.panes[0].session(), w.sessions.first());
        });
    }

    /// An agent may describe a session (title, usage, commands) before `new_session` returns:
    /// those events wait for the session, up to 1,000 of them.
    #[gpui_kit::test]
    fn events_before_the_session_lands_are_replayed(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session("fake".into(), None, false, None, window, cx)
            })
        });
        let preparing = |w: &Workspace, _: &_| matches!(w.panes[0], Pane::Preparing { .. });
        assert!(workspace.read_with(cx, preparing));
        registry.update(cx, |_, cx| {
            for i in 0..=1_000 {
                cx.emit(RegistryEvent::Session {
                    agent: "fake".into(),
                    session: "fake-1".into(),
                    event: SessionEvent::Title(format!("title {i}")),
                });
            }
        });

        std::fs::write(&gate, "").unwrap();
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
        });
        let title = workspace.read_with(cx, |w, cx| {
            w.panes[0].session().unwrap().read(cx).model.title.clone()
        });
        // The 1,001st event was dropped.
        assert_eq!(title.as_deref(), Some("title 999"));
    }

    /// ⌘W on a "Preparing…" pane only takes it off the screen: the session still opens, in the
    /// sidebar.
    #[gpui_kit::test]
    fn hide_while_preparing_still_opens_the_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));

        start_unwaited(&workspace, cx);
        cx.simulate_keystrokes("secondary-w");
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Empty(None)]))
        });
        start_unwaited(&workspace, cx);
        wait_until(cx, "both sessions to land", |cx| {
            workspace.read_with(cx, |w, _| {
                w.starting.get("fake") == Some(&0) && w.panes[0].session().is_some()
            })
        });

        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 2, "both sessions open");
            assert_eq!(w.panes[0].session(), w.sessions.last());
        });
    }

    /// R87: a session pane's × does what ⌘W does there, focused or not: its pane goes and the
    /// session stays open in the sidebar, running.
    #[gpui_kit::test]
    fn close_button_hides_its_own_pane(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for (row, side) in rows.iter().zip([false, true]) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
        }
        let first = pane_session(&workspace, 0, cx);
        let second = pane_session(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(0, window, cx)));

        cx.update(|window, cx| {
            window.render_frame(cx);
            let pane = ElementId::View(second.entity_id());
            window.within(pane).click("session-close", cx);
        });

        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.panes[0].session(), Some(&first));
            assert!(w.sessions.contains(&second), "it stays in the open list");
        });

        // A click's mouse-down already focuses its pane; the × pressed from the keyboard does
        // not, and still hides its own pane.
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show(second.clone(), true, window, cx);
                w.focus_pane(0, window, cx);
            })
        });
        second.update(cx, |_, cx| cx.emit(ChatEvent::Hide));
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.panes[0].session(), Some(&first));
        });

        // ⌘W on the last pane leaves it empty; both sessions stay open.
        cx.simulate_keystrokes("secondary-w");
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Empty(None)]));
            assert_eq!(w.sessions, [first.clone(), second.clone()]);
        });
    }

    /// An Open row's × ends that session: it leaves the open list and the pane showing it goes.
    #[gpui_kit::test]
    fn open_row_close_ends_the_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(3));
        let rows = load_history(&workspace, 3, cx);
        for (row, side) in rows.iter().zip([false, false, true]) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
        }
        let close = |session: &Entity<crate::chat::ChatSession>, cx: &mut VisualTestContext| {
            let ix = workspace.read_with(cx, |w, _| w.sessions.iter().position(|s| s == session));
            reveal(("open-close", ix.unwrap()), cx);
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click(("open-close", ix.unwrap()), cx);
            });
        };
        let (left, right) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        // A plain click shows the session alone (work areas D9): the first is open, in no pane.
        let hidden = workspace.read_with(cx, |w, _| {
            w.sessions
                .iter()
                .find(|s| ![&left, &right].contains(s))
                .cloned()
        });

        close(&hidden.expect("a session in no pane"), cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions, [left.clone(), right.clone()]);
            assert_eq!(w.panes.len(), 2, "no pane showed it");
        });

        close(&right, cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions, std::slice::from_ref(&left));
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.panes[0].session(), Some(&left));
        });
    }

    /// The Settings modal leaves the panes alone: the open session keeps its pane and stays in the
    /// Open list, and Escape closes the modal.
    #[gpui_kit::test]
    fn settings_modal_leaves_the_panes_alone(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(1));
        let rows = load_history(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        let session = pane_session(&workspace, 0, cx);

        cx.simulate_keystrokes("secondary-,");
        workspace.read_with(cx, |w, _| {
            assert!(w.settings_view().is_some());
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.panes[0].session(), Some(&session));
        });
        cx.simulate_keystrokes("escape");
        workspace.read_with(cx, |w, _| {
            assert!(w.settings_view().is_none());
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.panes[0].session(), Some(&session));
            assert_eq!(w.sessions, std::slice::from_ref(&session));
        });
    }

    /// The top bar's Settings button opens the modal; Escape closes it.
    #[gpui_kit::test]
    fn settings_button_opens_the_modal(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let shown = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.settings_view().is_some())
        };
        click("topbar-settings", cx);
        assert!(shown(cx));
        cx.simulate_keystrokes("escape");
        assert!(!shown(cx));
    }

    /// Draws a frame and returns `id`'s bounds, if it is drawn.
    fn drawn(id: &'static str, cx: &mut VisualTestContext) -> Option<gpui_kit::Bounds<Pixels>> {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.debug_bounds(id)
    }

    /// A lone empty pane's × closes the main area: the sidebar takes its width until something
    /// opens in a pane, and closing that pane leaves an empty pane. In a split, an empty pane's
    /// × drops that pane.
    #[gpui_kit::test]
    fn lone_empty_pane_closes_the_main_area(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_resize(size(px(1400.), px(900.)));
        click("pane-close", cx);
        assert!(drawn("pane-0", cx).is_none());
        let sidebar = drawn("sidebar", cx).expect("sidebar drawn");
        assert!(sidebar.size.width > px(1000.), "{sidebar:?}");

        start_now(&workspace, cx);
        assert!(drawn("pane-0", cx).is_some());
        let sidebar = drawn("sidebar", cx).expect("sidebar drawn");
        assert_eq!(sidebar.size.width, px(super::SIDEBAR_WIDTH));
        workspace.update(cx, |w, _| w.panes.push(Pane::Empty(None)));
        click("pane-close", cx);
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_)]));
            assert_eq!(w.sessions.len(), 1, "the session stays open");
        });

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(0, window, cx)));
        assert!(drawn("pane-0", cx).is_some(), "an empty pane is left");
        cx.simulate_keystrokes("secondary-w");
        assert!(drawn("pane-0", cx).is_none());
    }

    /// The terminal lives in the main area: it goes with it, and showing it brings the area back.
    #[gpui_kit::test]
    fn terminal_goes_with_the_main_area(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the terminal runs a real shell
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        assert!(drawn("terminal", cx).is_some());
        click("pane-close", cx);
        assert!(drawn("pane-0", cx).is_none() && drawn("terminal", cx).is_none());
        assert!(!workspace.read_with(cx, |w, _| w.terminal_visible));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.toggle_terminal(&ToggleTerminal, window, cx))
        });
        assert!(drawn("pane-0", cx).is_some() && drawn("terminal", cx).is_some());
    }

    /// ⌘B, the top bar's button and the selected rail icon hide the sidebar and show it again;
    /// another rail icon shows it on its tab. Hiding it in a closed main area brings that back.
    #[gpui_kit::test]
    fn sidebar_hides_and_shows(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_resize(size(px(1400.), px(900.)));
        let shown = |cx: &mut VisualTestContext| {
            let drawn = drawn("sidebar", cx).is_some();
            assert_eq!(drawn, workspace.read_with(cx, |w, _| !w.sidebar_hidden));
            drawn
        };
        let pane = drawn("pane-0", cx).expect("pane drawn");
        cx.simulate_keystrokes("secondary-b");
        assert!(!shown(cx));
        let wide = drawn("pane-0", cx).expect("pane drawn");
        assert!(wide.size.width > pane.size.width, "{wide:?} {pane:?}");
        cx.simulate_keystrokes("secondary-b");
        assert!(shown(cx));

        cx.simulate_keystrokes("secondary-b");
        assert!(!shown(cx));
        click("topbar-sidebar", cx);
        assert!(shown(cx));

        click("tab-sessions", cx);
        assert!(!shown(cx));
        click("tab-files", cx);
        assert!(shown(cx));
        assert_eq!(
            workspace.read_with(cx, |w, _| w.sidebar_tab),
            crate::sidebar::SidebarTab::Files
        );

        click("pane-close", cx);
        assert!(drawn("pane-0", cx).is_none());
        cx.simulate_keystrokes("secondary-b");
        assert!(!shown(cx));
        assert!(drawn("pane-0", cx).is_some(), "the main area comes back");
    }

    /// Both are saved on each change and come back at launch, never both gone.
    #[gpui_kit::test]
    fn sidebar_and_main_area_are_restored(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            sidebar_hidden: true,
            main_closed: true,
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
        assert!(drawn("sidebar", cx).is_none() && drawn("pane-0", cx).is_some());

        cx.simulate_keystrokes("secondary-b");
        let state = AppState::load(&path);
        assert!(!state.sidebar_hidden && !state.main_closed);
        click("pane-close", cx);
        assert!(AppState::load(&path).main_closed);
    }

    fn center_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Point<Pixels> {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        })
    }

    /// Drags from `from` to `x` of the way across pane `ix`, at its middle. Each event has its
    /// own update, as on a real window (`window.drag` sends them all in one): a pane's
    /// mouse-down focus, deferred, lands before the drop.
    pub(crate) fn drag_to_pane(from: Point<Pixels>, ix: usize, x: f32, cx: &mut VisualTestContext) {
        let pane = cx
            .debug_bounds(format!("pane-{ix}").leak())
            .expect("pane drawn");
        let to = point(pane.left() + pane.size.width * x, pane.center().y);
        let none = Modifiers::none();
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        for at in [from + point(px(8.), px(0.)), to] {
            cx.simulate_mouse_move(at, MouseButton::Left, none);
            cx.update(|window, cx| window.render_frame(cx));
        }
        cx.simulate_mouse_up(to, MouseButton::Left, none);
    }

    /// R89: an Open row dropped on a pane's right quarter opens in a new pane there, focused.
    #[gpui_kit::test]
    fn drag_open_row_to_right_edge_splits(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for row in &rows {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, false, window, cx)));
        }
        // The second took the only pane: the first is open in none.
        let (first, second) =
            workspace.read_with(cx, |w, _| (w.sessions[0].clone(), w.sessions[1].clone()));
        assert_eq!(pane_session(&workspace, 0, cx), second);

        let from = center_of(("open", 0usize), cx);
        drag_to_pane(from, 0, 0.9, cx);

        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2);
            assert_eq!(w.panes[0].session(), Some(&second));
            assert_eq!(w.panes[1].session(), Some(&first));
            assert_eq!(w.focused_pane, 1);
        });
    }

    /// An Agents card drags like an Open row: dropped on a pane's right quarter, its session
    /// opens in a new pane there.
    #[gpui_kit::test]
    fn drag_agent_card_to_right_edge_splits(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for row in &rows {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, false, window, cx)));
        }
        let (first, second) =
            workspace.read_with(cx, |w, _| (w.sessions[0].clone(), w.sessions[1].clone()));
        assert_eq!(pane_session(&workspace, 0, cx), second);

        click("tab-agents", cx);
        let from = center_of(("agent-card", 0usize), cx);
        drag_to_pane(from, 0, 0.9, cx);

        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2);
            assert_eq!(w.panes[0].session(), Some(&second));
            assert_eq!(w.panes[1].session(), Some(&first));
            assert_eq!(w.focused_pane, 1);
        });
    }

    /// R89: a History row dropped on a pane's center resumes there; the session it replaced
    /// stays open, in no pane.
    #[gpui_kit::test]
    fn history_drop_on_center_keeps_the_replaced_session_open(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        let first = pane_session(&workspace, 0, cx);

        click("seg-history", cx);
        let from = center_of(("history", 1usize), cx);
        drag_to_pane(from, 0, 0.5, cx);

        let shown = pane_session(&workspace, 0, cx);
        assert_eq!(shown.read_with(cx, |s, _| s.id.clone()), rows[1].id);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1);
            assert_eq!(w.sessions.len(), 2);
            assert!(
                w.sessions.contains(&first),
                "the replaced session stays open"
            );
        });
    }

    /// R89: a pane's header dropped on another pane's center swaps the two.
    #[gpui_kit::test]
    fn drag_header_onto_pane_swaps(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for (row, side) in rows.iter().zip([false, true]) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
        }
        let (first, second) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );

        let from = cx.update(|window, cx| {
            window.render_frame(cx);
            let header = window.within(ElementId::View(second.entity_id()));
            header.find("session-title").bounds().center()
        });
        drag_to_pane(from, 0, 0.5, cx);

        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2);
            assert_eq!(w.panes[0].session(), Some(&second));
            assert_eq!(w.panes[1].session(), Some(&first));
            assert_eq!(w.focused_pane, 0);
        });
    }

    /// Nothing floats over the transcript: a lone pane has no header (the toolbar holds the
    /// usage), and a split's headers sit in flow above their transcript.
    #[gpui_kit::test]
    fn pane_header_never_covers_the_transcript(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        cx.update(|window, cx| window.render_frame(cx));
        assert!(
            cx.update(|w, _| w.try_find("session-title").is_none()),
            "a lone pane has no header"
        );
        assert!(cx.update(|w, _| w.try_find("session-close").is_none()));
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[1], true, window, cx)));
        let panes = workspace.read_with(cx, |w, _| {
            w.panes
                .iter()
                .filter_map(|p| p.session().cloned())
                .collect::<Vec<_>>()
        });
        assert_eq!(panes.len(), 2);
        cx.update(|window, cx| {
            window.render_frame(cx);
            for session in &panes {
                let pane = window.within(ElementId::View(session.entity_id()));
                let header = pane.find("session-title").bounds();
                let transcript = pane.find("transcript").bounds();
                assert!(
                    header.bottom() <= transcript.top(),
                    "{header:?} covers {transcript:?}"
                );
            }
        });
    }

    /// R89: a center drop never replaces an editor with unsaved edits: the session opens beside.
    #[gpui_kit::test]
    fn center_drop_keeps_an_unsaved_editor(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "a").unwrap();
        let (workspace, cx) = open(cx, history_settings(1));
        let rows = load_history(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        let session = pane_session(&workspace, 0, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(path, None, window, cx)));
        cx.run_until_parked();
        // The session stays open, in no pane; the editor holds an unsaved tab.
        let editor = workspace.update(cx, |w, _| {
            w.panes.remove(0);
            w.focused_pane = 0;
            match &w.panes[..] {
                [Pane::Editor(editor)] => editor.clone(),
                _ => panic!("the editor pane alone"),
            }
        });
        let tab = editor.read_with(cx, |e, _| e.tabs[0].clone());
        tab.update(cx, |t, _| t.dirty = true);

        let dragged = super::DraggedSession {
            title: "Session".into(),
            source: super::Dragged::Open(session.clone()),
        };
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.drop_session(&dragged, 0, super::Zone::Center, window, cx)
            })
        });

        workspace.read_with(cx, |w, _| {
            assert!(matches!(&w.panes[0], Pane::Editor(e) if *e == editor));
            assert_eq!(w.panes.len(), 2);
            assert_eq!(w.panes[1].session(), Some(&session));
            assert_eq!(w.focused_pane, 1);
        });
        assert!(tab.read_with(cx, |t, _| t.dirty), "the edits stay");
    }

    fn template(name: &str, agent: Option<&str>, prompt: &str) -> wai_settings::Template {
        wai_settings::Template {
            name: name.into(),
            agent: agent.map(Into::into),
            prompt: prompt.into(),
        }
    }

    #[gpui_kit::test]
    fn template_prefills_prompt_without_sending(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        // No templates, no menu.
        assert!(!cx.debug_bounds("sidebar-templates").is_some());
        workspace.update(cx, |w, cx| {
            w.templates = vec![template("review", None, "Review this diff\nline 2")];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-templates").is_some());

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.start_template(0, window, cx));
        });
        workspace.read_with(cx, |w, cx| {
            let draft = w.panes[0].draft().unwrap().read(cx);
            assert_eq!(draft.agent, "fake");
            assert_eq!(draft.text(cx), "Review this diff\nline 2");
            assert!(w.sessions.is_empty(), "nothing started");
        });
    }

    #[gpui_kit::test]
    fn template_unknown_agent_is_error(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        workspace.update(cx, |w, _| {
            w.templates = vec![template("review", Some("ghost"), "x")];
        });
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.start_template(0, window, cx));
        });
        workspace.read_with(cx, |w, _| {
            assert!(matches!(
                &w.panes[0],
                Pane::Empty(Some(m)) if m == "Template \"review\" uses unknown agent \"ghost\""
            ));
            assert!(w.sessions.is_empty());
        });
    }

    #[gpui_kit::test]
    fn templates_reload_on_project_switch(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let (a, b, c) = (tmp_project("a"), tmp_project("b"), tmp_project("c"));
        let toml = |p: &PathBuf, body: &str| {
            std::fs::create_dir_all(p.join(".wai")).unwrap();
            std::fs::write(p.join(".wai/templates.toml"), body).unwrap();
        };
        toml(&a, "[[template]]\nname = \"alpha\"\n");
        toml(
            &b,
            "[[template]]\nname = \"beta\"\n[[template]]\nname = \"gamma\"\n",
        );
        toml(&c, "[[template]]\nprompt = 3\n");
        let names = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| {
                w.templates
                    .iter()
                    .map(|t| t.name.clone())
                    .collect::<Vec<_>>()
            })
        };
        let switch = |p: &PathBuf, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.set_project(p.clone(), window, cx))
            })
        };
        switch(&a, cx);
        assert_eq!(names(cx), ["alpha"]);
        switch(&b, cx);
        assert_eq!(names(cx), ["beta", "gamma"]);
        switch(&c, cx);
        assert!(names(cx).is_empty(), "the malformed file adds nothing");
        // The test window is never dropped: stop the project's watcher before its folder goes,
        // or its event lands on the test scheduler from the watcher's thread.
        switch(&PathBuf::from("/nonexistent"), cx);
        for p in [a, b, c] {
            std::fs::remove_dir_all(p).ok();
        }
    }

    fn tmp_project(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("wai-tpl-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[gpui_kit::test]
    fn history_filters_by_project(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(25));

        // The project is the sessions' folder.
        load_history(&workspace, 25, cx);

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
        });
        assert_eq!(history_rows(&workspace, cx), 0);

        click("seg-history", cx);
        cx.update(|window, cx| window.click("all-projects", cx));
        assert_eq!(history_rows(&workspace, cx), 25);
    }

    /// The old default's rows would resume with the new agent: they go until it lists its own.
    #[gpui_kit::test]
    fn switching_the_default_clears_the_old_history(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        load_history(&workspace, 2, cx);
        let mut settings = workspace.read_with(cx, |w, _| w.settings.clone());
        let other = settings.agents["fake"].clone();
        settings.agents.insert("other".into(), other);
        settings.default_agent = Some("other".into());
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.apply_settings(settings, vec![], window, cx))
        });
        assert_eq!(history_rows(&workspace, cx), 0);
        wait_until(cx, "the new default's history", |cx| {
            history_rows(&workspace, cx) == 2
        });
    }

    #[gpui_kit::test]
    fn open_to_side_caps_at_four_panes(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(5));
        let rows = load_history(&workspace, 5, cx);

        let mut panes = Vec::new();
        for row in &rows {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, true, window, cx)));
            panes.push(workspace.read_with(cx, |w, _| w.panes.len()));
        }

        // The empty pane takes the first; at four, the focused pane takes the fifth.
        assert_eq!(panes, [1, 2, 3, 4, 4]);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 5);

        let focused = workspace.read_with(cx, |w, _| w.focused_pane);
        cx.simulate_keystrokes("secondary-alt-right");
        assert_eq!(
            workspace.read_with(cx, |w, _| w.focused_pane),
            (focused + 1) % 4
        );
        cx.simulate_keystrokes("secondary-alt-left secondary-alt-left");
        assert_eq!(
            workspace.read_with(cx, |w, _| w.focused_pane),
            (focused + 3) % 4
        );
        for (keys, pane) in [("secondary-1", 0), ("secondary-4", 3), ("secondary-2", 1)] {
            cx.simulate_keystrokes(keys);
            assert_eq!(
                workspace.read_with(cx, |w, _| w.focused_pane),
                pane,
                "{keys}"
            );
        }
    }

    #[gpui_kit::test]
    fn fork_opens_side_pane_with_history(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(3));
        let rows = load_history(&workspace, 3, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));

        click("seg-history", cx);
        // A history row's menu offers Fork, and so does an open session's row.
        menu_item(("history", 1usize), "Fork", cx);
        wait_until(cx, "the fork", |cx| {
            workspace.read_with(cx, |w, _| w.panes.len() == 2)
        });
        let session = workspace
            .read_with(cx, |w, _| w.panes[1].session().cloned())
            .expect("the fork opens to the side");
        wait_until(cx, "the replay", |cx| {
            session.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && s.model.items.len() == 2
            })
        });
        session.read_with(cx, |s, _| {
            assert!(s.id.starts_with("fork-"), "{}", s.id);
            assert_eq!(s.model.title.as_deref(), Some("Session 1 (fork)"));
            assert_eq!(
                s.model.items[0],
                ChatItem::User {
                    text: "previous prompt".into()
                }
            );
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 2);
            assert_eq!(w.focused_pane, 1);
        });

        // An open session forks too, by its row.
        cx.update(|window, cx| window.click("tab-sessions", cx));
        menu_item(("open", 0usize), "Fork", cx);
        wait_until(cx, "the second fork", |cx| {
            workspace.read_with(cx, |w, _| w.panes.len() == 3)
        });
        let title = workspace.read_with(cx, |w, cx| {
            w.panes[2].session().unwrap().read(cx).model.title.clone()
        });
        assert_eq!(title.as_deref(), Some("Session 0 (fork)"));
    }

    #[gpui_kit::test]
    fn fork_failure_shows_a_notice_and_adds_no_pane(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let cwd = std::env::temp_dir();
        let flags = format!(
            "--fail-fork --sessions 2 --sessions-cwd {}",
            wai_agent::quote(&cwd)
        );
        let (workspace, cx) = open(cx, fake_settings(&flags));
        load_history(&workspace, 2, cx);
        click("seg-history", cx);

        menu_item(("history", 0usize), "Fork", cx);
        wait_until(cx, "the notice", |cx| {
            cx.update(|window, cx| !window.notifications(cx).is_empty())
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1);
            assert!(w.sessions.is_empty());
        });
        let error = AgentError::Protocol("Internal error".into());
        assert_eq!(
            super::fork_failure(&error),
            "Could not fork session: agent protocol error: Internal error"
        );
    }

    /// Fork loads the copy to replay it, so it needs both capabilities, on the session's agent.
    #[gpui_kit::test]
    fn fork_needs_fork_and_load_on_the_sessions_agent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let mut settings = fake_settings("");
        let plain = fake_settings("--no-load").agents["fake"].clone();
        settings.agents.insert("plain".into(), plain);
        let (workspace, cx) = open(cx, settings);
        workspace.update(cx, |w, cx| {
            w.registry.update(cx, |r, cx| {
                r.handle("fake", cx);
                r.handle("plain", cx);
            })
        });
        wait_until(cx, "both agents", |cx| {
            workspace.read_with(cx, |w, cx| {
                ["fake", "plain"]
                    .iter()
                    .all(|a| matches!(w.registry.read(cx).status(a), Some(AgentStatus::Ready(_))))
            })
        });
        workspace.read_with(cx, |w, cx| {
            assert!(w.can_fork("fake", cx));
            assert!(!w.can_fork("plain", cx), "fork without load is hidden");
            assert!(!w.can_fork("unknown", cx));
        });
    }

    #[gpui_kit::test]
    fn opens_with_one_empty_pane(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1);
            assert!(matches!(w.panes[0], Pane::Empty(None)));
        });
    }

    #[gpui_kit::test]
    fn toggle_terminal_action_flips_visibility(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the terminal runs a real shell
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        assert!(workspace.read_with(cx, |w, _| w.terminal_visible));
        cx.simulate_keystrokes("ctrl-`");
        assert!(!workspace.read_with(cx, |w, _| w.terminal_visible));
    }

    #[gpui_kit::test]
    fn sidebar_and_terminal_keep_260_px(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the terminal runs a real shell
        let (_, cx) = open(cx, Settings::default());
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.simulate_keystrokes("ctrl-`");
        for window in [size(px(1400.), px(900.)), size(px(1000.), px(600.))] {
            cx.simulate_resize(window);
            cx.run_until_parked();
            let sidebar = cx.debug_bounds("sidebar").expect("sidebar drawn");
            let terminal = cx.debug_bounds("terminal").expect("terminal drawn");
            assert_eq!(
                (sidebar.size.width, terminal.size.height),
                (px(super::SIDEBAR_WIDTH), px(super::TERMINAL_HEIGHT)),
                "window {window:?}"
            );
        }
    }

    /// At 700 px, with a 60-character project name and 4 panes, the title gives way and every
    /// action stays inside the window, clear of the title.
    #[gpui_kit::test]
    fn top_bar_fits_narrow_window(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update(cx, |w, cx| {
            // Only its name shows: no folder, no watcher.
            w.project = std::env::temp_dir().join("x".repeat(60));
            w.panes = (0..4).map(|_| Pane::Empty(None)).collect();
            cx.notify();
        });
        cx.simulate_resize(size(px(700.), px(700.)));
        cx.run_until_parked();
        assert!(crate::sidebar::tests::label("bottombar-version", cx).is_some());
        let title = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar-title").bounds()
        });
        let actions = cx.debug_bounds("topbar-actions").expect("actions drawn");
        assert!(actions.right() <= px(700.), "{actions:?}");
        assert!(title.right() <= actions.left(), "{title:?} {actions:?}");
    }

    /// Presses at `from` and moves 1 px: on the macOS title bar, a window move. The test
    /// window's `start_window_move` is `unimplemented!`, so a move panics.
    fn press_and_nudge(from: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.drag(from, from + point(px(1.), px(0.)), cx));
    }

    /// The title bar moves the window on any press inside it; a top-bar action stops that.
    #[gpui_kit::test]
    fn top_bar_actions_do_not_move_the_window(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, Settings::default());
        let palette = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar-palette").bounds().center()
        });
        press_and_nudge(palette, cx);
    }

    /// In full screen the traffic lights leave, and the rail's top row shrinks with them.
    #[cfg(target_os = "macos")]
    #[gpui_kit::test]
    fn rail_drops_the_traffic_light_row_in_full_screen(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, Settings::default());
        let top = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find("tab-sessions").bounds().top()
            })
        };
        let windowed = top(cx);
        cx.update(|window, _| window.toggle_fullscreen());
        assert!(top(cx) < windowed);
    }

    /// Off macOS the native title bar owns the window controls: the rail must not render a
    /// `TitleBar` (whose `WindowControls` would draw a duplicate min/max/close strip overflowing
    /// into the sidebar).
    #[cfg(not(target_os = "macos"))]
    #[gpui_kit::test]
    fn rail_has_no_title_bar_off_macos(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, Settings::default());
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("title-bar").is_none());
            assert!(window.try_find("window-controls").is_none());
        });
    }

    #[gpui_kit::test]
    fn registry_reports_auth_required(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--require-auth"));
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());

        start_unwaited(&workspace, cx);

        wait_until(cx, "SignedOut", |cx| {
            registry.read_with(cx, |r, _| r.status("fake") == Some(&AgentStatus::SignedOut))
        });
    }

    /// claude-agent-acp reports a sign-out when a prompt is sent. After the user signs in, the next
    /// session that starts on the same live process must bring the agent back to `Ready`.
    #[gpui_kit::test]
    fn successful_session_clears_signed_out(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--require-auth-on-prompt"));
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());

        let session = start_now(&workspace, cx).read_with(cx, |s, _| s.id.clone());
        let handle = registry.update(cx, |r, cx| r.handle("fake", cx)).unwrap();
        handle.prompt(session, vec![PromptBlock::Text("hi".into())]);
        wait_until(cx, "SignedOut", |cx| {
            registry.read_with(cx, |r, _| r.status("fake") == Some(&AgentStatus::SignedOut))
        });
        assert_eq!(
            workspace
                .read_with(cx, |w, cx| w.agent_problem(cx))
                .as_deref(),
            Some(
                "fake is not signed in. Open a terminal and run its login (for Claude: claude /login)."
            )
        );

        start_now(&workspace, cx);
        wait_until(cx, "Ready", |cx| {
            registry.read_with(cx, |r, _| {
                matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
            })
        });
        assert_eq!(workspace.read_with(cx, |w, cx| w.agent_problem(cx)), None);
    }

    /// The process ends ~200 ms after the quit hooks: the agents must be killed by then.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn quit_stops_agents(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("agent.pid");
        let flag = format!("--pid-file '{}'", pid_file.display());
        let (workspace, cx) = open(cx, fake_settings(&flag));
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());
        workspace.update(cx, |w, cx| w.start_agent(cx));
        wait_until(cx, "Ready", |cx| {
            registry.read_with(cx, |r, _| {
                matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
            })
        });
        let pid = std::fs::read_to_string(&pid_file).unwrap();

        // What the platform's quit runs: the quit hooks, then the windows close.
        cx.cx.update(|app| app.shutdown());

        let alive = || {
            std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive() {
            assert!(Instant::now() < deadline, "agent {pid} still alive");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The quit hooks have ~200 ms before the process ends: the agents are signalled first,
    /// so a shell slow to die (this one ignores SIGHUP, which costs portable-pty 200 ms) cannot
    /// hold their kill back.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn quit_signals_agents_before_the_terminal(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("agent.pid");
        let flag = format!("--pid-file '{}'", pid_file.display());
        let (workspace, cx) = open(cx, fake_settings(&flag));
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());
        workspace.update(cx, |w, cx| w.start_agent(cx));
        wait_until(cx, "Ready", |cx| {
            registry.read_with(cx, |r, _| {
                matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
            })
        });
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        // The shell ignores SIGHUP, so the terminal's stop holds it ~200 ms before the kill. It
        // marks the agent's death, which it sees only while it still runs: before that stop.
        let seen = dir.path().join("agent-dead");
        cx.simulate_keystrokes("ctrl-`");
        cx.simulate_input(&format!(
            "trap '' HUP; printf wai-%s watching; while kill -0 {} 2>/dev/null; do :; done; : > '{}'",
            pid.trim(),
            seen.display()
        ));
        cx.simulate_keystrokes("enter");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().unwrap());
        wait_until(cx, "the watch", |cx| {
            terminal.read_with(cx, |t, _| {
                t.grid().rows.iter().any(|row| {
                    let text: String = row.iter().map(|run| run.text.as_str()).collect();
                    text.contains("wai-watching")
                })
            })
        });

        cx.cx.update(|app| app.shutdown());

        assert!(seen.exists(), "the terminal stopped before the agent died");
    }

    /// R41: each agent numbers its requests from 1, so a resolution reaches only the sessions of
    /// the agent it came from. Agents `a` and `b` each ask request #1 (`flag`); `a`'s cancels.
    fn resolution_stays_with_its_agent(flag: &str, cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agents are real processes
        let mut settings = fake_settings(flag);
        let fake = settings.agents.remove("fake").unwrap();
        settings.agents = [("a".into(), fake.clone()), ("b".into(), fake)].into();
        settings.default_agent = Some("a".into());
        let (workspace, cx) = open(cx, settings);
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());
        let mut sessions = Vec::new();
        for agent in ["a", "b"] {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.start_session(agent.into(), None, false, None, window, cx)
                })
            });
            let find = |cx: &mut VisualTestContext| {
                workspace.read_with(cx, |w, cx| {
                    w.sessions
                        .iter()
                        .find(|s| s.read(cx).agent == agent)
                        .cloned()
                })
            };
            wait_until(cx, "the session", |cx| find(cx).is_some());
            let session = find(cx).unwrap();
            let id = session.read_with(cx, |s, _| s.id.clone());
            let handle = registry.update(cx, |r, cx| r.handle(agent, cx)).unwrap();
            handle.prompt(id, vec![PromptBlock::Text("go".into())]);
            sessions.push(session);
        }
        let request = |ix: usize, cx: &mut VisualTestContext| {
            sessions[ix].read_with(cx, |s, _| {
                (s.model.waiting.iter().chain(&s.model.items)).find_map(|item| match item {
                    ChatItem::Permission { request, answered } => {
                        Some((request.id, answered.clone()))
                    }
                    ChatItem::Question { request, answered } => {
                        Some((request.id, answered.clone()))
                    }
                    _ => None,
                })
            })
        };
        wait_until(cx, "both requests", |cx| {
            request(0, cx).is_some() && request(1, cx).is_some()
        });
        assert_eq!(request(0, cx), Some((1, None)));
        assert_eq!(request(1, cx), Some((1, None)));

        let (a, id) = sessions[0].read_with(cx, |s, _| (s.agent.clone(), s.id.clone()));
        let handle = registry.update(cx, |r, cx| r.handle(&a, cx)).unwrap();
        handle.cancel(id);
        wait_until(cx, "a's request resolved", |cx| {
            request(0, cx).is_some_and(|(_, answered)| answered.is_some())
        });

        assert_eq!(request(1, cx), Some((1, None)), "b's request still waits");
        let state = sessions[1].read_with(cx, |s, _| s.model.state.clone());
        assert_eq!(state, TurnState::NeedsYou);
    }

    #[gpui_kit::test]
    fn permission_resolution_stays_with_its_agent(cx: &mut TestAppContext) {
        resolution_stays_with_its_agent("--ask-permission", cx);
    }

    #[gpui_kit::test]
    fn question_resolution_stays_with_its_agent(cx: &mut TestAppContext) {
        resolution_stays_with_its_agent("--ask-question", cx);
    }

    /// What `app::run` does once the window is open, but the watcher.
    pub(crate) fn launch(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                let pending = unapproved(&Settings::default(), &w.settings, &w.approved);
                w.ask_approval(pending, window, cx);
                w.start_agent(cx);
                w.restore(window, cx);
            })
        });
    }

    pub(crate) fn saved(agent: &str, id: &str, pane: usize) -> OpenSession {
        OpenSession {
            agent: agent.into(),
            session_id: id.into(),
            cwd: std::env::temp_dir(),
            pane,
            name: None,
            hidden_by: None,
            terminal: false,
            title: None,
            done: false,
            snoozed_until: None,
            snoozed_at: None,
            review_comments: Vec::new(),
            pr: None,
            opened_by: None,
        }
    }

    pub(crate) fn pane_session(
        workspace: &Entity<Workspace>,
        ix: usize,
        cx: &mut VisualTestContext,
    ) -> Entity<crate::chat::ChatSession> {
        workspace.read_with(cx, |w, _| {
            w.panes[ix].session().cloned().expect("a session")
        })
    }

    #[gpui_kit::test]
    fn state_saved_on_new_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        // The config dir does not exist yet on a first run.
        let path = dir.path().join("wai").join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        // Nothing but the built-ins is approved yet: the agent and the shell are asked for.
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }

        start_now(&workspace, cx);

        let state = AppState::load(&path);
        assert_eq!(
            state.open_sessions,
            [OpenSession {
                agent: "fake".into(),
                session_id: "fake-1".into(),
                cwd: canonical(&std::env::temp_dir()),
                pane: 0,
                name: None,
                hidden_by: None,
                terminal: false,
                title: None,
                done: false,
                snoozed_until: None,
                snoozed_at: None,
                review_comments: Vec::new(),
                pr: None,
                opened_by: None,
            }]
        );
        assert_eq!(state.project, Some(canonical(&std::env::temp_dir())));
    }

    /// Sessions come back into their panes, replayed by `load_session`, without notifying, and
    /// the terminal shows again. A session saved in no pane only joins the open list; an agent the
    /// settings no longer have drops its session.
    #[gpui_kit::test]
    fn restore_reopens_sessions(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let sessions = vec![
            saved("fake", "abc", 0),
            saved("ghost", "gone", 1),
            saved("fake", "def", 1),
            saved("fake", "ghi", super::MAX_PANES),
        ];
        let state = AppState {
            open_sessions: sessions,
            terminal_visible: true,
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        cx.deactivate_window();

        launch(&workspace, cx);

        let previous = ChatItem::User {
            text: "previous prompt".into(),
        };
        for ix in 0..2 {
            let session = pane_session(&workspace, ix, cx);
            wait_until(cx, "the replay", |cx| {
                session.read_with(cx, |s, _| {
                    s.model.state == TurnState::Idle && s.model.items.contains(&previous)
                })
            });
        }
        let ids = workspace.read_with(cx, |w, cx| {
            let ids = w
                .panes
                .iter()
                .map(|p| p.session().unwrap().read(cx).id.clone());
            ids.collect::<Vec<_>>()
        });
        assert_eq!(ids, ["abc", "def"]);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 3);
        assert!(workspace.read_with(cx, |w, _| w.terminal_visible && !w.terminals.is_empty()));
        // The ghost's stays for a launch whose settings have its agent.
        let kept = AppState::load(&path).open_sessions;
        let hidden = saved("fake", "ghi", super::MAX_PANES);
        let ghost = saved("ghost", "gone", 1);
        assert_eq!(
            kept,
            [
                saved("fake", "abc", 0),
                saved("fake", "def", 1),
                hidden,
                ghost
            ]
        );
        assert_eq!(notify::sent(), []);
    }

    /// A launch with `abc` in pane 0 and `def` in no pane, as `restore_reopens_sessions`.
    fn launch_one_on_screen(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![
                saved("fake", "abc", 0),
                saved("fake", "def", super::MAX_PANES),
            ],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
        launch(&workspace, cx);
        (workspace, cx)
    }

    fn replayed(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> bool {
        let previous = ChatItem::User {
            text: "previous prompt".into(),
        };
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.items.contains(&previous)
        })
    }

    /// Only the sessions on screen load at launch: one left in the sidebar starts nothing in the
    /// agent until it shows (each load runs an agent process; 60 saved sessions froze a Mac).
    #[gpui_kit::test]
    fn restore_loads_only_sessions_on_screen(cx: &mut TestAppContext) {
        let (workspace, cx) = launch_one_on_screen(cx);

        let shown = pane_session(&workspace, 0, cx);
        wait_until(cx, "the replay", |cx| replayed(&shown, cx));
        let off = workspace.read_with(cx, |w, cx| w.session("fake", "def", cx).unwrap());
        off.read_with(cx, |s, _| {
            assert_eq!(s.model.state, TurnState::Idle);
            assert!(s.model.items.is_empty(), "not loaded");
        });

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(off.clone(), false, window, cx))
        });
        wait_until(cx, "the replay once shown", |cx| replayed(&off, cx));
    }

    /// An extension's prompt to a session not loaded yet loads it, then sends after the replay;
    /// until then its transcript reads as an error (a reader keeps its place).
    #[gpui_kit::test]
    fn extension_prompt_loads_an_unloaded_session(cx: &mut TestAppContext) {
        let (workspace, cx) = launch_one_on_screen(cx);
        let read =
            |w: &Workspace, cx: &gpui_kit::App| w.read_session("fake", "def", None, None, cx);
        assert!(workspace.read_with(cx, read).is_err());

        let prompt = wai_ext::ExtEvent::Prompt {
            agent: "fake".into(),
            session: "def".into(),
            text: "hi".into(),
        };
        let pet = wai_ext::ExtId::new("pet").unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.session_call(pet, prompt, window, cx))
        });

        let off = workspace.read_with(cx, |w, cx| w.session("fake", "def", cx).unwrap());
        wait_until(cx, "the answer", |cx| {
            off.read_with(cx, |s, _| matches!(s.model.items.last(), Some(ChatItem::Agent { text }) if text == "Hello from fake agent"))
        });
        let users: Vec<_> = off.read_with(cx, |s, _| {
            (s.model.items.iter())
                .filter_map(|i| match i {
                    ChatItem::User { text } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        assert_eq!(users, ["previous prompt", "hi"]);
        assert!(workspace.read_with(cx, read).is_ok());
    }

    /// API 1.20: a secret pasted in one window reaches the extension every window runs.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn secret_change_reaches_every_window(cx: &mut TestAppContext) {
        use crate::ext_host::tests::{bodies, install, log_path, logged, workspace_at};

        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"vaults\"\nname = \"Vaults\"\nversion = \"1.0.0\"\n\
            permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n\
            [[contributes.settings]]\nkey = \"token\"\ntype = \"secret\"\nlabel = \"Token\"\n";
        install(tmp.path(), &config, manifest, "", "");
        let (first, cx) = workspace_at(&config, fake_settings(""), cx);
        let (_, second) = cx
            .update(|_, cx| {
                gpui_kit::open_window(Default::default(), cx, |window, cx| {
                    let project = std::env::temp_dir();
                    cx.new(|cx| Workspace::new(project, fake_settings(""), None, false, window, cx))
                })
            })
            .expect("open the second window");
        second.update(cx, |w, cx| {
            w.user_dir = config.clone();
            w.start_extensions(cx);
        });
        let log = log_path(tmp.path(), "vaults");
        logged(&log, "both windows' extensions", cx, |l| {
            bodies(l, "initialize").len() == 2
        });

        let vaults = wai_ext::ExtId::new("vaults").unwrap();
        first.update_in(cx, |w, window, cx| {
            w.set_ext_setting(&vaults, "token", Some("t".into()), window, cx)
        });
        let lines = logged(&log, "both told", cx, |l| {
            bodies(l, "event/settings_changed").len() == 2
        });
        for told in bodies(&lines, "event/settings_changed") {
            assert_eq!(told["settings"], json!({"token": "t"}));
        }
    }

    /// A state whose one session is hidden by `opener`, with `installed` extensions: launched.
    #[cfg(unix)]
    fn launch_hidden<'a>(
        opener: Option<&str>,
        installed: bool,
        flags: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        if installed {
            let manifest = "id = \"opener\"\nname = \"Opener\"\nversion = \"1.0.0\"\napi = \"1.16\"\n\
                permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n";
            crate::ext_host::tests::install(tmp.path(), &config, manifest, flags, "");
        }
        let path = tmp.path().join("state.json");
        let mut session = saved("fake", "abc", super::MAX_PANES);
        session.hidden_by = opener.map(str::to_string);
        let state = AppState {
            open_sessions: vec![session],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
        workspace.update(cx, |w, cx| {
            w.user_dir = config;
            w.start_extensions(cx);
        });
        launch(&workspace, cx);
        (workspace, cx, tmp)
    }

    /// A session hidden by an enabled extension stays hidden after a restart.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn restore_keeps_hidden_sessions_of_an_enabled_opener(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1);
            assert!(w.is_hidden(&w.sessions[0]));
            assert_eq!(w.visible_sessions().count(), 0);
        });
    }

    /// Its opener removed meanwhile: nothing could ever show it, so it is visible.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn restore_unhides_sessions_of_a_missing_opener(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = launch_hidden(Some("gone"), false, "", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1);
            assert!(!w.is_hidden(&w.sessions[0]));
            assert_eq!(w.visible_sessions().count(), 1);
        });
    }

    /// Its opener crashed meanwhile: nothing could show it, so it is visible.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn crashed_opener_unhides_its_sessions(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "--crash", cx);
        wait_until(cx, "the session shows", |cx| {
            workspace.read_with(cx, |w, _| w.visible_sessions().count() == 1)
        });
    }

    /// With only a hidden session open, an empty pane still offers to start one.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn empty_pane_hint_ignores_hidden_sessions(cx: &mut TestAppContext) {
        use crate::sidebar::tests::label;
        let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "", cx);
        workspace.update(cx, |w, cx| {
            assert!(w.is_hidden(&w.sessions[0]));
            w.panes = vec![Pane::Empty(None)];
            cx.notify();
        });
        assert!(label(("new-session", 0usize), cx).is_some());
    }

    /// A session of an agent the settings do not have (a broken file at launch, a pending
    /// command) is not lost: the state keeps it for a launch that can restore it.
    #[gpui_kit::test]
    fn unrestored_sessions_stay_in_the_state(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("x", "1", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
        launch(&workspace, cx);
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert_eq!(AppState::load(&path).open_sessions, [saved("x", "1", 0)]);
    }

    #[gpui_kit::test]
    fn restored_session_keeps_the_agents_model(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let mut settings = fake_settings("--models");
        settings.models.insert("fake".into(), "fake-large".into());
        let (workspace, cx) = open_at(cx, settings, Some(path));
        cx.deactivate_window();
        launch(&workspace, cx);
        let session = pane_session(&workspace, 0, cx);
        wait_until(cx, "the replay", |cx| {
            session.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && !s.model.items.is_empty()
            })
        });
        session.update(cx, |s, cx| s.send_text("which?", cx));
        wait_until(cx, "the reply", |cx| {
            session.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle
                    && s.model.items.iter().any(
                        |i| matches!(i, ChatItem::Agent { text } if text == "model:fake-small"),
                    )
            })
        });
    }

    /// R14: the state keeps no titles; a restored session takes its title from the history.
    #[gpui_kit::test]
    fn restored_session_takes_history_title(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "session-1", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, history_settings(3), Some(path));

        launch(&workspace, cx);

        let session = pane_session(&workspace, 0, cx);
        wait_until(cx, "the history title", |cx| {
            session.read_with(cx, |s, _| s.model.title.as_deref() == Some("Session 1"))
        });
    }

    #[gpui_kit::test]
    fn restore_failure_shows_notice(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "missing-1", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));

        launch(&workspace, cx);

        let session = pane_session(&workspace, 0, cx);
        let notice = ChatItem::Notice {
            text: "Could not restore session missing-1".into(),
            kind: NoticeKind::Info,
        };
        wait_until(cx, "the notice", |cx| {
            session.read_with(cx, |s, _| s.model.items.contains(&notice))
        });
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert_eq!(AppState::load(&path).open_sessions, []);
    }

    /// Once `session` is idle, sends "hi": the `--echo-meta` fake's reply, `meta:<json>`.
    pub(crate) fn meta_reply(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
        let idle = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle)
        };
        wait_until(cx, "the load", idle);
        assert!(session.update(cx, |s, cx| s.send_settled("hi", cx)));
        let echoed = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| {
                let idle = s.model.state == TurnState::Idle;
                let reply = s.model.items.iter().find_map(|item| match item {
                    ChatItem::Agent { text } if text.starts_with("meta:") => Some(text.clone()),
                    _ => None,
                });
                reply.filter(|_| idle)
            })
        };
        wait_until(cx, "the reply", |cx| echoed(cx).is_some());
        echoed(cx).unwrap()
    }

    pub(crate) const ONE_MILLION: &str = r#""CLAUDE_CODE_DISABLE_1M_CONTEXT":"0""#;

    fn reload(session: &Entity<ChatSession>, long: bool, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            session.update(cx, |s, cx| {
                s.long_context = long;
                s.load(false, window, cx)
            })
        });
    }

    #[gpui_kit::test]
    fn long_session_loads_with_meta(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--echo-meta"));
        let session = start_now(&workspace, cx);
        let id = session.read_with(cx, |s, _| s.id.clone());
        workspace.update(cx, |w, _| w.long_context.insert(id));
        reload(&session, true, cx);
        let reply = meta_reply(&session, cx);
        assert!(reply.starts_with(r#"meta:{"claudeCode""#), "{reply}");
        assert!(reply.contains(ONE_MILLION), "{reply}");
    }

    #[gpui_kit::test]
    fn short_session_loads_without_meta(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--echo-meta"));
        let session = start_now(&workspace, cx);
        reload(&session, false, cx);
        assert_eq!(meta_reply(&session, cx), "meta:");
    }

    /// A 1M session comes back at 1M, whether restored at launch or reopened from History.
    #[gpui_kit::test]
    fn restore_sends_meta_for_long_ids(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0)],
            long_context: ["abc".to_string()].into(),
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let flags = format!(
            "--echo-meta --sessions 2 --sessions-cwd {}",
            wai_agent::quote(std::env::temp_dir())
        );
        let (workspace, cx) = open_at(cx, fake_settings(&flags), Some(path.clone()));
        launch(&workspace, cx);
        let session = pane_session(&workspace, 0, cx);
        assert!(session.read_with(cx, |s, _| s.long_context));
        assert!(meta_reply(&session, cx).contains(ONE_MILLION));
        assert!(AppState::load(&path).long_context.contains("abc"));

        let rows = load_history(&workspace, 2, cx);
        let row = rows.iter().find(|r| r.id != "abc").unwrap().clone();
        workspace.update(cx, |w, _| w.long_context.insert(row.id.clone()));
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, true, window, cx)));
        let session = workspace.read_with(cx, |w, cx| w.session("fake", &row.id, cx).unwrap());
        assert!(session.read_with(cx, |s, _| s.long_context));
        assert!(meta_reply(&session, cx).contains(ONE_MILLION));
    }

    #[gpui_kit::test]
    fn fork_inherits_long_context(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let flags = format!(
            "--echo-meta --sessions 1 --sessions-cwd {}",
            wai_agent::quote(std::env::temp_dir())
        );
        let (workspace, cx) = open(cx, fake_settings(&flags));
        let rows = load_history(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        let source = pane_session(&workspace, 0, cx);
        source.update(cx, |s, cx| {
            s.long_context = true;
            cx.emit(ChatEvent::ContextChanged);
        });
        assert!(workspace.read_with(cx, |w, _| w.long_context.contains(&rows[0].id)));

        let (id, cwd) = (rows[0].id.clone(), rows[0].cwd.clone());
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.fork("fake".into(), id, None, cwd, window, cx))
        });
        wait_until(cx, "the fork", |cx| {
            workspace.read_with(cx, |w, _| w.panes.len() == 2)
        });
        let fork = pane_session(&workspace, 1, cx);
        let fork_id = fork.read_with(cx, |s, _| s.id.clone());
        assert!(workspace.read_with(cx, |w, _| w.long_context.contains(&fork_id)));
        assert!(fork.read_with(cx, |s, _| s.long_context));
        assert!(meta_reply(&fork, cx).contains(ONE_MILLION));
    }

    /// A 1M session the agent no longer has keeps its size for a launch that can load it.
    #[gpui_kit::test]
    fn failed_load_keeps_long_context(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "missing-1", 0)],
            long_context: ["missing-1".to_string()].into(),
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings("--echo-meta"), Some(path.clone()));
        launch(&workspace, cx);
        wait_until(cx, "the failure", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.is_empty())
        });
        assert!(workspace.read_with(cx, |w, _| w.long_context.contains("missing-1")));
        assert!(AppState::load(&path).long_context.contains("missing-1"));
    }

    /// API 1.11: a background start takes no pane, not even its extension's last one.
    #[gpui_kit::test]
    fn extension_background_open_takes_no_pane(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let ext = wai_ext::ExtId::new("opener").unwrap();
        let start = |background: bool, cx: &mut VisualTestContext| {
            let n = workspace.read_with(cx, |w, _| w.sessions.len());
            let by = Some((ext.clone(), None, background));
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.start_session("fake".into(), None, false, by, window, cx)
                })
            });
            wait_until(cx, "their session", |cx| {
                workspace.read_with(cx, |w, _| w.sessions.len() == n + 1)
            });
            workspace.read_with(cx, |w, _| w.sessions[n].clone())
        };
        let panes = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| {
                w.panes
                    .iter()
                    .map(|p| p.session().cloned())
                    .collect::<Vec<_>>()
            })
        };

        let first = start(false, cx);
        let before = panes(cx);
        assert!(before.contains(&Some(first)));
        let second = start(true, cx);
        let after = panes(cx);
        assert_eq!(after, before);
        assert!(!after.contains(&Some(second)));
    }

    /// R57: an extension's sessions reuse the pane of its last one (R61: unless the user is in
    /// it), never a pane showing the user's session; with no pane free they open in the open
    /// list only. None takes the focus.
    #[gpui_kit::test]
    fn extension_opens_never_replace_user_sessions(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let mine = start_now(&workspace, cx);
        let ext = wai_ext::ExtId::new("opener").unwrap();
        let theirs = |prompt: &str, cx: &mut VisualTestContext| {
            let n = workspace.read_with(cx, |w, _| w.sessions.len());
            let (prompt, by) = (Some(prompt.to_string()), Some((ext.clone(), None, false)));
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.start_session("fake".into(), prompt, false, by, window, cx)
                })
            });
            wait_until(cx, "their session", |cx| {
                workspace.read_with(cx, |w, _| w.sessions.len() == n + 1)
            });
            workspace.read_with(cx, |w, _| w.sessions[n].clone())
        };

        let first = theirs("one", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2, "a pane beside the user's");
            assert_eq!(w.panes[0].session(), Some(&mine));
            assert_eq!(w.panes[1].session(), Some(&first));
            assert_eq!(w.focused_pane, 0);
        });

        let second = theirs("two", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2, "its last session's pane, no new one");
            assert_eq!(w.panes[0].session(), Some(&mine));
            assert_eq!(w.panes[1].session(), Some(&second));
        });

        // R61: not while the user is in that pane.
        workspace.update(cx, |w, _| w.focused_pane = 1);
        let third = theirs("three", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 3);
            assert_eq!(w.panes[1].session(), Some(&second));
            assert_eq!(w.panes[2].session(), Some(&third));
            assert_eq!(w.focused_pane, 1);
        });

        // Every pane the user's (a session, two starts) but the focused one, empty and saying
        // why their own start failed: none is free (R61: not even the focused empty pane).
        let users = |ticket| Pane::Preparing {
            agent: "fake".into(),
            ticket,
            by_extension: None,
        };
        workspace.update(cx, |w, _| {
            let failed = Pane::Empty(Some("Could not start".into()));
            w.panes = vec![Pane::Session(mine.clone()), users(90), users(91), failed];
            w.focused_pane = 3;
        });
        let fourth = theirs("four", cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), super::MAX_PANES);
            assert_eq!(w.panes[0].session(), Some(&mine));
            assert!(
                w.panes[1..3]
                    .iter()
                    .all(|p| matches!(p, Pane::Preparing { .. }))
            );
            assert!(matches!(&w.panes[3], Pane::Empty(Some(why)) if why == "Could not start"));
            assert!(w.sessions.contains(&fourth), "in the open list only");
        });
    }

    /// A window whose settings watcher looks at a fresh user dir holding `file`.
    pub(crate) fn live<'a>(
        cx: &'a mut TestAppContext,
        settings: Settings,
        file: Option<&str>,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking(); // the watcher thread is real
        let dir = tempfile::tempdir().unwrap();
        if let Some(file) = file {
            std::fs::write(dir.path().join("settings.toml"), file).unwrap();
        }
        let (workspace, cx) = open(cx, settings);
        let user = dir.path().to_path_buf();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.user_dir = user;
                w.watch_settings(window, cx);
            })
        });
        (workspace, cx, dir)
    }

    /// `live` with the fake agent also in the settings file, so `set_project`'s reload keeps it.
    pub(crate) fn fake_live<'a>(
        cx: &'a mut TestAppContext,
        flag: &str,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        tempfile::TempDir,
    ) {
        let settings = fake_settings(flag);
        let file = format!(
            "default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
            settings.agents["fake"].command
        );
        live(cx, settings, Some(&file))
    }

    #[gpui_kit::test]
    fn editing_the_file_applies_the_theme(cx: &mut TestAppContext) {
        let (_workspace, cx, dir) = live(cx, Settings::default(), None);
        assert!(cx.update(|_, cx| cx.theme().is_dark()));
        std::fs::write(dir.path().join("settings.toml"), "theme = \"light\"\n").unwrap();
        wait_until(cx, "the light theme", |cx| {
            cx.update(|_, cx| !cx.theme().is_dark())
        });
    }

    #[gpui_kit::test]
    fn theme_file_in_the_folder_loads_live(cx: &mut TestAppContext) {
        use crate::appearance::catalog::ThemeCatalog;
        use gpui_kit::component::ThemeMode;

        let (_workspace, cx, dir) = live(cx, Settings::default(), None);
        let has = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                ThemeCatalog::global(cx)
                    .find("Mine", ThemeMode::Dark)
                    .is_some()
            })
        };
        let background =
            |cx: &mut VisualTestContext| cx.update(|_, cx| cx.theme().colors.background);
        let bundled = background(cx);
        std::fs::write(
            dir.path().join("settings.toml"),
            "[theme]\ndark = \"Mine\"\n",
        )
        .unwrap();
        cx.run_until_parked();
        assert!(!has(cx));
        let themes = dir.path().join("themes");
        std::fs::create_dir(&themes).unwrap();
        let file = themes.join("mine.json");
        std::fs::write(
            &file,
            r##"{"name":"set","themes":[{"name":"Mine","mode":"dark","colors":{"background":"#101010"}}]}"##,
        )
        .unwrap();
        wait_until(cx, "the theme in the catalog", |cx| has(cx));
        wait_until(cx, "the selected theme drawn", |cx| {
            background(cx) != bundled
        });
        std::fs::remove_file(&file).unwrap();
        wait_until(cx, "the theme gone", |cx| !has(cx));
        wait_until(cx, "the fallback drawn", |cx| background(cx) == bundled);
    }

    #[gpui_kit::test]
    fn disabled_extension_theme_leaves_the_catalog(cx: &mut TestAppContext) {
        use crate::appearance::catalog::ThemeCatalog;
        use gpui_kit::component::ThemeMode;
        use wai_ext::{ExtStore, Source};

        let (workspace, cx, dir) = live(cx, Settings::default(), None);
        let src = dir.path().join("src");
        std::fs::create_dir_all(src.join("themes")).unwrap();
        std::fs::write(
            src.join(wai_ext::MANIFEST_FILE),
            "id = \"sunset\"\nname = \"Sunset\"\nversion = \"0.1.0\"\n\
             [contributes]\nthemes = [\"themes/sunset.json\"]\n",
        )
        .unwrap();
        std::fs::write(
            src.join("themes/sunset.json"),
            r##"{"name":"set","themes":[{"name":"Sunset","mode":"dark","colors":{"background":"#201008"}}]}"##,
        )
        .unwrap();
        let has = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                ThemeCatalog::global(cx)
                    .find("Sunset", ThemeMode::Dark)
                    .is_some()
            })
        };
        let start = |cx: &mut VisualTestContext| {
            workspace.update(cx, |w, cx| w.start_extensions(cx));
            cx.run_until_parked();
        };

        let mut store = ExtStore::open(dir.path());
        let staged = store.stage(&Source::Folder(src)).unwrap();
        let id = store.commit(staged, Vec::new()).unwrap();
        start(cx);
        assert!(has(cx), "an enabled extension's theme is listed");

        store.set_enabled(&id, false).unwrap();
        start(cx);
        assert!(!has(cx), "a disabled extension's theme is gone");
    }

    /// The test platform cannot flip the app's appearance, so the observer's handler runs
    /// directly; it reads the platform's (light) appearance, as the observer does on a change.
    #[gpui_kit::test]
    fn system_mode_switches_with_the_os(cx: &mut TestAppContext) {
        let system = Settings {
            theme: ThemeSettings {
                mode: ThemeChoice::System,
                ..Default::default()
            },
            ..Default::default()
        };
        let (workspace, cx) = open(cx, Settings::default());
        assert!(cx.update(|_, cx| cx.theme().is_dark()));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.settings = system;
                w.appearance_changed(window, cx)
            })
        });
        assert!(cx.update(|_, cx| !cx.theme().is_dark()));

        let dark = Settings {
            theme: ThemeSettings {
                mode: ThemeChoice::Dark,
                ..Default::default()
            },
            ..Default::default()
        };
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.settings = dark;
                w.appearance_changed(window, cx)
            })
        });
        assert!(
            cx.update(|_, cx| !cx.theme().is_dark()),
            "a fixed mode ignores the OS"
        );
    }

    #[gpui_kit::test]
    fn broken_edit_keeps_the_last_good_settings(cx: &mut TestAppContext) {
        let light = Settings {
            theme: ThemeSettings {
                mode: ThemeChoice::Light,
                ..Default::default()
            },
            ..Default::default()
        };
        let (workspace, cx, dir) = live(cx, light, Some("theme = \"light\"\n"));
        std::fs::write(dir.path().join("settings.toml"), "theme = [").unwrap();
        wait_until(cx, "the error", |cx| {
            workspace.read_with(cx, |w, _| w.settings_error.is_some())
        });
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.settings.theme.mode, ThemeChoice::Light)
        });
        assert!(cx.update(|_, cx| !cx.theme().is_dark()));
        assert!(cx.update(|window, cx| !window.notifications(cx).is_empty()));
    }

    #[gpui_kit::test]
    fn own_write_reloads_once_without_a_second_dialog(cx: &mut TestAppContext) {
        let (workspace, cx, _dir) = live(cx, Settings::default(), None);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.change_setting(Change::ThemeMode(ThemeChoice::Light), window, cx)
            })
        });
        wait_until(cx, "the light theme", |cx| {
            cx.update(|_, cx| !cx.theme().is_dark())
        });
        // Past the debounce: a second batch would show up as a second apply.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
        workspace.read_with(cx, |w, _| assert_eq!(w.applied, 1));
        assert!(cx.update(|window, cx| !window.has_active_dialog(cx)));
    }

    #[gpui_kit::test]
    fn deleted_user_file_falls_back_to_first_run(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let settings = history_settings(1);
        let file = format!(
            "default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
            settings.agents["fake"].command
        );
        let (workspace, cx, dir) = live(cx, settings, Some(&file));
        let rows = load_history(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
        });
        std::fs::remove_file(dir.path().join("settings.toml")).unwrap();
        wait_until(cx, "the first-run settings", |cx| {
            workspace.read_with(cx, |w, _| w.default_agent().is_none())
        });
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.sessions.len(), 1);
            let status = w.registry.read(cx).status("fake").cloned();
            assert!(matches!(status, Some(AgentStatus::Ready(_))), "{status:?}");
        });
    }

    #[gpui_kit::test]
    fn project_switch_reloads_settings(cx: &mut TestAppContext) {
        let (workspace, cx, _dir) = live(cx, Settings::default(), None);
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join(".wai")).unwrap();
        std::fs::write(
            project.path().join(".wai/settings.toml"),
            "theme = \"light\"\n",
        )
        .unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.set_project(project.path().to_path_buf(), window, cx)
            })
        });
        assert!(cx.update(|_, cx| !cx.theme().is_dark()));
    }

    #[gpui_kit::test]
    fn changed_command_applies_to_the_next_start(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let settings = history_settings(1);
        let (workspace, cx, dir) = live(cx, settings.clone(), None);
        load_history(&workspace, 1, cx);
        std::fs::write(
            dir.path().join("settings.toml"),
            "default_agent = \"fake\"\n[agents.fake]\ncommand = \"/bin/true\"\n",
        )
        .unwrap();
        wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
        click("approval-allow", cx);
        workspace.read_with(cx, |w, cx| {
            let status = w.registry.read(cx).status("fake").cloned();
            assert!(matches!(status, Some(AgentStatus::Ready(_))), "{status:?}");
            assert_eq!(w.registry.read(cx).command("fake"), Some("/bin/true"));
        });
    }

    #[gpui_kit::test]
    fn shell_change_reaches_the_next_spawn_only(cx: &mut TestAppContext) {
        let (workspace, cx, dir) = live(cx, Settings::default(), None);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.toggle_terminal(&ToggleTerminal, window, cx));
        });
        let shell = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.terminal().unwrap().read(cx).shell.clone())
        };
        let before = shell(cx);
        std::fs::write(
            dir.path().join("settings.toml"),
            "[terminal]\nshell = \"/bin/other\"\n",
        )
        .unwrap();
        wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
        click("approval-allow", cx);
        assert_eq!(shell(cx).as_deref(), Some("/bin/other"));
        assert_ne!(before.as_deref(), Some("/bin/other"));
    }

    #[gpui_kit::test]
    fn reloads_push_a_load_notice_once(cx: &mut TestAppContext) {
        let (workspace, cx, _dir) = live(cx, Settings::default(), None);
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join(".wai")).unwrap();
        std::fs::write(
            project.path().join(".wai/settings.toml"),
            "[agents.x]\ncommand = \"x\"\n",
        )
        .unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.set_project(project.path().to_path_buf(), window, cx);
                w.reload_settings(window, cx);
            })
        });
        assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
    }

    /// The launch's notices count as shown: the first reload does not push them again.
    #[gpui_kit::test]
    fn launch_notices_are_not_pushed_again(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show_load_notices(vec!["x".into()], window, cx);
                let settings = w.settings.clone();
                w.apply_settings(settings, vec!["x".into()], window, cx);
            })
        });
        assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
    }

    /// Right-clicks the element `target`, then clicks the item labelled `item` in its menu.
    pub(crate) fn menu_item(target: impl Into<ElementId>, item: &str, cx: &mut VisualTestContext) {
        use gpui_kit::test::TestQueryExt as _;
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(target).bounds().center()
        });
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        let item = cx.update(|window, cx| {
            window.render_frame(cx);
            let menu: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let found = window.find_all_by_label(item);
            let inside = |label: &&gpui_kit::test::ElementSnapshot| {
                menu.iter().any(|m| label.path().starts_with(m.path()))
            };
            found
                .iter()
                .find(inside)
                .expect("a menu item")
                .bounds()
                .center()
        });
        cx.simulate_mouse_move(item, None, Modifiers::none());
        cx.simulate_click(item, Modifiers::none());
        cx.run_until_parked();
    }

    pub(crate) fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
        cx.run_until_parked();
    }

    /// Moves the mouse onto a row's hover button, which shows it, as before a click.
    pub(crate) fn reveal(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        let id = id.into();
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        });
        cx.simulate_mouse_move(at, None, Modifiers::none());
    }

    /// The approval dialog's text while it is open.
    pub(crate) fn question(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Option<String> {
        let open = cx.update(|window, cx| {
            window.render_frame(cx);
            window.has_active_dialog(cx)
        });
        let titled = cx.debug_bounds("approval-title").is_some();
        let text = workspace.read_with(cx, |w, _| w.asking.first().map(super::approval_text));
        text.filter(|_| open && titled)
    }

    /// `fake` run with `flag`, and a user settings.toml choosing it.
    fn fake_file(flag: &str) -> (String, String) {
        let command = fake_settings(flag).agents["fake"].command.clone();
        let file = format!("default_agent = \"fake\"\n[agents.fake]\ncommand = '''{command}'''\n");
        (command, file)
    }

    /// Writes the user's settings.toml in `dir` and reloads, as the watcher does.
    fn edit_user_file(
        workspace: &Entity<Workspace>,
        dir: &Path,
        file: &str,
        cx: &mut VisualTestContext,
    ) {
        std::fs::write(dir.join("settings.toml"), file).unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.user_dir = dir.into();
                w.reload_settings(window, cx)
            })
        });
        cx.run_until_parked();
    }

    /// A new `agent` session that sends "hi": the agent's reply.
    fn reply(workspace: &Entity<Workspace>, agent: &str, cx: &mut VisualTestContext) -> String {
        let n = workspace.read_with(cx, |w, _| w.sessions.len());
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                let prompt = Some("hi".into());
                w.start_session(agent.into(), prompt, true, None, window, cx)
            })
        });
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() > n)
        });
        let session = workspace.read_with(cx, |w, _| w.sessions[n].clone());
        let text = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| {
                let idle = s.model.state == TurnState::Idle;
                let agent = s.model.items.iter().rev().find_map(|item| match item {
                    ChatItem::Agent { text } => Some(text.clone()),
                    _ => None,
                });
                agent.filter(|_| idle)
            })
        };
        wait_until(cx, "the reply", |cx| text(cx).is_some());
        text(cx).unwrap()
    }

    #[test]
    fn question_shows_line_breaks_escaped() {
        let hidden = wai_settings::Approval::Agent {
            id: "a\nb".into(),
            old: None,
            new: "ok\n\n\nevil".into(),
        };
        assert_eq!(
            super::approval_text(&hidden),
            "a\\nb (new): ok\\n\\n\\nevil"
        );
    }

    #[test]
    fn question_shows_format_characters_escaped() {
        let hidden = wai_settings::Approval::Shell {
            old: None,
            new: "/bin/sh\u{202e}\u{200b}x".into(),
        };
        assert_eq!(
            super::approval_text(&hidden),
            "Terminal shell: system default → /bin/sh\\u{202e}\\u{200b}x"
        );
    }

    fn asked(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.render_frame(cx));
        cx.debug_bounds("confirm-title").is_some()
    }

    fn working(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        open(
            cx,
            fake_settings("--reply 'a b c d e f g h i j' --chunk-delay-ms 1000"),
        )
    }

    fn work(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
        session.update(cx, |s, cx| s.send_text("go", cx));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn quit_asks_while_a_session_works(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        let session = start_now(&workspace, cx);

        cx.simulate_keystrokes("secondary-q");
        assert!(!asked(cx), "an idle session does not stop a quit");

        work(&session, cx);
        cx.simulate_keystrokes("secondary-q");
        assert!(asked(cx));
        cx.update(|window, _| window.find_by_label("1 session is still working"));
        click("cancel", cx);
        assert!(!asked(cx));
        assert_eq!(
            session.read_with(cx, |s, _| s.status().clone()),
            TurnState::Working
        );
    }

    fn staged(file: &Path, sha256: &str) -> crate::update::UpdateStatus {
        crate::update::UpdateStatus::Ready(crate::update::Staged {
            tag: "v9.0.0".into(),
            file: file.into(),
            sha256: sha256.into(),
        })
    }

    fn leave_update(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.leave(super::Leave::Update, window, cx));
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn restart_asks_while_a_session_works(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        let session = start_now(&workspace, cx);
        work(&session, cx);
        let ready = staged(Path::new("/nonexistent/wai.zip"), "00");
        workspace.update(cx, |w, _| w.update = ready.clone());

        leave_update(&workspace, cx);
        assert!(asked(cx));
        cx.update(|window, _| window.find_by_label("1 session is still working"));
        click("cancel", cx);
        assert!(!asked(cx));
        assert_eq!(workspace.read_with(cx, |w, _| w.update.clone()), ready);
        assert!(!cx.cx.update(|app| app.windows().is_empty()));
        assert_eq!(
            session.read_with(cx, |s, _| s.status().clone()),
            TurnState::Working
        );
    }

    #[gpui_kit::test]
    fn restart_asks_about_unsaved_edits(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "a").unwrap();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(path, None, window, cx)));
        cx.run_until_parked();
        let tab = workspace.read_with(cx, |w, cx| {
            let Some(Pane::Editor(editor)) = w.panes.iter().find(|p| matches!(p, Pane::Editor(_)))
            else {
                panic!("an editor pane")
            };
            editor.read(cx).tabs[0].clone()
        });
        tab.update(cx, |t, _| t.dirty = true);

        leave_update(&workspace, cx);
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(
            !asked(cx),
            "the unsaved-edits dialog comes first, not the busy one"
        );
        click("cancel", cx);
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    }

    #[gpui_kit::test]
    fn failed_install_keeps_wai_open(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("wai.zip");
        std::fs::write(&file, b"abd").unwrap();
        workspace.update(cx, |w, _| w.update = staged(&file, &"0".repeat(64)));

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.install_update(window, cx)));
        cx.run_until_parked();
        let status = workspace.read_with(cx, |w, _| w.update.clone());
        let crate::update::UpdateStatus::Failed(msg) = status else {
            panic!("{status:?}")
        };
        assert!(msg.contains("changed on disk"), "{msg}");
        assert!(!cx.cx.update(|app| app.windows().is_empty()));
    }

    #[gpui_kit::test]
    fn closing_the_window_asks_while_a_session_works(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        let session = start_now(&workspace, cx);
        work(&session, cx);

        assert!(!cx.simulate_close());
        assert!(asked(cx));
        click("cancel", cx);
        assert!(!cx.cx.update(|app| app.windows().is_empty()));

        assert!(!cx.simulate_close());
        click("confirm", cx);
        assert!(cx.cx.update(|app| app.windows().is_empty()));
    }

    #[gpui_kit::test]
    fn open_row_close_asks_while_its_session_works(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        let session = start_now(&workspace, cx);
        work(&session, cx);

        click_close(cx);
        assert!(asked(cx));
        cx.update(|window, _| window.find_by_label("This session is still working"));
        click("cancel", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);

        click_close(cx);
        click("confirm", cx);
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    }

    /// LIFE-50: archiving a working session asks in the Archive words.
    #[gpui_kit::test]
    fn inbox_archiving_a_working_session_asks(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        let session = start_now(&workspace, cx);
        work(&session, cx);

        workspace.update_in(cx, |w, window, cx| w.close_session(&session, window, cx));
        cx.run_until_parked();
        assert!(asked(cx));
        cx.update(|window, _| {
            window.find_by_label("This session is still working");
            window.find_by_label("Archiving it stops its turn. Archive it anyway?");
            assert_eq!(window.find("confirm").label(), Some("Archive"));
        });
        click("cancel", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
        workspace.update_in(cx, |w, window, cx| w.close_session(&session, window, cx));
        click("confirm", cx);
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    }

    #[gpui_kit::test]
    fn idle_session_row_close_does_not_ask(cx: &mut TestAppContext) {
        let (workspace, cx) = working(cx);
        start_now(&workspace, cx);

        click_close(cx);
        assert!(!asked(cx));
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    }

    #[test]
    fn claude_command_quotes_the_folder_and_id() {
        assert_eq!(
            super::claude_command(Path::new("/tmp/it's here"), "abc", true, None),
            r"cd '/tmp/it'\''s here' && claude --resume 'abc'"
        );
        let config = Some(Path::new("/c/abc.json"));
        assert_eq!(
            super::claude_command(Path::new("/tmp"), "abc", false, config),
            "cd '/tmp' && claude --session-id 'abc' --mcp-config '/c/abc.json'"
        );
    }

    /// The terminal's Claude Code gets the chat's servers, in a file only the user reads.
    #[test]
    fn the_mcp_config_holds_the_servers_privately() {
        let dir = tempfile::tempdir().unwrap();
        let servers = [wai_agent::McpServer {
            name: "browser".into(),
            command: "npx".into(),
            args: vec!["--cdp-endpoint".into(), "ws://127.0.0.1:1/t".into()],
            env: vec![("KEY".into(), "v".into())],
        }];
        let path = super::write_mcp_config(&dir.path().join("mcp"), "a/../b", &servers).unwrap();
        assert_eq!(path, dir.path().join("mcp").join("ab.json"));
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"mcpServers": {"browser": {
                "command": "npx",
                "args": ["--cdp-endpoint", "ws://127.0.0.1:1/t"],
                "env": {"KEY": "v"},
            }}})
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(&dir.path().join("mcp")), 0o700);
        }
    }

    fn closes_file(dir: &Path) -> (PathBuf, String) {
        let file = dir.join("closed");
        let flag = format!("--close-file {}", wai_agent::quote(&file));
        (file, flag)
    }

    fn closed(file: &Path) -> bool {
        std::fs::read_to_string(file).is_ok_and(|s| s.contains("fake-1"))
    }

    #[gpui_kit::test]
    fn ending_a_session_closes_it_in_the_agent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let (file, flag) = closes_file(dir.path());
        let (workspace, cx) = open(cx, fake_settings(&flag));
        start_now(&workspace, cx);

        click_close(cx);
        wait_until(cx, "the close", |_| closed(&file));
    }

    /// A workspace whose default agent `claude` is the fake one, its terminal `cat`: the resume
    /// command it runs echoes, and no real Claude Code starts.
    #[cfg(unix)]
    pub(crate) fn fake_claude<'a>(
        cx: &'a mut TestAppContext,
        flag: &str,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        fake_claude_at(cx, flag, None)
    }

    /// `fake_claude`, saving its state at `state`.
    #[cfg(unix)]
    fn fake_claude_at<'a>(
        cx: &'a mut TestAppContext,
        flag: &str,
        state: Option<PathBuf>,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let mut settings = fake_settings(flag);
        let fake = settings.agents.remove("fake").unwrap();
        settings.agents = [("claude".into(), fake)].into();
        settings.default_agent = Some("claude".into());
        let (workspace, cx) = open_at(cx, settings, state);
        workspace.update(cx, |w, _| w.shell = Some("/bin/cat".into()));
        (workspace, cx)
    }

    /// The rows of `session`'s terminal that show `text`, drawn first: the grid fits the pane.
    #[cfg(unix)]
    fn terminal_lines(
        session: &Entity<ChatSession>,
        text: &str,
        cx: &mut VisualTestContext,
    ) -> usize {
        cx.update(|window, cx| window.render_frame(cx));
        let Some(terminal) = session.read_with(cx, |s, _| s.terminal_view().cloned()) else {
            return 0;
        };
        terminal.read_with(cx, |t, _| {
            (t.grid().rows.iter())
                .filter(|row| {
                    let row: String = row.iter().map(|run| run.text.as_str()).collect();
                    row.contains(text)
                })
                .count()
        })
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn continue_in_terminal_keeps_the_session_and_runs_the_resume(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let dir = tempfile::tempdir().unwrap();
        let (file, flag) = closes_file(dir.path());
        let (workspace, cx) = fake_claude(cx, &flag);
        let session = start_now(&workspace, cx);

        menu_item(("open", 0usize), "Continue in terminal", cx);

        workspace.read_with(cx, |w, _| {
            assert!(w.sessions == [session.clone()]);
            assert_eq!(w.panes[w.focused_pane].session(), Some(&session));
            assert!(!w.terminal_visible && w.terminals.is_empty());
        });
        wait_until(cx, "the close", |_| closed(&file));
        // `cat` writes the line back only once Enter sent it.
        wait_until(cx, "the command, run", |cx| {
            terminal_lines(&session, "claude --resume 'fake-1'", cx) == 2
        });
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn the_prompt_bar_and_the_pane_switch_a_conversation_back_and_forth(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        // No transcript yet: nothing for `claude --resume` to open.
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find_by_label("Continue in terminal").is_none());
        });
        assert!(session.update(cx, |s, cx| s.send_text("hi", cx)));
        wait_until(cx, "the turn", |cx| {
            session.read_with(cx, |s, _| !s.model.items.is_empty() && !s.busy())
        });
        let pane = workspace.read_with(cx, |w, _| w.focused_pane);

        click("to-terminal", cx);
        wait_until(cx, "the resume", |cx| {
            terminal_lines(&session, "claude --resume 'fake-1'", cx) > 0
        });

        let bound = session.read_with(cx, |s, _| s.bound);
        click("terminal-to-chat", cx);
        wait_until(cx, "the chat, loaded", |cx| {
            session.read_with(cx, |s, _| {
                !s.in_terminal()
                    && s.bound != bound
                    && *s.status() == TurnState::Idle
                    && !s.model.items.is_empty()
            })
        });
        workspace.read_with(cx, |w, _| {
            assert!(w.sessions == [session.clone()]);
            assert_eq!(w.panes[pane].session(), Some(&session));
            assert!(!w.terminal_visible);
        });
    }

    /// ⌘W in the pane's terminal hides the pane; Claude keeps running and the bottom panel's
    /// shells stay.
    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn closing_the_terminal_pane_keeps_claude_running(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        cx.dispatch_action(crate::app::NewTerminal);
        menu_item(("open", 0usize), "Continue in terminal", cx);
        let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
        cx.update(|window, cx| {
            session.update(cx, |s, cx| s.focus(window, cx));
            window.render_frame(cx);
        });

        cx.simulate_keystrokes("secondary-w");

        workspace.read_with(cx, |w, _| {
            assert!(w.sessions == [session.clone()]);
            assert!(w.panes.iter().all(|p| p.session() != Some(&session)));
            assert_eq!(w.terminals.len(), 1);
        });
        assert!(terminal.read_with(cx, |t, _| t.has_shell()));

        click(("open", 0usize), cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.panes.iter().any(|p| p.session() == Some(&session)));
        });
        assert!(session.read_with(cx, |s, _| s.in_terminal()));
    }

    /// The row's × ends the shell, and Claude with it, without asking.
    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn closing_a_session_in_the_terminal_ends_its_shell(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        menu_item(("open", 0usize), "Continue in terminal", cx);
        let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());

        click_close(cx);

        assert!(!asked(cx));
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert!(!terminal.read_with(cx, |t, _| t.has_shell()));
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn continuing_in_the_terminal_again_keeps_the_running_one(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        menu_item(("open", 0usize), "Continue in terminal", cx);
        let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());

        workspace.update_in(cx, |w, window, cx| {
            w.continue_in_terminal(&session, window, cx)
        });

        let now = session.read_with(cx, |s, _| s.terminal_view().cloned());
        assert_eq!(now, Some(terminal.clone()));
        assert!(terminal.read_with(cx, |t, _| t.has_shell()));
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn back_to_the_terminal_while_the_chat_waits_skips_its_load(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        menu_item(("open", 0usize), "Continue in terminal", cx);

        workspace.update_in(cx, |w, window, cx| {
            w.continue_in_chat(&session, window, cx);
            w.continue_in_terminal(&session, window, cx);
        });
        let until = Instant::now() + Duration::from_secs(1);
        wait_until(cx, "the chat's wait", |_| Instant::now() > until);

        session.read_with(cx, |s, _| {
            assert!(s.in_terminal());
            let loaded = (s.model.items.iter())
                .any(|i| matches!(i, ChatItem::User { text } if text == "previous prompt"));
            assert!(!loaded, "the chat loaded under the terminal");
        });
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn a_session_in_the_terminal_is_saved_with_its_title(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        // A state from before approvals: with none, `claude` is not the fake but Claude Code.
        AppState::default().save(&path).unwrap();
        let (workspace, cx) = fake_claude_at(cx, "", Some(path.clone()));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| s.send_text("hello there", cx));
        wait_until(cx, "the reply", |cx| {
            session.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && s.model.items.len() > 1
            })
        });
        let title = session.read_with(cx, |s, _| s.model.shown_title().map(str::to_string));
        assert!(title.is_some());
        menu_item(("open", 0usize), "Continue in terminal", cx);

        let saved = &AppState::load(&path).open_sessions[0];
        assert!(saved.terminal);
        assert_eq!(saved.title, title);
    }

    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn a_session_in_the_terminal_comes_back_in_the_terminal(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![
                OpenSession {
                    terminal: true,
                    title: Some("Fix the build".into()),
                    ..saved("claude", "fake-1", 0)
                },
                // A new one in the terminal that never got a message.
                OpenSession {
                    terminal: true,
                    ..saved("claude", "fake-2", 9)
                },
            ],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = fake_claude_at(cx, "", Some(path));
        let home = dir.path().join("claude");
        std::fs::create_dir_all(home.join("projects/-p")).unwrap();
        std::fs::write(home.join("projects/-p/fake-1.jsonl"), "").unwrap();
        workspace.update(cx, |w, _| w.claude_home = home);

        launch(&workspace, cx);

        let session = pane_session(&workspace, 0, cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 2);
        assert!(session.read_with(cx, |s, _| s.in_terminal()));
        let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
        assert!(terminal.read_with(cx, |t, _| t.has_shell()));
        wait_until(cx, "the resume", |cx| {
            terminal_lines(&session, "claude --resume 'fake-1'", cx) > 0
        });
        let row = crate::sidebar::tests::label(("open", 0usize), cx);
        assert_eq!(row.as_deref(), Some("Fix the build"));
        // No conversation to resume: Claude Code starts it under its id.
        let new = workspace.read_with(cx, |w, cx| {
            (w.sessions
                .iter()
                .find(|s| s.read(cx).id == "fake-2")
                .cloned())
            .unwrap()
        });
        workspace.update_in(cx, |w, window, cx| w.show(new.clone(), false, window, cx));
        wait_until(cx, "the start", |cx| {
            terminal_lines(&new, "claude --session-id 'fake-2'", cx) > 0
        });
    }

    /// `conversation.new_sessions = "terminal"`: a new Claude Code session opens in the terminal
    /// under a new id, and no draft; a prompt to fill in still gets a draft.
    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn a_new_session_opens_in_the_terminal_when_chosen(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = fake_claude(cx, "");
        workspace.update(cx, |w, _| {
            w.settings.conversation.new_sessions = wai_settings::NewSessions::Terminal
        });

        workspace.update_in(cx, |w, window, cx| {
            w.new_session(&crate::app::NewSession, window, cx)
        });

        let session = pane_session(&workspace, 0, cx);
        let id = session.read_with(cx, |s, _| s.id.clone());
        assert!(uuid::Uuid::parse_str(&id).is_ok(), "{id}");
        assert!(session.read_with(cx, |s, _| s.in_terminal()));
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty() && w.sessions == [session.clone()])
        });
        // `cat` writes the line back only once Enter sent it.
        wait_until(cx, "the start", |cx| {
            terminal_lines(&session, "claude --session-id", cx) == 2
        });

        workspace.update_in(cx, |w, window, cx| {
            w.open_draft("claude".into(), Some("hi".into()), window, cx)
        });
        workspace.read_with(cx, |w, _| assert_eq!(w.drafts.len(), 1));
    }

    #[gpui_kit::test]
    fn continue_in_terminal_is_only_for_claude(cx: &mut TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        start_now(&workspace, cx);

        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("open", 0usize)).bounds().center()
        });
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find_by_label("Continue in terminal").is_none());
            assert!(window.try_find_by_label("Rename…").is_some());
        });
    }

    fn click_close(cx: &mut VisualTestContext) {
        reveal(("open-close", 0usize), cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("open-close", 0usize), cx);
        });
        cx.run_until_parked();
    }

    fn status(
        workspace: &Entity<Workspace>,
        agent: &str,
        cx: &mut VisualTestContext,
    ) -> Option<AgentStatus> {
        workspace.read_with(cx, |w, cx| w.registry.read(cx).status(agent).cloned())
    }

    /// A launch whose default agent's command waits for an answer runs nothing before it, not
    /// even the last approved command; Allow runs the new one.
    #[gpui_kit::test]
    fn launch_waits_for_the_default_agents_answer(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let none = AppState {
            approved: Some(Default::default()),
            ..AppState::default()
        };
        none.save(&state).unwrap();
        let command = fake_settings("--reply other").agents["fake"]
            .command
            .clone();
        let mut settings = Settings::default();
        let config = AgentConfig {
            command: command.clone(),
        };
        settings.agents.insert("antigravity".into(), config);
        settings.default_agent = Some("antigravity".into());
        let (workspace, cx) = open_at(cx, settings, Some(state));
        launch(&workspace, cx);
        assert_eq!(
            question(&workspace, cx),
            Some(format!("Antigravity: agy acp → {command}"))
        );
        assert_eq!(status(&workspace, "antigravity", cx), None);
        click("approval-allow", cx);
        assert!(status(&workspace, "antigravity", cx).is_some());
        // The test's shell.
        click("approval-allow", cx);
        assert_eq!(reply(&workspace, "antigravity", cx), "other");
    }

    /// The same on a switch of the default; Don't allow runs the last approved command.
    #[gpui_kit::test]
    fn switch_waits_for_the_default_agents_answer(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let settings = Settings {
            default_agent: None,
            ..fake_settings("")
        };
        let (workspace, cx) = open(cx, settings);
        let dir = tempfile::tempdir().unwrap();
        let (_, file) = fake_file("--reply other");
        edit_user_file(&workspace, dir.path(), &file, cx);
        assert!(question(&workspace, cx).is_some());
        assert_eq!(status(&workspace, "fake", cx), None);
        click("approval-deny", cx);
        assert!(status(&workspace, "fake", cx).is_some());
        assert_eq!(reply(&workspace, "fake", cx), "Hello from fake agent");
    }

    /// A declined value is not asked about again this run, unless its agent becomes the default;
    /// the next launch asks again.
    #[gpui_kit::test]
    fn declined_value_waits_for_the_next_launch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        // From before approvals: the first launch approves today's command.
        AppState::default().save(&state).unwrap();
        let settings = Settings {
            default_agent: None,
            ..fake_settings("")
        };
        let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
        launch(&workspace, cx);
        let (new, _) = fake_file("--reply other");
        let file = format!("[agents.fake]\ncommand = '''{new}'''\n");
        edit_user_file(&workspace, dir.path(), &file, cx);
        assert!(question(&workspace, cx).is_some());
        click("approval-deny", cx);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.change_setting(Change::ThemeMode(ThemeChoice::Light), window, cx);
                w.reload_settings(window, cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(question(&workspace, cx), None);
        let chosen = format!("default_agent = \"fake\"\n{file}");
        edit_user_file(&workspace, dir.path(), &chosen, cx);
        assert!(question(&workspace, cx).is_some());
        click("approval-deny", cx);

        relaunch.executor().allow_parking();
        let (settings, _) = Settings::load(dir.path(), None).unwrap();
        let (workspace, cx) = open_at(relaunch, settings, Some(state));
        launch(&workspace, cx);
        assert_eq!(question(&workspace, cx), Some(format!("fake (new): {new}")));
    }

    /// A command or shell edited on the screen is asked about before anything is written: Allow
    /// writes it, once and with no second question; Don't allow writes nothing.
    fn screen_edit_asks_first(change: Change, allow: bool, cx: &mut TestAppContext) {
        let (workspace, cx, dir) = live(cx, fake_settings(""), None);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.change_setting(change, window, cx)));
        assert!(question(&workspace, cx).is_some());
        let file = dir.path().join("settings.toml");
        assert!(!file.exists(), "nothing is written before the answer");
        click(
            if allow {
                "approval-allow"
            } else {
                "approval-deny"
            },
            cx,
        );
        if allow {
            wait_until(cx, "the reload", |cx| {
                workspace.read_with(cx, |w, _| w.applied == 1)
            });
        }
        // Past the debounce: a second batch would show up as a second apply.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
        assert_eq!(question(&workspace, cx), None);
        assert_eq!(file.exists(), allow);
        workspace.read_with(cx, |w, _| assert_eq!(w.applied, usize::from(allow)));
    }

    #[gpui_kit::test]
    fn allowed_screen_edit_is_written_once(cx: &mut TestAppContext) {
        let (command, _) = fake_file("--reply other");
        let agent = "fake".into();
        screen_edit_asks_first(Change::AgentCommand { agent, command }, true, cx);
    }

    #[gpui_kit::test]
    fn declined_screen_edit_writes_nothing(cx: &mut TestAppContext) {
        screen_edit_asks_first(Change::Shell(Some("/bin/other".into())), false, cx);
    }

    #[gpui_kit::test]
    fn hand_edited_command_asks_before_running(cx: &mut TestAppContext) {
        let (workspace, cx, dir) = live(cx, fake_settings(""), None);
        let old = fake_settings("").agents["fake"].command.clone();
        let (new, file) = fake_file("--reply other");
        std::fs::write(dir.path().join("settings.toml"), file).unwrap();
        wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
        assert_eq!(
            question(&workspace, cx).unwrap(),
            format!("fake: {old} → {new}")
        );
        assert_eq!(reply(&workspace, "fake", cx), "Hello from fake agent");
    }

    #[gpui_kit::test]
    fn declined_command_never_runs(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        // From before approvals: the first launch approves today's command.
        AppState::default().save(&state).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.clone()));
        launch(&workspace, cx);
        let (new, file) = fake_file("--reply other");
        edit_user_file(&workspace, dir.path(), &file, cx);
        assert!(question(&workspace, cx).is_some());
        click("approval-deny", cx);
        assert_eq!(question(&workspace, cx), None);
        let file_text = std::fs::read_to_string(dir.path().join("settings.toml")).unwrap();
        assert_eq!(file_text, file, "nothing is written");
        let old = fake_settings("").agents["fake"].command.clone();
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.registry.read(cx).command("fake"), Some(old.as_str()))
        });
        assert!(!AppState::load(&state).approved.unwrap().contains(&new));

        relaunch.executor().allow_parking();
        let (settings, _) = Settings::load(dir.path(), None).unwrap();
        let (workspace, cx) = open_at(relaunch, settings, Some(state.clone()));
        launch(&workspace, cx);
        assert_eq!(question(&workspace, cx), Some(format!("fake (new): {new}")));
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.registry.read(cx).command("fake"), None);
            assert_eq!(w.registry.read(cx).status("fake"), None, "never started");
        });
        assert!(!AppState::load(&state).approved.unwrap().contains(&new));
    }

    #[gpui_kit::test]
    fn allowed_command_is_remembered(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        // From before approvals: the first launch approves today's command.
        AppState::default().save(&state).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.clone()));
        launch(&workspace, cx);
        let (new, file) = fake_file("--reply other");
        edit_user_file(&workspace, dir.path(), &file, cx);
        click("approval-allow", cx);
        assert_eq!(question(&workspace, cx), None);
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.registry.read(cx).command("fake"), Some(new.as_str()))
        });
        assert!(AppState::load(&state).approved.unwrap().contains(&new));

        relaunch.executor().allow_parking();
        let (settings, _) = Settings::load(dir.path(), None).unwrap();
        let (workspace, cx) = open_at(relaunch, settings, Some(state));
        launch(&workspace, cx);
        assert_eq!(question(&workspace, cx), None);
        assert_eq!(reply(&workspace, "fake", cx), "other");
    }

    /// A launch whose `state.json` holds `text` (`None`: there is none) approves only the
    /// built-ins: it asks for the user's own command.
    fn asks_without_a_state(text: Option<&str>, cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        if let Some(text) = text {
            std::fs::write(&state, text).unwrap();
        }
        let settings = fake_settings("--reply mine");
        let command = settings.agents["fake"].command.clone();
        let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
        launch(&workspace, cx);
        assert_eq!(
            question(&workspace, cx),
            Some(format!("fake (new): {command}"))
        );
        workspace.read_with(cx, |w, cx| {
            assert!(!w.approved.contains(&command));
            assert_eq!(w.registry.read(cx).command("fake"), None);
        });
        assert!(!AppState::load(&state).approved.unwrap().contains(&command));
    }

    #[gpui_kit::test]
    fn missing_state_approves_nothing(cx: &mut TestAppContext) {
        asks_without_a_state(None, cx);
    }

    #[gpui_kit::test]
    fn corrupt_state_approves_nothing(cx: &mut TestAppContext) {
        asks_without_a_state(Some("{"), cx);
    }

    #[gpui_kit::test]
    fn existing_setup_is_seeded(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        AppState::default().save(&state).unwrap();
        let settings = fake_settings("--reply mine");
        let command = settings.agents["fake"].command.clone();
        let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
        launch(&workspace, cx);
        assert_eq!(question(&workspace, cx), None);
        workspace.read_with(cx, |w, _| assert!(w.approved.contains(&command)));
        assert!(AppState::load(&state).approved.unwrap().contains(&command));
    }

    #[gpui_kit::test]
    fn unapproved_shell_is_not_used(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        let before = workspace.read_with(cx, |w, _| w.settings.terminal.shell.clone().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let file = "[terminal]\nshell = \"/bin/other\"\n";
        edit_user_file(&workspace, dir.path(), file, cx);
        assert_eq!(
            question(&workspace, cx),
            Some(format!("Terminal shell: {before} → /bin/other"))
        );
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.toggle_terminal(&ToggleTerminal, window, cx));
        });
        let shell = workspace.read_with(cx, |w, cx| w.terminal().unwrap().read(cx).shell.clone());
        assert_eq!(shell, Some(before));
    }

    /// The workspace follows the focused session's folder, as Open folder does: moving to a
    /// session elsewhere switches the project and closes the editor pane; the focus stays put.
    #[gpui_kit::test]
    fn workspace_follows_the_focused_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for (row, side) in rows.iter().zip([false, true]) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
        }
        let project =
            |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.project.clone());
        let here = project(cx);
        let there = canonical(&tmp_project("follow"));
        let elsewhere = pane_session(&workspace, 0, cx);
        elsewhere.update(cx, |s, _| s.cwd = there.clone());
        let file = there.join("a.txt");
        std::fs::write(&file, "a").unwrap();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(file, None, window, cx)));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[2], Pane::Editor(_)));
            assert_eq!(w.focused_pane, 2);
        });

        // A session in this project changes nothing: set_project would close the editor pane.
        let pane = cx.debug_bounds("pane-1").expect("pane drawn");
        cx.simulate_click(pane.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(project(cx), here);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.focused_pane, 1);
            assert!(
                matches!(w.panes[2], Pane::Editor(_)),
                "the editor pane stays"
            );
        });

        let pane = cx.debug_bounds("pane-0").expect("pane drawn");
        cx.simulate_click(pane.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(project(cx), there);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2, "the editor pane closed");
            assert_eq!(w.panes[w.focused_pane].session(), Some(&elsewhere));
        });

        cx.simulate_keystrokes("secondary-alt-right");
        assert_eq!(project(cx), here);

        // Stop the project's watcher before its folder goes (see templates_reload_on_project_switch).
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
        });
        std::fs::remove_dir_all(there).ok();
    }

    /// Closing a pane follows the session that takes the focus, as the pane-hide branch intends.
    #[gpui_kit::test]
    fn closing_a_pane_follows_its_neighbour(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(2));
        let rows = load_history(&workspace, 2, cx);
        for (row, side) in rows.iter().zip([false, true]) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
        }
        let here = workspace.read_with(cx, |w, _| w.project.clone());
        let there = canonical(&tmp_project("close-follow"));
        let elsewhere = pane_session(&workspace, 0, cx);
        elsewhere.update(cx, |s, _| s.cwd = there.clone());
        workspace.read_with(cx, |w, _| assert_eq!(w.focused_pane, 1));

        cx.simulate_keystrokes("secondary-w");
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 1, "the pane went");
            assert_eq!(w.panes[0].session(), Some(&elsewhere));
            assert_eq!(w.project, there);
        });

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(here, window, cx)));
        std::fs::remove_dir_all(there).ok();
    }

    /// Restore puts a session back in its pane without moving the workspace to its folder.
    #[gpui_kit::test]
    fn restore_never_follows_a_session(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let there = tmp_project("restore");
        let mut away = saved("fake", "abc", 0);
        away.cwd = there.clone();
        let state = AppState {
            open_sessions: vec![away],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));

        launch(&workspace, cx);

        let session = pane_session(&workspace, 0, cx);
        wait_until(cx, "the replay", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle)
        });
        workspace.read_with(cx, |w, cx| {
            assert_eq!(session.read(cx).cwd, there);
            assert_eq!(w.project, canonical(&std::env::temp_dir()));
        });
        std::fs::remove_dir_all(there).ok();
    }

    #[gpui_kit::test]
    fn no_adapter_request_when_checks_are_off(cx: &mut TestAppContext) {
        let mut settings = Settings::default();
        settings.updates.check = false;
        settings.agents.insert(
            "npx".into(),
            AgentConfig {
                command: "npx -y @a/b@1.0.0".into(),
            },
        );
        let (workspace, cx) = open(cx, settings);
        workspace.update_in(cx, |w, window, cx| w.check_updates(true, window, cx));
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.registry.read(cx).newer_adapter("npx"), None);
            assert_eq!(w.update, crate::update::UpdateStatus::Idle);
        });
    }

    #[gpui_kit::test]
    fn no_newer_adapter_once_the_pin_catches_up(cx: &mut TestAppContext) {
        let mut settings = Settings::default();
        settings.agents.insert(
            "npx".into(),
            AgentConfig {
                command: "npx -y @a/b@1.2.0".into(),
            },
        );
        let (workspace, cx) = open(cx, settings);
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());
        registry.update(cx, |r, _| r.set_latest("@a/b".into(), Some("1.1.0".into())));
        registry.read_with(cx, |r, _| assert_eq!(r.newer_adapter("npx"), None));
        registry.update(cx, |r, _| r.set_latest("@a/b".into(), Some("1.3.0".into())));
        registry.read_with(cx, |r, _| {
            assert_eq!(r.newer_adapter("npx"), Some("1.3.0".into()))
        });
    }

    /// What the workspace broadcast to extensions, so far.
    fn sent(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<HostEvent> {
        workspace.read_with(cx, |w, cx| w.ext_host.read(cx).sent.borrow().clone())
    }

    /// Starts a session of `flags`' fake agent and sends `prompt`; returns the session and its id.
    fn prompted<'a>(
        flags: &str,
        prompt: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        String,
        &'a mut VisualTestContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(flags));
        let session = start_now(&workspace, cx);
        assert!(session.update(cx, |s, cx| s.send_text(prompt, cx)));
        let id = session.read_with(cx, |s, _| s.id.clone());
        (workspace, session, id, cx)
    }

    fn turn_state(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> TurnState {
        session.read_with(cx, |s, _| s.model.state.clone())
    }

    fn click_now(id: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
    }

    /// HOST-02: a running turn reaches a `sessions:content` extension as `event/session_update`s;
    /// applied in order, they rebuild the session's transcript.
    #[gpui_kit::test]
    fn remote_turn_streams_session_update(cx: &mut TestAppContext) {
        let words: Vec<String> = (0..10).map(|i| format!("w{i}")).collect();
        let flags = format!(
            "--steps 1 --reply '{}' --chunk-delay-ms 15",
            words.join(" ")
        );
        let (workspace, session, id, cx) = prompted(&flags, "hi", cx);
        let expected = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| {
                let items = ext_sessions::transcript(&s.model);
                items
                    .into_iter()
                    .map(ext_sessions::item_json)
                    .collect::<Vec<_>>()
            })
        };
        let mirrored = |cx: &mut VisualTestContext| {
            let mut mirror: Vec<Value> = Vec::new();
            for event in sent(&workspace, cx) {
                let HostEvent::SessionUpdate {
                    agent,
                    session,
                    total,
                    items,
                } = event
                else {
                    continue;
                };
                assert_eq!((agent.as_str(), session.as_str()), ("fake", id.as_str()));
                mirror.resize(total, Value::Null);
                for (ix, item) in items {
                    mirror[ix] = item;
                }
            }
            mirror
        };
        wait_until(cx, "the whole turn mirrored", |cx| {
            turn_state(&session, cx) == TurnState::Idle && mirrored(cx) == expected(cx)
        });
        let mirror = mirrored(cx);
        assert_eq!(mirror[0], json!({"kind": "user", "text": "hi"}));
        assert!(mirror.contains(&json!({"kind": "agent", "text": words.join(" ")})));
        assert!(
            mirror.contains(&json!({"kind": "tool", "title": "Read README.md",
            "tool_kind": "read", "status": "completed"}))
        );
        let updates = sent(&workspace, cx);
        let updates = updates
            .iter()
            .filter(|e| matches!(e, HostEvent::SessionUpdate { .. }));
        assert!(updates.count() > 1, "streamed, not sent once at the end");
    }

    /// HOST-04: `event/permission_requested` carries the session, the request id, the tool call's
    /// title and the options.
    #[gpui_kit::test]
    fn remote_permission_requested_event(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
        wait_until(cx, "the permission card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        let asked: Vec<_> = (sent(&workspace, cx).into_iter())
            .filter_map(|e| match e {
                HostEvent::PermissionRequested {
                    agent,
                    session,
                    request,
                    title,
                    options,
                } => Some((agent, session, request, title, options)),
                _ => None,
            })
            .collect();
        let options = json!([
            {"id": "allow-once", "name": "Yes", "kind": "allow_once"},
            {"id": "allow-always", "name": "Yes, always", "kind": "allow_always"},
            {"id": "reject-once", "name": "No", "kind": "reject_once"},
        ]);
        assert_eq!(
            asked,
            [("fake".into(), id, 1, "Write notes.md".into(), options)]
        );
    }

    /// The `event/permission_resolved`s broadcast so far: `(agent, session, request, option)`.
    fn permissions_resolved(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, String, u64, Option<String>)> {
        (sent(workspace, cx).into_iter())
            .filter_map(|e| match e {
                HostEvent::PermissionResolved {
                    agent,
                    session,
                    request,
                    option,
                } => Some((agent, session, request, option)),
                _ => None,
            })
            .collect()
    }

    /// HOST-06: an answer clicked in wai sends `event/permission_resolved` with the option.
    #[gpui_kit::test]
    fn remote_permission_resolved_event(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
        wait_until(cx, "the permission card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        assert!(permissions_resolved(&workspace, cx).is_empty());
        click_now("perm-allow_once", cx);
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            permissions_resolved(&workspace, cx),
            [("fake".into(), id, 1, Some("allow-once".into()))]
        );
    }

    /// QST-01: `event/question_requested` carries the message and each field's key, title,
    /// description, required flag, kind and choices.
    #[gpui_kit::test]
    fn remote_question_requested_event(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
        wait_until(cx, "the question card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        let asked: Vec<_> = (sent(&workspace, cx).into_iter())
            .filter_map(|e| match e {
                HostEvent::QuestionRequested {
                    agent,
                    session,
                    request,
                    message,
                    fields,
                } => Some((agent, session, request, message, fields)),
                _ => None,
            })
            .collect();
        let fields = json!([
            {"key": "color", "title": "Color", "description": null, "required": true,
                "kind": "single", "choices": [
                    {"value": "red", "label": "Red", "description": null},
                    {"value": "blue", "label": "Blue", "description": null},
                ]},
            {"key": "note", "title": "Note", "description": null, "required": false,
                "kind": "text", "choices": []},
        ]);
        assert_eq!(
            asked,
            [("fake".into(), id, 1, "Pick a color".into(), fields)]
        );
    }

    /// The `event/question_resolved`s broadcast so far: `(agent, session, request, answer)`.
    fn questions_resolved(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, String, u64, String)> {
        (sent(workspace, cx).into_iter())
            .filter_map(|e| match e {
                HostEvent::QuestionResolved {
                    agent,
                    session,
                    request,
                    answer,
                } => Some((agent, session, request, answer)),
                _ => None,
            })
            .collect()
    }

    /// QST-03: a question answered in wai sends `event/question_resolved` with the answer kind.
    #[gpui_kit::test]
    fn remote_question_resolved_event(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
        wait_until(cx, "the question card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        assert!(questions_resolved(&workspace, cx).is_empty());
        click_now("question-decline", cx);
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            questions_resolved(&workspace, cx),
            [("fake".into(), id, 1, "decline".into())]
        );
    }

    /// HOST-01: `sessions/read` returns the user's message, the agent's and its tool call (title
    /// and status, no output), in order.
    #[gpui_kit::test]
    fn remote_read_returns_transcript(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--steps 1", "hi", cx);
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
                && session.read_with(cx, |s, _| {
                    matches!(s.model.items.last(), Some(ChatItem::Agent { .. }))
                })
        });
        let read = |from, limit, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.read_session("fake", &id, from, limit, cx))
        };
        let (user, thought, tool, agent) = (
            json!({"kind": "user", "text": "hi"}),
            json!({"kind": "thought", "text": "Looking around"}),
            json!({"kind": "tool", "title": "Read README.md", "tool_kind": "read",
                "status": "completed"}),
            json!({"kind": "agent", "text": "Hello from fake agent"}),
        );
        assert_eq!(
            read(None, None, cx),
            Ok(json!({"items": [user, thought, tool, agent], "total": 4}))
        );
        assert_eq!(
            read(Some(1), Some(2), cx),
            Ok(json!({"items": [thought, tool], "total": 4}))
        );
        assert!(
            !read(None, None, cx)
                .unwrap()
                .to_string()
                .contains("step 0 output")
        );
    }

    /// HOST-03: a session that is not open is an error naming it.
    #[gpui_kit::test]
    fn remote_read_unknown_session_errors(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        let id = session.read_with(cx, |s, _| s.id.clone());
        let read = |agent: &str, session: &str, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.read_session(agent, session, None, None, cx))
        };
        assert!(read("fake", &id, cx).is_ok());
        assert_eq!(
            read("fake", "nope", cx),
            Err("No open session fake nope".into())
        );
        assert_eq!(
            read("other", &id, cx),
            Err(format!("No open session other {id}"))
        );
    }

    /// HOST-08: `sessions/cancel` stops a running turn as wai's Stop does: it ends `cancelled`.
    #[gpui_kit::test]
    fn remote_cancel_ends_turn_cancelled(cx: &mut TestAppContext) {
        let words: Vec<String> = (0..40).map(|i| format!("w{i}")).collect();
        let flags = format!("--reply '{}' --chunk-delay-ms 50", words.join(" "));
        let (workspace, session, id, cx) = prompted(&flags, "go", cx);
        assert_eq!(turn_state(&session, cx), TurnState::Working);
        let cancel = |session: &str, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.cancel_session("fake", session, cx))
        };
        assert_eq!(cancel("nope", cx), Err("No open session fake nope".into()));
        assert_eq!(cancel(&id, cx), Ok(Value::Null));
        wait_until(cx, "the cancelled turn", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        let ended: Vec<_> = (sent(&workspace, cx).into_iter())
            .filter_map(|e| match e {
                HostEvent::TurnEnded {
                    agent,
                    session,
                    reason,
                } => Some((agent, session, reason)),
                _ => None,
            })
            .collect();
        assert_eq!(ended, [("fake".into(), id, "cancelled".into())]);
        let last = session.read_with(cx, |s, _| s.model.items.last().cloned());
        assert!(
            matches!(&last, Some(ChatItem::Notice { text, .. }) if text == "Cancelled"),
            "{last:?}"
        );
    }

    /// The closed permission or question card's `answered`, once there is one.
    fn answered(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
        session.read_with(cx, |s, _| {
            s.model.items.iter().rev().find_map(|item| match item {
                ChatItem::Permission { answered, .. } | ChatItem::Question { answered, .. } => {
                    answered.clone()
                }
                _ => None,
            })
        })
    }

    fn last_agent(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
        session.read_with(cx, |s, _| {
            s.model.items.iter().rev().find_map(|item| match item {
                ChatItem::Agent { text } => Some(text.clone()),
                _ => None,
            })
        })
    }

    /// `permission/answer` on `request` of the fake agent's session `id`.
    fn answer_permission(
        workspace: &Entity<Workspace>,
        id: &str,
        request: u64,
        option: &str,
        cx: &mut VisualTestContext,
    ) -> Result<Value, String> {
        workspace.update(cx, |w, cx| {
            w.answer_permission("fake", id, request, option, cx)
        })
    }

    /// `question/answer` on `request` of the fake agent's session `id`.
    fn answer_question(
        workspace: &Entity<Workspace>,
        id: &str,
        request: u64,
        answer: &str,
        values: Option<Value>,
        cx: &mut VisualTestContext,
    ) -> Result<Value, String> {
        let values = values.map(|v| v.as_object().unwrap().clone());
        workspace.update(cx, |w, cx| {
            w.answer_question("fake", id, request, answer, values, cx)
        })
    }

    /// HOST-05/06: `permission/answer` answers the agent with the option, closes wai's card as
    /// answered and sends `event/permission_resolved` with it.
    #[gpui_kit::test]
    fn remote_permission_answer_reaches_agent(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
        wait_until(cx, "the permission card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        assert_eq!(
            answer_permission(&workspace, &id, 1, "allow", cx),
            Err("No option allow in request 1".into())
        );
        assert_eq!(
            answer_permission(&workspace, "nope", 1, "allow-always", cx),
            Err("No open session fake nope".into())
        );
        assert_eq!(turn_state(&session, cx), TurnState::NeedsYou, "still waits");

        assert_eq!(
            answer_permission(&workspace, &id, 1, "allow-always", cx),
            Ok(Value::Null)
        );
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            last_agent(&session, cx).as_deref(),
            Some("chose:allow-always")
        );
        assert_eq!(answered(&session, cx).as_deref(), Some("Yes, always"));
        assert!(session.read_with(cx, |s, _| s.model.waiting.is_empty()));
        assert_eq!(
            permissions_resolved(&workspace, cx),
            [("fake".into(), id, 1, Some("allow-always".into()))]
        );
    }

    /// HOST-07: a request already answered, or never asked, is an error; the agent keeps the
    /// first answer.
    #[gpui_kit::test]
    fn remote_permission_answer_twice_errors(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
        wait_until(cx, "the permission card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        let stale = Err("Request 1 is already answered or unknown".to_string());
        assert_eq!(
            answer_permission(&workspace, &id, 9, "allow-once", cx),
            Err("Request 9 is already answered or unknown".into())
        );
        click_now("perm-reject_once", cx);
        assert_eq!(
            answer_permission(&workspace, &id, 1, "allow-once", cx),
            stale
        );
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            answer_permission(&workspace, &id, 1, "allow-once", cx),
            stale
        );
        assert_eq!(
            last_agent(&session, cx).as_deref(),
            Some("chose:reject-once")
        );
        assert_eq!(answered(&session, cx).as_deref(), Some("No"));
        assert_eq!(
            permissions_resolved(&workspace, cx),
            [("fake".into(), id, 1, Some("reject-once".into()))]
        );
    }

    /// QST-02/03: `question/answer` with `accept` and values, `decline` or `cancel` reaches the
    /// agent, closes wai's card as answered and sends `event/question_resolved`.
    #[gpui_kit::test]
    fn remote_question_answer_reaches_agent(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
        let cases = [
            ("accept", Some(json!({"color": "blue", "note": "hi"}))),
            ("decline", None),
            ("cancel", None),
        ];
        let replies = [
            r#"answered:{"color":"blue","note":"hi"}"#,
            "answered:declined",
            "answered:cancelled",
        ];
        let closed = ["Answered: Blue, hi", "Declined", "Cancelled"];
        for (k, (answer, values)) in cases.into_iter().enumerate() {
            let request = k as u64 + 1;
            if k > 0 {
                assert!(session.update(cx, |s, cx| s.send_text("again", cx)));
            }
            wait_until(cx, "the question card", |cx| {
                turn_state(&session, cx) == TurnState::NeedsYou
            });
            assert_eq!(
                answer_question(&workspace, &id, request, answer, values, cx),
                Ok(Value::Null)
            );
            wait_until(cx, "the answer", |cx| {
                turn_state(&session, cx) == TurnState::Idle
            });
            assert_eq!(last_agent(&session, cx).as_deref(), Some(replies[k]));
            assert_eq!(answered(&session, cx).as_deref(), Some(closed[k]));
        }
        assert_eq!(
            questions_resolved(&workspace, cx),
            [
                ("fake".into(), id.clone(), 1, "accept".into()),
                ("fake".into(), id.clone(), 2, "decline".into()),
                ("fake".into(), id, 3, "cancel".into()),
            ]
        );
    }

    /// QST-04: a question already answered, or never asked, is an error and changes nothing.
    #[gpui_kit::test]
    fn remote_question_answer_twice_errors(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
        wait_until(cx, "the question card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        let red = Some(json!({"color": "red"}));
        assert_eq!(
            answer_question(&workspace, &id, 9, "accept", red.clone(), cx),
            Err("Request 9 is already answered or unknown".into())
        );
        assert_eq!(
            answer_question(&workspace, &id, 1, "accept", red, cx),
            Ok(Value::Null)
        );
        let stale = Err("Request 1 is already answered or unknown".to_string());
        let blue = Some(json!({"color": "blue"}));
        assert_eq!(
            answer_question(&workspace, &id, 1, "accept", blue, cx),
            stale
        );
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            answer_question(&workspace, &id, 1, "decline", None, cx),
            stale
        );
        assert_eq!(
            last_agent(&session, cx).as_deref(),
            Some(r#"answered:{"color":"red"}"#)
        );
        assert_eq!(answered(&session, cx).as_deref(), Some("Answered: Red"));
        assert_eq!(
            questions_resolved(&workspace, cx),
            [("fake".into(), id, 1, "accept".into())]
        );
    }

    /// QST-05: an `accept` missing a required field, or with a value outside its kind or choices,
    /// is an error naming the field, and the question still waits.
    #[gpui_kit::test]
    fn remote_question_answer_invalid_stays_pending(cx: &mut TestAppContext) {
        let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
        wait_until(cx, "the question card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        let cases = [
            ("accept", None, "Field color: a value is required"),
            (
                "accept",
                Some(json!({"note": "hi"})),
                "Field color: a value is required",
            ),
            (
                "accept",
                Some(json!({"color": "green"})),
                "Field color: not one of its choices",
            ),
            (
                "accept",
                Some(json!({"color": "red", "note": 5})),
                "Field note: not text",
            ),
            (
                "maybe",
                None,
                "Unknown answer maybe: use accept, decline or cancel",
            ),
        ];
        for (answer, values, error) in cases {
            assert_eq!(
                answer_question(&workspace, &id, 1, answer, values, cx),
                Err(error.into())
            );
        }
        cx.run_until_parked();
        assert_eq!(turn_state(&session, cx), TurnState::NeedsYou);
        assert!(session.read_with(cx, |s, _| s.model.waiting_question(1).is_some()));
        assert!(questions_resolved(&workspace, cx).is_empty());
        // Still answerable.
        let blue = Some(json!({"color": "blue"}));
        assert_eq!(
            answer_question(&workspace, &id, 1, "accept", blue, cx),
            Ok(Value::Null)
        );
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(
            last_agent(&session, cx).as_deref(),
            Some(r#"answered:{"color":"blue"}"#)
        );
    }

    // macOS only: on the Windows runner these fake-agent-heavy tests starved the agent tests that
    // ran after them.
    #[cfg(all(browser, target_os = "macos"))]
    mod browser {
        use super::*;
        use crate::browser::AgentState;

        /// `open` with the first `n` history rows resumed: the first in pane 0, each other in a new
        /// pane to the right.
        fn with_sessions(
            n: usize,
            cx: &mut TestAppContext,
        ) -> (Entity<Workspace>, &mut VisualTestContext) {
            cx.executor().allow_parking(); // the fake agent is a real process
            let (workspace, cx) = open(cx, history_settings(n));
            let rows = load_history(&workspace, n, cx);
            for (i, row) in rows.iter().enumerate() {
                cx.update(|window, cx| {
                    workspace.update(cx, |w, cx| w.resume(row, i > 0, window, cx))
                });
            }
            // Wide enough for a page beside each of `MAX_PANES` panes.
            cx.simulate_resize(size(px(4000.), px(900.)));
            cx.run_until_parked();
            (workspace, cx)
        }

        fn toggle_browser(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.toggle_browser(&app::ToggleBrowser, window, cx)
                })
            });
            cx.run_until_parked();
        }

        fn focus(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(ix, window, cx)));
        }

        fn browser_in(
            workspace: &Entity<Workspace>,
            ix: usize,
            cx: &mut VisualTestContext,
        ) -> Entity<crate::browser::BrowserPane> {
            workspace.read_with(cx, |w, _| match &w.panes[ix] {
                Pane::Browser(browser) => browser.clone(),
                _ => panic!("pane {ix} is no browser"),
            })
        }

        fn browser_panes(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
            workspace.read_with(cx, |w, _| {
                (w.panes.iter())
                    .filter(|p| matches!(p, Pane::Browser(_)))
                    .count()
            })
        }

        #[gpui_kit::test]
        fn session_tokens_differ(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(2, cx);
            let tokens: Vec<String> = workspace.read_with(cx, |w, cx| {
                (w.sessions.iter())
                    .map(|s| s.read(cx).browser_token.clone())
                    .collect()
            });
            assert_eq!(tokens.len(), 2);
            assert_eq!(tokens[0].len(), 32);
            assert_ne!(tokens[0], tokens[1]);
        }

        /// A click on a session brings its page back beside it, unless the user hid the page.
        #[gpui_kit::test]
        fn a_shown_session_brings_its_page(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(2, cx);
            let (s0, s1) = (
                pane_session(&workspace, 0, cx),
                pane_session(&workspace, 1, cx),
            );
            let show = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
                let s = s.clone();
                cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(s, false, window, cx)));
                cx.run_until_parked();
            };
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            let page = browser_in(&workspace, 2, cx);
            show(&s1, cx);
            assert_eq!(browser_panes(&workspace, cx), 0);
            show(&s0, cx);
            assert_eq!(browser_in(&workspace, 1, cx), page);
            assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 0);

            cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(1, window, cx)));
            show(&s1, cx);
            show(&s0, cx);
            assert_eq!(browser_panes(&workspace, cx), 0, "the user hid it");
            toggle_browser(&workspace, cx);
            show(&s1, cx);
            show(&s0, cx);
            assert_eq!(browser_in(&workspace, 1, cx), page);
        }

        /// Agents and terminals get `BROWSER` while links open in wai, and lose it with the
        /// setting; a link no page can take goes to the system browser.
        #[gpui_kit::test]
        fn links_follow_the_setting(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.serve_links(window, cx)));
            let names = |cx: &mut VisualTestContext| {
                cx.update(|_, cx| crate::links::env(cx).into_iter().map(|(n, _)| n))
                    .collect::<Vec<_>>()
            };
            assert_eq!(names(cx), ["BROWSER", "WAI_LINKS"]);
            let opened = cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.open_link("https://example.com", window, cx))
            });
            assert!(!opened, "no CEF in tests: no page takes it");
            let mut off = workspace.read_with(cx, |w, _| w.settings.clone());
            off.browser.open_links = false;
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.apply_settings(off, Vec::new(), window, cx))
            });
            assert!(names(cx).is_empty());
        }

        #[gpui_kit::test]
        fn resolve_unknown_token_is_an_error(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            let found = cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.resolve_browser("nope", window, cx))
            });
            assert!(found.is_err());
            assert_eq!(browser_panes(&workspace, cx), 0);
        }

        /// An agent may connect before the pane was ever opened: its page opens beside the session,
        /// and focus stays where it was.
        #[gpui_kit::test]
        fn agent_before_the_pane_opens_it(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            let token =
                pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
            let found = cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
            });
            // No CEF in tests: the page is unavailable, and the pane says why.
            assert!(found.is_err());
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
                assert_eq!(w.focused_pane, 0);
            });
        }

        #[gpui_kit::test]
        fn background_agent_keeps_its_page_hidden(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(super::super::MAX_PANES + 1, cx);
            let (hidden, before) = workspace.read_with(cx, |w, _| {
                let hidden = (w.sessions.iter())
                    .find(|s| w.panes.iter().all(|p| p.session() != Some(s)))
                    .cloned()
                    .expect("one session in no pane");
                (
                    hidden,
                    w.panes
                        .iter()
                        .map(|p| p.session().map(|s| s.entity_id()))
                        .collect::<Vec<_>>(),
                )
            });
            let token = hidden.read_with(cx, |s, _| s.browser_token.clone());
            let found = cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
            });
            assert!(found.is_err());
            workspace.read_with(cx, |w, _| {
                let after = w
                    .panes
                    .iter()
                    .map(|p| p.session().map(|s| s.entity_id()))
                    .collect::<Vec<_>>();
                assert_eq!(after, before, "no pane is taken over");
                assert!(
                    w.browsers.contains_key(&hidden.entity_id()),
                    "the page is made"
                );
            });
        }

        #[gpui_kit::test]
        fn agent_leaving_hides_the_strip(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            let token =
                pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
            toggle_browser(&workspace, cx);
            let browser = browser_in(&workspace, 1, cx);
            browser.update(cx, |b, _| b.agent = AgentState::Waiting);
            workspace.update(cx, |w, cx| w.agent_left("someone else", cx));
            assert_eq!(browser.read_with(cx, |b, _| b.agent), AgentState::Waiting);
            workspace.update(cx, |w, cx| w.agent_left(&token, cx));
            assert_eq!(browser.read_with(cx, |b, _| b.agent), AgentState::Away);
        }

        #[gpui_kit::test]
        fn agent_mouse_reaches_its_own_page(cx: &mut TestAppContext) {
            use crate::browser::AgentMouse;
            let (workspace, cx) = with_sessions(1, cx);
            let token =
                pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
            toggle_browser(&workspace, cx);
            let browser = browser_in(&workspace, 1, cx);
            browser.update(cx, |b, _| b.agent = AgentState::Driving);
            let at = gpui_kit::point(gpui_kit::px(3.), gpui_kit::px(4.));
            workspace.update(cx, |w, cx| {
                w.agent_mouse("someone else", AgentMouse::Move(at), cx)
            });
            assert_eq!(browser.read_with(cx, |b, _| b.agent_marks()), None);
            workspace.update(cx, |w, cx| w.agent_mouse(&token, AgentMouse::Move(at), cx));
            assert_eq!(
                browser.read_with(cx, |b, _| b.agent_marks()),
                Some((at, None))
            );
        }

        /// A window too narrow for the page beside its session: the browser takes the session's
        /// pane as a second tab, ⌘⇧B switches between the two and ⌘W on the page drops the tab.
        #[gpui_kit::test]
        fn narrow_browser_shares_its_sessions_pane(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            cx.simulate_resize(size(px(1200.), px(800.)));
            cx.run_until_parked();
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_)]));
                assert!(w.stacked_browser(0).is_some());
                assert!(w.browser_shown());
            });
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(w.stacked_browser(0).is_none());
                assert_eq!(w.stacked.len(), 1, "the page keeps its tab");
                assert!(!w.browser_shown());
            });
            toggle_browser(&workspace, cx);
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(0, window, cx)));
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_)]));
                assert!(w.stacked.is_empty());
            });
        }

        #[gpui_kit::test]
        fn wide_browser_opens_beside(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            cx.simulate_resize(size(px(3200.), px(900.)));
            cx.run_until_parked();
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
                assert!(w.stacked.is_empty());
            });
        }

        /// The agent's page in a narrow window waits in a tab: the chat it is working in stays.
        #[gpui_kit::test]
        fn narrow_agent_page_waits_in_a_tab(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            cx.simulate_resize(size(px(1200.), px(800.)));
            cx.run_until_parked();
            let session = pane_session(&workspace, 0, cx);
            let token = session.read_with(cx, |s, _| s.browser_token.clone());
            let _ = cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
            });
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_)]));
                assert_eq!(w.stacked.get(&session.entity_id()), Some(&false));
                assert!(w.stacked_browser(0).is_none());
            });
        }

        #[gpui_kit::test]
        fn browser_opens_beside_its_session(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            let session = pane_session(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
                assert_eq!(w.focused_pane, 1);
                assert_eq!(w.browsers.len(), 1);
            });
            let browser = browser_in(&workspace, 1, cx);
            let owner = browser.read_with(cx, |b, _| b.session.upgrade());
            assert_eq!(owner, Some(session));
        }

        #[gpui_kit::test]
        fn browser_toggle_hides_and_keeps_the_page(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(1, cx);
            let shown =
                |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.browser_shown());
            assert!(!shown(cx));
            toggle_browser(&workspace, cx);
            let browser = browser_in(&workspace, 1, cx);
            assert!(shown(cx), "the focused pane is the browser");
            focus(&workspace, 0, cx);
            assert!(shown(cx), "the focused session's browser is in a pane");
            focus(&workspace, 1, cx);
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Session(_)]));
                assert_eq!(w.browsers.len(), 1, "the page stays open");
            });
            assert!(!shown(cx));
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            assert_eq!(
                browser_in(&workspace, 1, cx),
                browser,
                "the same page again"
            );
            // From the session's pane the shown browser hides too.
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            assert_eq!(browser_panes(&workspace, cx), 0);
        }

        #[gpui_kit::test]
        fn each_session_gets_its_own_browser(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(2, cx);
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            focus(&workspace, 1, cx);
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert_eq!(w.panes.len(), 4);
                assert_eq!(w.browsers.len(), 2);
            });
            assert_ne!(browser_in(&workspace, 2, cx), browser_in(&workspace, 3, cx));
        }

        #[gpui_kit::test]
        fn browser_needs_a_session(cx: &mut TestAppContext) {
            let (workspace, cx) = open(cx, fake_settings(""));
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(matches!(w.panes[..], [Pane::Empty(_)]));
                assert!(w.browsers.is_empty());
            });
        }

        #[gpui_kit::test]
        fn end_session_drops_its_hidden_browser(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(2, cx);
            let (first, second) = (
                pane_session(&workspace, 0, cx),
                pane_session(&workspace, 1, cx),
            );
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            toggle_browser(&workspace, cx);
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&first, window, cx)));
            workspace.read_with(cx, |w, _| assert!(w.browsers.is_empty()));
            assert_eq!(browser_panes(&workspace, cx), 0);

            // Shown, its pane goes too.
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            assert_eq!(browser_panes(&workspace, cx), 1);
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.end_session(&second, window, cx))
            });
            workspace.read_with(cx, |w, _| {
                assert!(w.browsers.is_empty());
                assert!(matches!(w.panes[..], [Pane::Empty(_)]));
            });
        }

        #[gpui_kit::test]
        fn browser_at_max_panes_spares_the_focused_session(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(4, cx);
            let replaced = pane_session(&workspace, 1, cx);
            focus(&workspace, 0, cx);
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert_eq!(w.panes.len(), super::super::MAX_PANES);
                assert!(matches!(w.panes[0], Pane::Session(_)));
                assert!(matches!(w.panes[1], Pane::Browser(_)));
                assert!(
                    w.sessions.contains(&replaced),
                    "the replaced session stays open"
                );
            });
        }

        #[gpui_kit::test]
        fn browser_at_max_panes_spares_the_editor(cx: &mut TestAppContext) {
            let (workspace, cx) = with_sessions(3, cx);
            let file = tmp_project("browser-editor").join("a.txt");
            std::fs::write(&file, "a").unwrap();
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| w.open_file(file, None, window, cx))
            });
            cx.run_until_parked();
            assert!(workspace.read_with(cx, |w, _| matches!(w.panes[3], Pane::Editor(_))));
            // The pane after the focused session is the editor's: the next one takes the browser.
            focus(&workspace, 2, cx);
            toggle_browser(&workspace, cx);
            workspace.read_with(cx, |w, _| {
                assert!(
                    matches!(w.panes[3], Pane::Editor(_)),
                    "the editor keeps its tabs"
                );
                assert!(matches!(w.panes[0], Pane::Browser(_)));
                assert!(matches!(w.panes[2], Pane::Session(_)));
            });
        }
    }

    mod account_sync {
        use std::collections::BTreeMap;
        use std::path::Path;
        use std::sync::{Arc, Mutex, PoisonError};

        use gpui_kit::{Entity, TestAppContext, VisualTestContext};
        use wai_account::api::{self, Profile};
        use wai_account::delete::Accounts;
        use wai_account::engine::Sessions;
        use wai_account::gist::{self, Gist, Gists};
        use wai_account::signin::{DeviceCode, Poll};
        use wai_account::store::Stored;
        use wai_ext::{ExtId, ExtStore, Source};
        use wai_settings::Settings;

        use super::open;
        use crate::account::Backend;
        use crate::workspace::Workspace;

        const KEY: [u8; 32] = [7; 32];

        /// Every gist and session call, and the one gist.
        #[derive(Clone, Default)]
        pub(super) struct Remote {
            calls: Arc<Mutex<Vec<String>>>,
            gist: Arc<Mutex<Option<Gist>>>,
            /// The account server answers `401` for the session.
            ended: bool,
        }

        impl Remote {
            pub(super) fn session_ended() -> Self {
                Self {
                    ended: true,
                    ..Self::default()
                }
            }

            pub(super) fn calls(&self) -> Vec<String> {
                self.calls
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            }

            fn log(&self, call: &str) {
                let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
                calls.push(call.into());
            }

            fn gist(&self) -> std::sync::MutexGuard<'_, Option<Gist>> {
                self.gist.lock().unwrap_or_else(PoisonError::into_inner)
            }
        }

        impl Gists for Remote {
            fn find(&self) -> Result<Option<Gist>, gist::Error> {
                self.log("find");
                Ok(self.gist().clone())
            }

            fn create(
                &self,
                files: &BTreeMap<String, String>,
                _public: bool,
            ) -> Result<Gist, gist::Error> {
                self.log("create");
                let made = Gist {
                    id: "g1".into(),
                    files: files.clone(),
                };
                *self.gist() = Some(made.clone());
                Ok(made)
            }

            fn update(
                &self,
                _: &str,
                files: &BTreeMap<String, Option<String>>,
            ) -> Result<(), gist::Error> {
                self.log("update");
                if let Some(gist) = self.gist().as_mut() {
                    for (name, content) in files {
                        match content {
                            Some(c) => gist.files.insert(name.clone(), c.clone()),
                            None => gist.files.remove(name),
                        };
                    }
                }
                Ok(())
            }

            fn delete(&self, _: &str) -> Result<(), gist::Error> {
                self.log("delete");
                *self.gist() = None;
                Ok(())
            }
        }

        impl Accounts for Remote {
            fn delete_account(&self, _: &str) -> Result<(), api::Error> {
                self.log("delete account");
                Ok(())
            }
        }

        impl Sessions for Remote {
            fn me(&self, _: &str) -> Result<Profile, api::Error> {
                self.log("me");
                if self.ended {
                    return Err(api::Error::SessionEnded);
                }
                Ok(Profile {
                    id: 1,
                    login: "octocat".into(),
                    avatar_url: "https://avatars.example/u/1".into(),
                })
            }
        }

        struct Synced(Remote);

        impl Backend for Synced {
            fn start(&self) -> anyhow::Result<DeviceCode> {
                anyhow::bail!("no sign-in here")
            }

            fn poll(&self, _: &DeviceCode) -> anyhow::Result<Poll> {
                Ok(Poll::Pending)
            }

            fn fetch(&self, _: &str) -> Result<Stored, api::Error> {
                Err(api::Error::Status(500))
            }

            fn sign_out(&self, session: &str) {
                self.0.log(&format!("sign out {session}"));
            }

            fn avatar(&self, _: &str) -> anyhow::Result<Vec<u8>> {
                anyhow::bail!("no avatar here")
            }

            fn gists(&self, _: &str) -> Box<dyn Gists + Send> {
                Box::new(self.0.clone())
            }

            fn sessions(&self) -> Box<dyn Sessions> {
                Box::new(self.0.clone())
            }

            fn accounts(&self) -> Box<dyn Accounts + Send> {
                Box::new(self.0.clone())
            }
        }

        /// GitHub authorizes at the first poll and the server hands out `account` for its token.
        pub(super) struct SignsIn(pub(super) Remote, pub(super) Stored);

        impl Backend for SignsIn {
            fn start(&self) -> anyhow::Result<DeviceCode> {
                Ok(serde_json::from_str(
                    crate::settings_view::account::tests::DEVICE,
                )?)
            }

            fn poll(&self, _: &DeviceCode) -> anyhow::Result<Poll> {
                Ok(Poll::Token(self.1.github_token.clone()))
            }

            fn fetch(&self, github_token: &str) -> Result<Stored, api::Error> {
                self.0.log(&format!("fetch {github_token}"));
                Ok(self.1.clone())
            }

            fn sign_out(&self, session: &str) {
                self.0.log(&format!("sign out {session}"));
            }

            fn avatar(&self, _: &str) -> anyhow::Result<Vec<u8>> {
                anyhow::bail!("no avatar here")
            }

            fn gists(&self, _: &str) -> Box<dyn Gists + Send> {
                Box::new(self.0.clone())
            }

            fn sessions(&self) -> Box<dyn Sessions> {
                Box::new(self.0.clone())
            }

            fn accounts(&self) -> Box<dyn Accounts + Send> {
                Box::new(self.0.clone())
            }
        }

        pub(super) fn stored() -> Stored {
            Stored {
                session: "s".into(),
                github_token: "t".into(),
                key: KEY,
                login: "octocat".into(),
                avatar_url: "https://avatars.example/u/1".into(),
            }
        }

        /// Installs `id` (no process) into `config`; `sync` is its `[sync] files`.
        fn install(config: &Path, id: &str, sync: &[&str]) {
            let src = config.join(format!("src-{id}"));
            std::fs::create_dir_all(&src).unwrap();
            let files: Vec<_> = sync.iter().map(|f| format!("{f:?}")).collect();
            let manifest = format!(
                "api = \"1.23\"\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\n[sync]\nfiles = [{}]\n",
                files.join(", ")
            );
            std::fs::write(src.join("wai-extension.toml"), manifest).unwrap();
            let mut store = ExtStore::open(config);
            let staged = store.stage(&Source::Folder(src)).unwrap();
            store.commit(staged, Vec::new()).unwrap();
        }

        /// A gist whose `ext.wai-notes` (newer than anything here) carries `config.json`.
        fn seed(remote: &Remote) {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("config.json"), b"{\"from\":\"A\"}").unwrap();
            let declared = vec!["config.json".to_string()];
            let packed = wai_account::extdata::pack("wai-notes", dir.path(), &declared, &KEY);
            let manifest = r#"{"version":1,"items":{"ext.wai-notes":{"changed_at":9000000000000,"hash":"remote"}}}"#;
            let files = [
                ("manifest.json".to_string(), manifest.to_string()),
                ("ext.wai-notes.bin".to_string(), packed.unwrap().blob),
            ];
            *remote.gist() = Some(Gist {
                id: "w1".into(),
                files: files.into_iter().collect(),
            });
        }

        /// A signed-in workspace whose config holds `wai-notes` (synced data) and `wai-plain`.
        pub(super) fn install_into(config: &Path, id: &str, sync: &[&str]) {
            install(config, id, sync);
        }

        pub(super) fn signed_in<'a>(
            cx: &'a mut TestAppContext,
            config: &Path,
            remote: &Remote,
        ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
            install(config, "wai-notes", &["config.json"]);
            install(config, "wai-plain", &[]);
            seed(remote);
            let (workspace, cx) = open(cx, Settings::default());
            let backend = Arc::new(Synced(remote.clone()));
            workspace.update(cx, |w, cx| {
                w.user_dir = config.to_path_buf();
                w.account.update(cx, |a, cx| {
                    a.backend = backend;
                    a.signed_in_as(stored(), cx);
                });
            });
            (workspace, cx)
        }

        pub(super) fn enabled(
            workspace: &Entity<Workspace>,
            id: &str,
            cx: &mut VisualTestContext,
        ) -> bool {
            let id = ExtId::new(id).unwrap();
            workspace.read_with(cx, |w, cx| w.ext_host.read(cx).is_enabled(&id))
        }
    }

    use account_sync::{Remote, SignsIn, enabled, install_into, signed_in};

    #[gpui_kit::test]
    fn account_sync_runs_before_extensions_start(cx: &mut TestAppContext) {
        let config = tempfile::tempdir().unwrap();
        let remote = Remote::default();
        let (workspace, cx) = signed_in(cx, config.path(), &remote);
        let data = config.path().join("extension-data/wai-notes/config.json");

        // As the app starts a window: the sync, then the extensions.
        workspace.update(cx, |w, cx| {
            w.sync_owner = true;
            w.start_sync(cx);
            w.start_extensions(cx);
        });
        assert!(
            enabled(&workspace, "wai-plain", cx),
            "no synced data: starts now"
        );
        assert!(!enabled(&workspace, "wai-notes", cx), "waits for its data");
        assert!(!data.exists());

        cx.run_until_parked();
        assert_eq!(std::fs::read(&data).unwrap(), b"{\"from\":\"A\"}");
        assert!(
            enabled(&workspace, "wai-notes", cx),
            "starts once its data is written"
        );
        assert!(enabled(&workspace, "wai-plain", cx));
        assert_eq!(remote.calls().first().map(String::as_str), Some("me"));
        assert!(remote.calls().contains(&"find".to_string()));
    }

    #[gpui_kit::test]
    fn account_sync_starts_only_with_the_instance_lock(cx: &mut TestAppContext) {
        let config = tempfile::tempdir().unwrap();
        let remote = Remote::default();
        let (workspace, cx) = signed_in(cx, config.path(), &remote);

        // A second wai (no lock) is signed in to the same account: it never syncs.
        workspace.update(cx, |w, cx| {
            assert!(!w.sync_owner);
            w.start_sync(cx);
            w.start_extensions(cx);
        });
        assert!(enabled(&workspace, "wai-notes", cx), "nothing to wait for");
        assert!(enabled(&workspace, "wai-plain", cx));
        cx.run_until_parked();
        workspace.update(cx, |w, cx| w.account.update(cx, |a, cx| a.local_change(cx)));
        cx.run_until_parked();
        assert!(remote.calls().is_empty(), "{:?}", remote.calls());
        assert!(
            !config
                .path()
                .join("extension-data/wai-notes/config.json")
                .exists()
        );
        assert!(!config.path().join("sync.json").exists());
    }

    #[gpui_kit::test]
    fn account_delete_confirms_then_signs_out(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        use crate::settings_view::account::tests::shows;

        let config = tempfile::tempdir().unwrap();
        let remote = Remote::default();
        let (workspace, cx) = signed_in(cx, config.path(), &remote);
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Account, None, window, cx)
        });
        cx.run_until_parked();
        assert!(shows("octocat", cx));

        // Cancel asks nothing of anyone.
        click("settings-account-delete", cx);
        assert!(shows(wai_account::delete::CONFIRM_TITLE, cx));
        assert!(shows(wai_account::delete::CONFIRM_BODY, cx));
        click("settings-account-delete-cancel", cx);
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(remote.calls().is_empty());
        assert!(shows("octocat", cx));

        click("settings-account-delete", cx);
        click("settings-account-delete-confirm", cx);
        cx.run_until_parked();
        assert_eq!(remote.calls(), ["delete account", "find", "delete"]);
        assert!(shows("Sign in with GitHub", cx));
        assert!(!shows("octocat", cx));
        assert!(config.path().exists(), "files on this computer stay");
    }

    /// Every file under `dir`, recursively, with its bytes.
    fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(files_under(&path));
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
        found
    }

    #[gpui_kit::test]
    fn account_sign_out_revokes_and_clears_both_tokens(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        use crate::settings_view::account::tests::shows;
        use wai_account::store::Stored;

        let config = tempfile::tempdir().unwrap();
        let settings = config.path().join("settings.toml");
        std::fs::write(&settings, "[appearance]\ntheme = \"dark\"\n").unwrap();
        let remote = Remote::default();
        let (workspace, cx) = signed_in(cx, config.path(), &remote);
        cx.update(|_, cx| account_sync::stored().save(crate::ext_host::secrets(cx)))
            .unwrap();
        workspace.update(cx, |w, cx| {
            w.sync_owner = true;
            w.start_sync(cx);
        });
        cx.run_until_parked();
        let before = std::fs::read(&settings).unwrap();
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Account, None, window, cx)
        });
        cx.run_until_parked();
        assert!(shows("octocat", cx));

        click("settings-account-sign-out", cx);
        cx.run_until_parked();

        // Revoked on the server with the stored session.
        assert_eq!(
            remote.calls().last().map(String::as_str),
            Some("sign out s")
        );
        cx.update(|_, cx| {
            let secrets = crate::ext_host::secrets(cx);
            assert_eq!(Stored::load(secrets), None);
            for entry in ["session", "github", "key", "profile"] {
                assert_eq!(secrets.get("account", entry), None, "{entry}");
            }
        });
        assert!(shows("Sign in with GitHub", cx));
        assert!(!shows("octocat", cx));
        assert_eq!(std::fs::read(&settings).unwrap(), before);
    }

    #[gpui_kit::test]
    fn account_session_ended_signs_out_with_message(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        use crate::settings_view::account::tests::shows;
        use wai_account::store::Stored;

        let config = tempfile::tempdir().unwrap();
        let remote = Remote::session_ended();
        let (workspace, cx) = signed_in(cx, config.path(), &remote);
        cx.update(|_, cx| account_sync::stored().save(crate::ext_host::secrets(cx)))
            .unwrap();
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Account, None, window, cx)
        });
        cx.run_until_parked();
        assert!(shows("octocat", cx));

        // The sync asks the server first; it answers 401.
        workspace.update(cx, |w, cx| {
            w.sync_owner = true;
            w.start_sync(cx);
        });
        cx.run_until_parked();

        assert_eq!(remote.calls(), ["me"], "nothing synced after the 401");
        assert!(shows("Your session ended. Sign in again.", cx));
        assert!(shows("Sign in with GitHub", cx));
        assert!(!shows("octocat", cx));
        cx.update(|_, cx| {
            let secrets = crate::ext_host::secrets(cx);
            assert_eq!(Stored::load(secrets), None);
            assert_eq!(secrets.get("account", "session"), None);
            assert_eq!(secrets.get("account", "github"), None);
        });
        workspace.read_with(cx, |w, cx| assert!(!w.account.read(cx).signed_in()));
    }

    #[gpui_kit::test]
    fn account_sign_in_writes_no_secret_under_config(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        use crate::settings_view::account::tests::shows;
        use base64::Engine as _;
        use base64::engine::general_purpose::STANDARD;
        use wai_account::store::Stored;
        use wai_settings::Settings;

        let config = tempfile::tempdir().unwrap();
        std::fs::write(
            config.path().join("settings.toml"),
            "[appearance]\ntheme = \"dark\"\n",
        )
        .unwrap();
        install_into(config.path(), "wai-notes", &["config.json"]);
        let data = config.path().join("extension-data/wai-notes");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("config.json"), b"{\"a\":1}").unwrap();
        let account = Stored {
            session: "wai-session-scan-me".into(),
            github_token: "gho_github-scan-me".into(),
            key: std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(11)),
            login: "octocat".into(),
            avatar_url: "https://avatars.example/u/1".into(),
        };
        let remote = Remote::default();
        let (workspace, cx) = open(cx, Settings::default());
        let backend = std::sync::Arc::new(SignsIn(remote.clone(), account.clone()));
        workspace.update(cx, |w, cx| {
            // The folder the app reads and writes its config in.
            w.user_dir = config.path().to_path_buf();
            w.sync_owner = true;
            w.account.update(cx, |a, _| a.backend = backend);
        });
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Account, None, window, cx)
        });
        cx.run_until_parked();

        // The whole sign-in: device page, GitHub's poll, the server's session and key.
        click("settings-account-sign-in", cx);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(6));
        cx.run_until_parked();
        assert!(shows("octocat", cx));
        assert!(
            remote
                .calls()
                .contains(&"fetch gho_github-scan-me".to_string())
        );
        cx.update(|_, cx| {
            let stored = Stored::load(crate::ext_host::secrets(cx));
            assert_eq!(
                stored.as_ref(),
                Some(&account),
                "kept in the credential store"
            );
        });
        // The sign-in started the sync, which wrote into the config folder.
        assert!(
            remote.calls().contains(&"create".to_string()),
            "{:?}",
            remote.calls()
        );
        assert!(config.path().join("sync.json").exists());

        let key_b64 = STANDARD.encode(account.key);
        let secrets: [(&str, &[u8]); 4] = [
            ("session", account.session.as_bytes()),
            ("GitHub token", account.github_token.as_bytes()),
            ("key (base64)", key_b64.as_bytes()),
            ("key (raw)", &account.key),
        ];
        let files = files_under(config.path());
        assert!(files.len() > 3, "{} files", files.len());
        for (path, bytes) in files {
            for (what, secret) in secrets {
                assert!(
                    !bytes.windows(secret.len()).any(|w| w == secret),
                    "{} holds the {what}",
                    path.display()
                );
            }
        }
    }

    use crate::lifecycle::{Lifecycle, unix_now};

    fn lifecycle_of(
        workspace: &Entity<Workspace>,
        id: &str,
        cx: &mut VisualTestContext,
    ) -> Lifecycle {
        workspace.read_with(cx, |w, cx| {
            let session = w.session("fake", id, cx).expect("the session is open");
            session.read(cx).model.lifecycle
        })
    }

    fn off_screen(id: &str) -> OpenSession {
        saved("fake", id, 99)
    }

    /// AT-17: a session keeps the id of the session that opened it across a restart.
    #[gpui_kit::test]
    fn r06_opener_survives_a_restart(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let child = OpenSession {
            opened_by: Some("parent".into()),
            ..off_screen("child")
        };
        let state = AppState {
            open_sessions: vec![off_screen("parent"), child],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let opener = |workspace: &Entity<Workspace>, id: &str, cx: &mut VisualTestContext| {
            let session = workspace.read_with(cx, |w, cx| w.session("fake", id, cx).unwrap());
            session.read_with(cx, |s, _| s.opened_by.clone())
        };
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        assert_eq!(opener(&workspace, "child", cx), Some("parent".to_string()));
        assert_eq!(opener(&workspace, "parent", cx), None);

        let parent = workspace.read_with(cx, |w, cx| w.session("fake", "parent", cx).unwrap());
        parent.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
        let kept = AppState::load(&path).open_sessions;
        let find = |id: &str| kept.iter().find(|s| s.session_id == id).unwrap();
        assert_eq!(find("child").opened_by, Some("parent".to_string()));
        assert_eq!(find("parent").opened_by, None);

        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        assert_eq!(opener(&workspace, "child", cx), Some("parent".to_string()));
    }

    /// LIFE-52: a snoozed session keeps its wake time and snooze moment, a done one stays done,
    /// whether the file came from the last launch or from a change made while running.
    #[gpui_kit::test]
    fn inbox_lifecycle_survives_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (until, at) = (unix_now() + 7200, unix_now() - 60);
        let snoozed = OpenSession {
            snoozed_until: Some(until),
            snoozed_at: Some(at),
            ..off_screen("snoozed")
        };
        let done = OpenSession {
            done: true,
            ..off_screen("done")
        };
        let state = AppState {
            open_sessions: vec![snoozed, done, off_screen("active")],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        let parked = Lifecycle::Snoozed { until, at };
        assert_eq!(lifecycle_of(&workspace, "snoozed", cx), parked);
        assert_eq!(lifecycle_of(&workspace, "done", cx), Lifecycle::Done);
        assert_eq!(lifecycle_of(&workspace, "active", cx), Lifecycle::Active);

        // A change while running reaches the file.
        let active = workspace.read_with(cx, |w, cx| w.session("fake", "active", cx).unwrap());
        active.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
        let saved_state = AppState::load(&path).open_sessions;
        let find = |id: &str| saved_state.iter().find(|s| s.session_id == id).unwrap();
        assert_eq!(find("snoozed").snoozed_until, Some(until));
        assert_eq!(find("snoozed").snoozed_at, Some(at));
        assert!(!find("snoozed").done);
        assert!(find("done").done);
        assert!(find("active").done, "the change was saved");

        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        assert_eq!(lifecycle_of(&workspace, "snoozed", cx), parked);
        assert_eq!(lifecycle_of(&workspace, "done", cx), Lifecycle::Done);
        assert_eq!(lifecycle_of(&workspace, "active", cx), Lifecycle::Done);
    }

    /// LIFE-53: a wake time that passed while wai was closed relaunches Active.
    #[gpui_kit::test]
    fn inbox_a_passed_snooze_relaunches_active(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let lapsed = OpenSession {
            snoozed_until: Some(unix_now() - 5),
            snoozed_at: Some(unix_now() - 3600),
            ..off_screen("lapsed")
        };
        let state = AppState {
            open_sessions: vec![lapsed],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        assert_eq!(lifecycle_of(&workspace, "lapsed", cx), Lifecycle::Active);
        let kept = AppState::load(&path).open_sessions;
        assert_eq!(kept[0].snoozed_until, None);
        assert_eq!(kept[0].snoozed_at, None);
    }

    /// LIFE-54: a state file written before the lifecycle fields existed restores Active.
    #[gpui_kit::test]
    fn inbox_an_old_state_file_relaunches_active(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let old =
            r#"{"open_sessions":[{"agent":"fake","session_id":"old","cwd":"/tmp","pane":99}]}"#;
        std::fs::write(&path, old).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
        launch(&workspace, cx);
        assert_eq!(lifecycle_of(&workspace, "old", cx), Lifecycle::Active);
    }

    /// LIFE-51: a session ended while Done, resumed from History, opens Active.
    #[gpui_kit::test]
    fn inbox_a_resumed_history_session_is_active(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(1));
        let rows = load_history(&workspace, 1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        let session = pane_session(&workspace, 0, cx);
        session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&session, window, cx)));
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 0);

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
        assert_eq!(lifecycle_of(&workspace, &rows[0].id, cx), Lifecycle::Active);
    }

    /// Two sessions, `abc` in pane 0 and `def` in pane 1, replayed and idle, pane 1 focused.
    fn two_idle_panes(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0), saved("fake", "def", 1)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
        launch(&workspace, cx);
        for ix in 0..2 {
            let session = pane_session(&workspace, ix, cx);
            wait_until(cx, "the replay", |cx| replayed(&session, cx));
        }
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(1, window, cx)));
        (workspace, cx)
    }

    /// LIFE-16: ⌘E marks the focused pane's session, and only that one.
    #[gpui_kit::test]
    fn inbox_cmd_e_marks_the_focused_session_done(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
        assert_eq!(lifecycle_of(&workspace, "abc", cx), Lifecycle::Active);
    }

    /// LIFE-23: a working session, or one that waits on an approval or a question, ignores ⌘E.
    #[gpui_kit::test]
    fn inbox_cmd_e_is_ignored_while_working_or_waiting(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let session = pane_session(&workspace, 1, cx);
        for state in [TurnState::Working, TurnState::NeedsYou] {
            session.update(cx, |s, _| s.model.state = state.clone());
            cx.simulate_keystrokes("secondary-e");
            assert_eq!(
                lifecycle_of(&workspace, "def", cx),
                Lifecycle::Active,
                "{state:?}"
            );
        }
        // An error is not a wait: it can be put away.
        session.update(cx, |s, _| s.model.state = TurnState::Error("exited".into()));
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
    }

    /// LIFE-24: ⌘E on a Done session makes it Active.
    #[gpui_kit::test]
    fn inbox_cmd_e_makes_a_done_session_active(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
    }

    /// Pane 1's session is named "Login fix"; ⌘E marks it done.
    fn marked_done(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let session = pane_session(&workspace, 1, cx);
        session.update(cx, |s, _| s.model.name = Some("Login fix".into()));
        cx.simulate_keystrokes("secondary-e");
        (workspace, cx)
    }

    /// Lets `secs` of the toast list's 50 ms clock pass.
    fn pass(secs: u64, cx: &mut VisualTestContext) {
        pass_ms(secs * 1000, cx)
    }

    fn pass_ms(ms: u64, cx: &mut VisualTestContext) {
        for _ in 0..ms / 50 {
            cx.executor().advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
        }
    }

    fn toast_shows(id: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id.to_string()).is_some()
        })
    }

    /// LIFE-17: the toast names the session, says a message reactivates it, and offers Undo.
    #[gpui_kit::test]
    fn inbox_marking_done_shows_the_undo_toast(cx: &mut TestAppContext) {
        let (_workspace, cx) = marked_done(cx);
        assert_eq!(
            label("undo-heading", cx).as_deref(),
            Some("Marked as done: Login fix")
        );
        assert_eq!(
            label("undo-note", cx).as_deref(),
            Some("A new message makes it active again.")
        );
        assert!(toast_shows("undo", cx));
    }

    /// The toast is wide enough for the title on one line with the inspector open too.
    #[gpui_kit::test]
    fn inbox_undo_toast_is_wide_with_the_inspector_open(cx: &mut TestAppContext) {
        let (workspace, cx) = marked_done(cx);
        assert!(workspace.read_with(cx, |w, _| w.agents_right && !w.agents_collapsed));
        assert!(toast_shows("undo", cx));
        let width = cx.update(|_, cx| cx.theme().notification.width);
        assert!(width >= px(330.), "{width:?}");
    }

    /// LIFE-18: Undo puts back what the session was, a snooze with its same wake time.
    #[gpui_kit::test]
    fn inbox_undo_restores_the_previous_lifecycle(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let parked = Lifecycle::Snoozed {
            until: unix_now() + 7200,
            at: unix_now() - 60,
        };
        let session = pane_session(&workspace, 1, cx);
        session.update(cx, |s, cx| s.set_lifecycle(parked, cx));
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
        pass(1, cx);
        click("undo", cx);
        assert_eq!(lifecycle_of(&workspace, "def", cx), parked);
    }

    /// LIFE-19: Undo after the lifecycle changed again leaves the session as it is.
    #[gpui_kit::test]
    fn inbox_a_stale_undo_does_nothing(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let parked = Lifecycle::Snoozed {
            until: unix_now() + 7200,
            at: unix_now() - 60,
        };
        let session = pane_session(&workspace, 1, cx);
        session.update(cx, |s, cx| s.set_lifecycle(parked, cx));
        cx.simulate_keystrokes("secondary-e");
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
        pass(1, cx);
        click("undo", cx);
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
    }

    /// LIFE-20: the toast closes itself 5 s after it appears.
    #[gpui_kit::test]
    fn inbox_the_undo_toast_closes_after_5s(cx: &mut TestAppContext) {
        let (_workspace, cx) = marked_done(cx);
        pass_ms(4900, cx);
        assert!(toast_shows("undo", cx), "still there at 4.9 s");
        pass_ms(800, cx);
        assert!(
            !toast_shows("undo", cx),
            "gone at 5.7 s, after its 200 ms exit"
        );
    }

    /// LIFE-11: a snoozed session whose time has passed is active within a minute; one whose
    /// time is ahead stays snoozed.
    #[gpui_kit::test]
    fn inbox_a_passed_wake_time_wakes_within_a_minute(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let ahead = Lifecycle::Snoozed {
            until: unix_now() + 7200,
            at: unix_now(),
        };
        let passed = Lifecycle::Snoozed {
            until: unix_now() - 5,
            at: unix_now() - 600,
        };
        pane_session(&workspace, 0, cx).update(cx, |s, cx| s.set_lifecycle(passed, cx));
        pane_session(&workspace, 1, cx).update(cx, |s, cx| s.set_lifecycle(ahead, cx));
        pass(60, cx);
        assert_eq!(lifecycle_of(&workspace, "abc", cx), Lifecycle::Active);
        assert_eq!(lifecycle_of(&workspace, "def", cx), ahead);
    }

    /// LIFE-12: snoozing a snoozed session again keeps only the new time.
    #[gpui_kit::test]
    fn inbox_snoozing_again_replaces_the_time(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let session = pane_session(&workspace, 1, cx);
        let first = unix_now() + 3600;
        let second = unix_now() + 86400;
        workspace.update(cx, |w, cx| w.snooze(&session, first, cx));
        workspace.update(cx, |w, cx| w.snooze(&session, second, cx));
        match lifecycle_of(&workspace, "def", cx) {
            Lifecycle::Snoozed { until, .. } => assert_eq!(until, second),
            other => panic!("expected a snooze, got {other:?}"),
        }
    }

    fn custom_snooze_open(
        workspace: &Entity<Workspace>,
        id: &str,
        ahead: Option<chrono::Duration>,
        cx: &mut VisualTestContext,
    ) {
        let session = workspace.read_with(cx, |w, cx| w.session("fake", id, cx).unwrap());
        workspace.update_in(cx, |w, window, cx| match ahead {
            None => w.custom_snooze(&session, window, cx),
            Some(d) => w.custom_snooze_from(&session, chrono::Local::now() + d, window, cx),
        });
        cx.run_until_parked();
    }

    fn custom_dialog_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("custom-snooze-title".to_string()).is_some()
        })
    }

    fn snooze_disabled(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("custom-snooze-apply").disabled() == Some(true)
        })
    }

    /// LIFE-73: Custom… opens a date-and-time field reading tomorrow 9:00, with Snooze ready.
    #[gpui_kit::test]
    fn inbox_custom_snooze_opens_prefilled(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        custom_snooze_open(&workspace, "def", None, cx);
        assert!(custom_dialog_open(cx));
        let tomorrow = (chrono::Local::now().date_naive() + chrono::Duration::days(1))
            .format("%Y-%m-%d 09:00")
            .to_string();
        assert_eq!(label("custom-snooze-moment", cx), Some(tomorrow));
        assert!(!snooze_disabled(cx));
    }

    /// LIFE-74: a moment under a minute ahead leaves Snooze disabled, and clicking it does nothing.
    #[gpui_kit::test]
    fn inbox_custom_snooze_disables_a_moment_under_a_minute(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        custom_snooze_open(&workspace, "def", Some(chrono::Duration::seconds(30)), cx);
        assert!(snooze_disabled(cx));
        click("custom-snooze-apply", cx);
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
        assert!(custom_dialog_open(cx), "the dialog stays open");
    }

    /// LIFE-75: Snooze snoozes the session until the moment and closes the dialog.
    #[gpui_kit::test]
    fn inbox_custom_snooze_applies_the_moment(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let start = chrono::Local::now() + chrono::Duration::hours(2);
        custom_snooze_open(&workspace, "def", Some(chrono::Duration::hours(2)), cx);
        assert!(!snooze_disabled(cx));
        click("custom-snooze-apply", cx);
        match lifecycle_of(&workspace, "def", cx) {
            Lifecycle::Snoozed { until, .. } => {
                // The field keeps minutes: the moment is the start, cut to its minute.
                assert!((start.timestamp() - 59..=start.timestamp()).contains(&until));
            }
            other => panic!("expected a snooze, got {other:?}"),
        }
        assert!(!custom_dialog_open(cx));
    }

    /// LIFE-76: Cancel and Escape close the dialog and leave the lifecycle as it was.
    #[gpui_kit::test]
    fn inbox_custom_snooze_cancel_keeps_the_lifecycle(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        custom_snooze_open(&workspace, "def", None, cx);
        click("custom-snooze-cancel", cx);
        assert!(!custom_dialog_open(cx));
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);

        custom_snooze_open(&workspace, "def", None, cx);
        assert!(custom_dialog_open(cx));
        cx.simulate_keystrokes("escape");
        assert!(!custom_dialog_open(cx));
        assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
    }

    /// The `event/session_state` events sent for session `id`: `(lifecycle, snoozed_until)`.
    fn lifecycle_events(
        workspace: &Entity<Workspace>,
        id: &str,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, Option<i64>)> {
        sent(workspace, cx)
            .into_iter()
            .filter_map(|e| match e {
                HostEvent::SessionState {
                    session,
                    lifecycle,
                    snoozed_until,
                    ..
                } if session == id => Some((lifecycle, snoozed_until)),
                _ => None,
            })
            .collect()
    }

    /// LIFE-78: each lifecycle change sends `event/session_state` for that session, with the
    /// new lifecycle and, only while snoozed, the wake time.
    #[gpui_kit::test]
    fn inbox_a_lifecycle_change_reaches_extensions(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let session = pane_session(&workspace, 1, cx);
        let until = unix_now() + 3600;
        workspace.update(cx, |w, cx| w.snooze(&session, until, cx));
        assert_eq!(
            lifecycle_events(&workspace, "def", cx).last(),
            Some(&("snoozed".to_string(), Some(until)))
        );
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(
            lifecycle_events(&workspace, "def", cx).last(),
            Some(&("done".to_string(), None))
        );
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(
            lifecycle_events(&workspace, "def", cx).last(),
            Some(&("active".to_string(), None))
        );
        // The untouched session never reports anything but active.
        assert!(
            (lifecycle_events(&workspace, "abc", cx).iter())
                .all(|e| *e == ("active".to_string(), None))
        );
    }

    /// LIFE-79: each `sessions/list` entry carries `lifecycle` and, while snoozed, `snoozed_until`.
    #[gpui_kit::test]
    fn inbox_sessions_list_carries_lifecycle(cx: &mut TestAppContext) {
        let (workspace, cx) = two_idle_panes(cx);
        let session = pane_session(&workspace, 1, cx);
        let until = unix_now() + 3600;
        workspace.update(cx, |w, cx| w.snooze(&session, until, cx));
        let listed = workspace.read_with(cx, |w, cx| w.listed_sessions(cx));
        let entry = |id: &str| {
            listed
                .iter()
                .find(|e| e["session"] == id)
                .unwrap_or_else(|| panic!("{id} is listed"))
                .clone()
        };
        assert_eq!(entry("def")["lifecycle"], "snoozed");
        assert_eq!(entry("def")["snoozed_until"], until);
        assert_eq!(entry("abc")["lifecycle"], "active");
        assert!(entry("abc").get("snoozed_until").is_none());
        cx.simulate_keystrokes("secondary-e");
        let listed = workspace.read_with(cx, |w, cx| w.listed_sessions(cx));
        let done = listed.iter().find(|e| e["session"] == "def").unwrap();
        assert_eq!(done["lifecycle"], "done");
        assert!(done.get("snoozed_until").is_none());
    }

    /// The first `n` history rows resumed: the first in pane 0, each other in a new pane to
    /// the right.
    pub(crate) fn review_sessions(
        n: usize,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(n));
        let rows = load_history(&workspace, n, cx);
        for (i, row) in rows.iter().enumerate() {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, i > 0, window, cx)));
        }
        cx.run_until_parked();
        (workspace, cx)
    }

    pub(crate) fn toggle_review_pane(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.toggle_review(&app::ToggleReview, window, cx))
        });
        cx.run_until_parked();
    }

    fn focus_at(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(ix, window, cx)));
    }

    /// The panes as one letter each: Session, Empty, Review, Editor, other.
    fn pane_shape(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
        workspace.read_with(cx, |w, _| {
            (w.panes.iter())
                .map(|p| match p {
                    Pane::Session(_) => 'S',
                    Pane::Empty(_) => 'E',
                    Pane::Review(_) => 'R',
                    Pane::Editor(_) => 'D',
                    _ => '?',
                })
                .collect()
        })
    }

    #[gpui_kit::test]
    fn rev_cmd_alt_r_toggles_review(cx: &mut TestAppContext) {
        let (workspace, cx) = review_sessions(1, cx);
        assert_eq!(pane_shape(&workspace, cx), "S");
        cx.simulate_keystrokes("secondary-alt-r");
        assert_eq!(pane_shape(&workspace, cx), "SR");
        cx.simulate_keystrokes("secondary-alt-r");
        assert_eq!(pane_shape(&workspace, cx), "S");
    }

    #[gpui_kit::test]
    fn rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused(
        cx: &mut TestAppContext,
        new_pane: &mut TestAppContext,
        last: &mut TestAppContext,
        last_focused: &mut TestAppContext,
        editor: &mut TestAppContext,
    ) {
        // The first empty pane, not a new one.
        let (workspace, cx) = review_sessions(1, cx);
        workspace.update(cx, |w, _| w.panes.insert(0, Pane::Empty(None)));
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "RS");
        // Room left: a new pane at the right end.
        let (workspace, cx) = review_sessions(3, new_pane);
        focus_at(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SSSR");
        // No room: the last pane that is not focused.
        let max = super::MAX_PANES;
        let (workspace, cx) = review_sessions(max, last);
        assert_eq!(pane_shape(&workspace, cx), "SSSS");
        focus_at(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SSSR");
        let (workspace, cx) = review_sessions(max, last_focused);
        focus_at(&workspace, max - 1, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SSRS");
        // Nor the editor's, whose tabs and unsaved edits would go with it.
        let (workspace, cx) = review_sessions(max, editor);
        workspace.update(cx, |w, cx| {
            w.panes[max - 1] = Pane::Editor(cx.new(|_| crate::editor::EditorPane::new()));
        });
        focus_at(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SSRD");
    }

    #[gpui_kit::test]
    fn rev_only_one_review_pane(cx: &mut TestAppContext) {
        let (workspace, cx) = review_sessions(1, cx);
        for _ in 0..2 {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.open_review(window, cx);
                })
            });
        }
        assert_eq!(pane_shape(&workspace, cx), "SR");
    }

    #[gpui_kit::test]
    fn rev_close_button_closes_review(cx: &mut TestAppContext) {
        let (workspace, cx) = review_sessions(1, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SR");
        click("review-close", cx);
        assert_eq!(pane_shape(&workspace, cx), "S");
    }

    #[gpui_kit::test]
    fn rev_review_is_closed_after_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "SR");
        workspace.read_with(cx, |w, cx| w.save_state(cx));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        assert_eq!(pane_shape(&workspace, cx), "S");
    }

    fn reviewed(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Option<gpui_kit::EntityId> {
        let review = workspace.read_with(cx, |w, _| w.review().cloned()).unwrap();
        review.read_with(cx, |r, _| r.session().map(|s| s.entity_id()))
    }

    #[gpui_kit::test]
    fn rev_review_follows_the_focused_session(cx: &mut TestAppContext) {
        let (workspace, cx) = review_sessions(2, cx);
        let (s0, s1) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        focus_at(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
        focus_at(&workspace, 1, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s1.entity_id()));
        focus_at(&workspace, 0, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
        // Focusing Review itself keeps the session it shows.
        focus_at(&workspace, 2, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
    }

    #[gpui_kit::test]
    fn rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = review_sessions(2, cx);
        for (ix, title) in ["Reviewed", "Other"].into_iter().enumerate() {
            pane_session(&workspace, ix, cx).update(cx, |s, cx| s.rename(Some(title.into()), cx));
        }
        // The labels of the sidebar's marked session rows.
        let marked = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                (0..2usize)
                    .map(|ix| window.find(("open", ix)))
                    .filter(|row| row.selected() == Some(true))
                    .filter_map(|row| row.label().map(str::to_string))
                    .collect::<Vec<_>>()
            })
        };
        focus_at(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(marked(cx), ["Reviewed"]);
        focus_at(&workspace, 2, cx);
        assert_eq!(pane_shape(&workspace, cx), "SSR");
        assert_eq!(marked(cx), ["Reviewed"]);
    }

    #[gpui_kit::test]
    fn rev_review_falls_back_when_its_session_ends(cx: &mut TestAppContext) {
        let (workspace, cx) = review_sessions(2, cx);
        let (s0, s1) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        focus_at(&workspace, 0, cx);
        focus_at(&workspace, 1, cx);
        toggle_review_pane(&workspace, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s1.entity_id()));
        let end = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
            let s = s.clone();
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&s, window, cx)));
            cx.run_until_parked();
        };
        end(&s1, cx);
        assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
        end(&s0, cx);
        assert_eq!(reviewed(&workspace, cx), None);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label(crate::review::NO_SESSION);
        });
    }

    /// Review open on one session whose folder is `dir`, idle.
    fn review_in<'a>(
        dir: &Path,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<crate::review::ReviewPane>,
        Entity<ChatSession>,
        &'a mut VisualTestContext,
    ) {
        let (workspace, cx) = review_sessions(1, cx);
        let session = pane_session(&workspace, 0, cx);
        session.update(cx, |s, _| s.cwd = dir.to_path_buf());
        toggle_review_pane(&workspace, cx);
        let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
        wait_until(cx, "the first run", |cx| {
            !pane.read_with(cx, |p, _| p.busy()) && pane.read_with(cx, |p, _| p.runs()) > 0
        });
        (workspace, pane, session, cx)
    }

    fn disk_event(workspace: &Entity<Workspace>, paths: Vec<PathBuf>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.disk_changed(&[wai_project::FsChange::Changed(paths)], window, cx)
            })
        });
    }

    /// Lets the fake clock run `ms` and the background Git runs finish.
    fn settle(ms: u64, pane: &Entity<crate::review::ReviewPane>, cx: &mut VisualTestContext) {
        for _ in 0..ms / 20 {
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
    }

    #[gpui_kit::test]
    fn rev_turn_end_refreshes_review(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let (_workspace, pane, session, cx) = review_in(&repo, cx);
        let before = pane.read_with(cx, |p, _| p.runs());
        session.update(cx, |_, cx| {
            cx.emit(ChatEvent::TurnEnded(wai_agent::StopReason::EndTurn))
        });
        settle(400, &pane, cx);
        assert_eq!(pane.read_with(cx, |p, _| p.runs()), before + 1);
    }

    #[gpui_kit::test]
    fn rev_file_change_shows_within_two_seconds(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let (workspace, pane, _session, cx) = review_in(&repo, cx);
        std::fs::write(repo.join("late.txt"), "x").unwrap();
        disk_event(&workspace, vec![repo.join("late.txt")], cx);
        let mut elapsed = 0;
        loop {
            let seen = cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find_by_label("late.txt").is_some()
            });
            if seen {
                break;
            }
            assert!(elapsed < 2000, "late.txt is not shown after 2 s");
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
            elapsed += 20;
        }
        let _ = pane;
    }

    #[gpui_kit::test]
    fn rev_git_internal_changes_do_not_refresh(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let (workspace, pane, _session, cx) = review_in(&repo, cx);
        let runs = |cx: &mut VisualTestContext| pane.read_with(cx, |p, _| p.runs());
        let before = runs(cx);
        let internal = ["index", "index.lock", "objects/ab/cdef", "FETCH_HEAD"];
        disk_event(
            &workspace,
            internal.iter().map(|f| repo.join(".git").join(f)).collect(),
            cx,
        );
        settle(1000, &pane, cx);
        assert_eq!(runs(cx), before, "Git's own files");
        disk_event(&workspace, vec![repo.join(".git/refs/heads/main")], cx);
        settle(1000, &pane, cx);
        assert_eq!(runs(cx), before + 1, "a branch moved");
    }

    #[gpui_kit::test]
    fn rev_closed_review_runs_no_git(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let (workspace, pane, session, cx) = review_in(&repo, cx);
        let weak = pane.downgrade();
        drop(pane);
        toggle_review_pane(&workspace, cx);
        assert!(weak.upgrade().is_none(), "the pane is released");
        // Nothing is left to receive a file change or a turn end.
        disk_event(&workspace, vec![repo.join("x.txt")], cx);
        session.update(cx, |_, cx| {
            cx.emit(ChatEvent::TurnEnded(wai_agent::StopReason::EndTurn))
        });
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
    }

    #[gpui_kit::test]
    fn rev_open_file_to_see_all_opens_the_editor(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        let text: String = (1..=2500).map(|n| format!("line {n}\n")).collect();
        std::fs::write(repo.join("big.txt"), text).unwrap();
        let (workspace, pane, _session, cx) = review_in(&repo, cx);
        wait_until(cx, "the rows", |cx| {
            pane.read_with(cx, |p, _| p.rows()) > 2000
        });
        let last = pane.read_with(cx, |p, _| p.scroll_to_last());
        wait_until(cx, "the link", |cx| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find_by_label("Open file to see all").is_some()
            })
        });
        click(("review-open-all", last), cx);
        let path = repo.join("big.txt");
        wait_until(cx, "the editor", |cx| {
            workspace.read_with(cx, |w, cx| w.has_tab(&path, cx))
        });
    }

    fn note(text: &str) -> wai_settings::ReviewComment {
        wai_settings::ReviewComment {
            path: "a.txt".into(),
            start: 1,
            end: 1,
            text: text.into(),
        }
    }

    fn comment_count(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> usize {
        session.read_with(cx, |s, _| s.review_comments.len())
    }

    /// Review open on a session holding `texts` as comments.
    fn commented<'a>(
        texts: &[&str],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        &'a mut VisualTestContext,
    ) {
        let (workspace, cx) = review_sessions(1, cx);
        let session = pane_session(&workspace, 0, cx);
        toggle_review_pane(&workspace, cx);
        let comments = texts.iter().map(|t| note(t)).collect();
        session.update(cx, |s, cx| s.set_comments(comments, cx));
        (workspace, session, cx)
    }

    #[gpui_kit::test]
    fn rev_discard_asks_with_the_count(cx: &mut TestAppContext) {
        let (_workspace, session, cx) = commented(&["one", "two"], cx);
        click("review-discard", cx);
        assert!(asked(cx));
        cx.update(|window, _| {
            window.find_by_label(&crate::review::diff::discard_question(2));
            assert_eq!(
                window.find("confirm-body").label(),
                Some("They are deleted and not sent.")
            );
            assert_eq!(window.find("confirm").label(), Some("Discard"));
            assert_eq!(window.find("cancel").label(), Some("Cancel"));
        });
        click("cancel", cx);
        assert_eq!(comment_count(&session, cx), 2, "Cancel keeps them");
        assert!(!asked(cx));

        session.update(cx, |s, cx| s.set_comments(vec![note("only")], cx));
        click("review-discard", cx);
        cx.update(|window, _| {
            window.find_by_label(&crate::review::diff::discard_question(1));
        });
        click("cancel", cx);
    }

    #[gpui_kit::test]
    fn rev_confirmed_discard_deletes_the_comments(cx: &mut TestAppContext) {
        let (_workspace, session, cx) = commented(&["one", "two"], cx);
        click("review-discard", cx);
        click("confirm", cx);
        assert_eq!(comment_count(&session, cx), 0);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("review-footer").is_none(),
                "the footer left"
            );
        });
    }

    #[gpui_kit::test]
    fn rev_comments_survive_close_tab_switch_and_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0), saved("fake", "def", 1)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        let (first, second) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        first.update(cx, |s, cx| {
            s.set_comments(vec![note("one"), note("two")], cx)
        });
        assert_eq!(
            AppState::load(&path).open_sessions[0].review_comments,
            vec![note("one"), note("two")],
            "saved as they change"
        );

        // Closing Review and switching to another session keep them.
        toggle_review_pane(&workspace, cx);
        toggle_review_pane(&workspace, cx);
        focus_at(&workspace, 1, cx);
        focus_at(&workspace, 0, cx);
        assert_eq!(comment_count(&first, cx), 2);
        assert_eq!(comment_count(&second, cx), 0);
        workspace.read_with(cx, |w, cx| w.save_state(cx));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        let (first, second) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        assert_eq!(
            first.read_with(cx, |s, _| s.review_comments.clone()),
            vec![note("one"), note("two")]
        );
        assert_eq!(comment_count(&second, cx), 0);
    }

    #[gpui_kit::test]
    fn rev_ending_the_session_drops_its_comments(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        let session = pane_session(&workspace, 0, cx);
        session.update(cx, |s, cx| s.set_comments(vec![note("one")], cx));
        assert_eq!(AppState::load(&path).open_sessions.len(), 1);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&session, window, cx)));
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| w.save_state(cx));
        let left = AppState::load(&path);
        assert!(
            left.open_sessions
                .iter()
                .all(|s| s.review_comments.is_empty()),
            "its comments left with it"
        );
        assert!(left.open_sessions.is_empty());
    }

    #[cfg(unix)]
    fn emit_worktree(
        workspace: &Entity<Workspace>,
        action: crate::settings_view::worktrees::WorktreeAction,
        cx: &mut VisualTestContext,
    ) {
        let view = workspace.read_with(cx, |w, _| w.settings_view().expect("Settings is open"));
        view.update(cx, |_, cx| {
            cx.emit(crate::settings_view::SettingsEvent::Worktree(action))
        });
        cx.run_until_parked();
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_page_lists_within_two_seconds(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        use gpui_kit::test::TestWindowExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update_in(cx, |w, window, cx| {
            w.project = repo.clone();
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        click("settings-nav-worktrees", cx);
        wait_until(cx, "the worktree rows", |cx| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window
                    .try_find(gpui_kit::ElementId::Name("wt-row-a".into()))
                    .is_some()
            })
        });
        for n in ["a", "b", "c"] {
            let id = gpui_kit::ElementId::Name(format!("wt-row-{n}").into());
            assert!(cx.update(|window, _| window.try_find(id).is_some()));
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_open_in_terminal_opens_a_tab_in_the_worktree(cx: &mut TestAppContext) {
        use crate::settings_view::{Section, worktrees::WorktreeAction};
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, Settings::default());
        let dir = tempfile::tempdir().unwrap();
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        emit_worktree(&workspace, WorktreeAction::Terminal(dir.path().into()), cx);
        workspace.read_with(cx, |w, cx| {
            assert!(w.settings_view().is_none(), "Settings closed");
            assert_eq!(w.terminals.len(), 1);
            assert_eq!(w.terminals[0].view.read(cx).cwd, dir.path());
            assert!(w.terminal_visible);
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_go_to_its_session_shows_the_session(cx: &mut TestAppContext) {
        use crate::settings_view::{Section, worktrees::WorktreeAction};
        let (workspace, cx) = crate::sidebar::tests::with_sessions(3, cx);
        let root = std::path::PathBuf::from("/wt/dock");
        let head = |root: &Path| crate::git::Head {
            root: root.into(),
            folder: "/wt".into(),
            branch: None,
            worktree: true,
        };
        let (older, newer, other) = workspace.read_with(cx, |w, _| {
            (
                w.sessions[0].clone(),
                w.sessions[1].clone(),
                w.sessions[2].clone(),
            )
        });
        let now = Instant::now();
        older.update(cx, |s, _| {
            s.head = Some(head(&root));
            s.since = Some(now - Duration::from_secs(60));
        });
        newer.update(cx, |s, _| {
            s.head = Some(head(&root));
            s.since = Some(now);
        });
        other.update(cx, |s, _| {
            s.head = Some(head(Path::new("/wt/other")));
            s.since = Some(now + Duration::from_secs(60));
        });
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        emit_worktree(&workspace, WorktreeAction::GoToSession(root), cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.settings_view().is_none(), "Settings closed");
            assert!(
                matches!(&w.panes[w.focused_pane], Pane::Session(s) if s == &newer),
                "the most recently active session on the worktree is shown"
            );
        });
    }

    /// Opens Settings on the worktrees of a fresh repository and waits for the rows.
    #[cfg(unix)]
    fn worktrees_listed(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
        use crate::settings_view::Section;
        use gpui_kit::test::TestWindowExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update_in(cx, |w, window, cx| {
            w.project = repo;
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        click("settings-nav-worktrees", cx);
        wait_until(cx, "the worktree rows", |cx| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window
                    .try_find(gpui_kit::ElementId::Name("wt-row-a".into()))
                    .is_some()
            })
        });
        (workspace, cx, tmp)
    }

    #[cfg(unix)]
    fn wt_row(name: &str, cx: &mut VisualTestContext) -> bool {
        use gpui_kit::test::TestWindowExt as _;
        let id = gpui_kit::ElementId::Name(format!("wt-row-{name}").into());
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    }

    #[cfg(unix)]
    fn ask_delete(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
        let path = workspace.read_with(cx, |w, _| w.project.join(".worktrees").join(name));
        let path = path.canonicalize().unwrap_or(path);
        emit_worktree(
            workspace,
            crate::settings_view::worktrees::WorktreeAction::Delete(path),
            cx,
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_delete_asks_with_the_dialog_words(cx: &mut TestAppContext) {
        use crate::settings_view::account::tests::shows;
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        ask_delete(&workspace, "a", cx);
        assert!(shows("Delete a?", cx));
        assert!(shows(crate::worktrees::DELETE_BODY, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.has_active_dialog(cx));
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_delete_blocked_opens_no_dialog(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        // `b` holds an uncommitted file; `a` is clean and merged, and here a session uses it.
        workspace.update(cx, |w, _| {
            if let Some(crate::worktrees::Page::Listed { rows, .. }) = &mut w.worktrees.page {
                rows.iter_mut()
                    .filter(|r| r.name == "a")
                    .for_each(|r| r.used = true);
            }
        });
        for name in ["b", "a"] {
            ask_delete(&workspace, name, cx);
            cx.run_until_parked();
            assert!(
                !cx.update(|window, cx| window.has_active_dialog(cx)),
                "{name}"
            );
            let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees").join(name));
            assert!(dir.exists(), "{name}");
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_delete_removes_the_worktree_and_row(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
        ask_delete(&workspace, "a", cx);
        click("confirm", cx);
        wait_until(cx, "the row to go", |cx| !wt_row("a", cx));
        assert!(!dir.exists());
        assert!(wt_row("b", cx) && wt_row("c", cx));
        let project = workspace.read_with(cx, |w, _| w.project.clone());
        let branches = crate::git::tests::git(&project, &["branch", "--list", "wai/a"]);
        assert!(branches.trim().is_empty(), "the merged branch goes with it");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_delete_cancel_changes_nothing(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
        ask_delete(&workspace, "a", cx);
        click("cancel", cx);
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(dir.exists());
        assert!(wt_row("a", cx));
        assert!(cx.update(|window, cx| window.notifications(cx).is_empty()));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_refused_delete_shows_a_toast(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
        // untracked after the read: the page still lists `a` as clean
        std::fs::write(dir.join("late.txt"), "x").unwrap();
        ask_delete(&workspace, "a", cx);
        click("confirm", cx);
        wait_until(cx, "the toast", |cx| {
            cx.update(|window, cx| !window.notifications(cx).is_empty())
        });
        assert!(dir.exists());
        assert!(wt_row("a", cx));
    }

    #[cfg(unix)]
    fn project_file(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> PathBuf {
        workspace.read_with(cx, |w, _| w.project.join(".wai/settings.toml"))
    }

    #[cfg(unix)]
    fn type_setting(
        workspace: &Entity<Workspace>,
        ix: usize,
        text: &str,
        cx: &mut VisualTestContext,
    ) {
        let view = workspace.read_with(cx, |w, _| w.settings_view().unwrap());
        cx.update(|window, _| window.activate_window());
        crate::settings_view::worktrees::tests::type_into(&view, ix, text, cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_enter_writes_the_project_file(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        type_setting(&workspace, 0, " .env , config/*.json,, ", cx);
        let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
        assert!(
            text.contains("copy = [\".env\", \"config/*.json\"]"),
            "{text}"
        );
        let config = workspace.read_with(cx, |w, _| w.worktrees.config.clone().unwrap());
        assert_eq!(config.copy, [".env", "config/*.json"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_page_edit_in_a_subfolder_lands_in_the_main_checkout(cx: &mut TestAppContext) {
        use crate::settings_view::Section;
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
        let sub = repo.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let sub = canonical(&sub);
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update_in(cx, |w, window, cx| {
            w.project = sub.clone();
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        click("settings-nav-worktrees", cx);
        wait_until(cx, "the worktree rows", |cx| wt_row("a", cx));
        emit_worktree(
            &workspace,
            crate::settings_view::worktrees::WorktreeAction::Save(Change::WorktreeCopy(vec![
                ".env".into(),
            ])),
            cx,
        );
        let text = std::fs::read_to_string(repo.join(".wai/settings.toml")).unwrap();
        assert!(text.contains("copy = [\".env\"]"), "{text}");
        assert!(
            !sub.join(".wai").exists(),
            "nothing written under the subfolder"
        );
        // What a new worktree reads: the settings of the repository root.
        let root = crate::git::repo(&sub).unwrap().root;
        let config = wai_settings::worktree::read(&root).unwrap();
        assert_eq!(config.copy, [".env"]);
        let shown = workspace.read_with(cx, |w, _| w.worktrees.config.clone().unwrap());
        assert_eq!(shown.copy, [".env"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_saving_a_script_approves_it(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let main = workspace.read_with(cx, |w, _| w.main_checkout());
        assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, "pnpm install")));
        type_setting(&workspace, 1, "pnpm install", cx);
        type_setting(&workspace, 2, "git push", cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.script_approved(&main, "pnpm install"));
            assert!(w.script_approved(&main, "git push"));
            assert!(!w.script_approved(&main, "rm -rf /"));
            assert_eq!(w.worktrees.approved, (true, true));
        });
        for id in ["wt-note-Setup script", "wt-note-Archive script"] {
            let note = crate::settings_view::worktrees::tests::find(id, cx).expect("a note");
            assert_eq!(note.label(), Some("Approved by you"));
        }
        // It survives a restart: the state file carries it.
        let state = _tmp.path().join("state.json");
        workspace.update(cx, |w, cx| {
            w.state_path = Some(state.clone());
            w.save_state(cx);
        });
        let saved = AppState::load(&state);
        assert!(saved.approved_scripts[&main].contains("pnpm install"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_switch_writes_remove_on_archive(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        click("wt-remove-switch", cx);
        let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
        assert!(text.contains("remove_on_archive = true"), "{text}");
        click("wt-remove-switch", cx);
        let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap_or_default();
        assert!(!text.contains("remove_on_archive"), "{text}");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_popup_writes_remove_merged_after_days(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        click("wt-cleanup", cx);
        crate::settings_view::worktrees::tests::pick("After 7 Days", cx);
        let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
        assert!(text.contains("remove_merged_after_days = 7"), "{text}");
        workspace.read_with(cx, |w, _| {
            assert_eq!(
                w.worktrees.config.clone().unwrap().remove_merged_after_days,
                Some(7)
            );
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_disk_change_shows_within_two_seconds(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let file = project_file(&workspace, cx);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "[worktree]\nsetup = \"make\"\nremove_merged_after_days = 14\n",
        )
        .unwrap();
        disk_event(&workspace, vec![file], cx);
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            let c = w.worktrees.config.clone().unwrap();
            assert_eq!(c.setup.as_deref(), Some("make"));
            assert_eq!(c.remove_merged_after_days, Some(14));
            assert!(!w.worktrees.approved.0, "typed elsewhere: not approved");
        });
        let view = workspace.read_with(cx, |w, _| w.settings_view().unwrap());
        cx.update(|window, cx| window.render_frame(cx));
        let shown = view.read_with(cx, |v, cx| v.wt.inputs[1].read(cx).value().to_string());
        assert_eq!(shown, "make");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_bad_project_file_shows_a_toast(cx: &mut TestAppContext) {
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        let file = project_file(&workspace, cx);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let bad = "[worktree\nsetup = ";
        std::fs::write(&file, bad).unwrap();
        type_setting(&workspace, 1, "make", cx);
        let said = label("toast-words", cx).expect("a toast");
        assert!(said.contains("Could not save settings"), "{said}");
        assert!(said.contains(".wai/settings.toml"), "{said}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            bad,
            "the bytes stay"
        );
        let main = workspace.read_with(cx, |w, _| w.main_checkout());
        assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, "make")));
    }

    /// A session in the linked worktree `.worktrees/dock-dark` of a throwaway repository whose
    /// project file holds `config` (a `[worktree]` table): (workspace, session, main, worktree).
    #[cfg(unix)]
    fn archiving_in<'a>(
        cx: &'a mut TestAppContext,
        config: &str,
        tmp: &Path,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        PathBuf,
        PathBuf,
        &'a mut VisualTestContext,
    ) {
        use crate::git::tests::{git, repo_with};
        cx.executor().allow_parking();
        let main = repo_with(&tmp.join("repo"), &[]);
        git(
            &main,
            &[
                "worktree",
                "add",
                ".worktrees/dock-dark",
                "-b",
                "wai/dock-dark",
            ],
        );
        std::fs::create_dir_all(main.join(".wai")).unwrap();
        std::fs::write(main.join(".wai/settings.toml"), config).unwrap();
        let wt = wai_settings::canonical(&main.join(".worktrees/dock-dark"));
        let state = tmp.join("state.json");
        AppState::default().save(&state).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(state));
        let command = fake_settings("").agents["fake"].command.clone();
        std::fs::write(
            tmp.join("settings.toml"),
            format!("default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{command}\'\'\'\n"),
        )
        .unwrap();
        workspace.update(cx, |w, _| w.user_dir = tmp.to_path_buf());
        let folder = wt.clone();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
        let session = start_now(&workspace, cx);
        wait_until(cx, "the session's repository", |cx| {
            session.read_with(cx, |s, _| s.head.is_some())
        });
        let main = session.read_with(cx, |s, _| s.head.as_ref().unwrap().folder.clone());
        (workspace, session, main, wt, cx)
    }

    #[cfg(unix)]
    fn approve_in(
        workspace: &Entity<Workspace>,
        main: &Path,
        command: &str,
        cx: &mut VisualTestContext,
    ) {
        workspace.update(cx, |w, cx| w.approve_script(main, command, cx));
    }

    #[cfg(unix)]
    fn close_in(
        workspace: &Entity<Workspace>,
        session: &Entity<ChatSession>,
        cx: &mut VisualTestContext,
    ) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_session(session, window, cx)));
    }

    /// Lets background work that should not happen have its chance to.
    #[cfg(unix)]
    fn idle(cx: &mut VisualTestContext) {
        for _ in 0..15 {
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
    }

    #[cfg(unix)]
    const ARCHIVE: &str =
        "[worktree]\non_archive = \"touch \\\"$WAI_ROOT_PATH/ran\\\"\"\nremove_on_archive = true\n";

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_archive_runs_the_script_then_removes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, session, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
        workspace.update(cx, |w, cx| {
            w.record_worktree(
                wt.clone(),
                wai_settings::WorktreeRecord {
                    from: "main".into(),
                    copied: None,
                    setup: None,
                },
                cx,
            );
        });
        approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
        close_in(&workspace, &session, cx);
        wait_until(cx, "the worktree to go", |_| !wt.exists());
        assert!(main.join("ran").exists());
        wait_until(cx, "the record to go", |cx| {
            workspace.read_with(cx, |w, _| w.worktree_records.is_empty())
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_archive_waits_for_the_last_session(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, first, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
        let second = start_now(&workspace, cx);
        wait_until(cx, "the second repository", |cx| {
            second.read_with(cx, |s, _| s.head.is_some())
        });
        approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
        close_in(&workspace, &first, cx);
        idle(cx);
        assert!(wt.exists() && !main.join("ran").exists());
        close_in(&workspace, &second, cx);
        wait_until(cx, "the worktree to go", |_| !wt.exists());
        assert!(main.join("ran").exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_clear_runs_no_script(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, session, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
        approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.clear_session(&session, window, cx)));
        idle(cx);
        assert!(wt.exists() && !main.join("ran").exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_archive_leaves_at_once_and_runs_in_the_background(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let slow = "sleep 1; touch \"$WAI_ROOT_PATH/ran\"";
        let config = format!("[worktree]\non_archive = '{slow}'\nremove_on_archive = true\n");
        let (workspace, session, main, wt, cx) = archiving_in(cx, &config, tmp.path());
        approve_in(&workspace, &main, slow, cx);
        close_in(&workspace, &session, cx);
        assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
        assert!(!main.join("ran").exists() && wt.exists());
        wait_until(cx, "the script", |_| main.join("ran").exists());
        wait_until(cx, "the worktree to go", |_| !wt.exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_failed_archive_script_shows_a_toast_and_keeps(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[worktree]\non_archive = \"exit 3\"\nremove_on_archive = true\n";
        let (workspace, session, main, wt, cx) = archiving_in(cx, config, tmp.path());
        approve_in(&workspace, &main, "exit 3", cx);
        close_in(&workspace, &session, cx);
        wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
        let said = label("toast-words", cx).unwrap();
        assert!(
            said.contains("Archive script failed in dock-dark"),
            "{said}"
        );
        assert!(said.contains("Exited with code 3"), "{said}");
        idle(cx);
        assert!(wt.exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_archive_with_a_bad_project_file_shows_a_toast(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[worktree\nremove_on_archive = ";
        let (workspace, session, _main, wt, cx) = archiving_in(cx, config, tmp.path());
        close_in(&workspace, &session, cx);
        wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
        let said = label("toast-words", cx).unwrap();
        assert!(said.contains("Could not read settings"), "{said}");
        assert!(said.contains(".wai/settings.toml"), "{said}");
        idle(cx);
        assert!(wt.exists(), "nothing ran, nothing was removed");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_show_in_finder_reveals_the_worktree_folder(cx: &mut TestAppContext) {
        use crate::settings_view::worktrees::tests::{menu, pick};
        let (workspace, cx, _tmp) = worktrees_listed(cx);
        menu("a", cx);
        pick("Show in Finder", cx);
        let want = workspace.read_with(cx, |w, _| canonical(&w.project.join(".worktrees/a")));
        let got = workspace.read_with(cx, |w, _| w.revealed.clone());
        assert_eq!(got, [want]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_archive_keeps_a_dirty_or_outside_worktree(cx: &mut TestAppContext) {
        use crate::git::tests::git;
        let tmp = tempfile::tempdir().unwrap();
        let config = "[worktree]\nremove_on_archive = true\n";
        let (workspace, session, main, wt, cx) = archiving_in(cx, config, tmp.path());
        // Uncommitted work stays.
        std::fs::write(wt.join("wip.txt"), "x").unwrap();
        close_in(&workspace, &session, cx);
        idle(cx);
        assert!(wt.exists());
        // So does a worktree outside `.worktrees/`.
        let outside = tmp.path().join("outside");
        git(
            &main,
            &[
                "worktree",
                "add",
                outside.to_str().unwrap(),
                "-b",
                "wai/outside",
            ],
        );
        let outside = wai_settings::canonical(&outside);
        let folder = outside.clone();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
        let second = start_now(&workspace, cx);
        wait_until(cx, "the repository", |cx| {
            second.read_with(cx, |s, _| s.head.is_some())
        });
        close_in(&workspace, &second, cx);
        idle(cx);
        assert!(outside.exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_unapproved_archive_script_asks(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let touch = |name: &str| format!("touch \"$WAI_ROOT_PATH/{name}\"");
        let write = |main: &Path, name: &str, remove: bool| {
            let config = format!(
                "[worktree]\non_archive = '{}'\nremove_on_archive = {remove}\n",
                touch(name)
            );
            std::fs::write(main.join(".wai/settings.toml"), config).unwrap();
        };
        let (workspace, session, main, wt, cx) = archiving_in(
            cx,
            &format!("[worktree]\non_archive = '{}'\n", touch("once")),
            tmp.path(),
        );
        // Asks, in these words, with the command in a block.
        close_in(&workspace, &session, cx);
        assert_eq!(
            label("archive-title", cx).as_deref(),
            Some("Run this project's archive script?")
        );
        assert_eq!(
            label("archive-body", cx).as_deref(),
            Some("The repository asks wai to run this when a session's worktree is archived.")
        );
        assert_eq!(label("archive-command", cx).unwrap(), touch("once"));
        for button in ["archive-dont-run", "archive-always", "archive-run-once"] {
            assert!(label(button, cx).is_some(), "{button}");
        }
        // Run Once runs and records nothing.
        click("archive-run-once", cx);
        wait_until(cx, "the script", |_| main.join("once").exists());
        assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, &touch("once"))));
        // Always approves the command and runs it.
        write(&main, "always", false);
        let again = start_now(&workspace, cx);
        wait_until(cx, "the repository", |cx| {
            again.read_with(cx, |s, _| s.head.is_some())
        });
        close_in(&workspace, &again, cx);
        click("archive-always", cx);
        wait_until(cx, "the script", |_| main.join("always").exists());
        assert!(workspace.read_with(cx, |w, _| w.script_approved(&main, &touch("always"))));
        // Don't Run runs nothing, yet the worktree still goes.
        write(&main, "never", true);
        let last = start_now(&workspace, cx);
        wait_until(cx, "the repository", |cx| {
            last.read_with(cx, |s, _| s.head.is_some())
        });
        close_in(&workspace, &last, cx);
        click("archive-dont-run", cx);
        wait_until(cx, "the worktree to go", |_| !wt.exists());
        assert!(!main.join("never").exists());
    }

    /// The repository with worktrees a, b (dirty) and c, its project file holding `config`, and
    /// a fake `gh` that answers `merged`; the workspace has just started watching it.
    #[cfg(unix)]
    fn cleaning<'a>(
        cx: &'a mut TestAppContext,
        config: &str,
        merged: &[&str],
        tmp: &Path,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext, PathBuf) {
        let repo = crate::worktrees::tests::repo_with_worktrees(tmp);
        std::fs::create_dir_all(repo.join(".wai")).unwrap();
        std::fs::write(repo.join(".wai/settings.toml"), config).unwrap();
        let gh = crate::pr::tests::fake_gh(tmp);
        merged_now(tmp, merged);
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update_in(cx, |w, window, cx| {
            w.project = repo.clone();
            w.gh = Some(gh);
            w.watch_project(window, cx);
        });
        (workspace, cx, repo)
    }

    /// The pull requests the fake `gh` says are merged.
    #[cfg(unix)]
    fn merged_now(tmp: &Path, branches: &[&str]) {
        let json = crate::worktrees::tests::merged_json(branches);
        crate::pr::tests::answer(tmp, "api", &json, "", 0);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_cleanup_runs_at_launch_and_every_hour(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[worktree]\nremove_merged_after_days = 0\n";
        let (_w, cx, repo) = cleaning(cx, config, &["wai/c"], tmp.path());
        wait_until(cx, "the launch cleanup", |_| {
            !repo.join(".worktrees/c").exists()
        });
        // A pull request merged after launch waits for the next hour.
        merged_now(tmp.path(), &["wai/a", "wai/c"]);
        idle(cx);
        assert!(repo.join(".worktrees/a").exists());
        cx.executor().advance_clock(Duration::from_secs(3600));
        wait_until(cx, "the hourly cleanup", |_| {
            !repo.join(".worktrees/a").exists()
        });
        assert!(repo.join(".worktrees/b").exists());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_cleanup_toast_names_the_removed(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[worktree]\nremove_merged_after_days = 0\n";
        let (_w, cx, _repo) = cleaning(cx, config, &["wai/a", "wai/c"], tmp.path());
        wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
        let said = label("toast-words", cx).unwrap();
        assert_eq!(said, "Removed merged worktrees. a, c");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn wt_cleanup_never_removes_nothing(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        // No `remove_merged_after_days`: Never.
        let config = "[worktree]\ncopy = [\".env\"]\n";
        let (_w, cx, repo) = cleaning(cx, config, &["wai/a", "wai/b", "wai/c"], tmp.path());
        idle(cx);
        cx.executor().advance_clock(Duration::from_secs(3600));
        idle(cx);
        assert!(
            ["a", "b", "c"]
                .iter()
                .all(|n| repo.join(".worktrees").join(n).exists())
        );
        assert!(label("toast-words", cx).is_none());
    }

    /// R-15: how many times the sidebar planned its rows, after a first pass that lets the
    /// session settle. The count is of this test's thread.
    #[cfg(unix)]
    fn plans(cx: &mut VisualTestContext) -> usize {
        idle(cx);
        crate::sidebar::LINE_PLANS.with(|n| n.get())
    }

    #[cfg(unix)]
    fn subagent(id: &str, title: &str, state: wai_agent::SubagentState) -> SessionEvent {
        SessionEvent::Subagent(wai_agent::SubagentPatch {
            id: id.into(),
            title: Some(title.into()),
            state: Some(state),
            ..Default::default()
        })
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_a_chunk_does_not_rebuild_the_sidebar(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| {
            s.set_rows_open(true, false, cx);
            s.handle_event(&subagent("a", "A", wai_agent::SubagentState::Running), cx)
        });
        let before = plans(cx);
        assert!(before > 0, "the sidebar planned its rows");
        session.update(cx, |s, cx| {
            for i in 0..20 {
                let said = SessionEvent::SubagentSaid {
                    id: "a".into(),
                    thought: i % 2 == 0,
                    text: format!("word {i}"),
                };
                s.handle_event(&said, cx);
            }
            let call = wai_agent::ToolCallView {
                id: "t".into(),
                title: "Grep x".into(),
                kind: "search".into(),
                status: wai_agent::ToolStatus::InProgress,
                content: vec![],
                locations: vec![],
                subagent: Some("a".into()),
            };
            s.handle_event(&SessionEvent::ToolCall(call), cx);
        });
        assert_eq!(plans(cx), before, "20 chunks and a tool call plan nothing");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_structure_changes_rebuild_once(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::{Done, Running};
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| s.set_rows_open(true, false, cx));
        let seen = std::cell::Cell::new(plans(cx));
        let once = |what: &str, cx: &mut VisualTestContext| {
            let now = plans(cx);
            assert_eq!(now, seen.get() + 1, "{what}: one rebuild");
            seen.set(now);
        };
        let send = |ev: SessionEvent, cx: &mut VisualTestContext| {
            session.update(cx, |s, cx| s.handle_event(&ev, cx));
        };
        send(subagent("a", "A", Running), cx);
        once("added", cx);
        send(subagent("a", "Renamed", Running), cx);
        once("renamed", cx);
        send(subagent("b", "B", Running), cx);
        once("a second one added", cx);
        cx.executor().advance_clock(Duration::from_secs(60));
        // Both went idle: each timer sends its own event, and the rows are planned once for the pair.
        let now = plans(cx);
        assert!(
            now > seen.get() && now <= seen.get() + 2,
            "idle: {} -> {now}",
            seen.get()
        );
        seen.set(now);
        send(subagent("a", "Renamed", Done), cx);
        once("state changed", cx);
    }
}
