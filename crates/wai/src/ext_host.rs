//! The enabled extensions' processes, one `ExtHandle` each. They start once the window is open
//! (and on install or enable) and stop on disable, before uninstall and at quit. They inherit
//! wai's cwd, the config dir (R18).
//!
//! Each live one granted `panels` shows its declared panels, as sidebar tabs or main-area panes
//! opened from the right bar. A panel outlives a
//! restart of its process (a project switch), so what the user typed stays; it goes when its
//! extension stops, fails or crashes.
//!
//! It also holds the enabled extensions' other contributions (templates, commands, agents, MCP
//! servers), shows their notifications and hands their session requests to the workspace
//! (`SessionCall`).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::*;
use serde_json::Value;
use wai_agent::McpServer;
use wai_ext::panel::{ItemState, clamp};
use wai_ext::{
    Bar, CommandSpec, ExtEvent, ExtHandle, ExtId, HostEvent, Installed, McpServerSpec, Mention,
    PanelLocation, PanelSpec, Permission, SettingKind, SettingOption,
};
use wai_settings::{AgentConfig, Secrets, Template};

use crate::ext_panel::{ExtPanel, PanelAction, PanelKey, lucide};
use crate::notify;
use crate::settings_view::{ExtField, ExtPage};

/// Events applied per wake of an extension's pump: a flooding one cannot hold the UI thread.
const MAX_BATCH: usize = 256;
/// At most one notification, one `sessions/open`, and one `panel/open` or `sessions/show` per 2 s
/// per extension (`panel/open` and `sessions/show` share that slot): the excess notifications are
/// dropped, the excess opens refused.
const CALL_GAP: Duration = Duration::from_secs(2);
/// At most `EMIT_LIMIT` `events/emit` per `EMIT_WINDOW` per extension; the excess is dropped.
const EMIT_LIMIT: u32 = 20;
const EMIT_WINDOW: Duration = Duration::from_secs(1);
const TOO_MANY_OPENS: &str = "Too many sessions opened; try again later";
const TOO_MANY_SHOWS: &str = "Too many panel opens; try again later";

/// An extension's `sessions/open`, `sessions/prompt`, `sessions/list`, `sessions/show` or
/// `panel/open`, for the workspace to carry out (and answer through the event's `Reply`).
pub struct SessionCall(Cell<Option<(ExtId, ExtEvent)>>);

impl SessionCall {
    /// The extension and its request, to the first subscriber that takes it.
    pub fn take(&self) -> Option<(ExtId, ExtEvent)> {
        self.0.take()
    }
}

impl EventEmitter<SessionCall> for ExtHost {}

/// A bar item's state changed: only the bar redraws. A notify would re-sync the workspace's
/// panels, agents and drafts on every tick of a live item.
pub struct ItemChanged;

impl EventEmitter<ItemChanged> for ExtHost {}

/// A panel's icon: a bundled Lucide one, or the extension's own SVG, drawn as a mask.
#[derive(Debug, Clone, PartialEq)]
pub enum PanelIcon {
    Lucide(Lucide),
    /// The absolute path of the file.
    Svg(SharedString),
}

/// The largest SVG icon file read.
pub(crate) const MAX_SVG_ICON: u64 = 32 * 1024;

/// `spec`'s icon: the extension's `.svg` file when it is a small regular file (no symlink),
/// else the Lucide icon of that name.
pub(crate) fn panel_icon(spec: &PanelSpec, ext_dir: &Path) -> Option<PanelIcon> {
    if let Some(rel) = spec.svg_icon() {
        let path = ext_dir.join(rel);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        let ok = meta.is_file() && meta.len() <= MAX_SVG_ICON;
        return ok.then(|| PanelIcon::Svg(path.to_string_lossy().into_owned().into()));
    }
    spec.icon.as_deref().and_then(lucide).map(PanelIcon::Lucide)
}

/// A name an extension registered for the `@` menu (`mentions/set`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtMention {
    pub ext: ExtId,
    pub id: String,
    pub name: String,
    pub ext_name: String,
    pub icon: Option<PanelIcon>,
}

/// A panel an extension contributes: a sidebar tab, or a pane in the main area.
pub struct Panel {
    pub ext: ExtId,
    pub id: String,
    pub title: String,
    /// The extension's name, shown in the pane's header.
    pub ext_name: SharedString,
    /// Its icon, when it has a usable one; else the rail shows the title's initials.
    pub icon: Option<PanelIcon>,
    /// A sidebar tab, a main-area pane, or a slot of the focused prompt box.
    pub location: PanelLocation,
    /// A prompt panel's width in px.
    pub width: Option<u16>,
    /// A sidebar panel shown in the main area's place (`Workspace::wide_shown`).
    pub wide: bool,
    /// A `prompt-side` panel drawn in a box of its own.
    pub frame: bool,
    pub view: Entity<ExtPanel>,
    /// Its clicks, sent to the extension as `panel/action`.
    _actions: Subscription,
    _keys: Subscription,
}

