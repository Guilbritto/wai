//! The wai account in the app: the GitHub sign-in's steps, the stored account, the avatar. The
//! rules and words are `wai_account`'s; this runs them off the UI thread and keeps the result.

use std::sync::Arc;
use std::time::Instant;

use gpui_kit::*;
use wai_account::api::{self, Server};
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
}

pub enum AccountEvent {
    SignedIn,
    SignedOut,
}

pub struct Account {
    pub(crate) backend: Arc<dyn Backend>,
    machine: Machine,
    stored: Option<Stored>,
    /// The attempt being polled, with its device code.
    attempt: Option<(Attempt, DeviceCode)>,
    avatar: Option<Arc<Image>>,
    _task: Option<Task<()>>,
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
            _task: None,
            _avatar_task: None,
        };
        this.load_avatar(cx);
        this
    }

    pub fn avatar(&self) -> Option<Arc<Image>> {
        self.avatar.clone()
    }

    /// What Settings > Account shows.
    pub fn view(&self) -> AccountView {
        account_view(self.machine.state(), None, &local_time)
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
        if !matches!(self.machine.state(), State::Pending { .. }) {
            return;
        }
        let saved = fetched.and_then(|stored| {
            let secrets = crate::ext_host::secrets(cx);
            (stored
                .save(secrets)
                .map_err(|e| api::Error::Other(anyhow::anyhow!(e))))
            .map(|()| stored)
        });
        match saved {
            Ok(stored) => {
                self.machine
                    .finish(attempt, &stored.login, &stored.avatar_url);
                self.stored = Some(stored);
                self.attempt = None;
                self.load_avatar(cx);
                cx.emit(AccountEvent::SignedIn);
            }
            Err(e) => {
                self.machine = Machine::new(State::SignedOut {
                    message: Some(format!("Could not sign in to wai: {e}")),
                });
            }
        }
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
        self._task = None;
        cx.emit(AccountEvent::SignedOut);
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
