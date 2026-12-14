//! GitHub device-flow sign-in: `GitHub` makes the two requests, `Machine` holds the state the
//! Account section shows. Time comes in as `now`, so the 10-minute deadline and the polling
//! interval are tested without waiting.

use std::time::{Duration, Instant};

use anyhow::bail;
use serde::Deserialize;
use serde_json::json;

use crate::http::{Client, Request};

pub const GITHUB_URL: &str = "https://github.com";
pub const EXPIRED: &str = "Sign-in expired. Try again.";
pub const DENIED: &str = "GitHub sign-in was cancelled.";
/// Wai asks for nothing but gists.
const SCOPE: &str = "gist";
const DEADLINE: Duration = Duration::from_secs(10 * 60);
/// GitHub's `slow_down` asks for 5 more seconds between polls.
const SLOW_DOWN: Duration = Duration::from_secs(5);

/// GitHub's OAuth endpoints for wai's OAuth app.
pub struct GitHub {
    client: Client,
    base: String,
    client_id: String,
}

#[derive(Clone, Deserialize)]
pub struct DeviceCode {
    device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    /// Seconds between polls.
    pub interval: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Poll {
    Pending,
    SlowDown,
    Token(String),
    Expired,
    Denied,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    error: Option<String>,
}

impl GitHub {
    pub fn new(client_id: &str) -> Self {
        Self::at(GITHUB_URL, Client::new(), client_id)
    }

    /// GitHub at `base` (no trailing slash) through `client`: tests point it at a fake.
    pub fn at(base: &str, client: Client, client_id: &str) -> Self {
        Self {
            client,
            base: base.to_string(),
            client_id: client_id.to_string(),
        }
    }

    pub fn start(&self) -> anyhow::Result<DeviceCode> {
        let request = Request::post(&format!("{}/login/device/code", self.base))
            .accept("application/json")
            .json(&json!({"client_id": self.client_id, "scope": SCOPE}))?;
        let response = self.client.send(request)?;
        if response.status != 200 {
            bail!("GitHub answered HTTP {}", response.status);
        }
        response.json()
    }