impl Panel {
    pub fn main(&self) -> bool {
        self.location == PanelLocation::Main
    }

    /// `<ext id>/<panel id>`.
    pub fn key(&self) -> String {
        format!("{}/{}", self.ext.as_str(), self.id)
    }
}

/// An item an enabled extension contributes to a bar.
#[derive(Debug, Clone, PartialEq)]
pub struct BarItem {
    /// `<ext id>#<item id>`, apart from a panel's `<ext id>/<panel id>`.
    pub key: String,
    pub ext: ExtId,
    pub ext_name: SharedString,
    pub id: String,
    pub bar: Bar,
    pub title: String,
    /// What its live process last said, when that is drawn.
    pub state: Option<ItemState>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExtStatus {
    Starting,
    Ready,
    Failed(String),
    Crashed(String),
}

impl ExtStatus {
    fn live(&self) -> bool {
        matches!(self, Self::Starting | Self::Ready)
    }
}

/// API 1.20: a server of an extension with a process finds that process's data folder.
fn mcp_server(i: &Installed, m: &McpServerSpec) -> McpServer {
    let mut env = m.env.clone();
    if i.manifest.process.is_some() {
        env.push(("WAI_EXT_DATA".into(), i.data.to_string_lossy().into_owned()));
    }
    McpServer {
        name: m.name.clone(),
        command: i.program(&m.command),
        args: m.args.clone(),
        env,
    }
}

/// The OS credential store, where extensions' secret settings live; an in-memory one in tests.
pub struct ExtSecrets(pub Secrets);

impl Global for ExtSecrets {}

/// The app's credential store; none before `app::init`.
pub fn secrets(cx: &App) -> &Secrets {
    static NONE: std::sync::LazyLock<Secrets> = std::sync::LazyLock::new(Secrets::missing);
    cx.try_global::<ExtSecrets>().map_or(&NONE, |s| &s.0)
}

/// What extension `i` gets in `initialize` and `event/settings_changed`: its declared keys that
/// have a value, the secrets from `secrets`. Never logged.
fn settings_of(
    i: &Installed,
    values: &BTreeMap<String, BTreeMap<String, String>>,
    secrets: &Secrets,
) -> Value {
    let ext = i.manifest.id.as_str();
    let saved = values.get(ext);
    let mut out = serde_json::Map::new();
    for spec in &i.manifest.contributes.settings {
        let value = match spec.kind {
            SettingKind::Secret => secrets.get(ext, &spec.key),
            _ => saved.and_then(|s| s.get(&spec.key)).cloned(),
        };
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            out.insert(spec.key.clone(), Value::String(value));
        }
    }
    Value::Object(out)
}

struct Running {
    installed: Installed,
    status: ExtStatus,
    /// Dropping it kills the process.
    handle: ExtHandle,
    /// When its last notification showed.
    notified: Option<Instant>,
    /// When it last opened a session.
    opened: Option<Instant>,
    /// When it last showed one of its panels (`panel/open`) or a session (`sessions/show`).
    shown: Option<Instant>,
    /// The start and count of its current `events/emit` window.
    emitted: Option<(Instant, u32)>,
    /// What each item last said (`item/update`); empty again for a fresh process.
    items: HashMap<String, ItemState>,
    /// What it last registered (`mentions/set`); empty again for a fresh process.
    mentions: Vec<Mention>,
    /// The settings it was last given. Never logged.
    settings: Value,
    /// Each dynamic select's options and note (`settings/options`); empty again for a fresh
    /// process.
    options: HashMap<String, (Vec<SettingOption>, Option<String>)>,
    _pump: Task<()>,
}

pub struct ExtHost {
    /// Sent in `initialize`.
    project: PathBuf,
    running: HashMap<ExtId, Running>,
    /// The running extensions' panels, in the order of the list `sync` got.
    panels: Vec<Panel>,
    /// The enabled extensions, in the order of the list `sync` got: their contributions.
    enabled: Vec<Installed>,
    /// `[extensions.settings]`: extension id → key → value (secrets are in `secrets`).
    pub(crate) values: BTreeMap<String, BTreeMap<String, String>>,
    /// The last `event/session_focused`, sent again to an extension that starts. Set while the
    /// workspace renders, so not through an update.
    focused: RefCell<Option<(Option<String>, Option<String>)>>,
    /// Every broadcast, for tests that run no extension.
    #[cfg(test)]
    pub(crate) sent: RefCell<Vec<HostEvent>>,
    /// Every `mention_message`, for tests that run no extension.
    #[cfg(test)]
    pub(crate) mentioned: RefCell<Vec<(ExtId, String, String)>>,
}

