//! The wai account server (`services/wai-account`): its session routes as `Server`, and the
//! account operations wai runs on them (finish a sign-in, sign out, check the session), which
//! keep the credential store in step.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;
use wai_settings::Secrets;

use crate::crypto::Key;
use crate::http::{Client, Request, Response};
use crate::store::Stored;

pub const SESSION_ENDED: &str = "Your session ended. Sign in again.";

#[derive(Debug)]
pub enum Error {
    /// The server refused the session (`401`): missing, unknown or expired.
    SessionEnded,
    /// Any other unexpected HTTP status.
    Status(u16),
    /// No answer, an unreadable one, or the credential store refused.
    Other(anyhow::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::SessionEnded => f.write_str(SESSION_ENDED),
            Error::Status(status) => write!(f, "the wai server answered HTTP {status}"),
            Error::Other(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<anyhow::Error> for Error {
    fn from(error: anyhow::Error) -> Self {
        Error::Other(error)
    }
}

/// The account as the server returns it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Profile {
    pub id: i64,
    pub login: String,
    pub avatar_url: String,
}

#[derive(Deserialize)]
struct Created {
    session: String,
    account: Profile,
}

#[derive(Deserialize)]
struct KeyAnswer {
    key: String,
}

pub struct Server {
    client: Client,
    base: String,
}

impl Server {
    /// The server at `base` (`https://…`, no trailing slash).
    pub fn new(base: &str) -> Self {
        Self::at(base, Client::new())
    }

    pub fn at(base: &str, client: Client) -> Self {
        Self {
            client,
            base: base.to_string(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// `request` with `session`, expecting `want`; `401` ends the session.
    fn authed(&self, request: Request, session: &str, want: u16) -> Result<Response, Error> {
        let response = self.client.send(request.bearer(session))?;
        match response.status {
            status if status == want => Ok(response),
            401 => Err(Error::SessionEnded),
            status => Err(Error::Status(status)),
        }
    }

    /// Trades a GitHub token of wai's OAuth app for a wai session.
    pub fn create_session(&self, github_token: &str) -> Result<(String, Profile), Error> {
        let request = Request::post(&self.url("/v1/sessions"))
            .json(&json!({"github_token": github_token}))?;
        let response = self.client.send(request)?;
        if response.status != 201 {
            return Err(Error::Status(response.status));
        }
        let created: Created = response.json()?;
        Ok((created.session, created.account))
    }

    pub fn me(&self, session: &str) -> Result<Profile, Error> {
        Ok(self
            .authed(Request::get(&self.url("/v1/me")), session, 200)?
            .json()?)
    }

    pub fn key(&self, session: &str) -> Result<Key, Error> {
        let answer: KeyAnswer = self
            .authed(Request::get(&self.url("/v1/key")), session, 200)?
            .json()?;
        let key = STANDARD
            .decode(answer.key)
            .map_err(|e| anyhow::anyhow!("the key is not base64: {e}"))?;
        key.try_into()
            .map_err(|_| Error::Other(anyhow::anyhow!("the key is not 32 bytes")))
    }

    pub fn sign_out(&self, session: &str) -> Result<(), Error> {
        self.authed(
            Request::delete(&self.url("/v1/sessions/current")),
            session,
            204,
        )
        .map(drop)
    }

    pub fn delete_account(&self, session: &str) -> Result<(), Error> {
        self.authed(Request::delete(&self.url("/v1/account")), session, 204)
            .map(drop)
    }
}

/// After GitHub handed over `github_token`: a wai session and the account key, kept in the store.
pub fn finish(server: &Server, secrets: &Secrets, github_token: &str) -> Result<Stored, Error> {
    let stored = fetch(server, github_token)?;
    stored
        .save(secrets)
        .map_err(|e| Error::Other(anyhow::anyhow!(e)))?;
    Ok(stored)
}

/// The wai session and the account key for `github_token`, not stored yet (the network half of
/// [`finish`], for callers that store on another thread).
pub fn fetch(server: &Server, github_token: &str) -> Result<Stored, Error> {
    let (session, profile) = server.create_session(github_token)?;
    let key = server.key(&session)?;
    Ok(Stored {
        session,
        github_token: github_token.to_string(),
        key,
        login: profile.login,
        avatar_url: profile.avatar_url,
    })
}

/// Revokes the session on the server, then clears the store even when the server failed.
pub fn sign_out(server: &Server, secrets: &Secrets, stored: &Stored) -> Result<(), String> {
    // ponytail: a revoke that fails leaves the session to expire on the server (90 days unused).
    let _ = server.sign_out(&stored.session);
    Stored::clear(secrets)
}

/// The account as the server sees it now; a refused session clears the store
/// (`Error::SessionEnded`, shown as "Your session ended. Sign in again.").
pub fn check(server: &Server, secrets: &Secrets, stored: &Stored) -> Result<Profile, Error> {
    let checked = server.me(&stored.session);
    if let Err(Error::SessionEnded) = checked {
        // ponytail: a store that will not delete keeps stale entries; the next check ends again.
        let _ = Stored::clear(secrets);
    }
    checked
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::TcpListener;

    use super::*;
    use crate::fake::Fake;
    use crate::store::tests::stored;

    pub(crate) const KEY_B64: &str = "BQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQU=";

    /// The account server's answers for a sign-in as `octocat`.
    pub(crate) fn server_fake() -> Fake {
        Fake::start(|r| {
            match (r.method.as_str(), r.path.as_str()) {
            ("POST", "/v1/sessions") => (
                201,
                r#"{"session":"wai-session-new","account":{"id":7,"login":"octocat","avatar_url":"https://avatars.githubusercontent.com/u/1"}}"#.into(),
            ),
            ("GET", "/v1/key") if r.header("authorization") == Some("Bearer wai-session-new") => {
                (200, format!(r#"{{"key":"{KEY_B64}"}}"#))
            }
            _ => (404, String::new()),
        }
        })
    }

    pub(crate) fn server(fake: &Fake) -> Server {
        Server::at(&fake.url, Client::local_http())
    }

    #[test]
    fn finish_stores_session_and_key() {
        let fake = server_fake();
        let secrets = Secrets::memory();

        let done = finish(&server(&fake), &secrets, "gho_from_github").unwrap();

        let expected = Stored {
            session: "wai-session-new".into(),
            github_token: "gho_from_github".into(),
            key: [5; 32],
            login: "octocat".into(),
            avatar_url: "https://avatars.githubusercontent.com/u/1".into(),
        };
        assert_eq!(done, expected);
        assert_eq!(Stored::load(&secrets), Some(expected));

        let seen = fake.requests();
        let lines: Vec<_> = seen
            .iter()
            .map(|r| (r.method.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(lines, [("POST", "/v1/sessions"), ("GET", "/v1/key")]);
        assert_eq!(
            seen[0].json(),
            serde_json::json!({"github_token": "gho_from_github"})
        );
        assert_eq!(seen[0].header("authorization"), None);
        assert_eq!(
            seen[1].header("authorization"),
            Some("Bearer wai-session-new")
        );
    }

    #[test]
    fn sign_out_revokes_and_clears_store() {
        let config = tempfile::tempdir().unwrap();
        let settings = config.path().join("settings.toml");
        std::fs::write(&settings, "[appearance]\ntheme = \"dark\"\n").unwrap();
        let entries = ["session", "github", "key", "profile"];

        let fake = Fake::start(|r| match (r.method.as_str(), r.path.as_str()) {
            ("DELETE", "/v1/sessions/current") => (204, String::new()),
            _ => (404, String::new()),
        });
        let secrets = Secrets::memory();
        stored().save(&secrets).unwrap();
        sign_out(&server(&fake), &secrets, &stored()).unwrap();

        let seen = fake.requests();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("DELETE", "/v1/sessions/current")
        );
        assert_eq!(
            seen[0].header("authorization"),
            Some("Bearer wai-session-token-1")
        );
        assert_eq!(Stored::load(&secrets), None);
        for entry in entries {
            assert_eq!(secrets.get("account", entry), None, "{entry}");
        }
        assert_eq!(
            std::fs::read_to_string(&settings).unwrap(),
            "[appearance]\ntheme = \"dark\"\n"
        );

        // The server failing or unreachable still signs out locally.
        let failing = Fake::start(|_| (500, String::new()));
        let unreachable = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        for base in [failing.url.clone(), unreachable] {
            let secrets = Secrets::memory();
            stored().save(&secrets).unwrap();
            sign_out(
                &Server::at(&base, Client::local_http()),
                &secrets,
                &stored(),
            )
            .unwrap();
            for entry in entries {
                assert_eq!(secrets.get("account", entry), None, "{base} {entry}");
            }
        }
        assert_eq!(failing.requests().len(), 1);
    }

    #[test]
    fn server_401_signs_out_with_message() {
        let fake = Fake::start(|_| (401, "session required\n".into()));
        let secrets = Secrets::memory();
        stored().save(&secrets).unwrap();

        let ended = check(&server(&fake), &secrets, &stored()).unwrap_err();
        assert!(matches!(ended, Error::SessionEnded));
        assert_eq!(ended.to_string(), "Your session ended. Sign in again.");
        assert_eq!(Stored::load(&secrets), None);
        assert_eq!(secrets.get("account", "github"), None);
        let seen = fake.requests();
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("GET", "/v1/me")
        );
        assert_eq!(
            seen[0].header("authorization"),
            Some("Bearer wai-session-token-1")
        );

        // Every session route reads 401 the same way.
        let server = server(&fake);
        assert!(matches!(server.key("s"), Err(Error::SessionEnded)));
        assert!(matches!(server.sign_out("s"), Err(Error::SessionEnded)));
        assert!(matches!(
            server.delete_account("s"),
            Err(Error::SessionEnded)
        ));

        // A server error is not an ended session: the account stays.
        let down = Fake::start(|_| (503, String::new()));
        let secrets = Secrets::memory();
        stored().save(&secrets).unwrap();
        let failed = check(
            &Server::at(&down.url, Client::local_http()),
            &secrets,
            &stored(),
        );
        assert!(matches!(failed, Err(Error::Status(503))));
        assert_eq!(Stored::load(&secrets), Some(stored()));
    }

    #[test]
    fn me_and_delete_account_requests() {
        let fake = Fake::start(|r| match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/v1/me") => (
                200,
                r#"{"id":7,"login":"octocat","avatar_url":"https://a/1"}"#.into(),
            ),
            ("DELETE", "/v1/account") => (204, String::new()),
            _ => (404, String::new()),
        });
        let server = server(&fake);
        assert_eq!(
            server.me("s1").unwrap(),
            Profile {
                id: 7,
                login: "octocat".into(),
                avatar_url: "https://a/1".into()
            }
        );
        server.delete_account("s1").unwrap();
        let seen = fake.requests();
        let lines: Vec<_> = seen
            .iter()
            .map(|r| (r.method.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(lines, [("GET", "/v1/me"), ("DELETE", "/v1/account")]);
        assert!(
            seen.iter()
                .all(|r| r.header("authorization") == Some("Bearer s1"))
        );
    }
}
