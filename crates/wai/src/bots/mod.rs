//! Native bot workspace. Each step runs as a normal, independently inspectable ACP chat.
mod activity;
mod automation;
mod automations;
mod autoui;
pub(crate) mod auxiliary;
mod avatar;
mod botpage;
pub(crate) mod cards;
mod constellation;
mod conversation;
mod editor;
mod exchange;
mod hire;
mod i18n;
mod inbox;
mod inspector;
mod interview;
mod item;
mod library;
mod memory;
pub(crate) mod model;
pub(crate) mod motion;
mod navigation;
mod overview;
mod routines;
mod runs;
pub(crate) mod runtime;
pub(crate) mod session;
mod settings;
mod states;
mod templates;
mod today;
mod tools;
mod transfer;
pub(crate) mod view;
mod webhook;
mod welcome;

use std::collections::VecDeque;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use wai_settings::SeenModel;

use crate::agents::AgentRegistry;
use crate::chat::ChatSession;
use avatar::{Mood, Portrait};
use editor::Editor;
use model::{Store, Target};
use runtime::Job;

pub(crate) enum BotEvent {
    Show,
    Launch(u64, Option<String>),
    Inspect(Entity<ChatSession>),
    OpenSession(model::SessionRef),
    Notify { title: String, body: String },
    Extensions,
    Updated,
}