impl ExtHost {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            running: HashMap::new(),
            panels: Vec::new(),
            enabled: Vec::new(),
            values: BTreeMap::new(),
            focused: RefCell::new(None),
            #[cfg(test)]
            sent: RefCell::default(),
            #[cfg(test)]
            mentioned: RefCell::default(),
        }
    }

    /// Runs exactly the enabled extensions of `list` that have a process: starts the missing
    /// ones, stops the rest. Their contributions are the enabled ones'.
    pub fn sync(&mut self, list: &[Installed], cx: &mut Context<Self>) {
        self.enabled = list.iter().filter(|i| i.enabled).cloned().collect();
        let wanted = |i: &&Installed| i.enabled && i.manifest.process.is_some();
        let wanted: Vec<_> = list.iter().filter(wanted).collect();
        self.running
            .retain(|id, _| wanted.iter().any(|i| i.manifest.id == *id));
        for installed in &wanted {
            if !self.running.contains_key(&installed.manifest.id) {
                self.start((*installed).clone(), cx);
            }
        }
        let mut old = std::mem::take(&mut self.panels);
        let live = |id| self.running.get(id).is_some_and(|r| r.status.live());
        let granted: Vec<_> = (wanted.iter())
            .filter(|i| i.granted.contains(&Permission::Panels) && live(&i.manifest.id))
            .collect();
        for installed in granted {
            let ext = &installed.manifest.id;
            for spec in &installed.manifest.contributes.panels {
                let kept = old.iter().position(|p| p.ext == *ext && p.id == spec.id);
                let panel = match kept {
                    Some(ix) => old.swap_remove(ix),
                    None => self.panel(installed, spec, cx),
                };
                self.panels.push(panel);
            }
        }
        cx.notify();
    }

    /// Whether `id` is installed and enabled.
    pub fn is_enabled(&self, id: &ExtId) -> bool {
        self.enabled.iter().any(|i| i.manifest.id == *id)
    }

    /// Whether `id` is enabled and declares an `api` of at least `min`.
    pub fn api_at_least(&self, id: &ExtId, min: (u32, u32)) -> bool {
        (self.enabled.iter())
            .find(|i| i.manifest.id == *id)
            .is_some_and(|i| i.manifest.api >= Some(min))
    }

    /// Kills its process now, on this thread; its contributions go (uninstall).
    pub fn stop(&mut self, id: &ExtId, cx: &mut Context<Self>) {
        self.running.remove(id);
        self.panels.retain(|p| p.ext != *id);
        self.enabled.retain(|i| i.manifest.id != *id);
        cx.notify();
    }

    pub fn stop_all(&mut self) {
        self.running.clear();
        self.panels.clear();
    }

    /// `initialize` told them the project: the live ones start again in the new one. A failed or
    /// crashed one stays so (its 3 restarts are spent until the user re-enables it).
    pub fn set_project(&mut self, project: PathBuf, cx: &mut Context<Self>) {
        if project == self.project {
            return;
        }
        self.project = project;
        let restart: Vec<ExtId> = (self.running.iter())
            .filter(|(_, r)| r.status.live())
            .map(|(id, _)| id.clone())
            .collect();
        for id in restart {
            if let Some(old) = self.running.remove(&id) {
                self.start(old.installed, cx);
            }
        }
        cx.notify();
    }

    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }

    /// The panels with a right bar button: not the docked ones.
    pub fn rail_panels(&self) -> Vec<&Panel> {
        (self.panels.iter())
            .filter(|p| !p.location.docked())
            .collect()
    }

    /// Extension `ext`'s panel `id`, while shown.
    pub fn panel_of(&self, ext: &ExtId, id: &str) -> Option<&Panel> {
        (self.panels.iter()).find(|p| p.ext == *ext && p.id == id)
    }

    /// Every item of the enabled extensions granted `bar`: stopped ones stay listed, without a
    /// state.
    pub fn items(&self) -> Vec<BarItem> {
        let items = self.enabled.iter().flat_map(|i| {
            let ext = &i.manifest.id;
            let running = self.running.get(ext).filter(|r| r.status.live());
            let granted = i.granted.contains(&Permission::Bar);
            (i.manifest.contributes.items.iter().filter(move |_| granted)).map(move |spec| {
                let state = running.and_then(|r| r.items.get(&spec.id));
                BarItem {
                    key: format!("{}#{}", ext.as_str(), spec.id),
                    ext: ext.clone(),
                    ext_name: clamp(&i.manifest.name, crate::extensions_view::NAME_CHARS).into(),
                    id: spec.id.clone(),
                    bar: spec.bar,
                    title: clamp(&spec.title, crate::extensions_view::NAME_CHARS),
                    state: state.filter(|s| s.shown()).cloned(),
                }
            })
        });
        items.collect()
    }

    /// The live enabled extensions' mentions, in the list's order.
    pub fn mentions(&self) -> Vec<ExtMention> {
        let mentions = self.enabled.iter().flat_map(|i| {
            let ext = &i.manifest.id;
            let running = self.running.get(ext).filter(|r| r.status.live());
            let icon =
                (i.manifest.contributes.panels.iter()).find_map(|spec| panel_icon(spec, &i.dir));
            (running.into_iter().flat_map(|r| r.mentions.iter())).map(move |m| ExtMention {
                ext: ext.clone(),
                id: m.id.clone(),
                name: m.name.clone(),
                ext_name: i.manifest.name.clone(),
                icon: icon.clone(),
            })
        });
        mentions.collect()
    }

    /// `mention/message`, to a running extension.
    pub fn mention_message(
        &self,
        ext: &ExtId,
        id: &str,
        text: &str,
        agent: Option<&str>,
        session: Option<&str>,
    ) {
        #[cfg(test)]
        (self.mentioned.borrow_mut()).push((ext.clone(), id.to_string(), text.to_string()));
        if let Some(handle) = self.handle(ext) {
            handle.mention_message(id, text, agent, session);
        }
    }

    /// `item/action`, to a running extension.
    pub fn item_action(&self, ext: &ExtId, item: &str) {
        if let Some(handle) = self.handle(ext) {
            handle.item_action(item);
        }
    }

    /// Every enabled extension's name, and how its process is, when it has one.
    pub fn states(&self) -> Vec<(&str, Option<&ExtStatus>)> {
        (self.enabled.iter())
            .map(|i| (i.manifest.name.as_str(), self.status(&i.manifest.id)))
            .collect()
    }

    pub fn handle(&self, id: &ExtId) -> Option<&ExtHandle> {
        self.running.get(id).map(|r| &r.handle)
    }

    /// Tells every running extension, as far as each was granted what `event` needs.
    pub fn broadcast(&self, event: HostEvent) {
        #[cfg(test)]
        self.sent.borrow_mut().push(event.clone());
        for running in self.running.values() {
            running.handle.notify_event(event.clone());
        }
    }

    /// `event/session_focused` when the focused session changed: `agent` and `session` of the
    /// focused pane's session, `None` when it is not one.
    pub fn focus(&self, agent: Option<String>, session: Option<String>) {
        let now = Some((agent, session));
        if *self.focused.borrow() != now {
            self.focused.replace(now);
            self.broadcast(self.focus_event().unwrap());
        }
    }

    fn focus_event(&self) -> Option<HostEvent> {
        let (agent, session) = self.focused.borrow().clone()?;
        Some(HostEvent::SessionFocused { agent, session })
    }

    /// The first panel at `location` of the running extensions, in list order.
    pub fn panel_at(&self, location: PanelLocation) -> Option<&Panel> {
        self.panels.iter().find(|p| p.location == location)
    }

    /// `command/run`, to a running extension.
    pub fn run_command(&self, ext: &ExtId, id: &str) {
        if let Some(handle) = self.handle(ext) {
            handle.run_command(id);
        }
    }

    /// The enabled extensions' theme files as (extension folder, file).
    pub fn theme_files(&self) -> Vec<(String, PathBuf)> {
        let files = self.enabled.iter().flat_map(|i| {
            let dir = i.dir.to_string_lossy().into_owned();
            (i.manifest.contributes.themes.iter()).map(move |t| (dir.clone(), i.dir.join(t)))
        });
        files.collect()
    }

    /// The icon theme in force as (extension folder, file): `pick` names an extension, `"none"`
    /// is wai's own icons, and no pick is the first enabled extension that has one.
    pub fn icon_theme_file(&self, pick: Option<&str>) -> Option<(PathBuf, PathBuf)> {
        let theme = |i: &Installed| {
            let file = i.manifest.contributes.icon_themes.first()?;
            Some((i.dir.clone(), i.dir.join(file)))
        };
        match pick {
            Some("none") => None,
            Some(id) => (self.enabled.iter())
                .find(|i| i.manifest.id.as_str() == id)
                .and_then(theme),
            None => self.enabled.iter().find_map(theme),
        }
    }

    /// The enabled extensions that bring an icon theme, as (id, name): the Settings choices.
    pub fn icon_theme_choices(&self) -> Vec<(String, String)> {
        let has = |i: &&Installed| !i.manifest.contributes.icon_themes.is_empty();
        (self.enabled.iter().filter(has))
            .map(|i| (i.manifest.id.as_str().to_string(), i.manifest.name.clone()))
            .collect()
    }

    pub fn templates(&self) -> impl Iterator<Item = &Template> {
        (self.enabled.iter()).flat_map(|i| &i.manifest.contributes.templates)
    }

    /// The commands the palette offers: prompt-only ones, and the others of a live process.
    pub fn commands(&self) -> Vec<(ExtId, CommandSpec)> {
        let live = |id| self.running.get(id).is_some_and(|r| r.status.live());
        let commands = self.enabled.iter().flat_map(|i| {
            let id = &i.manifest.id;
            (i.manifest.contributes.commands.iter())
                .filter(move |c| c.prompt.is_some() || live(id))
                .map(move |c| (id.clone(), c.clone()))
        });
        commands.collect()
    }

    /// Agents and MCP servers run code: only an enabled extension granted `process` brings them
    /// (R48), never a project's `.wai/` (R15).
    fn trusted(&self) -> impl Iterator<Item = &Installed> {
        (self.enabled.iter()).filter(|i| i.granted.contains(&Permission::Process))
    }

    /// `<ext-id>/<name>`, each spawned like a settings agent, from wai's cwd (R18).
    pub fn agents(&self) -> BTreeMap<String, AgentConfig> {
        let agents = self.trusted().flat_map(|i| {
            (i.manifest.contributes.agents.iter()).map(move |a| {
                let name = format!("{}/{}", i.manifest.id.as_str(), a.name);
                // The JSON form takes the path as it is: no shell quoting to get wrong.
                let program = i.program(&a.command);
                // Lossy: `json!` on a path that is not UTF-8 would panic.
                let command = serde_json::json!({"command": program.to_string_lossy()});
                let command = command.to_string();
                (name, AgentConfig { command })
            })
        });
        agents.collect()
    }

    /// What every session gets; `own_sessions` servers go only through `own_mcp_servers`.
    pub fn mcp_servers(&self) -> Vec<McpServer> {
        // wai's own browser supersedes wai-navegador's.
        let superseded =
            |i: &&Installed| crate::browser::BUILT && i.manifest.id.as_str() == "wai-navegador";
        let servers = self.trusted().filter(|i| !superseded(i)).flat_map(|i| {
            (i.manifest.contributes.mcp_servers.iter())
                .filter(|m| !m.own_sessions)
                .map(move |m| mcp_server(i, m))
        });
        servers.collect()
    }

    /// API 1.15: the running extension `ext`'s `own_sessions` servers, for a session it opens.
    /// They find its process through the same data folder and instance it has.
    pub fn own_mcp_servers(&self, ext: &ExtId) -> Vec<McpServer> {
        let Some(running) = self.running.get(ext) else {
            return Vec::new();
        };
        let i = &running.installed;
        let own = (i.manifest.contributes.mcp_servers.iter()).filter(|m| m.own_sessions);
        own.map(|m| {
            let mut server = mcp_server(i, m);
            let instance = running.handle.instance().to_owned();
            server.env.push(("WAI_EXT_INSTANCE".into(), instance));
            server
        })
        .collect()
    }

    /// An OS notification, at most one per `CALL_GAP` per extension.
    fn notify(&mut self, id: &ExtId, title: &str, body: &str) {
        let Some(running) = self.running.get_mut(id) else {
            return;
        };
        if !allow(&mut running.notified, Instant::now()) {
            let title = clamp(title, 80);
            return eprintln!("wai: {} notifies too often; dropped {title:?}", id.as_str());
        }
        notify::notify(&clamp(title, 100), &clamp(body, 300));
    }

    /// Whether extension `id` may open a session now, at most once per `CALL_GAP`.
    fn may_open(&mut self, id: &ExtId) -> bool {
        (self.running.get_mut(id)).is_some_and(|r| allow(&mut r.opened, Instant::now()))
    }

    /// Whether extension `id` may show a panel or session now, at most once per `CALL_GAP`.
    fn may_show(&mut self, id: &ExtId) -> bool {
        (self.running.get_mut(id)).is_some_and(|r| allow(&mut r.shown, Instant::now()))
    }

    fn panel(&self, installed: &Installed, spec: &PanelSpec, cx: &mut Context<Self>) -> Panel {
        let (ext, ext_name) = (
            installed.manifest.id.clone(),
            installed.manifest.name.clone(),
        );
        let ext_name = SharedString::from(ext_name);
        let foot = spec.location == PanelLocation::SidebarFoot;
        let view = cx.new(|_| {
            let mut panel = ExtPanel::new(ext_name.clone());
            panel.foot = foot;
            panel
        });
        let (to, panel) = (ext.clone(), spec.id.clone());
        let keys = cx.subscribe(&view, {
            let (to, panel) = (to.clone(), panel.clone());
            move |this, _, key: &PanelKey, _| {
                if let Some(handle) = this.handle(&to) {
                    handle.panel_key(&panel, &key.scene, &key.key, key.repeat);
                }
            }
        });
        let actions = cx.subscribe(&view, move |this, _, action: &PanelAction, _| {
            if let Some(handle) = this.handle(&to) {
                handle.panel_action(&panel, &action.action, action.values.clone());
            }
        });
        Panel {
            ext,
            id: spec.id.clone(),
            title: spec.title.clone(),
            ext_name,
            icon: panel_icon(spec, &installed.dir),
            location: spec.location,
            width: spec.width,
            wide: spec.wide,
            frame: spec.frame.unwrap_or(true),
            view,
            _actions: actions,
            _keys: keys,
        }
    }

    /// API 1.20: the saved values changed, or a secret did. Each running extension whose
    /// settings differ from what it was last given gets `event/settings_changed`.
    pub fn set_ext_settings(
        &mut self,
        values: BTreeMap<String, BTreeMap<String, String>>,
        cx: &mut Context<Self>,
    ) {
        self.values = values;
        let secrets = secrets(cx);
        for running in self.running.values_mut() {
            let settings = settings_of(&running.installed, &self.values, secrets);
            if settings != running.settings {
                running.handle.set_settings(settings.clone());
                running.settings = settings;
            }
        }
        cx.notify();
    }

    /// One page per enabled extension that declares settings, in the list's order. A secret's
    /// value never leaves the store: its field says only whether one is saved.
    pub fn setting_pages(&self, secrets: &Secrets) -> Vec<ExtPage> {
        let declaring =
            (self.enabled.iter()).filter(|i| !i.manifest.contributes.settings.is_empty());
        let pages = declaring.map(|i| {
            let ext = &i.manifest.id;
            let saved = self.values.get(ext.as_str());
            let running = self.running.get(ext).filter(|r| r.status.live());
            let fields = (i.manifest.contributes.settings.iter()).map(|spec| {
                let secret = spec.kind == SettingKind::Secret;
                let value = (!secret)
                    .then(|| saved.and_then(|s| s.get(&spec.key)).cloned())
                    .flatten();
                ExtField {
                    spec: spec.clone(),
                    saved: if secret {
                        secrets.get(ext.as_str(), &spec.key).is_some()
                    } else {
                        value.is_some()
                    },
                    value,
                    options: running.and_then(|r| r.options.get(&spec.key)).cloned(),
                }
            });
            ExtPage {
                id: ext.clone(),
                name: i.manifest.name.clone(),
                icon: (i.manifest.contributes.panels.iter())
                    .find_map(|spec| panel_icon(spec, &i.dir)),
                fields: fields.collect(),
                store: secrets.available(),
            }
        });
        pages.collect()
    }

    /// Whether enabled extension `ext` declares `key` a secret; `None` when it does not declare it.
    pub fn is_secret(&self, ext: &ExtId, key: &str) -> Option<bool> {
        let i = self.enabled.iter().find(|i| &i.manifest.id == ext)?;
        let spec = (i.manifest.contributes.settings.iter()).find(|s| s.key == key)?;
        Some(spec.kind == SettingKind::Secret)
    }

    pub fn status(&self, id: &ExtId) -> Option<&ExtStatus> {
        self.running.get(id).map(|r| &r.status)
    }

    fn start(&mut self, installed: Installed, cx: &mut Context<Self>) {
        let settings = settings_of(&installed, &self.values, secrets(cx));
        let (handle, events) = ExtHandle::spawn(&installed, &self.project, settings.clone());
        if let Some(event) = self.focus_event() {
            handle.notify_event(event);
        }
        let id = installed.manifest.id.clone();
        let pump = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                while let Ok(first) = events.recv().await {
                    let applied = this.update(cx, |this, cx| {
                        for event in batch(first, &events) {
                            this.apply(&id, event, cx);
                        }
                    });
                    if applied.is_err() {
                        break;
                    }
                    // A full channel answers `recv` at once: let the frame and input through.
                    smol::future::yield_now().await;
                }
            }
        });
        let running = Running {
            installed,
            status: ExtStatus::Starting,
            handle,
            notified: None,
            opened: None,
            shown: None,
            emitted: None,
            items: HashMap::new(),
            mentions: Vec::new(),
            settings,
            options: HashMap::new(),
            _pump: pump,
        };
        self.running.insert(id, running);
    }

    fn apply(&mut self, id: &ExtId, event: ExtEvent, cx: &mut Context<Self>) {
        let status = match event {
            ExtEvent::Ready { .. } => ExtStatus::Ready,
            ExtEvent::Failed { error, .. } => ExtStatus::Failed(error),
            ExtEvent::Crashed { stderr_tail, .. } => ExtStatus::Crashed(stderr_tail),
            ExtEvent::Render { panel, tree } => {
                let panel = self.panels.iter().find(|p| p.ext == *id && p.id == panel);
                // An unchanged tree skips the update, which alone would redraw the panel.
                if let Some(panel) = panel.filter(|p| !p.view.read(cx).shows(&tree)) {
                    #[cfg(feature = "demo")]
                    if let Ok(now) =
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    {
                        let loading = format!("{tree:?}").contains("Loading");
                        eprintln!(
                            "wai: panel render loading={loading} at {} ms",
                            now.as_millis()
                        );
                    }
                    panel.view.update(cx, |view, cx| view.set_tree(tree, cx));
                }
                return;
            }
            ExtEvent::Item { item, state } => {
                if let Some(running) = self.running.get_mut(id).filter(|r| r.status.live())
                    && running.items.get(&item) != Some(&state)
                {
                    running.items.insert(item, state);
                    cx.emit(ItemChanged);
                }
                return;
            }
            ExtEvent::Emit { name, data } => {
                let Some(running) = self.running.get_mut(id) else {
                    return;
                };
                if !allow_burst(&mut running.emitted, Instant::now()) {
                    // Once per window: a flood must not flood the log too.
                    if running.emitted.is_some_and(|(_, n)| n == EMIT_LIMIT + 1) {
                        eprintln!("wai: {} emits too often; dropping events", id.as_str());
                    }
                    return;
                }
                for (other, running) in &self.running {
                    if other != id {
                        running.handle.notify_event(HostEvent::Ext {
                            source: id.clone(),
                            name: name.clone(),
                            data: data.clone(),
                        });
                    }
                }
                return;
            }
            ExtEvent::Mentions { names } => {
                if let Some(running) = self.running.get_mut(id).filter(|r| r.status.live())
                    && running.mentions != names
                {
                    running.mentions = names;
                    cx.notify();
                }
                return;
            }
            ExtEvent::Notify { title, body } => return self.notify(id, &title, &body),
            ExtEvent::SettingsOptions { key, options, note } => {
                if let Some(running) = self.running.get_mut(id).filter(|r| r.status.live())
                    && running.options.get(&key) != Some(&(options.clone(), note.clone()))
                {
                    running.options.insert(key, (options, note));
                    cx.notify();
                }
                return;
            }
            ExtEvent::OpenSession { reply, .. } if !self.may_open(id) => {
                return reply.send(Err(TOO_MANY_OPENS.into()));
            }
            ExtEvent::OpenPanel { reply, .. }
            | ExtEvent::ShowSession { reply, .. }
            | ExtEvent::ShowExtension { reply, .. }
                if !self.may_show(id) =>
            {
                return reply.send(Err(TOO_MANY_SHOWS.into()));
            }
            event @ (ExtEvent::OpenSession { .. }
            | ExtEvent::Prompt { .. }
            | ExtEvent::ListSessions { .. }
            | ExtEvent::ReadSession { .. }
            | ExtEvent::CancelSession { .. }
            | ExtEvent::ShowSession { .. }
            | ExtEvent::CloseSession { .. }
            | ExtEvent::HideSession { .. }
            | ExtEvent::AnswerPermission { .. }
            | ExtEvent::AnswerQuestion { .. }
            | ExtEvent::OpenPanel { .. }
            | ExtEvent::ListExtensions { .. }
            | ExtEvent::ShowExtension { .. }
            | ExtEvent::EnableExtension { .. }) => {
                return cx.emit(SessionCall(Cell::new(Some((id.clone(), event)))));
            }
        };
        if let Some(running) = self.running.get_mut(id) {
            if !status.live() {
                self.panels.retain(|p| p.ext != *id);
                running.items.clear();
                running.mentions.clear();
                running.options.clear();
            }
            running.status = status;
            cx.notify();
        }
    }
}

