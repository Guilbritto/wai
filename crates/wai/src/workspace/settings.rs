//! The Settings page's side: the files behind it, approvals, worktrees, updates and extensions.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory as _};
use wai_agent::AgentError;
use wai_ext::ExtId;
use wai_project::ProjectWatcher;
use wai_settings::{
    AgentConfig, Approval, Change, Settings, ThemeChoice, agent_label, is_approved, unapproved,
    write_change,
};

use super::projects::{touches, touches_under};
use super::{Leave, Workspace, seen_models, started_modes};
use crate::agents::AgentStatus;
use crate::appearance::{self, fonts};
use crate::extensions_view::{ExtensionsView, InstallPlugin, ToggleRail};
use crate::icon_theme::ActiveIcons;
use crate::settings_view::{
    AgentRow, RowStatus, Section, SettingsData, SettingsEvent, SettingsView,
};
use crate::sidebar::canonical;
use crate::update::{self, Outcome, UpdateStatus};
use crate::{aurora, campo};

impl Workspace {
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
    pub(super) fn appearance_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            campo::alert(
                dialog,
                Lucide::Terminal,
                title,
                approval_body(&approval, cx),
                cx,
            )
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
    pub(super) fn default_asked(&self) -> bool {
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

    /// The enabled extensions' agents and MCP servers, to the registry.
    /// The file icons follow the extensions and the `theme.icons` setting.
    fn sync_icons(&self, cx: &mut Context<Self>) {
        let pick = self.settings.theme.icons.as_deref();
        ActiveIcons::set(self.ext_host.read(cx).icon_theme_file(pick), cx);
    }

    pub(super) fn sync_contributions(&self, cx: &mut Context<Self>) {
        let host = self.ext_host.read(cx);
        let (agents, mcp) = (host.agents(), host.mcp_servers());
        self.registry
            .update(cx, |r, _| r.set_extensions(agents, mcp));
        self.sync_drafts(cx);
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
                self.set_update(UpdateStatus::NotInstalled(message), cx);
            }
        }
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
    pub(super) fn read_worktrees(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn main_checkout(&self) -> PathBuf {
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

    /// "Always run this command" also answers the other starting sessions of the same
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
    pub(super) fn reload_worktree_config(&mut self, cx: &mut Context<Self>) {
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
                window.push_notification(campo::toast::warn(text, cx), cx);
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
            self.regain_focus(window, cx);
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
    pub(super) fn set_ext_setting(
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

    /// The settings screen follows `self.settings`. Its "Choose an agent" notice goes once one is
    /// chosen.
    pub fn sync_settings_view(&self, cx: &mut Context<Self>) {
        if let Some(view) = self.settings_view() {
            let notice = (view.read(cx).notice()).filter(|_| self.default_agent().is_none());
            let data = self.settings_data(notice, cx);
            view.update(cx, |v, cx| v.set(data, cx));
        }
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
                this.uncover(window, cx);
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

    pub(super) fn account_event(
        &mut self,
        event: &crate::account::AccountEvent,
        cx: &mut Context<Self>,
    ) {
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
        self.close_settings(window, cx);
        self.extensions_open = true;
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
}

/// Each agent's config while its command is approved, else its `last` one while that is, else
/// none.
pub(super) fn approved_configs(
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

/// What an approval asks about: what would run it, the new command, and the one it runs now
/// (none for a new agent). Control and format characters show escaped: a value cannot hide its end
/// behind line breaks, bidi overrides or zero-width characters.
pub(crate) fn approval_parts(approval: &Approval) -> (String, String, Option<String>) {
    let hidden = |c: char| c.is_control() || c.general_category() == GeneralCategory::Format;
    let visible = |c: char| match hidden(c) {
        true => c.escape_default().to_string(),
        false => c.into(),
    };
    let shown = |text: &str| text.chars().map(visible).collect::<String>();
    match approval {
        Approval::Agent { id, old, new } => {
            let old = old.as_deref().map(shown);
            (shown(&agent_label(id)), shown(new), old)
        }
        Approval::Shell { old, new } => {
            let old = old.as_deref().unwrap_or("the system default");
            ("The terminal".into(), shown(new), Some(shown(old)))
        }
    }
}

/// An approval's body: who runs the command, the command whole in a well of its own, and what runs
/// now.
fn approval_body(approval: &Approval, cx: &App) -> Div {
    let (what, new, old) = approval_parts(approval);
    let was = match old {
        Some(old) => format!("Now it runs {old}."),
        None => "wai has not run it before.".to_string(),
    };
    v_flex()
        .w_full()
        .gap(px(8.))
        .child(format!("{what} would run:"))
        .child(
            div()
                .id("approval-command")
                .debug_selector(|| "approval-command".into())
                .w_full()
                .max_h(px(200.))
                .overflow_y_scroll()
                .px(px(8.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(campo::recessed(cx))
                .font_family(fonts::editor_family(cx))
                .text_size(fonts::editor(cx, 12.))
                .text_color(aurora::tinta(cx))
                .child(new),
        )
        .child(was)
}
