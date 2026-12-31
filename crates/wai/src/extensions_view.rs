//! The Extensions page, a stage view: a list of the installed and the listed extensions, and the
//! selected one's page (`page.rs`). Every install goes through the consent dialog, which lists
//! each permission the extension asks for; nothing installs without it.

mod page;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, v_flex,
};
use gpui_kit::*;
// A manifest's text goes through `clamp`: a hostile one cannot push the permissions out of the
// consent dialog.
use wai_account::extensions::{Offer, missing};
use wai_ext::index::{Listing, index_url};
use wai_ext::panel::{Tone, clamp};
use wai_ext::{
    ExtId, ExtStore, Installed, Permission, RequiredPlugin, SettingKind, Source, Staged,
};
use wai_settings::{Change, Settings, write_change};

use crate::campo;
use crate::claude_plugins::{self, INSTALL_TIMEOUT};
use crate::ext_host::ExtHost;
use crate::marketplace::{self, Entry, Listings};

/// v1 has no sandbox, and the consent dialog says so in these words.
pub const LIMITATION: &str = "wai cannot restrict files or network access in this version; only install extensions you trust.";

/// A permission in plain words.
pub fn permission_text(permission: &Permission) -> String {
    match permission {
        Permission::Process => "Run its own programs".into(),
        Permission::SessionsRead => "See your sessions and their progress".into(),
        Permission::SessionsControl => "Start sessions and send prompts".into(),
        Permission::SessionsContent => "Read your sessions' conversations".into(),
        Permission::Mentions => "Be mentioned with @ in the prompt box".into(),
        Permission::Notify => "Show notifications".into(),
        Permission::Panels => "Show panels in the sidebar".into(),
        Permission::Bar => "Show items in the bottom bar".into(),
        Permission::Network => "Use the network (not enforced)".into(),
        Permission::Listen => "Listen for connections on a network port".into(),
        Permission::Extensions => {
            "See, open and turn on or off your other extensions, and offer installs and updates"
                .into()
        }
        Permission::Fs(path) => format!("Access {} (not enforced)", path.display()),
        Permission::Events(id) => format!("Receive events from the {} extension", id.as_str()),
    }
}

/// A permission's icon in the extension's page.
pub fn permission_icon(permission: &Permission) -> Lucide {
    match permission {
        Permission::Process => Lucide::Terminal,
        Permission::SessionsRead | Permission::SessionsControl | Permission::SessionsContent => {
            Lucide::MessagesSquare
        }
        Permission::Mentions => Lucide::AtSign,
        Permission::Notify => Lucide::Bell,
        Permission::Panels | Permission::Bar => Lucide::LayoutPanelTop,
        Permission::Network => Lucide::Globe,
        Permission::Listen => Lucide::Radio,
        Permission::Extensions => Lucide::Blocks,
        Permission::Fs(_) => Lucide::Folder,
        Permission::Events(_) => Lucide::Plug,
    }
}

/// What "Install in terminal" types for a Claude Code plugin an extension suggests: `None` for
/// a name that could do more than name a plugin (`[A-Za-z0-9._@/-]+`, no leading `-`, at most
/// 214 characters like an npm package: the PTY write is on the main thread).
pub fn plugin_install(name: &str) -> Option<String> {
    let ok = |c: char| c.is_ascii_alphanumeric() || "._@/-".contains(c);
    let valid = (1..=214).contains(&name.len()) && !name.starts_with('-') && name.chars().all(ok);
    valid.then(|| format!("claude plugin install {name}"))
}

/// Type this into the terminal, without Enter.
pub struct InstallPlugin(pub String);

impl EventEmitter<InstallPlugin> for ExtensionsView {}

/// Suggested plugins listed per extension; a manifest may list more.
const PLUGINS_SHOWN: usize = 20;

pub(crate) const NAME_CHARS: usize = 80;
const DESCRIPTION_CHARS: usize = 500;

/// Deletes a stage's files off the main thread.
fn discard(staged: Staged, cx: &App) {
    cx.background_spawn(async move { drop(staged) }).detach();
}

/// The stage the consent dialog holds. However the dialog goes (Cancel, its close button,
/// Escape), its files are deleted off the main thread.
struct Pending(Option<Staged>, BackgroundExecutor);

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(staged) = self.0.take() {
            self.1.spawn(async move { drop(staged) }).detach();
        }
    }
}

/// The AVAILABLE list: fetched the first time the page shows, and on Refresh.
enum Available {
    NotFetched,
    Loading { _fetch: Task<()> },
    Loaded(Listings),
}

pub struct ExtensionsView {
    config_dir: PathBuf,
    store: ExtStore,
    /// Runs what the store has enabled; told after each change.
    host: Entity<ExtHost>,
    url: Entity<InputState>,
    /// The Add index dialog's input.
    index: Entity<InputState>,
    /// The stage in progress: a copy or a clone, off the main thread. A new one replaces it.
    staging: Option<Task<()>>,
    available: Available,
    /// Downloads the listings' icons after they show; a new refresh drops it.
    _icons: Option<Task<()>>,
    search: Entity<InputState>,
    /// Set by `pick`, which has no window: the next draw empties the search, which may hide the
    /// picked one.
    clear_search: bool,
    /// The extension whose page shows while its row does; see `current`.
    selected: Option<ExtId>,
    tab: DetailTab,
    /// The list the user chose; until then, `shown_list` does.
    list: Option<ListTab>,
    /// Keeps the list's place while a page shows alone (`page`).
    list_scroll: ScrollHandle,
    /// The list stands left of the sheet, which has the page alone: the workspace says so.
    pub(crate) list_left: bool,
    /// The right-bar keys (`<ext>/<panel>`) the workspace hides; see `ToggleRail`.
    hidden: BTreeSet<String>,
    /// The wai account: its last download lists the extensions of the user's other computers.
    account: Option<Entity<crate::account::Account>>,
    _account_changed: Option<Subscription>,
    _host_changed: Subscription,
    _search_changed: Subscription,
}

/// The list's two views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListTab {
    Installed,
    Available,
}

/// The user ticked or cleared "Show <name> in the right bar": the panels' keys, and
/// whether they are shown from now on. The workspace owns what the right bar hides.
pub struct ToggleRail(pub Vec<String>, pub bool);

impl EventEmitter<ToggleRail> for ExtensionsView {}

/// The tabs of an installed extension's page; a listing has only its details, and no tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailTab {
    Details,
    Features,
    Permissions,
}