/// Whether a call (a notification, a session opened) at `now` may go; it then counts as the last
/// one.
fn allow(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|last| now < last + CALL_GAP) {
        return false;
    }
    *last = Some(now);
    true
}

/// Whether an event at `now` fits the emitter's current window of `EMIT_LIMIT` per `EMIT_WINDOW`.
fn allow_burst(window: &mut Option<(Instant, u32)>, now: Instant) -> bool {
    let (start, count) = match *window {
        Some((start, count)) if now < start + EMIT_WINDOW => (start, count + 1),
        _ => (now, 1),
    };
    *window = Some((start, count));
    count <= EMIT_LIMIT
}

/// `first` and what else waits, up to `MAX_BATCH` events: one update applies them.
fn batch<T>(first: T, rx: &smol::channel::Receiver<T>) -> Vec<T> {
    let more = std::iter::from_fn(|| rx.try_recv().ok()).take(MAX_BATCH - 1);
    std::iter::once(first).chain(more).collect()
}

/// The real-process tests: extensions are `/bin/sh` scripts.
#[cfg(all(test, unix))]
pub(crate) mod tests;

#[cfg(test)]
mod limits {
    use std::time::{Duration, Instant};

    use super::{CALL_GAP, EMIT_LIMIT, EMIT_WINDOW, MAX_BATCH, allow, allow_burst, batch};