#[derive(Clone, Debug)]
pub(crate) struct LaunchSpec {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub project: PathBuf,
    pub isolate_worktree: bool,
    pub force_worktree: bool,
    pub worktree_slug: String,
    pub resume_session: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct AgentCatalog {
    pub default_agent: Option<String>,
    pub default_models: BTreeMap<String, String>,
    pub models: BTreeMap<String, Vec<SeenModel>>,
    pub efforts: BTreeMap<String, Vec<SeenModel>>,
}

impl EventEmitter<BotEvent> for Bots {}

/// One page of the Bots area. The V4 prototype (`WAI-V4.html`) screen each one draws is noted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    /// `#conversas` (08) and `#equipe` (19): a direct conversation or a room.
    Chat,
    /// `#tripulacao` (05).
    Overview,
    /// `#caixa` (10).
    Inbox,
    Evals,
    /// `#atividade` (14).
    Activity,
    /// Old name of `Automations`; drawn by the same page.
    Routines,
    Edit,
    /// `#modelos` (02).
    Templates,
    Scale,
    /// `#entrada` (01): no bot yet.
    Welcome,
    /// `#criar` (03).
    Hire,
    /// `#entrevista` (04).
    Interview,
    /// `#inicio` (06): the bot's "Hoje".
    Today,
    /// `#item` (07).
    Item,
    /// `#automacoes` (11).
    Automations,
    /// `#automacao` (12).
    AutomationEdit,
    /// `#execucoes` (13).
    Runs,
    /// `#memoria` (15).
    Memory,
    /// `#ferramentas` (16).
    Tools,
    /// `#ajustes` (17).
    Settings,
    /// `#exportar` (18).
    Transfer,
    /// `#estados` (21).
    States,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Overlay {
    #[default]
    None,
    Library,
    Inspector,
    Tasks,
    Tools,
}

#[derive(Default)]
struct Navigation {
    hidden: bool,
    folded_bots: bool,
    folded_groups: bool,
    attention: bool,
    pinned: bool,
    overlay: Overlay,
}

pub(crate) struct Bots {
    project: PathBuf,
    state: Option<PathBuf>,
    registry: Entity<AgentRegistry>,
    store: Store,
    target: Target,
    focus: usize,
    page: Page,
    panel: bool,
    nav: Navigation,
    notebook: Option<memory::Notebook>,
    filter: Entity<InputState>,
    composer: Entity<TextareaState>,
    drafts: HashMap<Target, String>,
    editor: Option<Editor>,
    jobs: Vec<Job>,
    fanouts: Vec<runtime::FanoutBatch>,
    parallel_rooms: std::collections::HashSet<Target>,
    cancelling: HashMap<usize, (EntityId, Subscription)>,
    source: HashMap<(usize, i64), WeakEntity<ChatSession>>,
    sequence: u64,
    routine_wake: Option<Task<()>>,
    auto: automations::Auto,
    tools: tools::Tools,
    settings: Option<settings::Settings>,
    transfer: transfer::Transfer,
    notice: Option<String>,
    portrait: Entity<Portrait>,
    thumbs: avatar::Thumbnails,
    states: states::Lab,
    scroll: ScrollHandle,
    needs: inbox::Needs,
    gallery: templates::Gallery,
    hiring: Option<hire::Hire>,
    intro: interview::Interview,
    board: item::Board,
    catalog: AgentCatalog,
    webhook_port: Option<u16>,
    webhook_log: VecDeque<webhook::WebhookDelivery>,
    chat_tick: Option<Task<()>>,
    dismissed_autocomplete: Option<String>,
    pub(super) language: wai_settings::UiLanguage,
    _webhook_server: Option<webhook::WebhookServer>,
    _webhook: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Bots {
    pub fn new(
        project: PathBuf,
        state: Option<PathBuf>,
        registry: Entity<AgentRegistry>,
        language: wai_settings::UiLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = Store::load(state.as_deref(), &project);
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n::t(language, i18n::SEARCH_BOTS))
        });
        let composer = cx.new(|cx| {
            let mut area = TextareaState::new(window, cx).auto_grow(1, 5).placeholder(
                i18n::direct_placeholder(
                    language,
                    store.bots.first().map(|b| b.current.profile.name.as_str()),
                ),
            );
            area.set_submit_on_enter(true, cx);
            area
        });
        let portrait = cx.new(|_| Portrait::default());
        let subscriptions = vec![
            cx.subscribe(&filter, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe_in(
                &composer,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                        this.submit(window, cx);
                    }
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ),
        ];
        let mut this = Self {
            store,
            project,
            state,
            registry,
            target: Target::Direct(0),
            focus: 0,
            page: Page::Overview,
            panel: true,
            nav: Navigation::default(),
            notebook: None,
            filter,
            composer,
            drafts: HashMap::new(),
            editor: None,
            jobs: Vec::new(),
            fanouts: Vec::new(),
            parallel_rooms: std::collections::HashSet::new(),
            cancelling: HashMap::new(),
            source: HashMap::new(),
            sequence: 0,
            routine_wake: None,
            auto: Default::default(),
            tools: Default::default(),
            settings: None,
            transfer: Default::default(),
            notice: None,
            portrait,
            thumbs: Default::default(),
            states: Default::default(),
            scroll: ScrollHandle::new(),
            needs: inbox::Needs::new(cx),
            gallery: templates::Gallery::new(window, cx),
            hiring: None,
            intro: Default::default(),
            board: Default::default(),
            catalog: AgentCatalog::default(),
            webhook_port: None,
            webhook_log: VecDeque::new(),
            chat_tick: None,
            dismissed_autocomplete: None,
            language,
            _webhook_server: None,
            _webhook: None,
            _subscriptions: subscriptions,
        };
        if this.store.bots.is_empty() {
            this.page = Page::Welcome;
        }
        this.sequence = this
            .store
            .paused_chains
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0);
        this.restore_reviews();
        this.close_orphan_runs();
        this.watch_routines(cx);
        #[cfg(not(test))]
        this.start_webhook(cx);
        this
    }

    #[cfg_attr(test, allow(dead_code))]
    fn start_webhook(&mut self, cx: &mut Context<Self>) {
        if self.webhook_port.is_some() {
            return;
        }
        let Ok((server, rx)) = webhook::WebhookServer::start() else {
            return;
        };
        self.webhook_port = Some(server.port);
        self._webhook_server = Some(server);
        self._webhook = Some(cx.spawn(async move |this, cx| {
            while let Ok(call) = rx.recv().await {
                if this
                    .update(cx, |this, cx| this.webhook_call(call, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    pub(super) fn webhook_url(&self, handle: &str) -> String {
        let port = self.webhook_port.unwrap_or(7341);
        format!("http://127.0.0.1:{port}/hooks/{handle}")
    }

    pub fn switch_project(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if path == self.project {
            return;
        }
        for job in self.jobs.drain(..) {
            if let Some(chat) = job.session {
                chat.update(cx, |s, cx| s.cancel_bot(cx));
            }
        }
        self.store = Store::load(self.state.as_deref(), path);
        self.sequence = self
            .store
            .paused_chains
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0);
        self.restore_reviews();
        self.close_orphan_runs();
        self.auto = Default::default();
        self.settings = None;
        self.tools = Default::default();
        self.transfer = Default::default();
        self.board = Default::default();
        self.watch_routines(cx);
        self.gallery = templates::Gallery::new(window, cx);
        self.hiring = None;
        self.intro = Default::default();
        self.project = path.to_owned();
        self.target = Target::Direct(0);
        self.focus = 0;
        self.page = if self.store.bots.is_empty() {
            Page::Welcome
        } else {
            Page::Overview
        };
        self.editor = None;
        self.nav = Navigation::default();
        self.notebook = None;
        self.needs = inbox::Needs::new(cx);
        self.composer_hint(window, cx);
        self.source.clear();
        self.drafts.clear();
        self.fanouts.clear();
        self.parallel_rooms.clear();
        self.cancelling.clear();
        self.webhook_log.clear();
        self.chat_tick = None;
        self.dismissed_autocomplete = None;
        self.notice = None;
        self.filter.update(cx, |s, cx| s.set_value("", window, cx));
        self.composer
            .update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    fn compose(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::input::Position;
        let last = text.split('\n').count() as u32 - 1;
        self.composer.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.set_cursor_position(Position::new(last, u32::MAX), window, cx);
        });
    }

    pub(crate) fn set_language(
        &mut self,
        language: wai_settings::UiLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.filter.update(cx, |s, cx| {
            s.set_placeholder(i18n::t(language, i18n::SEARCH_BOTS), window, cx)
        });
        self.composer_hint(window, cx);
        cx.notify();
    }

    fn composer_hint(&self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.language;
        let label = match self.target {
            Target::Group(_) if self.parallel_rooms.contains(&self.target) => {
                i18n::t(lang, i18n::PLACEHOLDER_PARALLEL).to_owned()
            }
            Target::Group(_) => i18n::t(lang, i18n::PLACEHOLDER_GROUP).to_owned(),
            Target::Direct(i) => i18n::direct_placeholder(
                lang,
                self.store
                    .bots
                    .get(i)
                    .map(|b| b.current.profile.name.as_str()),
            ),
        };
        self.composer
            .update(cx, |s, cx| s.set_placeholder(label, window, cx));
    }

    fn select(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.bots.is_empty() {
            return self.go(Page::Welcome, cx);
        }
        if self.target != target {
            let draft = self.composer.read(cx).value().to_string();
            if !draft.is_empty() {
                self.drafts.insert(self.target, draft);
            }
            let next = self.drafts.remove(&target).unwrap_or_default();
            self.compose(next, window, cx);
        }
        self.target = target;
        self.nav.overlay = Overlay::None;
        self.nav.pinned = false;
        self.composer_hint(window, cx);
        self.focus = self
            .jobs
            .iter()
            .find(|j| j.target == target && !j.queued)
            .or_else(|| self.jobs.iter().find(|j| j.target == target))
            .map_or(self.store.members(&target)[0], |j| j.bot);
        self.editor = None;
        self.page = Page::Chat;
        self.notice = None;
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    pub(crate) fn set_agent_catalog(&mut self, catalog: AgentCatalog, cx: &mut Context<Self>) {
        self.catalog = catalog;
        cx.notify();
    }

    pub(crate) fn launch_spec(&self, id: u64) -> Result<LaunchSpec, String> {
        let Some(job) = self.jobs.iter().find(|j| j.id == id) else {
            return Err("Tarefa não encontrada.".into());
        };
        let p = &self.store.bots[job.bot].current.profile;
        let bot = &self.store.bots[job.bot];
        let raw_project = if p.projects.is_empty() {
            self.project.clone()
        } else {
            p.projects
                .iter()
                .find(|dir| dir.is_dir())
                .cloned()
                .ok_or_else(|| {
                    "Nenhuma pasta configurada em Projetos está disponível neste Mac.".to_owned()
                })?
        };
        let project = raw_project.canonicalize().unwrap_or(raw_project);
        let has_git = project.ancestors().any(|dir| dir.join(".git").exists());
        let isolate_worktree = job.case.is_none()
            && has_git
            && (job.force_worktree
                || matches!(
                    p.autonomy,
                    model::Autonomy::AskBeforeLeaving | model::Autonomy::Worktrees
                ));
        let slug_base = format!(
            "bot-{}-{}",
            crate::git::slug(&p.handle),
            crate::git::slug(&job.task)
        );
        let worktree_slug = slug_base.chars().take(40).collect::<String>();
        let resume_session = if matches!(job.target, Target::Direct(_))
            && !job.fresh
            && job.case.is_none()
            && job.revision == bot.current.number
        {
            bot.last_session
                .as_ref()
                .filter(|(sid, rev, cwd, isolated)| {
                    !sid.is_empty()
                        && *rev == bot.current.number
                        && *cwd == project
                        && *isolated == isolate_worktree
                })
                .map(|(sid, ..)| sid.clone())
        } else {
            None
        };
        Ok(LaunchSpec {
            model: p.model.clone(),
            effort: p.effort.clone(),
            project,
            isolate_worktree,
            force_worktree: job.force_worktree,
            worktree_slug,
            resume_session,
        })
    }

    fn resolve_agent<'a>(&'a self, agent: Option<&'a str>) -> Option<&'a str> {
        agent.or(self.catalog.default_agent.as_deref())
    }

    fn catalog_models(&self, agent: Option<&str>) -> Vec<SeenModel> {
        let Some(id) = self.resolve_agent(agent) else {
            return Vec::new();
        };
        let mut models = self.catalog.models.get(id).cloned().unwrap_or_default();
        if let Some(default) = self.catalog.default_models.get(id)
            && !models.iter().any(|m| m.id == *default)
        {
            models.insert(
                0,
                SeenModel {
                    id: default.clone(),
                    name: default.clone(),
                },
            );
        }
        models
    }

    fn catalog_efforts(&self, agent: Option<&str>) -> Vec<SeenModel> {
        if let Some(id) = self.resolve_agent(agent)
            && let Some(seen) = self.catalog.efforts.get(id)
            && !seen.is_empty()
        {
            return seen.clone();
        }
        [("low", "Baixo"), ("medium", "Médio"), ("high", "Alto")]
            .into_iter()
            .map(|(id, name)| SeenModel {
                id: id.into(),
                name: name.into(),
            })
            .collect()
    }

    fn model_label(&self, agent: Option<&str>, model: Option<&str>) -> String {
        let Some(id) = model else {
            return "Modelo padrão".into();
        };
        self.catalog_models(agent)
            .into_iter()
            .find(|m| m.id == id)
            .map_or_else(|| id.to_owned(), |m| m.name)
    }

    fn effort_label(&self, agent: Option<&str>, effort: Option<&str>) -> String {
        let Some(id) = effort else {
            return "Esforço padrão".into();
        };
        let name = self
            .catalog_efforts(agent)
            .into_iter()
            .find(|e| e.id.eq_ignore_ascii_case(id) || e.name.eq_ignore_ascii_case(id))
            .map_or_else(|| id.to_owned(), |e| e.name);
        format!("Esforço {name}")
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.store.reviews = self.jobs.iter().filter_map(Job::review).collect();
        self.store.save();
        self.watch_routines(cx);
        cx.emit(BotEvent::Updated);
        cx.notify();
    }

    fn warn(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        cx.notify();
    }

    fn mood(&self, bot: usize, cx: &App) -> Mood {
        let Some(b) = self.store.bots.get(bot) else {
            return Mood::Idle;
        };
        if b.paused {
            return Mood::Pause;
        }
        if self.jobs.iter().any(|j| j.bot == bot && j.needs_you(cx)) {
            return Mood::Ask;
        }
        if self
            .jobs
            .iter()
            .any(|j| j.bot == bot && !j.queued && !j.review && j.budget_pause.is_none())
        {
            return Mood::Work;
        }
        if bot == self.focus && self.page == Page::Interview {
            return Mood::Setup;
        }
        if bot == self.focus
            && self.page == Page::Chat
            && !self.composer.read(cx).value().is_empty()
        {
            return Mood::Listen;
        }
        match b
            .receipts
            .first()
            .filter(|r| chrono::Utc::now().timestamp_millis() - r.finished < 60000)
            .map(|r| r.outcome)
        {
            Some(model::Outcome::Completed | model::Outcome::Passed) => Mood::Done,
            Some(model::Outcome::Interrupted | model::Outcome::Failed) => Mood::Error,
            _ => Mood::Idle,
        }
    }

    /// A scripted state for screenshots (`WAI_SHOT_BOTS=room,tasks`): comma-separated steps,
    /// applied in order. `bot:N` opens the direct conversation with bot N (and focuses it); a V4
    /// screen id (`entrada`, `tripulacao`, `inicio`, `caixa`, `automacoes`…) opens that page for
    /// the focused bot; `room`, `inbox`, `overview`, `evals` and `scale` are older names; `tasks`,
    /// `tools` and `drawer` (the profile, below 786 px) open that overlay; `look` and `profile`
    /// open the focused bot's editor.
    #[cfg(feature = "demo")]
    pub(crate) fn demo(&mut self, spec: &str, window: &mut Window, cx: &mut Context<Self>) {
        for step in spec.split(',').map(str::trim) {
            match step {
                "room" => {
                    if let Some(g) = self.store.groups.iter().position(|g| !g.collection) {
                        self.select(Target::Group(g), window, cx);
                    }
                }
                "inbox" => self.go(Page::Inbox, cx),
                "overview" => self.go(Page::Overview, cx),
                "evals" => self.go(Page::Evals, cx),
                "scale" => self.go(Page::Scale, cx),
                // The V4 prototype's screen ids (`WAI-V4.html#<id>`).
                "entrada" => self.go(Page::Welcome, cx),
                "modelos" => self.go(Page::Templates, cx),
                "criar" => self.begin_hire(Some(0), window, cx),
                "entrevista" => self.start_interview(cx),
                "entrevista-fim" => self.skip_interview(cx),
                "tripulacao" => self.go(Page::Overview, cx),
                "inicio" => self.go(Page::Today, cx),
                "item" => self.first_item(window, cx),
                "conversas" => self.select(Target::Direct(self.focus), window, cx),
                "caixa" => {
                    self.needs.focus_mode = false;
                    self.go(Page::Inbox, cx)
                }
                "caixa-foco" => {
                    self.needs.focus_mode = true;
                    self.go(Page::Inbox, cx)
                }
                "automacoes" => self.go(Page::Automations, cx),
                "automacao" => self.go(Page::AutomationEdit, cx),
                "execucoes" => self.go(Page::Runs, cx),
                "atividade" => self.go(Page::Activity, cx),
                "memoria" => self.go(Page::Memory, cx),
                "ferramentas" => self.go(Page::Tools, cx),
                "ajustes" => self.go(Page::Settings, cx),
                "exportar" => self.go(Page::Transfer, cx),
                "estados" => self.go(Page::States, cx),
                "estados-fim" => self.states.scroll.set_offset(point(px(0.), px(-10000.))),
                // `estados:<bot>:<state>` picks the laboratory's bot and state (`estados:0:fail`).
                s if s.starts_with("estados:") => {
                    self.states.pick(&s[8..]);
                    self.go(Page::States, cx);
                }
                "equipe" => {
                    if let Some(g) = self.store.groups.iter().position(|g| !g.collection) {
                        self.select(Target::Group(g), window, cx);
                    }
                }
                // `bot:N` opens the direct conversation with bot N and focuses it.
                s if s.starts_with("bot:") => {
                    if let Some(i) = s[4..]
                        .parse::<usize>()
                        .ok()
                        .filter(|&i| i < self.store.bots.len())
                    {
                        self.select(Target::Direct(i), window, cx);
                    }
                }
                "tasks" => self.nav.overlay = Overlay::Tasks,
                "tools" => self.nav.overlay = Overlay::Tools,
                "drawer" => self.nav.overlay = Overlay::Inspector,
                "look" => self.profile(Some(self.focus), window, cx),
                "profile" => self.profile_details(Some(self.focus), window, cx),
                _ => {}
            }
        }
        cx.notify();
    }
}
