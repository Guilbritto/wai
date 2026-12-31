//! The wai account in the app: the GitHub sign-in's steps, the stored account, the avatar. The
//! rules and words are `wai_account`'s; this runs them off the UI thread and keeps the result.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use gpui_kit::*;
use wai_account::api::{self, Server};
use wai_account::delete::{self, Accounts, Notice};
use wai_account::engine::{Engine, Now, Report, Sessions, Status};
use wai_account::extensions::Synced;
use wai_account::gist::{self, Gists};
use wai_account::http::{Client, Request};
use wai_account::signin::{self, Attempt, DeviceCode, Machine, Poll, State};
use wai_account::store::Stored;
use wai_account::view::{AccountView, account_view};

/// What the account does over the network; tests put a fake in.
pub trait Backend: Send + Sync {
    fn start(&self) -> anyhow::Result<DeviceCode>;
    fn poll(&self, code: &DeviceCode) -> anyhow::Result<Poll>;
    /// The wai session and key for a GitHub token.
    fn fetch(&self, github_token: &str) -> Result<Stored, api::Error>;
    fn sign_out(&self, session: &str);
    fn avatar(&self, url: &str) -> anyhow::Result<Vec<u8>>;
    /// The user's gists through their GitHub token.
    fn gists(&self, github_token: &str) -> Box<dyn Gists + Send>;
    fn sessions(&self) -> Box<dyn Sessions>;
    fn accounts(&self) -> Box<dyn Accounts + Send>;
}

/// GitHub and the wai account server this build points at.
pub struct Live;

impl Backend for Live {
    fn start(&self) -> anyhow::Result<DeviceCode> {
        signin::GitHub::new(wai_account::GITHUB_CLIENT_ID).start()
    }

    fn poll(&self, code: &DeviceCode) -> anyhow::Result<Poll> {
        signin::GitHub::new(wai_account::GITHUB_CLIENT_ID).poll(code)
    }

    fn fetch(&self, github_token: &str) -> Result<Stored, api::Error> {
        api::fetch(&Server::new(wai_account::ACCOUNT_URL), github_token)
    }

    fn sign_out(&self, session: &str) {
        // ponytail: a revoke that fails leaves the session to expire on the server.
        let _ = Server::new(wai_account::ACCOUNT_URL).sign_out(session);
    }

    fn avatar(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        let response = Client::new().send(Request::get(url))?;
        anyhow::ensure!(response.status == 200, "HTTP {}", response.status);
        Ok(response.body)
    }

    fn gists(&self, github_token: &str) -> Box<dyn Gists + Send> {
        Box::new(gist::GitHub::new(github_token))
    }

    fn sessions(&self) -> Box<dyn Sessions> {
        Box::new(Server::new(wai_account::ACCOUNT_URL))
    }

    fn accounts(&self) -> Box<dyn Accounts + Send> {
        Box::new(Server::new(wai_account::ACCOUNT_URL))
    }
}

pub enum AccountEvent {
    SignedIn,
    SignedOut,
    /// A sync step ended; `applied` are the extensions whose data it wrote.
    Synced {
        applied: Vec<String>,
    },
}

pub struct Account {
    pub(crate) backend: Arc<dyn Backend>,
    machine: Machine,
    stored: Option<Stored>,
    /// The attempt being polled, with its device code.
    attempt: Option<(Attempt, DeviceCode)>,
    avatar: Option<Arc<Image>>,
    /// The settings sync, while signed in on the wai that holds the instance lock.
    engine: Option<Arc<Mutex<Engine>>>,
    /// The engine's last report.
    report: Option<Report>,
    /// The extensions list the last download held (the Extensions page's offers).
    pub(crate) remote_extensions: Vec<Synced>,
    /// What the last account deletion left to say.
    notice: Option<Notice>,
    _delete_task: Option<Task<()>>,
    _task: Option<Task<()>>,
    _sync_task: Option<Task<()>>,
    _tick_task: Option<Task<()>>,
    _avatar_task: Option<Task<()>>,
}

impl EventEmitter<AccountEvent> for Account {}

impl Account {
    /// Signed in when the credential store holds an account (no request is made for that).
    pub fn new(backend: Arc<dyn Backend>, stored: Option<Stored>, cx: &mut Context<Self>) -> Self {
        let machine = match &stored {
            Some(s) => Machine::new(State::SignedIn {
                login: s.login.clone(),
                avatar_url: s.avatar_url.clone(),
            }),
            None => Machine::default(),
        };
        let mut this = Self {
            backend,
            machine,
            stored,
            attempt: None,
            avatar: None,
            engine: None,
            report: None,
            remote_extensions: Vec::new(),
            notice: None,
            _delete_task: None,
            _task: None,
            _sync_task: None,
            _tick_task: None,
            _avatar_task: None,
        };
        this.load_avatar(cx);
        this
    }

    pub fn avatar(&self) -> Option<Arc<Image>> {
        self.avatar.clone()
    }

    pub fn signed_in(&self) -> bool {
        self.stored.is_some()
    }