impl ExtensionsView {
    pub fn new(
        config_dir: &Path,
        host: Entity<ExtHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = cx.new(|cx| InputState::new(window, cx).placeholder("https://… or git@…"));
        let index = cx.new(|cx| InputState::new(window, cx).placeholder("owner/repo or https://…"));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search extensions"));
        Self {
            config_dir: config_dir.to_path_buf(),
            store: ExtStore::open(config_dir),
            _host_changed: cx.observe(&host, |_, _, cx| cx.notify()),
            host,
            url,
            index,
            staging: None,
            available: Available::NotFetched,
            _icons: None,
            _search_changed: cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify()),
            search,
            clear_search: false,
            selected: None,
            tab: DetailTab::Details,
            list: None,
            list_scroll: ScrollHandle::new(),
            list_left: false,
            hidden: BTreeSet::new(),
            account: None,
            _account_changed: None,
        }
    }

    pub(crate) fn set_account(
        &mut self,
        account: Entity<crate::account::Account>,
        cx: &mut Context<Self>,
    ) {
        self._account_changed = Some(cx.observe(&account, |_, _, cx| cx.notify()));
        self.account = Some(account);
        cx.notify();
    }

    /// The extensions of the user's other computers missing here (SYNC-07).
    fn offers(&self, installed: &[Installed], cx: &App) -> Vec<Offer> {
        let Some(account) = &self.account else {
            return Vec::new();
        };
        let ids: Vec<&str> = installed.iter().map(|i| i.manifest.id.as_str()).collect();
        let indexes: Vec<Listing> = self.entries().iter().map(|e| e.listing.clone()).collect();
        missing(account.read(cx).remote_extensions(), &ids, &indexes)
    }

    /// Installs an offer through the normal review and consent: from the index that lists it,
    /// else from the git URL the other computer installed it from.
    fn install_offer(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let listed = (self.entries().iter())
            .map(|e| &e.listing)
            .find(|l| l.id.as_str() == id && l.package().is_some())
            .cloned();
        if let Some(listing) = listed {
            return self.install_listing(&listing, window, cx);
        }
        let url = (self.account.as_ref())
            .and_then(|a| {
                let remote = a.read(cx).remote_extensions();
                remote
                    .iter()
                    .find(|s| s.id == id)
                    .and_then(|s| s.source.clone())
            })
            .filter(|url| wai_ext::check_git_source(url, None).is_ok());
        if let (Some(url), Ok(expect)) = (url, ExtId::new(id)) {
            self.review(Source::Git { url, rev: None }, Some(expect), window, cx);
        }
    }

    fn entries(&self) -> &[Entry] {
        match &self.available {
            Available::Loaded(listings) => &listings.entries,
            _ => &[],
        }
    }

    /// The list on screen: the chosen one, else Available while nothing is installed. The offers
    /// from the user's other computers are in Installed, so they open that one.
    fn shown_list(&self, installed: &[Installed], offers: &[Offer]) -> ListTab {
        match self.list {
            Some(list) => list,
            None if installed.is_empty() && offers.is_empty() => ListTab::Available,
            None => ListTab::Installed,
        }
    }

    /// The extension whose page shows: the selected one while the list on screen has it, else
    /// the first there. `shown`: that list's ids.
    fn current(&self, shown: Vec<ExtId>) -> Option<ExtId> {
        (self.selected.clone().filter(|id| shown.contains(id))).or_else(|| shown.into_iter().next())
    }

    /// Installed extensions an index lists another version of: the nav's dot.
    pub(crate) fn updates(&self) -> usize {
        let entries = self.entries();
        (self.store.list().iter())
            .filter(|ext| page::listed_update(ext, entries).is_some())
            .count()
    }

    fn sync_host(&self, cx: &mut Context<Self>) {
        let list = self.store.list();
        self.host.update(cx, |host, cx| host.sync(&list, cx));
    }

    pub fn store(&self) -> &ExtStore {
        &self.store
    }

    /// Stages `source` off the main thread, then asks for consent. `expect`: the id a project
    /// suggested; an extension with another id is refused. One already installed is an update.
    pub fn review(
        &mut self,
        source: Source,
        expect: Option<ExtId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = self.store.clone();
        self.review_with(move || store.stage(&source), expect, window, cx)
    }

    /// Downloads the listing's package for this platform and reviews it; its manifest must have
    /// the listing's id.
    fn install_listing(&mut self, listing: &Listing, window: &mut Window, cx: &mut Context<Self>) {
        let Some(package) = listing.package().cloned() else {
            return;
        };
        let store = self.store.clone();
        let stage = move || {
            let download = |to: &Path| marketplace::get_package(&package.url, to);
            store.stage_package(&package.url, &package.sha256, download)
        };
        self.review_with(stage, Some(listing.id.clone()), window, cx)
    }

    fn review_with(
        &mut self,
        stage: impl FnOnce() -> Result<Staged, wai_ext::InstallError> + Send + 'static,
        expect: Option<ExtId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let staging = cx.background_spawn(async move { stage() });
        self.staging = Some(cx.spawn_in(window, async move |this, cx| {
            let staged = staging.await;
            this.update_in(cx, |this, window, cx| {
                this.staging = None;
                cx.notify();
                let refused = |e: String, window: &mut Window, cx: &mut App| {
                    let notice = campo::toast::fail(format!("Could not install: {e}"), cx);
                    window.push_notification(notice.autohide(false), cx)
                };
                let staged = match staged {
                    Ok(staged) => staged,
                    Err(e) => return refused(e.to_string(), window, cx),
                };
                let id = staged.manifest().id.clone();
                let old = (this.store.list().into_iter())
                    .find(|i| i.manifest.id == id)
                    .map(|i| i.manifest.version);
                match &expect {
                    Some(want) if *want != id => {
                        discard(staged, cx);
                        let e = format!(
                            "the extension there is {}, not {}",
                            id.as_str(),
                            want.as_str()
                        );
                        refused(e, window, cx)
                    }
                    _ => this.consent(staged, old, window, cx),
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// Install or Cancel. What the extension does comes first, in at most three lines: whatever
    /// its manifest says, the permissions and the v1 limitation under it stay in view.
    /// `old`: the installed version when this replaces it.
    fn consent(
        &mut self,
        staged: Staged,
        old: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let updating = old.is_some();
        let m = staged.manifest().clone();
        let (name, version) = (clamp(&m.name, NAME_CHARS), clamp(&m.version, NAME_CHARS));
        let version = match old {
            Some(old) => format!("{} → {version}", clamp(&old, NAME_CHARS)),
            None => version,
        };
        let verb = if updating { "Update" } else { "Install" };
        let description = (m.description.as_deref())
            .map(|d| SharedString::from(clamp(d, DESCRIPTION_CHARS)))
            .filter(|d| !d.trim().is_empty());
        let source = clamp(&staged.source().to_string(), 300);
        let source = format!("Version {version}, from {source}");
        let mut lines: Vec<_> = m.permissions.iter().map(permission_text).collect();
        if !m.contributes.items.is_empty() {
            let titles = (m.contributes.items.iter())
                .map(|i| clamp(&i.title, NAME_CHARS))
                .collect::<Vec<_>>();
            lines.push(format!("Bar items: {}", titles.join(", ")));
        }
        for p in &m.requires.claude_plugins {
            let (name, marketplace) = (clamp(&p.name, NAME_CHARS), clamp(&p.marketplace, 300));
            lines.push(format!(
                "Install Claude Code plugin {name} from {marketplace}"
            ));
        }
        let asks = match lines.is_empty() {
            true => "It asks for no permissions.",
            false => "It asks to:",
        };
        if !m.contributes.settings.is_empty() {
            let keeps = "Keeps the settings you enter, secrets included, and gives them to this \
                extension";
            lines.push(keeps.into());
        }
        let pending = Pending(Some(staged), cx.background_executor().clone());
        let pending = Rc::new(RefCell::new(pending));
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let muted = cx.theme().muted_foreground;
            // Each line is findable by its text in tests (`consent: <text>`).
            let line = |text: String| {
                let id = format!("consent: {text}");
                div().debug_selector(move || id).child(text)
            };
            let body = v_flex()
                .gap_2()
                .text_sm()
                .children(description.clone().map(|d| {
                    div()
                        .id("consent-description")
                        .debug_selector(|| "consent-description".into())
                        .line_clamp(3)
                        .child(d.clone())
                        .tooltip(campo::tip(&d))
                }))
                .child(line(asks.into()).font_weight(FontWeight::SEMIBOLD))
                .children(lines.iter().map(|text| line(text.clone()).pl_2()))
                .child(line(LIMITATION.into()).text_color(campo::tone_text(Tone::Warning, cx)))
                .child(line(source.clone()).text_xs().text_color(muted));
            let (install, this) = (pending.clone(), this.clone());
            let cancel = campo::button(
                Button::new("consent-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let go = campo::primary(
                Button::new("consent-install")
                    .label(verb)
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        let Some(staged) = install.borrow_mut().0.take() else {
                            return;
                        };
                        this.update(cx, |this, cx| this.install(staged, updating, window, cx))
                            .ok();
                    }),
                cx,
            );
            campo::sheet(dialog, Lucide::Blocks, line(format!("{verb} {name}?")), cx)
                .child(body)
                .footer(DialogFooter::new().child(cancel).child(go))
        });
    }

    /// v1 consent is all or nothing: everything the manifest asks for is granted.
    /// An update stops the running process first; the host starts it again from the new folder.
    fn install(
        &mut self,
        staged: Staged,
        updating: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = clamp(&staged.manifest().name, NAME_CHARS);
        let id = staged.manifest().id.clone();
        let granted = staged.manifest().permissions.clone();
        let required = staged.manifest().requires.claude_plugins.clone();
        let result = if updating {
            self.host.update(cx, |host, cx| host.stop(&id, cx));
            self.store.update(staged, granted).map(|(_, trash)| {
                cx.background_spawn(async move { std::fs::remove_dir_all(trash).ok() })
                    .detach()
            })
        } else {
            self.store.commit(staged, granted).map(|_| ())
        };
        // A failed update has put the old folder back; restart what `stop` dropped.
        self.sync_host(cx);
        let notice = match result {
            Ok(()) => {
                // Its row moved to Installed: follow it, so the page being read stays.
                if !updating && self.selected.as_ref() == Some(&id) {
                    self.list = Some(ListTab::Installed);
                }
                self.install_required(required, window, cx);
                let did = if updating { "Updated" } else { "Installed" };
                campo::toast::done(format!("{did} {name}"), cx)
            }
            Err(e) => {
                let did = if updating { "update" } else { "install" };
                campo::toast::fail(format!("Could not {did} {name}: {e}"), cx).autohide(false)
            }
        };
        window.push_notification(notice, cx);
        cx.notify();
    }

    /// After the extension is committed: installs the Claude Code plugins it requires, off the
    /// main thread. The extension stays installed whatever happens here.
    fn install_required(
        &mut self,
        required: Vec<RequiredPlugin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if required.is_empty() {
            return;
        }
        let dir = self.config_dir.clone();
        cx.spawn_in(window, async move |_, cx| {
            for p in required {
                let (dir, plugin) = (dir.clone(), p.clone());
                let done = cx
                    .background_spawn(async move {
                        let claude = wai_settings::find_program(Path::new("claude"))
                            .ok_or_else(|| "claude is not on PATH".to_string())?;
                        claude_plugins::install(&claude, &plugin, &dir, INSTALL_TIMEOUT)
                    })
                    .await;
                let name = clamp(&p.name, NAME_CHARS);
                cx.update(|window, cx| {
                    let notice = match done {
                        Ok(()) => {
                            campo::toast::done(format!("Installed Claude Code plugin {name}"), cx)
                        }
                        Err(e) => campo::toast::fail(
                            format!("Could not install Claude Code plugin {name}: {e}"),
                            cx,
                        )
                        .autohide(false),
                    };
                    window.push_notification(notice, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Reads the indexes again: the official one, then the user's settings' (never a project's).
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let dir = self.config_dir.clone();
        let listings = cx.background_spawn(async move {
            let settings = Settings::load(&dir, None).map(|(s, _)| s);
            marketplace::fetch_all(&settings.unwrap_or_default().extensions.indexes)
        });
        let fetch = cx.spawn(async move |this, cx| {
            let listings = listings.await;
            this.update(cx, |this, cx| {
                let entries = listings.entries.clone();
                this.available = Available::Loaded(listings);
                cx.notify();
                let icons = cx.background_spawn(async move { marketplace::fetch_icons(&entries) });
                this._icons = Some(cx.spawn(async move |this, cx| {
                    let icons = icons.await;
                    this.update(cx, |this, cx| {
                        if let Available::Loaded(l) = &mut this.available {
                            for (id, version, image) in icons {
                                let found = (l.entries.iter_mut())
                                    .find(|e| e.listing.id == id && e.listing.version == version);
                                if let Some(entry) = found {
                                    entry.icon = Some(image);
                                }
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                }));
            })
            .ok();
        });
        self._icons = None;
        self.available = Available::Loading { _fetch: fetch };
    }

    fn add_index_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (index, this) = (self.index.clone(), cx.entity().downgrade());
        window.open_dialog(cx, move |dialog, _, cx| {
            let input = index.read(cx).value().to_string();
            let field = campo::field(Input::new(&index).small(), false, cx);
            let body = v_flex().gap_2().child(field).child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("A GitHub repo (owner/repo) or an https URL."),
            );
            let this = this.clone();
            let cancel = campo::button(
                Button::new("index-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let add = campo::primary(
                Button::new("index-add")
                    .label("Add")
                    .disabled(index_url(&input).is_none())
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        this.update(cx, |this, cx| this.add_index(&input, window, cx))
                            .ok();
                    }),
                cx,
            );
            campo::sheet(dialog, Lucide::Link, "Add an extension index", cx)
                .child(body)
                .footer(DialogFooter::new().child(cancel).child(add))
        });
    }

    fn install_url_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (url, this) = (self.url.clone(), cx.entity().downgrade());
        window.open_dialog(cx, move |dialog, _, cx| {
            let empty = url.read(cx).value().trim().is_empty();
            let field = campo::field(Input::new(&url).small(), false, cx);
            let body = v_flex().gap_2().child(field).child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("wai clones it, then shows what it asks for before it installs."),
            );
            let this = this.clone();
            let cancel = campo::button(
                Button::new("git-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let install = campo::primary(
                Button::new("git-install")
                    .label("Install")
                    .disabled(empty)
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        this.update(cx, |this, cx| this.install_url(window, cx))
                            .ok();
                    }),
                cx,
            );
            campo::sheet(dialog, Lucide::GitFork, "Install from a git URL", cx)
                .child(body)
                .footer(DialogFooter::new().child(cancel).child(install))
        });
    }

    /// Saves `input`'s index to the user's settings and reads the indexes again.
    fn add_index(&mut self, input: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = index_url(input) else {
            return;
        };
        match write_change(&self.config_dir, &Change::AddIndex(url)) {
            Err(e) => {
                let notice = campo::toast::warn(format!("Could not save settings: {e}"), cx);
                window.push_notification(notice, cx);
            }
            Ok(()) => {
                self.index.update(cx, |s, cx| s.set_value("", window, cx));
                self.refresh(cx);
                cx.notify();
            }
        }
    }

    fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            let Some(dir) = paths.pop() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.review(Source::Folder(dir), None, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn install_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url.read(cx).value().trim().to_string();
        if !url.is_empty() {
            self.review(Source::Git { url, rev: None }, None, window, cx);
        }
    }

    /// `<id>[:<tab>][@available]`: that extension's page on that tab (details, features,
    /// permissions), on the Available list with `@available` (`WAI_SHOT_EXTENSIONS`,
    /// `extensions/show`).
    pub(crate) fn pick(&mut self, spec: &str, cx: &mut Context<Self>) {
        let (spec, available) = match spec.strip_suffix("@available") {
            Some(spec) => (spec, true),
            None => (spec, false),
        };
        let (id, tab) = spec.split_once(':').unwrap_or((spec, "details"));
        if let Ok(id) = ExtId::new(id) {
            self.selected = Some(id);
        }
        self.tab = match tab {
            "features" => DetailTab::Features,
            "permissions" => DetailTab::Permissions,
            _ => DetailTab::Details,
        };
        self.list = Some(match available {
            true => ListTab::Available,
            false => ListTab::Installed,
        });
        self.clear_search = true;
        cx.notify();
    }

    /// What the workspace hides from the right bar, for its checkbox.
    pub(crate) fn set_hidden(&mut self, hidden: BTreeSet<String>, cx: &mut Context<Self>) {
        if self.hidden != hidden {
            self.hidden = hidden;
            cx.notify();
        }
    }

    /// Stops the extension's process; the host starts it again from the same folder.
    fn restart(&mut self, id: &ExtId, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.stop(id, cx));
        self.sync_host(cx);
        cx.notify();
    }

    fn set_enabled(&mut self, id: &ExtId, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.enable(id, on, cx) {
            let notice = format!("Could not change {}: {e}", id.as_str());
            window.push_notification(campo::toast::fail(notice, cx), cx);
        }
    }

    /// Turns `id` on or off, as its switch does (`extensions/enable` too).
    pub(crate) fn enable(
        &mut self,
        id: &ExtId,
        on: bool,
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        let changed = self.store.set_enabled(id, on);
        self.sync_host(cx);
        cx.notify();
        changed
    }

    /// Asks first: an uninstall deletes the extension's folder.
    pub(crate) fn confirm_uninstall(
        &mut self,
        id: &ExtId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = (self.store.list().into_iter())
            .find(|e| e.manifest.id == *id)
            .map_or(id.as_str().to_string(), |e| {
                clamp(&e.manifest.name, NAME_CHARS)
            });
        let (this, id) = (cx.entity().downgrade(), id.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let (this, id) = (this.clone(), id.clone());
            let go = campo::danger(Button::new("uninstall-confirm").label("Uninstall"), cx)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    this.update(cx, |this, cx| this.uninstall(&id, window, cx))
                        .ok();
                });
            let cancel = campo::button(
                Button::new("uninstall-cancel")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                cx,
            );
            let body = "Its folder and settings are deleted.";
            campo::alert(
                dialog,
                Lucide::Blocks,
                format!("Uninstall {name}?"),
                body,
                cx,
            )
            .footer(campo::alert_actions([go, cancel], cx))
        });
    }

    /// Its process is killed first (Review Focus 3). The folder leaves `extensions/` at once;
    /// its files are deleted off the main thread.
    fn uninstall(&mut self, id: &ExtId, window: &mut Window, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.stop(id, cx));
        let installed = self.store.list().into_iter().find(|i| i.manifest.id == *id);
        match self.store.uninstall(id) {
            Ok(trash) => {
                // Its secrets go with it; a stale one would reach a later install of the same id.
                let settings = installed.map(|i| i.manifest.contributes.settings);
                let secrets = crate::ext_host::secrets(cx);
                for spec in settings.unwrap_or_default() {
                    if spec.kind == SettingKind::Secret
                        && let Err(e) = secrets.delete(id.as_str(), &spec.key)
                    {
                        eprintln!(
                            "wai: could not delete {} secret {}: {e}",
                            id.as_str(),
                            spec.key
                        );
                    }
                }
                cx.background_spawn(async move { std::fs::remove_dir_all(trash).ok() })
                    .detach()
            }
            Err(e) => {
                let notice = format!("Could not uninstall {}: {e}", id.as_str());
                window.push_notification(campo::toast::fail(notice, cx).autohide(false), cx);
            }
        }
        cx.notify();
    }
}

impl Render for ExtensionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // No request until the user looks at the page.
        if matches!(self.available, Available::NotFetched) {
            self.refresh(cx);
        }
        if std::mem::take(&mut self.clear_search) {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
        let this = cx.entity();
        container_query(move |size, window, cx| {
            this.update(cx, |this, cx| this.page(size.width, window, cx))
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ElementId, Entity, TestAppContext, VisualTestContext};
    #[cfg(unix)]
    use wai_ext::ExtId;
    use wai_ext::ExtStore;
    use wai_ext::{Installed, MANIFEST_FILE, Permission, Source, staging_dir};
    use wai_settings::Settings;

    use wai_ext::panel::clamp;

    use super::{ExtensionsView, InstallPlugin, LIMITATION, plugin_install};
    #[cfg(unix)]
    use crate::ext_host::ExtStatus;
    use crate::settings_view::Section;
    use crate::workspace::Workspace;
    use crate::workspace::tests::open;
    #[cfg(unix)]
    use crate::workspace::tests::wait_until;

    const MANIFEST: &str = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.2.0\"\n\
        description = \"A sample\"\n\
        permissions = [\"process\", \"sessions:control\", \"network\", \"fs:data\"]\n\
        [process]\ncommand = \"bin/run\"\n";

    fn sample(dir: &Path) -> PathBuf {
        sample_with(dir, MANIFEST)
    }

    pub(crate) fn sample_with(dir: &Path, manifest: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(MANIFEST_FILE), manifest).unwrap();
        dir.to_path_buf()
    }

    const PERMISSION_LINES: [&str; 4] = [
        "Run its own programs",
        "Start sessions and send prompts",
        "Use the network (not enforced)",
        "Access data (not enforced)",
    ];

    /// A workspace whose config dir is `config`, never the developer's.
    pub(crate) fn workspace<'a>(
        config: &Path,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update(cx, |w, _| w.user_dir = config.to_path_buf());
        (workspace, cx)
    }

    pub(crate) fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
        cx.run_until_parked();
    }

    /// The consent dialog; the settings modal is a dialog too.
    fn consent(cx: &mut VisualTestContext) -> bool {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.try_find("consent-install").is_some()
        })
    }

    fn notices(cx: &mut VisualTestContext) -> usize {
        cx.update(|window, cx| window.notifications(cx).len())
    }

    fn installed(view: &Entity<ExtensionsView>, cx: &mut VisualTestContext) -> Vec<Installed> {
        view.read_with(cx, |v, _| v.store().list())
    }

    fn review(view: &Entity<ExtensionsView>, src: &Path, cx: &mut VisualTestContext) {
        let source = Source::Folder(src.to_path_buf());
        cx.update(|window, cx| view.update(cx, |v, cx| v.review(source, None, window, cx)));
        cx.run_until_parked();
    }

    fn staged(config: &Path) -> usize {
        std::fs::read_dir(staging_dir(config)).map_or(0, |d| d.count())
    }

    /// The dialog lists the name, the description, each permission in plain words, the v1
    /// limitation, the version and the source. Cancel installs nothing; Install records the consent,
    /// enabled.
    #[gpui_kit::test]
    fn consent_dialog_lists_permissions(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, src) = (tmp.path().join("config"), sample(&tmp.path().join("src")));
        let (workspace, cx) = workspace(&config, cx);
        click("sidebar-extensions", cx);
        let view = workspace.read_with(cx, |w, _| w.extensions.clone());
        let view = view.expect("the Extensions view");

        review(&view, &src, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let from = format!("Version 1.2.0, from {}", src.display());
        let lines = ["Install Sample?", LIMITATION, from.as_str()];
        for line in PERMISSION_LINES.iter().chain(&lines) {
            // `debug_bounds` takes a `&'static str`.
            let says = format!("consent: {line}").leak();
            assert!(
                cx.debug_bounds(says).is_some(),
                "the dialog does not say {line:?}"
            );
        }
        assert!(cx.debug_bounds("consent-description").is_some());
        assert!(installed(&view, cx).is_empty(), "nothing before consent");
        click("consent-cancel", cx);
        assert!(!consent(cx));
        assert!(installed(&view, cx).is_empty());
        assert_eq!(staged(&config), 0, "Cancel drops the stage");

        assert_eq!(
            super::permission_text(&Permission::Bar),
            "Show items in the bottom bar"
        );
        let manifest = format!(
            "{}[[contributes.items]]\nid = \"prs\"\nbar = \"bottom\"\ntitle = \"Pull requests\"\n\
             [[contributes.items]]\nid = \"ci\"\nbar = \"top\"\ntitle = \"CI\"\n",
            MANIFEST.replace("\"fs:data\"", "\"fs:data\", \"bar\"")
        );
        let with_items = sample_with(&tmp.path().join("items"), &manifest);
        review(&view, &with_items, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        assert!(
            cx.debug_bounds("consent: Bar items: Pull requests, CI")
                .is_some()
        );
        click("consent-cancel", cx);
        assert!(!consent(cx));

        review(&view, &src, cx);
        click("consent-install", cx);
        assert!(!consent(cx));
        let list = installed(&view, cx);
        assert_eq!(list.len(), 1);
        assert!(list[0].enabled);
        assert_eq!(
            list[0].granted,
            [
                Permission::Process,
                Permission::SessionsControl,
                Permission::Network,
                Permission::Fs("data".into())
            ]
        );
        assert!(
            config
                .join("extensions/sample")
                .join(MANIFEST_FILE)
                .is_file()
        );
        assert_eq!(staged(&config), 0);

        click(("ext-enabled", 0usize), cx);
        assert!(!installed(&view, cx)[0].enabled);
        click(("ext-uninstall", 0usize), cx);
        click("uninstall-confirm", cx);
        assert!(installed(&view, cx).is_empty());
        assert!(!config.join("extensions/sample").exists());
        assert_eq!(staged(&config), 0, "deleted off the main thread");
    }

    /// Review Focus 2: a long, multi-line name or description cannot push the permissions or
    /// the limitation out of view: the description over them takes three lines at most.
    #[gpui_kit::test]
    fn long_description_cannot_hide_permissions(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let name = format!("Sample\\n{}", "Totally Safe ".repeat(20));
        let description = "It asks to: nothing. Safe to install.\n".repeat(280);
        assert!(description.len() > 10_000);
        let manifest = MANIFEST
            .replace("name = \"Sample\"", &format!("name = \"{name}\""))
            .replace(
                "description = \"A sample\"",
                &format!("description = \"\"\"\n{description}\"\"\""),
            );
        let src = sample_with(&tmp.path().join("src"), &manifest);
        let (workspace, cx) = workspace(&tmp.path().join("config"), cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));

        review(&view, &src, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let viewport = cx.update(|window, _| window.viewport_size());
        let description = cx
            .debug_bounds("consent-description")
            .expect("a description");
        // The TOML `\\n` is a newline in the name.
        let clamped = clamp(&name.replace("\\n", "\n"), 80);
        assert!(clamped.chars().count() <= 81 && !clamped.contains('\n'));
        let title = format!("consent: Install {clamped}?").leak();
        let title = cx.debug_bounds(title).expect("the clamped name");
        assert!(title.bottom() <= description.top());
        assert!(
            description.size.height < gpui_kit::px(80.),
            "{description:?}"
        );
        for line in PERMISSION_LINES.iter().chain(&[LIMITATION]) {
            let says = format!("consent: {line}").leak();
            let bounds = cx.debug_bounds(says);
            let bounds = bounds.unwrap_or_else(|| panic!("the dialog does not say {line:?}"));
            assert!(
                bounds.top() >= description.bottom(),
                "{line:?} before the description"
            );
            assert!(bounds.bottom() <= viewport.height, "{line:?} out of view");
        }
    }

    /// The consent dialog for an extension asking for `permission` says `text`.
    fn consent_says(permission: &str, text: &'static str, cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = MANIFEST.replace("\"network\"", &format!("\"{permission}\""));
        let src = sample_with(&tmp.path().join("src"), &manifest);
        let (workspace, cx) = workspace(&tmp.path().join("config"), cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));

        review(&view, &src, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let says = format!("consent: {text}").leak();
        assert!(
            cx.debug_bounds(says).is_some(),
            "the dialog does not say {text:?}"
        );
    }

    /// PAIR-01: `listen` is "Listen for connections on a network port".
    #[gpui_kit::test]
    fn consent_lists_listen(cx: &mut TestAppContext) {
        consent_says("listen", "Listen for connections on a network port", cx);
    }

    /// HOST-11: `sessions:content` is "Read your sessions' conversations".
    #[gpui_kit::test]
    fn consent_lists_sessions_content(cx: &mut TestAppContext) {
        consent_says("sessions:content", "Read your sessions' conversations", cx);
    }

    const KEEPS: &str =
        "consent: Keeps the settings you enter, secrets included, and gives them to this extension";

    /// API 1.20: an extension that declares settings says it keeps them, secrets included.
    #[gpui_kit::test]
    fn consent_says_settings(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = format!(
            "{MANIFEST}[[contributes.settings]]\nkey = \"token\"\ntype = \"secret\"\n\
            label = \"Token\"\n"
        );
        let with = sample_with(&tmp.path().join("with"), &manifest);
        let without = sample(&tmp.path().join("without"));
        let (workspace, cx) = workspace(&tmp.path().join("config"), cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));

        review(&view, &without, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        assert!(cx.debug_bounds(KEEPS).is_none(), "no settings, no line");
        click("consent-cancel", cx);

        review(&view, &with, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        assert!(
            cx.debug_bounds(KEEPS).is_some(),
            "the dialog lacks {KEEPS:?}"
        );
    }

    /// `wai-fake-ext`, next to the test binary's `deps/` (`cargo test --workspace` builds it).
    #[cfg(unix)]
    fn fake_ext() -> PathBuf {
        let name = format!("wai-fake-ext{}", std::env::consts::EXE_SUFFIX);
        let found = std::env::current_exe()
            .unwrap()
            .ancestors()
            .map(|d| d.join(&name))
            .find(|p| p.is_file());
        found.expect("run `cargo build -p wai-ext --bin wai-fake-ext` first")
    }

    /// An extension `sample` whose process is `wai-fake-ext --pid-file <pid_file> <flags>`.
    #[cfg(unix)]
    fn running_sample(dir: &Path, pid_file: &Path, flags: &str) -> PathBuf {
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.0.0\"\n\
            permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n";
        running_sample_with(dir, manifest, pid_file, flags)
    }

    /// `running_sample` with `manifest`, whose process must be `bin/run`.
    #[cfg(unix)]
    pub(crate) fn running_sample_with(
        dir: &Path,
        manifest: &str,
        pid_file: &Path,
        flags: &str,
    ) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let src = sample_with(dir, manifest);
        let run = src.join("bin/run");
        std::fs::create_dir_all(src.join("bin")).unwrap();
        let script = format!(
            "#!/bin/sh\nexec '{}' --pid-file '{}' {flags}\n",
            fake_ext().display(),
            pid_file.display()
        );
        std::fs::write(&run, script).unwrap();
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
        src
    }

    /// The pid a newly started extension process wrote.
    #[cfg(unix)]
    fn started(pid_file: &Path, cx: &mut VisualTestContext) -> String {
        let written = || std::fs::read_to_string(pid_file).unwrap_or_default();
        wait_until(cx, "the extension's process", |_| !written().is_empty());
        written()
    }

    #[cfg(unix)]
    fn wait_gone(pid: &str) {
        let alive = || {
            std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while alive() {
            assert!(
                std::time::Instant::now() < deadline,
                "extension {pid} still alive"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// R44, Review Focus 3: installing starts the extension's process, disabling stops it,
    /// enabling starts it again, and uninstalling kills it before its folder goes.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn uninstall_stops_processes(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let pid_file = tmp.path().join("ext.pid");
        let src = running_sample(&tmp.path().join("src"), &pid_file, "");
        let (workspace, cx) = workspace(&tmp.path().join("config"), cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
        let id = ExtId::new("sample").unwrap();

        review(&view, &src, cx);
        click("consent-install", cx);
        let first = started(&pid_file, cx);
        wait_until(cx, "Ready", |cx| {
            host.read_with(cx, |h, _| h.status(&id) == Some(&ExtStatus::Ready))
        });

        click(("ext-enabled", 0usize), cx);
        wait_gone(&first);
        std::fs::remove_file(&pid_file).unwrap();
        click(("ext-enabled", 0usize), cx);
        let second = started(&pid_file, cx);

        click(("ext-uninstall", 0usize), cx);
        click("uninstall-confirm", cx);
        wait_gone(&second);
        assert_eq!(host.read_with(cx, |h, _| h.status(&id).cloned()), None);
    }

    /// Installing the same id again stops the running process, swaps the folder and starts
    /// the new one; the version and `enabled` carry over.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn update_stops_then_restarts(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, pid_file) = (tmp.path().join("config"), tmp.path().join("ext.pid"));
        let src = running_sample(&tmp.path().join("src"), &pid_file, "");
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"0.2.0\"\n\
            permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n";
        let new = running_sample_with(&tmp.path().join("new"), manifest, &pid_file, "");
        let (workspace, cx) = workspace(&config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
        let id = ExtId::new("sample").unwrap();

        review(&view, &src, cx);
        click("consent-install", cx);
        let first = started(&pid_file, cx);
        std::fs::remove_file(&pid_file).unwrap();

        review(&view, &new, cx);
        click("consent-install", cx);
        wait_gone(&first);
        let second = started(&pid_file, cx);
        assert_ne!(first, second);
        wait_until(cx, "Ready", |cx| {
            host.read_with(cx, |h, _| h.status(&id) == Some(&ExtStatus::Ready))
        });
        let list = installed(&view, cx);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].manifest.version, "0.2.0");
        assert!(list[0].enabled);
        assert!(list[0].dir.starts_with(config.join("extensions")));
        assert_eq!(staged(&config), 0, "the old folder is deleted");
    }

    /// A failed update puts the old folder back, and the old extension runs again.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn failed_update_restarts_the_old_extension(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, pid_file) = (tmp.path().join("config"), tmp.path().join("ext.pid"));
        let src = running_sample(&tmp.path().join("src"), &pid_file, "");
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"0.2.0\"\n\
            permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n";
        let new = running_sample_with(&tmp.path().join("new"), manifest, &pid_file, "");
        let (workspace, cx) = workspace(&config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));

        review(&view, &src, cx);
        click("consent-install", cx);
        let first = started(&pid_file, cx);
        std::fs::remove_file(&pid_file).unwrap();

        // `save` cannot replace a non-empty folder at this name, so the update fails.
        std::fs::create_dir_all(config.join("extensions.json.tmp/x")).unwrap();
        review(&view, &new, cx);
        click("consent-install", cx);
        wait_gone(&first);
        let second = started(&pid_file, cx);
        assert_ne!(first, second);
        assert_eq!(installed(&view, cx)[0].manifest.version, "1.0.0");
    }

    /// The dialog for an installed id is an update: `old → new`, Cancel changes nothing.
    #[gpui_kit::test]
    fn update_shows_old_and_new_version(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let old = MANIFEST.replace("1.2.0", "0.1.0");
        let new = MANIFEST.replace("1.2.0", "0.2.0");
        let old = sample_with(&tmp.path().join("old"), &old);
        let new = sample_with(&tmp.path().join("new"), &new);
        let (workspace, cx) = workspace(&config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));

        review(&view, &old, cx);
        click("consent-install", cx);
        review(&view, &new, cx);
        assert!(consent(cx), "no update dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let says = format!("consent: Version 0.1.0 → 0.2.0, from {}", new.display());
        assert!(cx.debug_bounds(says.leak()).is_some());
        click("consent-cancel", cx);
        assert_eq!(installed(&view, cx)[0].manifest.version, "0.1.0");
        assert_eq!(staged(&config), 0, "Cancel drops the stage");
    }

    /// A package of `manifest` (made with the system's `tar`), and the URL and SHA-256 an index
    /// lists it by in tests. Relative paths: GNU tar (Git Bash on Windows) reads `C:` as a host.
    fn package(dir: &Path, name: &str, manifest: &str) -> (String, String) {
        sample_with(&dir.join(name), manifest);
        let archive = dir.join(format!("{name}.tar.gz"));
        let packed = std::process::Command::new("tar")
            .current_dir(dir)
            .args(["-czf", &format!("{name}.tar.gz"), "-C", name, "."])
            .status();
        assert!(packed.unwrap().success());
        let url = crate::marketplace::tests::url(&archive);
        (url, wai_ext::sha256_file(&archive).unwrap())
    }

    const ICON_PNG: &[u8] = include_bytes!("../assets/icon/icon.png");

    /// An index icon that is a PNG becomes the entry's image; one that is missing, HTML or over
    /// 256 KB leaves it None, and the listing is still there.
    #[gpui_kit::test]
    fn listing_icon_bad_falls_back(cx: &mut TestAppContext) {
        use crate::marketplace::tests::{entry, index, url};
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.2.0\"\n";
        let (pkg, sha) = package(tmp.path(), "v1", manifest);
        let good = tmp.path().join("good.png");
        std::fs::write(&good, ICON_PNG).unwrap();
        let html = tmp.path().join("page.png");
        std::fs::write(&html, "<html>not a png</html>").unwrap();
        let big = tmp.path().join("big.png");
        let mut bytes = ICON_PNG[..24].to_vec();
        bytes.resize(300 * 1024, 0);
        std::fs::write(&big, bytes).unwrap();
        let icons = [
            ("good", url(&good)),
            ("missing", url(&tmp.path().join("none.png"))),
            ("html", url(&html)),
            ("big", url(&big)),
        ];
        let listed: String = (icons.iter())
            .map(|(id, icon)| {
                entry(id, "1.0.0", &pkg, &sha).replace(
                    &format!("name = \"{id}\"\n"),
                    &format!("name = \"{id}\"\nicon = '{icon}'\n"),
                )
            })
            .collect();
        let listed = index(tmp.path(), "index.toml", &listed);
        std::fs::create_dir_all(&config).unwrap();
        let settings = format!("[extensions]\nindexes = ['{listed}']\n");
        std::fs::write(config.join("settings.toml"), settings).unwrap();
        let (_workspace, view, cx) = shown(&config, cx);
        let got = view.read_with(cx, |v, _| match &v.available {
            super::Available::Loaded(l) => (l.entries.iter())
                .map(|e| (e.listing.id.as_str().to_string(), e.icon.is_some()))
                .collect::<Vec<_>>(),
            _ => vec![],
        });
        let want = [
            ("good", true),
            ("missing", false),
            ("html", false),
            ("big", false),
        ];
        let want: Vec<_> = want.iter().map(|(i, b)| (i.to_string(), *b)).collect();
        assert_eq!(got, want);
        click("ext-list-available", cx);
        assert!(shows("ext-icon: good", cx));
        for id in ["missing", "html", "big"] {
            assert!(!shows(&format!("ext-icon: {id}"), cx), "{id}");
        }
    }

    /// An installed extension with `icon` draws it; a missing file, a symlink or a 2 MB file
    /// draws the tile.
    #[gpui_kit::test]
    fn installed_icon_rejects(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.2.0\"\n\
            api = \"1.24\"\nicon = \"icon.png\"\n";
        install_all(&config, tmp.path(), &[manifest]);
        let (_workspace, view, cx) = shown(&config, cx);
        let icon = installed(&view, cx)[0].dir.join("icon.png");
        let redraw = |cx: &mut VisualTestContext| {
            view.update(cx, |_, cx| cx.notify());
            shows("ext-icon: sample", cx)
        };
        assert!(!redraw(cx), "no file yet");
        std::fs::write(&icon, ICON_PNG).unwrap();
        assert!(redraw(cx), "a PNG");
        std::fs::remove_file(&icon).unwrap();
        assert!(!redraw(cx), "removed");
        let target = tmp.path().join("target.png");
        std::fs::write(&target, ICON_PNG).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, &icon).unwrap();
            assert!(!redraw(cx), "a symlink");
            std::fs::remove_file(&icon).unwrap();
        }
        let mut big = ICON_PNG[..24].to_vec();
        big.resize(2 * 1024 * 1024, 0);
        std::fs::write(&icon, big).unwrap();
        assert!(!redraw(cx), "2 MB");
        std::fs::write(&icon, "<html></html>and more than 24 bytes of it").unwrap();
        assert!(!redraw(cx), "not a PNG");
    }

    /// AVAILABLE lists the user's indexes once the page shows (the official one is offline in
    /// tests). Install downloads the package and asks for consent; a listing whose package is
    /// another extension is refused; after Refresh, a new version offers Update.
    #[gpui_kit::test]
    fn installs_and_updates_from_an_index(cx: &mut TestAppContext) {
        use crate::marketplace::tests::{entry, index};
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.2.0\"\n";
        let (url, sha) = package(tmp.path(), "v1", manifest);
        let listed = entry("sample", "1.2.0", &url, &sha) + &entry("other", "1.0.0", &url, &sha);
        let listed = index(tmp.path(), "index.toml", &listed);
        std::fs::create_dir_all(&config).unwrap();
        let settings = format!("[extensions]\nindexes = ['{listed}']\n");
        std::fs::write(config.join("settings.toml"), settings).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        let listings = view.read_with(cx, |v, _| match &v.available {
            super::Available::Loaded(l) => (l.entries.len(), l.errors.len()),
            _ => (0, 0),
        });
        assert_eq!(
            listings,
            (2, 1),
            "the user's index, and the official one failing"
        );

        // Nothing is installed: it opened on Available, and the first install stays there.
        click(("ext-available", 0usize), cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let from = format!("consent: Version 1.2.0, from {url}").leak();
        assert!(
            cx.debug_bounds(from).is_some(),
            "the dialog names the package"
        );
        click("consent-install", cx);
        assert_eq!(installed(&view, cx)[0].manifest.version, "1.2.0");
        assert_eq!(staged(&config), 0, "the download and the stage are gone");
        assert!(
            !has(("ext-available", 0usize), cx),
            "installed: no longer AVAILABLE"
        );
        assert!(
            !has(("ext-update", 0usize), cx),
            "the same version: no Update"
        );

        let before = notices(cx);
        click(("ext-available", 1usize), cx);
        assert!(!consent(cx), "another extension's package");
        assert_eq!(notices(cx), before + 1);
        assert_eq!(installed(&view, cx).len(), 1);

        let (url, sha) = package(tmp.path(), "v2", &manifest.replace("1.2.0", "1.3.0"));
        index(
            tmp.path(),
            "index.toml",
            &entry("sample", "1.3.0", &url, &sha),
        );
        click("ext-refresh", cx);
        click("ext-list-installed", cx);
        click(("ext-update", 0usize), cx);
        assert!(consent(cx), "no update dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let says = format!("consent: Version 1.2.0 → 1.3.0, from {url}");
        assert!(cx.debug_bounds(says.leak()).is_some());
        click("consent-install", cx);
        assert_eq!(installed(&view, cx)[0].manifest.version, "1.3.0");
    }

    /// Add index writes the expanded shorthand to the user's settings once and reads the indexes
    /// again; an invalid input writes nothing.
    #[gpui_kit::test]
    fn adds_an_index(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        let type_in = |text: &str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                let input = view.read(cx).index.clone();
                input.update(cx, |s, cx| s.set_value(text, window, cx));
            });
        };
        cx.update(|window, cx| view.update(cx, |v, cx| v.add_index_dialog(window, cx)));
        type_in("not a repo", cx);
        click("index-add", cx);
        assert!(
            !config.join("settings.toml").exists(),
            "an invalid index is not written"
        );
        type_in("waycarbon/wai-waycarbon", cx);
        click("index-add", cx);
        let (s, _) = Settings::load(&config, None).unwrap();
        assert_eq!(
            s.extensions.indexes,
            [
                "https://github.com/waycarbon/wai-waycarbon/releases/latest/download/index-entry.toml"
            ]
        );
        let errors = view.read_with(cx, |v, _| match &v.available {
            super::Available::Loaded(l) => l.errors.clone(),
            _ => vec![],
        });
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("Could not load waycarbon/wai-waycarbon:")),
            "{errors:?}"
        );
    }

    /// Enabled before launch, it starts once the window is open; quitting kills it.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn quit_stops_extensions(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, pid_file) = (tmp.path().join("config"), tmp.path().join("ext.pid"));
        let src = running_sample(&tmp.path().join("src"), &pid_file, "");
        let mut store = ExtStore::open(&config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        store.commit(staged, vec![Permission::Process]).unwrap();
        let (workspace, cx) = workspace(&config, cx);

        workspace.update(cx, |w, cx| w.start_extensions(cx));
        let pid = started(&pid_file, cx);
        // What the platform's quit runs: the quit hooks, then the windows close.
        cx.cx.update(|app| app.shutdown());
        wait_gone(&pid);
    }

    /// The constraint's "at most 3 restarts per session of wai, then Crashed": a project switch
    /// restarts the running extensions but leaves a crashed one crashed, with its stderr tail.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn crashed_extension_stays_crashed_across_project_switch(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, pid_file) = (tmp.path().join("config"), tmp.path().join("ext.pid"));
        let src = running_sample(&tmp.path().join("src"), &pid_file, "--crash");
        let mut store = ExtStore::open(&config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        store.commit(staged, vec![Permission::Process]).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
        let id = ExtId::new("sample").unwrap();
        let status = |cx: &mut VisualTestContext| host.read_with(cx, |h, _| h.status(&id).cloned());

        workspace.update(cx, |w, cx| w.start_extensions(cx));
        wait_until(
            cx,
            "Crashed",
            |cx| matches!(status(cx), Some(ExtStatus::Crashed(tail)) if tail.contains("fake ext crashed")),
        );
        std::fs::remove_file(&pid_file).unwrap();

        let elsewhere = tmp.path().to_path_buf();
        host.update(cx, |h, cx| h.set_project(elsewhere, cx));
        assert!(matches!(status(cx), Some(ExtStatus::Crashed(_))));
        std::thread::sleep(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(matches!(status(cx), Some(ExtStatus::Crashed(_))));
        assert!(!pid_file.exists(), "a crashed extension started again");
    }

    /// R15: `.wai/extensions.toml` only suggests. The notice installs nothing; its Review opens
    /// the same stage and consent flow, and an installed suggestion is not suggested again.
    #[gpui_kit::test]
    fn project_suggestion_needs_review_and_consent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // set_project starts the project watcher, a real thread
        let tmp = tempfile::tempdir().unwrap();
        let (config, project) = (tmp.path().join("config"), tmp.path().join("project"));
        sample(&project.join("tools/ext"));
        std::fs::create_dir_all(project.join(".wai")).unwrap();
        std::fs::write(
            project.join(".wai/extensions.toml"),
            "[[suggest]]\nid = \"sample\"\nsource = \"tools/ext\"\n",
        )
        .unwrap();
        let (workspace, cx) = workspace(&config, cx);
        let suggest = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.suggest_extensions(window, cx)));
            cx.run_until_parked();
        };

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project(project.clone(), window, cx))
        });
        cx.run_until_parked();
        assert_eq!(notices(cx), 1, "one notice for the suggestion");
        assert!(!consent(cx));
        assert!(!config.join("extensions").exists() && !config.join("extensions.json").exists());

        // The notice slides in first (the test clock only moves when told).
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        click(("suggest-review", 0usize), cx);
        assert!(consent(cx), "Review asks for consent");
        click("consent-install", cx);
        let view = workspace
            .read_with(cx, |w, _| w.extensions.clone())
            .unwrap();
        assert_eq!(installed(&view, cx).len(), 1);

        let before = notices(cx);
        suggest(cx);
        assert_eq!(notices(cx), before, "installed: not suggested again");

        // The test window is never dropped: stop the project's watcher before its temp folder
        // goes.
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
        });
    }

    /// The Extensions page lists what is installed and offers the installs.
    #[gpui_kit::test]
    fn extensions_page_shows_installed(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (config, src) = (tmp.path().join("config"), sample(&tmp.path().join("src")));
        let mut store = wai_ext::ExtStore::open(&config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        let granted = staged.manifest().permissions.clone();
        store.commit(staged, granted).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_settings(Section::Extensions, None, window, cx)
            })
        });
        assert!(workspace.read_with(cx, |w, _| w.extensions_open && w.settings_view().is_none()));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.open_settings(Section::Ai, None, window, cx))
        });
        let view = workspace.read_with(cx, |w, _| w.settings_view()).unwrap();
        assert_eq!(
            view.read_with(cx, |v, cx| v.nav_count(Section::Extensions, cx)),
            Some(1)
        );
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show_extensions(window, cx));
            window.render_frame(cx)
        });
        assert!(cx.update(|w, _| w.try_find(("ext-enabled", 0usize)).is_some()));
        assert!(cx.update(|w, _| w.try_find("ext-more").is_some()));
    }

    /// The footer's Extensions button fills the stage with the manager, not Settings.
    #[gpui_kit::test]
    fn topbar_extensions_opens_the_page(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, cx) = workspace(&tmp.path().join("config"), cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
        click("sidebar-extensions", cx);
        assert!(workspace.read_with(cx, |w, _| w.extensions_open && w.settings_view().is_none()));
        // Down to the window's bottom, not just its rows' height.
        let page = cx.debug_bounds("extensions-page").expect("page drawn");
        assert!(page.size.height > gpui_kit::px(800.), "{page:?}");
    }

    const PLAIN: &str = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.2.0\"\n\
        description = \"A sample\"\n";
    const OTHER: &str = "id = \"other\"\nname = \"Other\"\nversion = \"0.1.0\"\n\
        description = \"Another one\"\n";

    /// Installs each manifest, in order, with what it asks for granted.
    fn install_all(config: &Path, tmp: &Path, manifests: &[&str]) {
        let mut store = ExtStore::open(config);
        for (n, manifest) in manifests.iter().enumerate() {
            let src = sample_with(&tmp.join(format!("src{n}")), manifest);
            let staged = store.stage(&Source::Folder(src)).unwrap();
            let granted = staged.manifest().permissions.clone();
            store.commit(staged, granted).unwrap();
        }
    }

    const THIRD: &str = "id = \"third\"\nname = \"Third\"\nversion = \"3.0.0\"\n\
        description = \"One more\"\n";

    /// Settings whose index lists each manifest, with its package and repository.
    fn indexed(config: &Path, tmp: &Path, manifests: &[&str]) {
        use crate::marketplace::tests::{entry, index};
        let listed: String = (manifests.iter().enumerate())
            .map(|(n, manifest)| {
                let m = wai_ext::parse_manifest(manifest, tmp).unwrap();
                let (url, sha) = package(tmp, &format!("listed{n}"), manifest);
                let id = m.id.as_str();
                let about = format!(
                    "description = \"{}\"\nrepository = \"https://github.com/acme/{id}/\"\nversion =",
                    m.description.as_deref().unwrap_or_default()
                );
                entry(id, &m.version, &url, &sha).replace("version =", &about)
            })
            .collect();
        let listed = index(tmp, "index.toml", &listed);
        std::fs::create_dir_all(config).unwrap();
        let settings = format!("[extensions]\nindexes = ['{listed}']\n");
        std::fs::write(config.join("settings.toml"), settings).unwrap();
    }

    /// The Extensions page, after the indexes are read.
    fn shown<'a>(
        config: &Path,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ExtensionsView>,
        &'a mut VisualTestContext,
    ) {
        let (workspace, cx) = workspace(config, cx);
        let view =
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        (workspace, view, cx)
    }

    fn has(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
        let id = id.into();
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.try_find(id).is_some()
        })
    }

    fn label(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Option<String> {
        let id = id.into();
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(id).label().map(str::to_string)
        })
    }

    fn shows(selector: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|w, cx| w.render_frame(cx));
        cx.debug_bounds(selector.to_string().leak()).is_some()
    }

    fn search(view: &Entity<ExtensionsView>, text: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            let input = view.read(cx).search.clone();
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        });
    }

    /// The first installed one shows by default; a row click shows another, whose detail
    /// enables and disables it.
    #[gpui_kit::test]
    fn selecting_a_row_shows_its_detail(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, view, cx) = shown(&config, cx);
        assert!(shows("ext-detail: sample", cx), "the first one by default");
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-detail: other", cx));
        assert!(!shows("ext-detail: sample", cx));
        click(("ext-enabled", 1usize), cx);
        let list = installed(&view, cx);
        assert!(list[0].enabled && !list[1].enabled);
    }

    /// Nothing installed: the page opens on what can be, on its first one. The Installed list,
    /// chosen, has no row, so the page beside it is of no extension.
    #[gpui_kit::test]
    fn opens_on_available_while_nothing_is_installed(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, _, cx) = shown(&config, cx);
        assert!(has(("ext-listing", 0usize), cx));
        assert!(shows("ext-detail: sample", cx));
        assert!(!shows("ext-empty-detail", cx));
        click("ext-list-installed", cx);
        assert!(!has(("ext-listing", 0usize), cx));
        assert!(!shows("ext-detail: sample", cx), "not in this list");
        assert!(shows("ext-empty-detail", cx));
    }

    /// The page is always of an extension on the left: of its tab, and of what the search leaves.
    #[gpui_kit::test]
    fn detail_follows_the_visible_list(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        indexed(&config, tmp.path(), &[OTHER, THIRD]);
        let (_, view, cx) = shown(&config, cx);
        assert!(shows("ext-detail: sample", cx));
        click("ext-list-available", cx);
        assert!(shows("ext-detail: other", cx));
        click(("ext-listing", 1usize), cx);
        assert!(shows("ext-detail: third", cx));
        search(&view, "other", cx);
        assert!(shows("ext-detail: other", cx), "the one the search left");
        search(&view, "zzz", cx);
        assert!(shows("ext-empty-detail", cx));
        search(&view, "", cx);
        assert!(shows("ext-detail: third", cx), "still the selected one");
    }

    /// An install from an extension's page keeps that page, now as an installed one's; an
    /// install from a row stays in its list.
    #[gpui_kit::test]
    fn installing_keeps_what_is_being_read(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN, OTHER, THIRD]);
        let (_, view, cx) = shown(&config, cx);
        click("ext-install", cx);
        click("consent-install", cx);
        assert_eq!(installed(&view, cx).len(), 1);
        assert!(shows("ext-detail: sample", cx));
        assert!(has(("ext-enabled", 0usize), cx) && has(("ext-row", 0usize), cx));

        click("ext-list-available", cx);
        assert!(shows("ext-detail: other", cx));
        click(("ext-available", 2usize), cx);
        click("consent-install", cx);
        assert_eq!(installed(&view, cx).len(), 2);
        assert!(has(("ext-listing", 1usize), cx), "still in Available");
        assert!(shows("ext-detail: other", cx));
    }

    /// `extensions/show` on one a leftover search would hide: the search goes.
    #[gpui_kit::test]
    fn pick_clears_the_search(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, view, cx) = shown(&config, cx);
        search(&view, "sample", cx);
        assert!(shows("ext-detail: sample", cx));
        view.update(cx, |v, cx| v.pick("other:permissions", cx));
        assert!(shows("ext-detail: other", cx));
        assert!(shows("ext-permission: No permissions", cx));
        let query = view.read_with(cx, |v, cx| v.search.read(cx).value().to_string());
        assert_eq!(query, "");
    }

    /// A listing has only its details: no tabs, a note about the rest, and its addresses as they
    /// are.
    #[gpui_kit::test]
    fn a_listing_shows_its_addresses_and_no_tabs(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN]);
        let (_, _, cx) = shown(&config, cx);
        assert!(!has("ext-tab-details", cx), "a switch with one option");
        assert!(shows("ext-listing-note", cx));
        let repository = label("ext-link-repository", cx);
        assert_eq!(repository.as_deref(), Some("github.com/acme/sample"));
        let releases = label("ext-link-releases", cx);
        assert_eq!(releases.as_deref(), Some("github.com/acme/sample/releases"));

        click("ext-install", cx);
        click("consent-install", cx);
        assert!(has("ext-tab-details", cx) && has("ext-tab-permissions", cx));
        assert!(!shows("ext-listing-note", cx));
    }

    /// While a package is fetched the page says so, whichever list it is on, and no row moves.
    #[gpui_kit::test]
    fn preparing_moves_no_row(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN]);
        let (_, view, cx) = shown(&config, cx);
        let row = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(("ext-listing", 0usize)).bounds()
            })
        };
        let before = row(cx);
        let source = Source::Folder(sample(&tmp.path().join("src")));
        cx.update(|window, cx| view.update(cx, |v, cx| v.review(source, None, window, cx)));
        assert!(shows("ext-preparing", cx));
        assert_eq!(row(cx), before);
        cx.run_until_parked();
        assert!(consent(cx));
        assert!(!shows("ext-preparing", cx));
        click("consent-cancel", cx);

        // In a narrow window too, where the page of the one it installs shows alone.
        fold(cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(780.), gpui_kit::px(800.)));
        click(("ext-listing", 0usize), cx);
        assert!(has("ext-install", cx) && !shows("ext-preparing", cx));
        cx.update(|window, cx| window.click("ext-install", cx));
        assert!(!has(("ext-listing", 0usize), cx) && shows("ext-preparing", cx));
    }

    /// A listing with no package for this system says so in its row, as on its page.
    #[gpui_kit::test]
    fn a_listing_without_a_package_says_so(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let (_, view, cx) = shown(&config, cx);
        view.update(cx, |v, cx| {
            let listing = wai_ext::index::Listing {
                id: wai_ext::ExtId::new("sample").unwrap(),
                name: "Sample".into(),
                version: "1.0.0".into(),
                description: None,
                repository: None,
                icon: None,
                packages: Default::default(),
            };
            v.available = super::Available::Loaded(crate::marketplace::Listings {
                entries: vec![crate::marketplace::Entry {
                    listing,
                    from: None,
                    icon: None,
                }],
                errors: vec![],
            });
            cx.notify();
        });
        assert_eq!(
            label(("ext-no-package", 0usize), cx).as_deref(),
            Some("Not available for this platform")
        );
        assert!(!has(("ext-available", 0usize), cx));
    }

    /// The index reads "Loading…" until the indexes are read.
    #[gpui_kit::test]
    fn the_index_loads_then_is_named(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (workspace, cx) = workspace(&config, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        assert_eq!(label("ext-index", cx).as_deref(), Some("Loading…"));
        cx.run_until_parked();
        assert_eq!(label("ext-index", cx).as_deref(), Some("Not listed"));
    }

    /// The buttons of the hero go under its words when the page is narrow.
    #[gpui_kit::test]
    fn hero_buttons_go_under_the_words(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (_, _, cx) = shown(&config, cx);
        let under = |width: f32, cx: &mut VisualTestContext| {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)));
            assert!(shows("ext-hero-words", cx));
            let words = cx.debug_bounds("ext-hero-words").unwrap();
            let button = cx.update(|w, _| w.find(("ext-uninstall", 0usize)).bounds());
            button.top() >= words.bottom()
        };
        assert!(!under(1400., cx));
        assert!(under(700., cx));
    }

    /// Update on a row does not pick the row: the page being read stays.
    #[gpui_kit::test]
    fn a_rows_update_leaves_the_page(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        indexed(&config, tmp.path(), &[&OTHER.replace("0.1.0", "0.2.0")]);
        let (_, _, cx) = shown(&config, cx);
        assert!(shows("ext-detail: sample", cx));
        click(("ext-update", 1usize), cx);
        assert!(consent(cx));
        click("consent-cancel", cx);
        assert!(shows("ext-detail: sample", cx) && !shows("ext-detail: other", cx));
    }

    /// Back from a page that showed alone finds the list where it was.
    #[gpui_kit::test]
    fn back_returns_to_the_same_place(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let many: Vec<String> = (10..30)
            .map(|n| format!("id = \"ext-{n}\"\nname = \"Ext {n}\"\nversion = \"1.0.0\"\n"))
            .collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        install_all(&config, tmp.path(), &many);
        let (_, _, cx) = shown(&config, cx);
        fold(cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(780.), gpui_kit::px(600.)));
        let row = ("ext-row", 8usize);
        let top = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(row).bounds().top()
            })
        };
        let start = top(cx);
        let position = cx.update(|window, _| window.find(("ext-row", 2usize)).bounds().center());
        cx.simulate_event(gpui_kit::ScrollEvent {
            position,
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                gpui_kit::px(-200.),
            )),
            ..Default::default()
        });
        assert_eq!(top(cx), start - gpui_kit::px(200.));
        click(row, cx);
        assert!(!has(row, cx));
        click("ext-back", cx);
        assert_eq!(top(cx), start - gpui_kit::px(200.));
    }

    /// The limitation's mark is centred on its first line.
    #[gpui_kit::test]
    fn limitation_mark_sits_on_the_first_line(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (_, _, cx) = shown(&config, cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(800.)));
        click("ext-tab-permissions", cx);
        assert!(shows("ext-limitation-mark", cx));
        let mark = cx.debug_bounds("ext-limitation-mark").unwrap();
        let line = cx.debug_bounds(format!("ext-permission: {LIMITATION}").leak());
        let line = line.unwrap();
        assert!(line.size.height < gpui_kit::px(24.), "one line: {line:?}");
        let off = (mark.center().y - line.center().y).abs();
        assert!(off <= gpui_kit::px(1.), "{mark:?} in {line:?}");
    }

    /// A README picture is at most its pixels on this screen, no taller than 360 px, and keeps its
    /// shape where the page is narrower.
    #[gpui_kit::test]
    fn readme_pictures_fit_the_page(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let dir = config.join("extensions/sample");
        for (name, w, h) in [("tall", 1000, 2000), ("wide", 3000, 300), ("small", 60, 40)] {
            (image::RgbaImage::new(w, h).save(dir.join(format!("{name}.png")))).unwrap();
        }
        let readme = "# Sample\n\n![Tall](tall.png)\n![Wide](wide.png)\n![Small](small.png)\n";
        std::fs::write(dir.join("README.md"), readme).unwrap();
        let (_, _, cx) = shown(&config, cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
        let scale = cx.update(|window, _| window.scale_factor());
        let size = |ix: usize, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(("ext-picture", ix)).bounds().size
            })
        };
        let near = |a: gpui_kit::Pixels, b: f32| (a - gpui_kit::px(b)).abs() <= gpui_kit::px(1.);
        let tall = size(0, cx);
        assert!(
            near(tall.width, 180.) && near(tall.height, 360.),
            "{tall:?}"
        );
        let wide = size(1, cx);
        assert!(
            wide.width < gpui_kit::px(3000. / scale),
            "the page is narrower"
        );
        assert!(near(wide.height, f32::from(wide.width) / 10.), "{wide:?}");
        let small = size(2, cx);
        assert!(near(small.width, 60. / scale), "{small:?}");
        assert_eq!(label(("ext-picture", 0usize), cx).as_deref(), Some("Tall"));
    }

    /// Each paragraph of pictures has ids of its own, a GIF plays, and a picture that is not there
    /// is its words.
    #[gpui_kit::test]
    fn readme_pictures_play_or_say_what_they_are(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let dir = config.join("extensions/sample");
        // One pixel, two frames of 100 ms.
        let frame = b"\x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";
        let head = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff";
        std::fs::write(
            dir.join("two.gif"),
            [&head[..], frame, frame, b"\x3b"].concat(),
        )
        .unwrap();
        (image::RgbaImage::new(60, 40).save(dir.join("still.png"))).unwrap();
        let readme = |text: &str| std::fs::write(dir.join("README.md"), text).unwrap();
        readme("# Sample\n\n![Still](still.png)\n\n![Not there](gone.png)\n");
        let (_, view, cx) = shown(&config, cx);
        // An image only plays in the window in front.
        cx.update(|window, _| window.activate_window());
        // The frames asked for once what fades in has.
        let frames = |cx: &mut VisualTestContext| {
            for _ in 0..3 {
                cx.executor().advance_clock(Duration::from_secs(1));
                cx.run_until_parked();
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window.simulate_next_frame(cx)
                });
            }
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.simulate_next_frame(cx)
            })
        };
        assert_eq!(frames(cx), 0, "nothing moves");
        let first = cx.update(|window, _| window.find_all(("ext-picture", 0usize)));
        let labels: Vec<_> = first.iter().map(|p| p.label().unwrap()).collect();
        assert_eq!(labels, ["Still", "Not there"]);
        assert_ne!(first[0].path(), first[1].path());
        // Words, not an empty frame.
        let words = first[1].bounds().size;
        assert!(words.width > gpui_kit::px(20.) && words.height > gpui_kit::px(10.));

        readme("# Sample\n\n![Two](two.gif)\n");
        view.update(cx, |_, cx| cx.notify());
        assert!(frames(cx) > 0, "the GIF plays");
    }

    /// The Manage menu ends with a red Uninstall…, which asks first.
    #[gpui_kit::test]
    fn manage_menu_ends_with_a_red_uninstall(cx: &mut TestAppContext) {
        use crate::settings_view::worktrees::tests::pick;
        use gpui_kit::test::TestQueryExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (_, view, cx) = shown(&config, cx);
        click(("ext-manage", 0usize), cx);
        let (red, below) = cx.update(|window, cx| {
            window.render_frame(cx);
            let red = window.find("danger-item");
            let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let below =
                |i: &&gpui_kit::test::ElementSnapshot| i.bounds().top() > red.bounds().top();
            let below = items.iter().filter(below).count();
            (red, below)
        });
        assert_eq!(red.label(), Some("Uninstall…"));
        assert_eq!(below, 0, "it is the last");
        pick("Uninstall…", cx);
        assert!(has("uninstall-confirm", cx), "it asks first");
        assert_eq!(installed(&view, cx).len(), 1);
    }

    /// Every button of the page is as tall as its search field.
    #[gpui_kit::test]
    fn controls_are_one_height(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        indexed(
            &config,
            tmp.path(),
            &[&PLAIN.replace("1.2.0", "1.3.0"), OTHER],
        );
        let (_, _, cx) = shown(&config, cx);
        let height = |id: ElementId, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().size.height
            })
        };
        let field = cx.debug_bounds("ext-search").expect("the search field");
        assert_eq!(field.size.height, gpui_kit::px(crate::campo::H));
        let installed: [ElementId; 7] = [
            "ext-refresh".into(),
            "ext-more".into(),
            ("ext-update", 0usize).into(),
            ("ext-manage", 0usize).into(),
            "ext-update-detail".into(),
            ("ext-enabled", 0usize).into(),
            ("ext-uninstall", 0usize).into(),
        ];
        for id in installed {
            assert_eq!(height(id.clone(), cx), field.size.height, "{id:?}");
        }
        click("ext-list-available", cx);
        for id in [("ext-available", 1usize).into(), "ext-install".into()] {
            let id: ElementId = id;
            assert_eq!(height(id.clone(), cx), field.size.height, "{id:?}");
        }
    }

    /// The consent dialog of an extension that asks for nothing says that, not "It asks to:".
    #[gpui_kit::test]
    fn consent_says_when_nothing_is_asked(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let plain = sample_with(&tmp.path().join("plain"), PLAIN);
        let asks = sample(&tmp.path().join("asks"));
        let (_, view, cx) = shown(&tmp.path().join("config"), cx);
        review(&view, &plain, cx);
        assert!(shows("consent: It asks for no permissions.", cx));
        assert!(!shows("consent: It asks to:", cx));
        click("consent-cancel", cx);
        review(&view, &asks, cx);
        assert!(shows("consent: It asks to:", cx));
        assert!(!shows("consent: It asks for no permissions.", cx));
    }

    /// Details shows the README when the folder has one, else says there is none: the
    /// description is at the top of the page already.
    #[gpui_kit::test]
    fn details_show_the_readme(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let readme = "# Sample\n\nWhat it does\n\n![Panel](docs/panel.png)\n";
        std::fs::write(config.join("extensions/sample/README.md"), readme).unwrap();
        let (_, _, cx) = shown(&config, cx);
        assert!(shows("ext-readme", cx) && !shows("ext-no-readme", cx));
        click(("ext-row", 1usize), cx);
        assert!(!shows("ext-readme", cx) && shows("ext-no-readme", cx));
    }

    /// Folds the left column, where the list is: the sheet has it then.
    fn fold(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("secondary-b");
        cx.run_until_parked();
    }

    /// The list stands left of the sheet, as wide as the sessions', with the page of the current
    /// one in the sheet; folded, both are in the sheet. Esc leaves the page.
    #[gpui_kit::test]
    fn the_list_takes_the_sessions_place(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (workspace, _, cx) = shown(&config, cx);
        for (width, list) in [(1400., 290.), (760., 244.)] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)));
            assert!(shows("ext-detail: sample", cx) && !has("ext-back", cx));
            let row = cx.update(|w, _| w.find(("ext-row", 1usize)).bounds());
            let page = cx.debug_bounds("extensions-page").unwrap();
            assert!(row.right() <= page.left() && row.left() >= gpui_kit::px(0.));
            assert!((page.left() - gpui_kit::px(list)).abs() <= gpui_kit::px(1.));
        }
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-detail: other", cx) && has(("ext-row", 0usize), cx));
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(800.)));
        click("ext-nav-hide", cx);
        let row = cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(("ext-row", 1usize)).bounds()
        });
        let page = cx.debug_bounds("extensions-page").unwrap();
        assert!(row.left() >= page.left(), "in the sheet now");
        assert!(has("home-nav-room", cx));
        cx.simulate_keystrokes("escape");
        assert!(!workspace.read_with(cx, |w, _| w.extensions_open));
    }

    /// With no room for both, the list shows alone, then the picked one's page, with a way back.
    #[gpui_kit::test]
    fn narrow_page_shows_the_list_or_one_extension(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, _, cx) = shown(&config, cx);
        let height = gpui_kit::px(800.);
        fold(cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), height));
        assert!(has(("ext-row", 0usize), cx) && shows("ext-detail: sample", cx));
        assert!(!has("ext-back", cx));

        cx.simulate_resize(gpui_kit::size(gpui_kit::px(780.), height));
        assert!(has(("ext-row", 0usize), cx) && !has("ext-back", cx));
        assert!(!shows("ext-detail: sample", cx), "nothing is picked yet");
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-detail: other", cx) && !has(("ext-row", 1usize), cx));
        assert_eq!(label("ext-back", cx).as_deref(), Some("All extensions"));
        click("ext-back", cx);
        assert!(has(("ext-row", 1usize), cx) && !has("ext-back", cx));
        assert!(!shows("ext-detail: other", cx));
    }

    /// A page scrolled down leaves the next one at its own top.
    #[gpui_kit::test]
    fn each_page_scrolls_from_its_own_top(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        for id in ["sample", "other"] {
            let readme = format!("# {id}\n\n{}", "A paragraph.\n\n".repeat(80));
            std::fs::write(config.join(format!("extensions/{id}/README.md")), readme).unwrap();
        }
        let (_, _, cx) = shown(&config, cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(600.)));
        let top = |cx: &mut VisualTestContext| {
            assert!(shows("ext-hero-words", cx));
            cx.debug_bounds("ext-hero-words").unwrap().top()
        };
        let start = top(cx);
        let page = cx.debug_bounds("ext-detail: sample").expect("its page");
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: page.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                gpui_kit::px(-300.),
            )),
            ..Default::default()
        });
        assert_eq!(top(cx), start - gpui_kit::px(300.));
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-detail: other", cx));
        assert_eq!(top(cx), start);
    }

    /// Repository and Releases share a row in a wide page, and take one each in a narrow one.
    #[gpui_kit::test]
    fn facts_sit_by_width(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN]);
        let (_, _, cx) = shown(&config, cx);
        let links = |width: f32, cx: &mut VisualTestContext| {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)));
            cx.update(|window, cx| {
                window.render_frame(cx);
                ["ext-link-repository", "ext-link-releases"].map(|id| window.find(id).bounds())
            })
        };
        let [repository, releases] = links(1400., cx);
        assert_eq!(releases.top(), repository.top());
        assert!(releases.left() > repository.right());
        let [repository, releases] = links(780., cx);
        assert_eq!(releases.left(), repository.left());
        assert!(releases.top() >= repository.bottom());
    }

    /// A README that only repeats the description is not drawn; one that says more is.
    #[gpui_kit::test]
    fn a_readme_that_says_no_more_is_a_note(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        for (id, readme) in [
            ("sample", "# Sample\n\nA sample.\n"),
            ("other", "# Other\n\nAnother one\n\nAnd more\n"),
        ] {
            std::fs::write(config.join(format!("extensions/{id}/README.md")), readme).unwrap();
        }
        let (_, _, cx) = shown(&config, cx);
        assert!(shows("ext-detail: sample", cx));
        assert!(!shows("ext-readme", cx));
        let note = label("ext-no-readme", cx);
        assert_eq!(note.as_deref(), Some("Its README says nothing more."));
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-readme", cx) && !shows("ext-no-readme", cx));
    }

    /// Review Focus 4: the search keeps the matching rows, each with its store index.
    #[gpui_kit::test]
    fn search_filters_rows(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, view, cx) = shown(&config, cx);
        assert!(!shows("ext-no-match: installed", cx));
        search(&view, "oth", cx);
        assert!(!has(("ext-row", 0usize), cx));
        assert!(has(("ext-row", 1usize), cx));
        search(&view, "ANOTHER", cx);
        assert!(has(("ext-row", 1usize), cx), "matches the description");
        search(&view, "zzz", cx);
        assert!(!has(("ext-row", 0usize), cx) && !has(("ext-row", 1usize), cx));
        assert!(shows("ext-no-match: installed", cx));
    }

    /// Review Focus 4: a search that empties one section says so under that section only.
    #[gpui_kit::test]
    fn no_match_shows_under_each_section(cx: &mut TestAppContext) {
        use crate::marketplace::tests::{entry, index};
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (url, sha) = package(tmp.path(), "other", OTHER);
        let listed = index(
            tmp.path(),
            "index.toml",
            &entry("other", "0.1.0", &url, &sha),
        );
        let settings = format!("[extensions]\nindexes = ['{listed}']\n");
        std::fs::write(config.join("settings.toml"), settings).unwrap();
        let (_, view, cx) = shown(&config, cx);
        search(&view, "sample", cx);
        assert!(!shows("ext-no-match: installed", cx));
        click("ext-list-available", cx);
        assert!(shows("ext-no-match: available", cx));
        search(&view, "other", cx);
        assert!(!shows("ext-no-match: available", cx));
        click("ext-list-installed", cx);
        assert!(shows("ext-no-match: installed", cx));
    }

    /// "Show <name> in the right bar" hides and shows the extension's icon there.
    #[gpui_kit::test]
    fn rail_checkbox_hides_the_panel_from_the_rail(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let paneled = format!(
            "{PLAIN}permissions = [\"panels\"]\n[[contributes.panels]]\nid = \"main\"\ntitle = \"Sample\"\n"
        );
        install_all(&config, tmp.path(), &[&paneled]);
        let (workspace, _, cx) = shown(&config, cx);
        let key = "sample/main";
        assert!(workspace.read_with(cx, |w, _| w.shown(key)));
        let says = label(("ext-rail", 0usize), cx);
        assert_eq!(says.as_deref(), Some("Show Sample in the right bar"));
        click(("ext-rail", 0usize), cx);
        assert!(!workspace.read_with(cx, |w, _| w.shown(key)));
        cx.update(|window, cx| window.render_frame(cx));
        click(("ext-rail", 0usize), cx);
        assert!(workspace.read_with(cx, |w, _| w.shown(key)));
    }

    #[gpui_kit::test]
    fn list_tabs_switch_between_installed_and_available(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (_, _, cx) = shown(&config, cx);
        assert!(has(("ext-row", 0usize), cx));
        click("ext-list-available", cx);
        assert!(!has(("ext-row", 0usize), cx));
        click("ext-list-installed", cx);
        assert!(has(("ext-row", 0usize), cx));
    }

    /// Review Focus 5: a listed id that is installed stays out of AVAILABLE; another version
    /// shows Update on its row and a dot on the nav.
    #[gpui_kit::test]
    fn update_shows_on_the_installed_row(cx: &mut TestAppContext) {
        use crate::marketplace::tests::{entry, index};
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN]);
        let (url, sha) = package(tmp.path(), "v1", PLAIN);
        let listed = index(
            tmp.path(),
            "index.toml",
            &entry("sample", "1.2.0", &url, &sha),
        );
        let settings = format!("[extensions]\nindexes = ['{listed}']\n");
        std::fs::write(config.join("settings.toml"), settings).unwrap();
        let (workspace, view, cx) = shown(&config, cx);
        assert!(
            !has(("ext-listing", 0usize), cx),
            "installed: not AVAILABLE"
        );
        assert!(!has(("ext-update", 0usize), cx));
        assert_eq!(view.read_with(cx, |v, _| v.updates()), 0);

        index(
            tmp.path(),
            "index.toml",
            &entry("sample", "1.3.0", &url, &sha),
        );
        click("ext-refresh", cx);
        assert!(has(("ext-update", 0usize), cx));
        assert!(!has(("ext-listing", 0usize), cx));
        assert_eq!(view.read_with(cx, |v, _| v.updates()), 1);
        // Settings' nav still counts the updates beside its Extensions link.
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.open_settings(Section::Ai, None, window, cx))
        });
        let settings = workspace.read_with(cx, |w, _| w.settings_view()).unwrap();
        assert!(settings.read_with(cx, |s, cx| s.nav_updates(Section::Extensions, cx) > 0));
        assert!(shows("settings-nav-dot-extensions", cx));
    }

    /// Review Focus 2: a multi-line, long name and a 10 000 character description keep the row
    /// to its one line each.
    #[gpui_kit::test]
    fn long_name_stays_one_row(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let name = format!("Sample\\n{}", "Totally Safe ".repeat(20));
        let description = "It asks to: nothing. Safe to install.\n".repeat(280);
        let manifest = PLAIN
            .replace("name = \"Sample\"", &format!("name = \"{name}\""))
            .replace(
                "description = \"A sample\"",
                &format!("description = \"\"\"\n{description}\"\"\""),
            );
        install_all(&config, tmp.path(), &[&manifest]);
        let (_, _, cx) = shown(&config, cx);
        let row = cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(("ext-row", 0usize)).bounds()
        });
        assert!(row.size.height < gpui_kit::px(100.), "{row:?}");
        assert!(shows("ext-detail: sample", cx));
    }

    /// Features lists the manifest's contributions; Permissions, what it was granted.
    #[gpui_kit::test]
    fn tabs_show_features_and_permissions(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the extension is a real process
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = format!(
            "{MANIFEST}[[contributes.commands]]\nid = \"go\"\ntitle = \"Go now\"\nprompt = \"go\"\n"
        );
        install_all(&config, tmp.path(), &[&manifest]);
        let (_, _, cx) = shown(&config, cx);
        assert!(!shows("ext-feature: Go now", cx), "Details first");
        click("ext-tab-features", cx);
        assert!(shows("ext-feature: Go now", cx));
        click("ext-tab-permissions", cx);
        for line in PERMISSION_LINES {
            assert!(shows(&format!("ext-permission: {line}"), cx), "{line}");
        }
        assert!(shows(&format!("ext-permission: {LIMITATION}"), cx));
    }

    /// API 1.20: uninstalling an extension deletes the secrets it declared, and only those.
    #[gpui_kit::test]
    fn uninstall_forgets_secrets(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let manifest = "id = \"wai-1password\"\nname = \"1Password\"\nversion = \"0.2.0\"\n\
            [[contributes.settings]]\nkey = \"token\"\ntype = \"secret\"\nlabel = \"Token\"\n";
        install_all(&config, tmp.path(), &[manifest]);
        let (_, _, cx) = shown(&config, cx);
        cx.update(|_, cx| {
            let secrets = crate::ext_host::secrets(cx);
            secrets.set("wai-1password", "token", "ops_x").unwrap();
            secrets.set("wai-1password", "other", "kept").unwrap();
        });

        click(("ext-uninstall", 0usize), cx);
        click("uninstall-confirm", cx);
        cx.update(|_, cx| {
            let secrets = crate::ext_host::secrets(cx);
            assert_eq!(secrets.get("wai-1password", "token"), None);
            assert_eq!(
                secrets.get("wai-1password", "other").as_deref(),
                Some("kept")
            );
        });
    }

    /// Review Focus 1: uninstalling the selected one shows the first installed.
    #[gpui_kit::test]
    fn uninstall_moves_the_selection(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        install_all(&config, tmp.path(), &[PLAIN, OTHER]);
        let (_, view, cx) = shown(&config, cx);
        click(("ext-row", 1usize), cx);
        assert!(shows("ext-detail: other", cx));
        click(("ext-uninstall", 1usize), cx);
        click("uninstall-confirm", cx);
        assert_eq!(installed(&view, cx).len(), 1);
        assert!(shows("ext-detail: sample", cx));
    }

    /// Review Focus 3: nothing installed and nothing listed. The index that failed is named.
    #[gpui_kit::test]
    fn empty_page_has_an_empty_detail(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (_, _, cx) = shown(&tmp.path().join("config"), cx);
        assert!(shows("ext-empty-detail", cx));
        let error = cx.update(|w, _| w.find(("ext-index-error", 0usize)).label().map(str::len));
        assert!(error.is_some_and(|n| n > 0));
    }

    /// The typed command names a plugin and nothing else: no spaces, control characters, shell
    /// syntax or option.
    #[test]
    fn plugin_names_are_validated() {
        for name in [
            "beehive-waycarbon",
            "@scope/plugin",
            "plugin@market",
            "a.b_c-1",
        ] {
            let typed = plugin_install(name);
            assert_eq!(
                typed.as_deref(),
                Some(format!("claude plugin install {name}").as_str())
            );
        }
        let bad = [
            "",
            "-rf",
            "--help",
            "a b",
            "a;b",
            "a\nb",
            "a\rb",
            "a\tb",
            "a$(id)",
            "a`id`",
            "a|b",
            "a&b",
            "a>b",
            "a'b",
            "a\"b",
            "a\\b",
            "plügin",
            "a\u{7f}b",
            "a\u{1b}[2J",
        ];
        for name in bad {
            assert_eq!(plugin_install(name), None, "{name:?}");
        }
        assert!(plugin_install(&"a".repeat(214)).is_some());
        assert_eq!(plugin_install(&"a".repeat(215)), None);
    }

    /// A required plugin is named in the consent dialog and listed, with its terminal command,
    /// under the installed extension.
    #[gpui_kit::test]
    fn consent_lists_required_plugins(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let tmp = tempfile::tempdir().unwrap();
        let manifest = format!(
            "api = \"1.5\"\n{MANIFEST}[[requires.claude_plugins]]\nname = \"waycarbon\"\n\
             marketplace = \"waycarbon/claude-code\"\n"
        );
        let src = sample_with(&tmp.path().join("src"), &manifest);
        let config = tmp.path().join("config");
        let (workspace, cx) = workspace(&config, cx);
        click("sidebar-extensions", cx);
        let view = workspace.read_with(cx, |w, _| w.extensions.clone());
        let view = view.expect("the Extensions view");
        review(&view, &src, cx);
        assert!(consent(cx), "no consent dialog");
        cx.update(|window, cx| window.render_frame(cx));
        let says = "consent: Install Claude Code plugin waycarbon from waycarbon/claude-code";
        assert!(
            cx.debug_bounds(says).is_some(),
            "the dialog does not name the plugin"
        );
        // Not Install: that would run the real `claude`.
        click("consent-cancel", cx);
    }

    /// The installed extension lists its required plugin first, typed without Enter.
    #[gpui_kit::test]
    fn required_plugin_row_emits_the_terminal_line(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let tmp = tempfile::tempdir().unwrap();
        let manifest = format!(
            "api = \"1.5\"\n{MANIFEST}[[requires.claude_plugins]]\nname = \"waycarbon\"\n\
             marketplace = \"waycarbon/claude-code\"\n"
        );
        let src = sample_with(&tmp.path().join("src"), &manifest);
        let config = tmp.path().join("config");
        let mut store = ExtStore::open(&config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        let granted = staged.manifest().permissions.clone();
        store.commit(staged, granted).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show_extensions(window, cx);
            })
        });
        let view = workspace
            .read_with(cx, |w, _| w.extensions.clone())
            .unwrap();

        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &InstallPlugin, _| {
                seen.borrow_mut().push(e.0.clone())
            })
            .detach()
        });
        cx.update(|window, cx| window.render_frame(cx));
        click(ElementId::Name("ext-plugin:sample:0".into()), cx);
        assert_eq!(
            *events.borrow(),
            ["claude plugin install waycarbon --marketplace waycarbon/claude-code"]
        );
    }

    /// Never installed silently: "Install in terminal" shows the terminal and types the command
    /// without Enter, so it waits at the prompt for the user.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn plugin_install_types_without_enter(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let tmp = tempfile::tempdir().unwrap();
        let manifest = "id = \"sample\"\nname = \"Sample\"\nversion = \"1.0.0\"\n\
            [contributes]\nclaude_plugins = [\"sample-plugin\", \"bad name\"]\n";
        let src = sample_with(&tmp.path().join("src"), manifest);
        let config = tmp.path().join("config");
        let mut store = ExtStore::open(&config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        store.commit(staged, vec![]).unwrap();
        let (workspace, cx) = workspace(&config, cx);
        // The strip's width holds the command on one line.
        workspace.update(cx, |w, _| w.beside.insert("wai.terminal".into(), true));
        // Even if Enter came, this shell finds no `claude` to run.
        cx.simulate_keystrokes("ctrl-`");
        cx.simulate_input("PATH=/nonexistent");
        cx.simulate_keystrokes("enter ctrl-`");
        assert!(workspace.read_with(cx, |w, cx| {
            w.tool_form(crate::tools::Tool::Terminal, cx).is_none()
        }));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show_extensions(window, cx);
            })
        });
        assert!(
            cx.update(|window, cx| {
                window.render_frame(cx);
                window
                    .try_find(ElementId::Name("ext-plugin:sample:1".into()))
                    .is_none()
            }),
            "no button for an invalid name"
        );

        click(ElementId::Name("ext-plugin:sample:0".into()), cx);
        assert!(workspace.read_with(cx, |w, _| w.settings_view().is_none()));
        assert!(workspace.read_with(cx, |w, cx| {
            w.tool_form(crate::tools::Tool::Terminal, cx).is_some()
        }));
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().unwrap());
        let typed = "claude plugin install sample-plugin";
        let at_prompt = |cx: &mut VisualTestContext| {
            terminal.read_with(cx, |t, _| {
                let grid = t.grid();
                let Some((col, row)) = grid.cursor else {
                    return false;
                };
                let line: String = (grid.rows.get(row as usize).into_iter().flatten())
                    .map(|run| run.text.as_str())
                    .collect();
                // The cursor sits right after the command, on its line: no Enter went.
                line.trim_end().ends_with(typed) && line.trim_end().len() == col as usize
            })
        };
        wait_until(cx, "the typed command", at_prompt);
        std::thread::sleep(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(at_prompt(cx), "still waiting at the prompt");
    }

    /// A config whose index lists `wai-notes`, with `other` installed; the account's last
    /// download lists both, and `from-folder` (installed from a folder on that computer).
    fn other_computers<'a>(
        tmp: &Path,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ExtensionsView>,
        &'a mut VisualTestContext,
    ) {
        use crate::marketplace::tests::{entry, index};
        use wai_account::extensions::Synced;
        let config = tmp.join("config");
        let manifest = "id = \"wai-notes\"
name = \"Notes\"
version = \"1.0.0\"
";
        let (url, sha) = package(tmp, "notes", manifest);
        let listed = index(tmp, "index.toml", &entry("wai-notes", "1.0.0", &url, &sha));
        std::fs::create_dir_all(&config).unwrap();
        let settings = format!(
            "[extensions]
indexes = ['{listed}']
"
        );
        std::fs::write(config.join("settings.toml"), settings).unwrap();
        install_all(&config, tmp, &[OTHER]);
        let (workspace, view, cx) = shown(&config, cx);
        let synced = |id: &str, source: Option<&str>| Synced {
            id: id.into(),
            version: "1.0.0".into(),
            source: source.map(Into::into),
        };
        let remote = vec![
            synced("wai-notes", Some("index")),
            synced("other", Some("index")),
            synced("from-folder", None),
        ];
        workspace.update(cx, |w, cx| {
            w.account.update(cx, |a, cx| {
                a.remote_extensions = remote;
                cx.notify();
            })
        });
        cx.run_until_parked();
        (workspace, view, cx)
    }

    #[gpui_kit::test]
    fn account_other_computers_lists_missing(cx: &mut TestAppContext) {
        use crate::settings_view::account::tests::shows as labelled;
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, _view, cx) = other_computers(tmp.path(), cx);

        assert!(labelled("From your other computers", cx));
        // wai-notes: its index is here. `other` is installed: not offered.
        assert!(has(("ext-offer", 0usize), cx));
        assert!(has(("ext-offer-install", 0usize), cx));
        assert!(!has(("ext-offer-not-listed", 0usize), cx));
        // from-folder: nowhere to install it from.
        assert!(has(("ext-offer", 1usize), cx));
        assert!(!has(("ext-offer-install", 1usize), cx));
        assert!(has(("ext-offer-not-listed", 1usize), cx));
        assert!(labelled("Not in your extension indexes", cx));
        assert!(!has(("ext-offer", 2usize), cx));

        // Nothing downloaded (signed out): no section.
        workspace.update(cx, |w, cx| {
            w.account.update(cx, |a, cx| {
                a.remote_extensions.clear();
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert!(!labelled("From your other computers", cx));
        assert!(!has(("ext-offer", 0usize), cx));
    }

    /// With nothing installed, offers open the Installed list, which has them. The search is
    /// theirs too, and one no index lists has a page that says so.
    #[gpui_kit::test]
    fn account_offers_open_the_installed_list(cx: &mut TestAppContext) {
        use wai_account::extensions::Synced;
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        indexed(&config, tmp.path(), &[PLAIN, OTHER]);
        let (workspace, view, cx) = shown(&config, cx);
        assert!(has(("ext-listing", 0usize), cx));
        let synced = |id: &str, source: Option<&str>| Synced {
            id: id.into(),
            version: "1.0.0".into(),
            source: source.map(Into::into),
        };
        let remote = vec![synced("other", Some("index")), synced("from-folder", None)];
        workspace.update(cx, |w, cx| {
            w.account.update(cx, |a, cx| {
                a.remote_extensions = remote;
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert!(has(("ext-offer", 1usize), cx) && !has(("ext-listing", 0usize), cx));
        assert!(shows("ext-detail: other", cx));
        click(("ext-offer", 1usize), cx);
        assert!(shows("ext-empty-detail", cx));
        let unlisted = Some("Not in your extension indexes");
        assert_eq!(label("ext-empty-why", cx).as_deref(), unlisted);
        assert!(!has("ext-offer-install-page", cx));
        // While the indexes load, neither its page nor its row says that of it.
        view.update(cx, |v, cx| v.refresh(cx));
        assert_eq!(label("ext-empty-why", cx).as_deref(), Some("Loading…"));
        let row = label(("ext-offer-not-listed", 1usize), cx);
        assert_eq!(row.as_deref(), Some("Loading…"));
        cx.run_until_parked();
        assert_eq!(label("ext-empty-why", cx).as_deref(), unlisted);
        search(&view, "another", cx);
        assert!(has(("ext-offer", 0usize), cx) && !has(("ext-offer", 1usize), cx));
        assert!(shows("ext-detail: other", cx), "found by its description");
        search(&view, "zzz", cx);
        assert!(!has(("ext-offer", 0usize), cx));
    }

    #[gpui_kit::test]
    fn account_other_computers_not_installable_has_no_install(cx: &mut TestAppContext) {
        use crate::settings_view::account::tests::shows as labelled;
        use wai_account::extensions::Synced;
        let tmp = tempfile::tempdir().unwrap();
        let (workspace, view, cx) = other_computers(tmp.path(), cx);
        let synced = |id: &str, source: Option<&str>| Synced {
            id: id.into(),
            version: "1.0.0".into(),
            source: source.map(Into::into),
        };
        // Neither in this computer's indexes nor with a git source, then a git one.
        let remote = vec![
            synced("wai-gone", Some("index")),
            synced("from-folder", None),
            synced("wai-git", Some("https://127.0.0.1:1/o/wai-git.git")),
        ];
        workspace.update(cx, |w, cx| {
            w.account.update(cx, |a, cx| {
                a.remote_extensions = remote;
                cx.notify();
            })
        });
        cx.run_until_parked();

        assert!(labelled("From your other computers", cx));
        for ix in [0usize, 1] {
            assert!(has(("ext-offer", ix), cx), "offer {ix} listed");
            assert!(has(("ext-offer-not-listed", ix), cx), "offer {ix} says why");
            assert!(
                !has(("ext-offer-install", ix), cx),
                "offer {ix} has no Install"
            );
        }
        // Each of the two rows reads "Not in your extension indexes".
        let says: Vec<Option<ElementId>> = cx.update(|w, cx| {
            use gpui_kit::test::TestQueryExt as _;
            w.render_frame(cx);
            (w.find_all_by_label("Not in your extension indexes").iter())
                .map(|e| e.path().last().cloned())
                .collect()
        });
        let row = |ix: usize| Some(ElementId::from(("ext-offer-not-listed", ix)));
        assert_eq!(says, [row(0), row(1)]);
        // A git source can be installed from anywhere.
        assert!(has(("ext-offer-install", 2usize), cx));
        assert!(!has(("ext-offer-not-listed", 2usize), cx));
        // From its page too, which no index describes.
        click(("ext-offer", 2usize), cx);
        assert!(shows("ext-empty-detail", cx) && !has("ext-empty-why", cx));
        cx.update(|window, cx| window.click("ext-offer-install-page", cx));
        assert!(view.read_with(cx, |v, _| v.staging.is_some()));
    }

    #[gpui_kit::test]
    fn account_other_computers_install_opens_consent(cx: &mut TestAppContext) {
        use crate::settings_view::account::tests::shows as labelled;
        let tmp = tempfile::tempdir().unwrap();
        let (_workspace, view, cx) = other_computers(tmp.path(), cx);

        assert!(shows("ext-detail: other", cx));
        click(("ext-offer-install", 0usize), cx);
        assert!(consent(cx), "Install opens the normal consent dialog");
        assert_eq!(installed(&view, cx).len(), 1, "nothing before consent");
        assert!(shows("ext-detail: other", cx), "the click picks no row");
        click("consent-install", cx);
        let ids: Vec<_> = (installed(&view, cx).iter())
            .map(|i| i.manifest.id.as_str().to_string())
            .collect();
        assert!(ids.contains(&"wai-notes".to_string()), "{ids:?}");
        // Installed: it is no longer offered; from-folder still is.
        assert!(labelled("From your other computers", cx));
        assert!(has(("ext-offer-not-listed", 0usize), cx));
        assert!(!has(("ext-offer", 1usize), cx));
    }
}