    pub fn poll(&self, code: &DeviceCode) -> anyhow::Result<Poll> {
        let request = Request::post(&format!("{}/login/oauth/access_token", self.base))
            .accept("application/json")
            .json(&json!({
                "client_id": self.client_id,
                "device_code": code.device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
            }))?;
        let response = self.client.send(request)?;
        if response.status != 200 {
            bail!("GitHub answered HTTP {}", response.status);
        }
        let answer: TokenAnswer = response.json()?;
        Ok(match (answer.access_token, answer.error.as_deref()) {
            (Some(token), _) => Poll::Token(token),
            (None, Some("authorization_pending")) => Poll::Pending,
            (None, Some("slow_down")) => Poll::SlowDown,
            (None, Some("expired_token")) => Poll::Expired,
            (None, Some("access_denied")) => Poll::Denied,
            (None, error) => bail!(
                "GitHub refused the sign-in: {}",
                error.unwrap_or("no token")
            ),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    SignedOut {
        message: Option<String>,
    },
    Pending {
        user_code: String,
        verification_uri: String,
        deadline: Instant,
    },
    SignedIn {
        login: String,
        avatar_url: String,
    },
}

/// One sign-in attempt; results of an attempt that is no longer current are ignored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attempt(u64);

pub struct Machine {
    state: State,
    attempt: u64,
    interval: Duration,
    next_poll: Option<Instant>,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new(State::SignedOut { message: None })
    }
}

impl Machine {
    pub fn new(state: State) -> Self {
        Self {
            state,
            attempt: 0,
            interval: Duration::ZERO,
            next_poll: None,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Pending on `code` from `now`, with a 10-minute deadline.
    pub fn begin(&mut self, code: &DeviceCode, now: Instant) -> Attempt {
        self.attempt += 1;
        self.interval = Duration::from_secs(code.interval);
        self.next_poll = Some(now + self.interval);
        self.state = State::Pending {
            user_code: code.user_code.clone(),
            verification_uri: code.verification_uri.clone(),
            deadline: now + DEADLINE,
        };
        Attempt(self.attempt)
    }

    /// When to poll GitHub next; `None` unless waiting on GitHub.
    pub fn next_poll(&self) -> Option<Instant> {
        self.next_poll.filter(|_| self.pending())
    }

    fn pending(&self) -> bool {
        matches!(self.state, State::Pending { .. })
    }

    fn current(&self, attempt: Attempt) -> bool {
        attempt.0 == self.attempt && self.pending()
    }

    fn sign_out(&mut self, message: Option<&str>) {
        self.next_poll = None;
        self.state = State::SignedOut {
            message: message.map(str::to_string),
        };
    }

    /// Expires a pending sign-in past its deadline.
    pub fn tick(&mut self, now: Instant) {
        if let State::Pending { deadline, .. } = self.state
            && now >= deadline
        {
            self.sign_out(Some(EXPIRED));
        }
    }

    /// Applies a poll's result; returns the GitHub token to finish the sign-in with.
    pub fn on_poll(&mut self, attempt: Attempt, poll: Poll, now: Instant) -> Option<String> {
        self.tick(now);
        if !self.current(attempt) {
            return None;
        }
        match poll {
            Poll::Pending => self.next_poll = Some(now + self.interval),
            Poll::SlowDown => {
                self.interval += SLOW_DOWN;
                self.next_poll = Some(now + self.interval);
            }
            Poll::Expired => self.sign_out(Some(EXPIRED)),
            Poll::Denied => self.sign_out(Some(DENIED)),
            Poll::Token(token) => {
                self.next_poll = None;
                return Some(token);
            }
        }
        None
    }

    /// The account server took the token: signed in as `login`.
    pub fn finish(&mut self, attempt: Attempt, login: &str, avatar_url: &str) {
        if self.current(attempt) {
            self.next_poll = None;
            self.state = State::SignedIn {
                login: login.to_string(),
                avatar_url: avatar_url.to_string(),
            };
        }
    }

    pub fn cancel(&mut self) {
        if self.pending() {
            self.attempt += 1;
            self.sign_out(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::fake::Fake;

    const DEVICE: &str = r#"{"device_code":"dev-123","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;

    fn github(fake: &Fake) -> GitHub {
        GitHub::at(&fake.url, Client::local_http(), "wai-client-id")
    }

    fn code() -> DeviceCode {
        serde_json::from_str(DEVICE).unwrap()
    }

    #[test]
    fn start_requests_gist_scope_and_returns_device_page() {
        let fake = Fake::start(|_| (200, DEVICE.into()));
        let code = github(&fake).start().unwrap();

        let seen = fake.requests();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/login/device/code")
        );
        assert_eq!(seen[0].header("accept"), Some("application/json"));
        assert_eq!(
            seen[0].json(),
            serde_json::json!({"client_id": "wai-client-id", "scope": "gist"})
        );

        let now = Instant::now();
        let mut machine = Machine::default();
        machine.begin(&code, now);
        assert_eq!(
            machine.state(),
            &State::Pending {
                user_code: "WDJB-MJHT".into(),
                verification_uri: "https://github.com/login/device".into(),
                deadline: now + Duration::from_secs(600),
            }
        );
        assert_eq!(machine.next_poll(), Some(now + Duration::from_secs(5)));
    }

    #[test]
    fn authorized_poll_signs_in() {
        let fake = Fake::start(|_| {
            (
                200,
                r#"{"access_token":"gho_abc","token_type":"bearer","scope":"gist"}"#.into(),
            )
        });
        let poll = github(&fake).poll(&code()).unwrap();
        assert_eq!(poll, Poll::Token("gho_abc".into()));
        let seen = fake.requests();
        assert_eq!(seen[0].path, "/login/oauth/access_token");
        let body: Value = seen[0].json();
        assert_eq!(body["client_id"], "wai-client-id");
        assert_eq!(body["device_code"], "dev-123");
        assert_eq!(
            body["grant_type"],
            "urn:ietf:params:oauth:grant-type:device_code"
        );

        let now = Instant::now();
        let mut machine = Machine::default();
        let attempt = machine.begin(&code(), now);
        let token = machine.on_poll(attempt, poll, now + Duration::from_secs(5));
        assert_eq!(token.as_deref(), Some("gho_abc"));
        assert_eq!(machine.next_poll(), None);

        machine.finish(
            attempt,
            "octocat",
            "https://avatars.githubusercontent.com/u/1",
        );
        assert_eq!(
            machine.state(),
            &State::SignedIn {
                login: "octocat".into(),
                avatar_url: "https://avatars.githubusercontent.com/u/1".into(),
            }
        );
    }

    #[test]
    fn pending_after_ten_minutes_expires_with_message() {
        let fake = Fake::start(|_| (200, r#"{"error":"authorization_pending"}"#.into()));
        let pending = github(&fake).poll(&code()).unwrap();
        assert_eq!(pending, Poll::Pending);

        let now = Instant::now();
        let mut machine = Machine::default();
        let attempt = machine.begin(&code(), now);
        let almost = now + Duration::from_secs(599);
        assert_eq!(machine.on_poll(attempt, pending.clone(), almost), None);
        assert!(matches!(machine.state(), State::Pending { .. }));
        assert_eq!(machine.next_poll(), Some(almost + Duration::from_secs(5)));

        machine.tick(now + Duration::from_secs(600));
        let expired = State::SignedOut {
            message: Some("Sign-in expired. Try again.".into()),
        };
        assert_eq!(machine.state(), &expired);
        assert_eq!(machine.next_poll(), None);

        // A poll answered after the deadline also expires, and so does GitHub's own expiry.
        let attempt = machine.begin(&code(), now);
        machine.on_poll(attempt, pending, now + Duration::from_secs(601));
        assert_eq!(machine.state(), &expired);
        let attempt = machine.begin(&code(), now);
        machine.on_poll(attempt, Poll::Expired, now + Duration::from_secs(10));
        assert_eq!(machine.state(), &expired);
    }

    #[test]
    fn cancel_ignores_later_completion() {
        let now = Instant::now();
        let mut machine = Machine::default();
        let attempt = machine.begin(&code(), now);
        machine.cancel();
        let signed_out = State::SignedOut { message: None };
        assert_eq!(machine.state(), &signed_out);
        assert_eq!(machine.next_poll(), None);

        // The cancelled attempt's token and its finish change nothing.
        let later = now + Duration::from_secs(5);
        assert_eq!(
            machine.on_poll(attempt, Poll::Token("gho_late".into()), later),
            None
        );
        machine.finish(attempt, "octocat", "a");
        assert_eq!(machine.state(), &signed_out);

        // Nor do they touch a new attempt.
        let fresh = machine.begin(&code(), later);
        assert_eq!(
            machine.on_poll(attempt, Poll::Token("gho_late".into()), later),
            None
        );
        machine.finish(attempt, "octocat", "a");
        assert!(matches!(machine.state(), State::Pending { .. }));
        // Cancelling after the token came, while the server finishes, still wins.
        assert!(
            machine
                .on_poll(fresh, Poll::Token("gho_new".into()), later)
                .is_some()
        );
        machine.cancel();
        machine.finish(fresh, "octocat", "a");
        assert_eq!(machine.state(), &signed_out);
    }

    #[test]
    fn access_denied_shows_cancelled_message() {
        let fake = Fake::start(|_| (200, r#"{"error":"access_denied"}"#.into()));
        let denied = github(&fake).poll(&code()).unwrap();
        assert_eq!(denied, Poll::Denied);

        let now = Instant::now();
        let mut machine = Machine::default();
        let attempt = machine.begin(&code(), now);
        assert_eq!(
            machine.on_poll(attempt, denied, now + Duration::from_secs(5)),
            None
        );
        assert_eq!(
            machine.state(),
            &State::SignedOut {
                message: Some("GitHub sign-in was cancelled.".into())
            }
        );
    }

    #[test]
    fn slow_down_adds_five_seconds() {
        let fake = Fake::start(|_| (200, r#"{"error":"slow_down","interval":10}"#.into()));
        let slow = github(&fake).poll(&code()).unwrap();
        assert_eq!(slow, Poll::SlowDown);

        let now = Instant::now();
        let mut machine = Machine::default();
        let attempt = machine.begin(&code(), now);
        let first = now + Duration::from_secs(5);
        machine.on_poll(attempt, slow.clone(), first);
        assert_eq!(machine.next_poll(), Some(first + Duration::from_secs(10)));
        let second = first + Duration::from_secs(10);
        machine.on_poll(attempt, slow, second);
        assert_eq!(machine.next_poll(), Some(second + Duration::from_secs(15)));
        // The slower pace stays for later pending answers.
        let third = second + Duration::from_secs(15);
        machine.on_poll(attempt, Poll::Pending, third);
        assert_eq!(machine.next_poll(), Some(third + Duration::from_secs(15)));
    }
}