    pub fn remote_extensions(&self) -> &[Synced] {
        &self.remote_extensions
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Who is signed in.
    pub(crate) fn login(&self) -> Option<&str> {
        self.stored.as_ref().map(|stored| stored.login.as_str())
    }

    /// What Settings > Account shows.
    pub fn view(&self) -> AccountView {
        account_view(self.machine.state(), self.report.as_ref(), &local_time)
    }

    /// Starts the settings sync in `config`: the gist is read and newer items applied, off the
    /// UI thread. Signed out, nothing starts and nothing is sent.
    pub fn start_sync(&mut self, config: PathBuf, cx: &mut Context<Self>) {
        let Some(stored) = self.stored.clone() else {
            return;
        };
        let gists = self.backend.gists(&stored.github_token);
        let engine = Engine::new(&config, gists, self.backend.sessions(), Some(stored));
        self.report = Some(engine.report().clone());
        self.engine = Some(Arc::new(Mutex::new(engine)));
        self.run(Engine::on_open, cx);
    }

    /// A synced file changed here: uploaded after the debounce.
    pub fn local_change(&mut self, cx: &mut Context<Self>) {
        self.run(Engine::on_local_change, cx);
    }

    /// Runs `step` on the engine off the UI thread, then shows its report and waits for what is
    /// due next.
    fn run(&mut self, step: fn(&mut Engine, Now), cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let done = cx.background_spawn(async move {
            let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            step(&mut engine, Now::system());
            let remote = engine.remote_extensions().to_vec();
            (
                engine.report().clone(),
                engine.due(),
                remote,
                engine.take_applied(),
            )
        });
        self._sync_task = Some(cx.spawn(async move |this, cx| {
            let (report, due, remote, applied) = done.await;
            this.update(cx, |this, cx| this.ran(report, due, remote, applied, cx))
                .ok();
        }));
    }

    fn ran(
        &mut self,
        report: Report,
        due: Option<Instant>,
        remote: Vec<Synced>,
        applied: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.engine.is_none() {
            return;
        }
        if report.status == Status::SessionEnded {
            self.engine = None;
            self.report = None;
            self.stored = None;
            return self.signed_out(Some(api::SESSION_ENDED), cx);
        }
        self.report = Some(report);
        self.remote_extensions = remote;
        self._tick_task = due.map(|due| {
            let wait = due.saturating_duration_since(Instant::now());
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |this, cx| this.run(Engine::tick, cx)).ok();
            })
        });
        cx.emit(AccountEvent::Synced { applied });
        cx.notify();
    }

    /// Asks GitHub for a device code, then opens its page with the code on the clipboard.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.machine.state(), State::SignedOut { .. }) {
            return;
        }
        let backend = self.backend.clone();
        let started = cx.background_spawn(async move { backend.start() });
        self._task = Some(cx.spawn(async move |this, cx| {
            let started = started.await;
            this.update(cx, |this, cx| this.started(started, cx)).ok();
        }));
    }

    fn started(&mut self, started: anyhow::Result<DeviceCode>, cx: &mut Context<Self>) {
        match started {
            Ok(code) => {
                let attempt = self.machine.begin(&code, Instant::now());
                cx.open_url(&code.verification_uri);
                cx.write_to_clipboard(ClipboardItem::new_string(code.user_code.clone()));
                self.attempt = Some((attempt, code));
                self.schedule_poll(cx);
            }
            Err(e) => {
                let message = format!("Could not start the GitHub sign-in: {e:#}");
                self.machine = Machine::new(State::SignedOut {
                    message: Some(message),
                });
            }
        }
        cx.notify();
    }

    fn schedule_poll(&mut self, cx: &mut Context<Self>) {
        let (Some(next), Some((attempt, code))) = (self.machine.next_poll(), self.attempt.clone())
        else {
            return;
        };
        let wait = next.saturating_duration_since(Instant::now());
        let backend = self.backend.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let poll = cx.background_spawn(async move { backend.poll(&code) });
            let poll = poll.await;
            this.update(cx, |this, cx| this.polled(attempt, poll, cx))
                .ok();
        }));
    }

    fn polled(&mut self, attempt: Attempt, poll: anyhow::Result<Poll>, cx: &mut Context<Self>) {
        // No answer: asked again at the next interval, up to the deadline.
        let poll = poll.unwrap_or(Poll::Pending);
        match self.machine.on_poll(attempt, poll, Instant::now()) {
            Some(token) => self.finish(attempt, token, cx),
            None => self.schedule_poll(cx),
        }
        cx.notify();
    }

    fn finish(&mut self, attempt: Attempt, token: String, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let fetched = cx.background_spawn(async move { backend.fetch(&token) });
        self._task = Some(cx.spawn(async move |this, cx| {
            let fetched = fetched.await;
            this.update(cx, |this, cx| this.fetched(attempt, fetched, cx))
                .ok();
        }));
    }

    fn fetched(
        &mut self,
        attempt: Attempt,
        fetched: Result<Stored, api::Error>,
        cx: &mut Context<Self>,
    ) {
        // A cancelled or replaced attempt changes nothing.
        if self.attempt.as_ref().map(|(a, _)| *a) != Some(attempt) {
            return;
        }
        let saved = fetched.and_then(|stored| {
            let secrets = crate::ext_host::secrets(cx);
            (stored.save(secrets))
                .map_err(|e| api::Error::Other(anyhow::anyhow!(e)))
                .map(|()| stored)
        });
        match saved {
            Ok(stored) => self.signed_in_as(stored, cx),
            Err(e) => {
                self.attempt = None;
                self.machine = Machine::new(State::SignedOut {
                    message: Some(format!("Could not sign in to wai: {e}")),
                });
                cx.notify();
            }
        }
    }

    /// Signed in as `stored`, which the credential store already holds.
    pub(crate) fn signed_in_as(&mut self, stored: Stored, cx: &mut Context<Self>) {
        self.machine = Machine::new(State::SignedIn {
            login: stored.login.clone(),
            avatar_url: stored.avatar_url.clone(),
        });
        self.stored = Some(stored);
        self.notice = None;
        self.attempt = None;
        self._task = None;
        self.load_avatar(cx);
        cx.emit(AccountEvent::SignedIn);
        cx.notify();
    }

    /// Back to signed out; a later answer of that attempt is ignored.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.machine.cancel();
        self.attempt = None;
        self._task = None;
        cx.notify();
    }

    /// Revokes the session (off the UI thread) and clears the credential store; files stay.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.signed_out(None, cx);
        if let Some(stored) = self.stored.take() {
            let backend = self.backend.clone();
            cx.background_spawn(async move { backend.sign_out(&stored.session) })
                .detach();
        }
    }

    /// Signed out with `message`: the store holds no account any more.
    pub(crate) fn signed_out(&mut self, message: Option<&str>, cx: &mut Context<Self>) {
        let secrets = crate::ext_host::secrets(cx);
        if let Err(e) = Stored::clear(secrets) {
            eprintln!("wai: cannot clear the account from the credential store: {e}");
        }
        self.machine = Machine::new(State::SignedOut {
            message: message.map(str::to_string),
        });
        self.attempt = None;
        self.avatar = None;
        self.engine = None;
        self.report = None;
        self.remote_extensions.clear();
        self._task = None;
        self._sync_task = None;
        self._tick_task = None;
        cx.emit(AccountEvent::SignedOut);
        cx.notify();
    }

    /// Deletes the account on the server, then its gist (off the UI thread); the sync stops
    /// first so it cannot write the gist again. Signed out after, unless the server refused.
    pub fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(stored) = self.stored.clone() else {
            return;
        };
        if self._delete_task.is_some() {
            return;
        }
        self.notice = None;
        let (backend, engine) = (self.backend.clone(), self.engine.clone());
        let done = cx.background_spawn(async move {
            let mut engine =
                (engine.as_ref()).map(|e| e.lock().unwrap_or_else(PoisonError::into_inner));
            let gists = backend.gists(&stored.github_token);
            let deleted = delete::delete(&*backend.accounts(), &*gists, &stored);
            if deleted.is_ok()
                && let Some(engine) = engine.as_mut()
            {
                engine.stop();
            }
            deleted
        });
        self._delete_task = Some(cx.spawn(async move |this, cx| {
            let deleted = done.await;
            this.update(cx, |this, cx| this.deleted(deleted, cx)).ok();
        }));
    }

    fn deleted(&mut self, deleted: Result<Option<Notice>, Notice>, cx: &mut Context<Self>) {
        self._delete_task = None;
        match deleted {
            Ok(left) => {
                self.stored = None;
                self.signed_out(None, cx);
                self.notice = left;
            }
            Err(failed) => self.notice = Some(failed),
        }
        cx.notify();
    }

    pub fn open_privacy(&self, cx: &mut Context<Self>) {
        cx.open_url(&wai_account::privacy_url());
    }

    fn load_avatar(&mut self, cx: &mut Context<Self>) {
        let Some(url) = self.stored.as_ref().map(|s| s.avatar_url.clone()) else {
            return;
        };
        let backend = self.backend.clone();
        let bytes = cx.background_spawn(async move { backend.avatar(&url) });
        self._avatar_task = Some(cx.spawn(async move |this, cx| {
            let Ok(bytes) = bytes.await else { return };
            let format = if bytes.starts_with(b"\x89PNG") {
                ImageFormat::Png
            } else {
                ImageFormat::Jpeg
            };
            this.update(cx, |this, cx| {
                this.avatar = Some(Arc::new(Image::from_bytes(format, bytes)));
                cx.notify();
            })
            .ok();
        }));
    }
}

/// A unix-ms time as the user reads it: today's as a time, others with the date.
pub(crate) fn local_time(ms: i64) -> String {
    use chrono::TimeZone as _;
    let Some(at) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let today = chrono::Local::now().date_naive();
    if at.date_naive() == today {
        at.format("today at %H:%M").to_string()
    } else {
        at.format("%b %-d at %H:%M").to_string()
    }
}