    #[test]
    fn notifications_wait_two_seconds() {
        let (mut last, now) = (None, Instant::now());
        assert!(allow(&mut last, now));
        assert!(!allow(&mut last, now + Duration::from_millis(1_999)));
        assert!(allow(&mut last, now + CALL_GAP));
        assert!(!allow(&mut last, now + CALL_GAP + Duration::from_secs(1)));
    }

    #[test]
    fn allow_burst_lets_twenty_through_per_second() {
        let (mut window, t0) = (None, Instant::now());
        for _ in 0..EMIT_LIMIT {
            assert!(allow_burst(&mut window, t0));
        }
        assert!(!allow_burst(&mut window, t0));
        assert!(!allow_burst(&mut window, t0 + Duration::from_millis(999)));
        assert!(allow_burst(&mut window, t0 + EMIT_WINDOW));
        assert_eq!(window, Some((t0 + EMIT_WINDOW, 1)));
    }

    /// R56: an extension folder whose path is not UTF-8 never panics: its agents' commands
    /// carry the path lossily.
    #[cfg(unix)]
    #[test]
    fn agent_commands_take_any_folder() {
        use std::os::unix::ffi::OsStrExt as _;
        use std::path::Path;

        use wai_ext::{Installed, Permission, parse_manifest};

        let dir = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/ext-\xff"));
        let manifest = "id = \"odd\"\nname = \"Odd\"\nversion = \"1.0.0\"\n\
            permissions = [\"process\"]\n\
            [[contributes.agents]]\nname = \"echo\"\ncommand = \"bin/agent\"\n";
        let mut host = super::ExtHost::new(dir.into());
        host.enabled = vec![Installed {
            manifest: parse_manifest(manifest, dir).unwrap(),
            dir: dir.into(),
            data: dir.join("data"),
            enabled: true,
            granted: vec![Permission::Process],
        }];
        let command = &host.agents()["odd/echo"].command;
        let command: serde_json::Value = serde_json::from_str(command).unwrap();
        assert_eq!(command["command"], "/tmp/ext-\u{fffd}/bin/agent");
    }

