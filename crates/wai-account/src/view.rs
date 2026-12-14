//! What Settings > Account shows, from the sign-in state and the sync's report. wai's view only
//! draws this: every word and every button is decided here.

use crate::engine::{OFFLINE, PENDING, REVOKED, Report, SYNCED, Status};
use crate::signin::State;

pub const SIGNED_OUT: &str = "Not signed in";
pub const SIGNED_OUT_HINT: &str =
    "Sign in to keep your settings and extensions the same on every computer.";
pub const WAITING: &str = "Waiting for GitHub…";
pub const CODE_HINT: &str = "Enter this code on the GitHub page that opened. It is copied.";
pub const SYNCING: &str = "Syncing…";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SignIn,
    Privacy,
    Cancel,
    SignOut,
    Delete,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::SignIn => "Sign in with GitHub",
            Action::Privacy => "Privacy",
            Action::Cancel => "Cancel",
            Action::SignOut => "Sign out",
            Action::Delete => "Delete account",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Done,
    Warning,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
}

impl Line {
    fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    /// The login when signed in.
    pub title: String,
    pub avatar_url: Option<String>,
    /// The code GitHub asks for, while waiting.
    pub code: Option<String>,
    pub lines: Vec<Line>,
    pub actions: Vec<Action>,
}

/// The Account section for `state`; `sync` is the sync's report while signed in. `time` writes
/// a unix-ms time the way the user reads it.
pub fn account_view(
    state: &State,
    sync: Option<&Report>,
    time: &dyn Fn(i64) -> String,
) -> AccountView {
    match state {
        State::SignedOut { message } => {
            let mut lines = vec![Line::new(SIGNED_OUT_HINT, Tone::Plain)];
            lines.extend(message.iter().map(|m| Line::new(m, Tone::Warning)));
            AccountView {
                title: SIGNED_OUT.into(),
                avatar_url: None,
                code: None,
                lines,
                actions: vec![Action::SignIn, Action::Privacy],
            }
        }
        State::Pending { user_code, .. } => AccountView {
            title: WAITING.into(),
            avatar_url: None,
            code: Some(user_code.clone()),
            lines: vec![Line::new(CODE_HINT, Tone::Plain)],
            actions: vec![Action::Cancel],
        },
        State::SignedIn { login, avatar_url } => AccountView {
            title: login.clone(),
            avatar_url: Some(avatar_url.clone()),
            code: None,
            lines: sync.map(|r| sync_lines(r, time)).unwrap_or_default(),
            actions: vec![Action::SignOut, Action::Delete],
        },
    }
}

fn sync_lines(report: &Report, time: &dyn Fn(i64) -> String) -> Vec<Line> {
    let mut lines = Vec::new();
    let status = match report.status {
        Status::Idle => Line::new(SYNCING, Tone::Plain),
        Status::Synced => Line::new(SYNCED, Tone::Done),
        Status::Pending => Line::new(PENDING, Tone::Warning),
        Status::Revoked | Status::SessionEnded => Line::new(REVOKED, Tone::Failed),
    };
    lines.push(status);
    if let Some(at) = report.last_sync {
        lines.push(Line::new(format!("Last synced {}", time(at)), Tone::Plain));
    }
    if report.offline {
        lines.push(Line::new(OFFLINE, Tone::Warning));
    }
    lines.extend(report.notes.iter().map(|n| Line::new(n, Tone::Warning)));
    lines
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn time(ms: i64) -> String {
        format!("at {ms}")
    }

    fn texts(view: &AccountView) -> Vec<&str> {
        view.lines.iter().map(|l| l.text.as_str()).collect()
    }

    fn signed_in() -> State {
        State::SignedIn {
            login: "octocat".into(),
            avatar_url: "https://avatars.githubusercontent.com/u/1".into(),
        }
    }

    fn report(status: Status, last_sync: Option<i64>) -> Report {
        Report {
            status,
            last_sync,
            offline: false,
            notes: Vec::new(),
        }
    }

    #[test]
    fn signed_out_shows_sign_in_and_privacy() {
        let view = account_view(&State::SignedOut { message: None }, None, &time);
        assert_eq!(view.actions, [Action::SignIn, Action::Privacy]);
        let labels: Vec<_> = view.actions.iter().map(|a| a.label()).collect();
        assert_eq!(labels, ["Sign in with GitHub", "Privacy"]);
        assert_eq!(view.title, "Not signed in");
        assert_eq!(view.avatar_url, None);
        assert_eq!(view.code, None);

        // With why the last attempt ended.
        for message in [
            "Sign-in expired. Try again.",
            "GitHub sign-in was cancelled.",
            "Your session ended. Sign in again.",
        ] {
            let state = State::SignedOut {
                message: Some(message.into()),
            };
            let view = account_view(&state, None, &time);
            assert_eq!(view.actions, [Action::SignIn, Action::Privacy]);
            assert!(texts(&view).contains(&message), "{message}");
            assert_eq!(view.lines.last().unwrap().tone, Tone::Warning);
        }
    }

    #[test]
    fn pending_shows_code_and_cancel() {
        let state = State::Pending {
            user_code: "WDJB-MJHT".into(),
            verification_uri: "https://github.com/login/device".into(),
            deadline: Instant::now(),
        };
        let view = account_view(&state, None, &time);
        assert_eq!(view.title, "Waiting for GitHub…");
        assert_eq!(view.code.as_deref(), Some("WDJB-MJHT"));
        assert_eq!(view.actions, [Action::Cancel]);
        assert_eq!(Action::Cancel.label(), "Cancel");
    }

    #[test]
    fn signed_in_shows_last_sync_time() {
        let synced = report(Status::Synced, Some(1_700_000_000_000));
        let view = account_view(&signed_in(), Some(&synced), &time);
        assert_eq!(view.title, "octocat");
        assert_eq!(
            view.avatar_url.as_deref(),
            Some("https://avatars.githubusercontent.com/u/1")
        );
        assert_eq!(texts(&view), ["Synced", "Last synced at 1700000000000"]);
        assert_eq!(view.lines[0].tone, Tone::Done);

        // Pending keeps the last good time; the problems show under it.
        let mut pending = report(Status::Pending, Some(5));
        pending.offline = true;
        pending.notes = vec!["The synced settings could not be read.".into()];
        let view = account_view(&signed_in(), Some(&pending), &time);
        assert_eq!(
            texts(&view),
            [
                "Sync pending",
                "Last synced at 5",
                "Can't reach the wai server",
                "The synced settings could not be read."
            ]
        );

        // Before the first sync ends there is no time to show.
        let view = account_view(&signed_in(), Some(&report(Status::Idle, None)), &time);
        assert_eq!(texts(&view), ["Syncing…"]);
        let view = account_view(&signed_in(), Some(&report(Status::Revoked, None)), &time);
        assert_eq!(texts(&view), ["GitHub access was revoked. Sign in again."]);
        assert_eq!(view.lines[0].tone, Tone::Failed);
    }

    #[test]
    fn signed_in_shows_delete_account() {
        let view = account_view(&signed_in(), None, &time);
        assert_eq!(view.actions, [Action::SignOut, Action::Delete]);
        assert_eq!(Action::Delete.label(), "Delete account");
        assert_eq!(Action::SignOut.label(), "Sign out");
        // Never while signed out or waiting.
        let out = account_view(&State::SignedOut { message: None }, None, &time);
        assert!(!out.actions.contains(&Action::Delete));
    }
}