    /// R51: one wake applies at most 256 events; the rest wait for the next.
    #[test]
    fn event_drain_is_capped() {
        let (tx, rx) = smol::channel::unbounded();
        for n in 1..1_000 {
            tx.try_send(n).unwrap();
        }
        let first = batch(0, &rx);
        assert_eq!(first.len(), MAX_BATCH);
        assert_eq!(first.last(), Some(&255));
        assert_eq!(rx.len(), 1_000 - MAX_BATCH);
    }
}

#[cfg(test)]
mod ext_settings {
    use std::collections::BTreeMap;
    use std::path::Path;

    use serde_json::json;
    use wai_ext::{Installed, Permission, parse_manifest};
    use wai_settings::Secrets;

    use super::{ExtHost, settings_of};

    const VAULTS: &str = "id = \"vaults\"\nname = \"Vaults\"\nversion = \"1.0.0\"\n\
        permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n\
        [[contributes.mcp_servers]]\nname = \"vaults\"\ncommand = \"bin/mcp\"\n\
        [[contributes.settings]]\nkey = \"vault\"\ntype = \"select\"\nlabel = \"Vault\"\n\
        options = \"dynamic\"\n\
        [[contributes.settings]]\nkey = \"account\"\ntype = \"string\"\nlabel = \"Account\"\n\
        [[contributes.settings]]\nkey = \"token\"\ntype = \"secret\"\nlabel = \"Token\"\n";

    fn installed(manifest: &str) -> Installed {
        let manifest = parse_manifest(manifest, Path::new("/x")).unwrap();
        let dir = Path::new("/ext").join(manifest.id.as_str());
        Installed {
            data: Path::new("/data").join(manifest.id.as_str()),
            manifest,
            dir,
            enabled: true,
            granted: vec![Permission::Process],
        }
    }

    /// API 1.20: every MCP server of an extension with a process finds its data folder; an
    /// MCP-only extension has none to find.
    #[test]
    fn process_extension_mcp_servers_get_data_dir() {
        let mcp_only = "id = \"plain\"\nname = \"Plain\"\nversion = \"1.0.0\"\n\
            permissions = [\"process\"]\n\
            [[contributes.mcp_servers]]\nname = \"plain\"\ncommand = \"bin/mcp\"\n";
        let mut host = ExtHost::new("/p".into());
        host.enabled = vec![installed(VAULTS), installed(mcp_only)];
        let servers = host.mcp_servers();
        let data = |name: &str| {
            let server = servers.iter().find(|s| s.name == name).unwrap();
            (server.env.iter())
                .find(|(k, _)| k == "WAI_EXT_DATA")
                .map(|(_, v)| v.clone())
        };
        let vaults = Path::new("/data").join("vaults");
        assert_eq!(data("vaults").as_deref(), vaults.to_str());
        assert_eq!(data("plain"), None);
    }

    /// Only declared keys go to the extension; a secret comes from the credential store; unset
    /// and empty keys are left out.
    #[test]
    fn settings_of_takes_declared_keys_only() {
        let i = installed(VAULTS);
        let values = BTreeMap::from([(
            "vaults".to_string(),
            BTreeMap::from([
                ("vault".to_string(), "v".to_string()),
                ("account".to_string(), String::new()),
                ("x".to_string(), "y".to_string()),
            ]),
        )]);
        let secrets = Secrets::memory();
        assert_eq!(settings_of(&i, &values, &secrets), json!({"vault": "v"}));
        secrets.set("vaults", "token", "t").unwrap();
        secrets.set("other", "vault", "w").unwrap();
        assert_eq!(
            settings_of(&i, &values, &secrets),
            json!({"vault": "v", "token": "t"})
        );
    }
}
