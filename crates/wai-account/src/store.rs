//! The signed-in account in the OS credential store (service `wai`): `account/session`,
//! `account/github`, `account/key` and `account/profile`. Nothing of it goes to a file.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use wai_settings::Secrets;

use crate::crypto::Key;

const ENTRIES: &str = "account";
const SESSION: &str = "session";
const GITHUB: &str = "github";
const KEY: &str = "key";
const PROFILE: &str = "profile";

#[derive(Clone, PartialEq)]
pub struct Stored {
    /// The wai account server's session token.
    pub session: String,
    /// The GitHub token (scope `gist`).
    pub github_token: String,
    pub key: Key,
    pub login: String,
    pub avatar_url: String,
}

// Tokens and key stay out of logs and panics.
impl std::fmt::Debug for Stored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stored")
            .field("login", &self.login)
            .field("avatar_url", &self.avatar_url)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
struct Profile {
    login: String,
    avatar_url: String,
}

impl Stored {
    /// The account wai starts signed in with; `None` when any entry is missing or unreadable.
    pub fn load(secrets: &Secrets) -> Option<Stored> {
        let key = STANDARD.decode(secrets.get(ENTRIES, KEY)?).ok()?;
        let profile: Profile = serde_json::from_str(&secrets.get(ENTRIES, PROFILE)?).ok()?;
        Some(Stored {
            session: secrets.get(ENTRIES, SESSION)?,
            github_token: secrets.get(ENTRIES, GITHUB)?,
            key: key.try_into().ok()?,
            login: profile.login,
            avatar_url: profile.avatar_url,
        })
    }

    pub fn save(&self, secrets: &Secrets) -> Result<(), String> {
        let profile = Profile {
            login: self.login.clone(),
            avatar_url: self.avatar_url.clone(),
        };
        let profile = serde_json::to_string(&profile).map_err(|e| e.to_string())?;
        secrets.set(ENTRIES, KEY, &STANDARD.encode(self.key))?;
        secrets.set(ENTRIES, PROFILE, &profile)?;
        secrets.set(ENTRIES, GITHUB, &self.github_token)?;
        // Last: a stored session means every other entry is there.
        secrets.set(ENTRIES, SESSION, &self.session)
    }

    /// Removes every entry, attempting all even when one fails.
    pub fn clear(secrets: &Secrets) -> Result<(), String> {
        [SESSION, GITHUB, KEY, PROFILE]
            .into_iter()
            .map(|name| secrets.delete(ENTRIES, name))
            .fold(Ok(()), Result::and)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use super::*;

    pub(crate) fn stored() -> Stored {
        Stored {
            session: "wai-session-token-1".into(),
            github_token: "gho_github-token-1".into(),
            key: [9; 32],
            login: "octocat".into(),
            avatar_url: "https://avatars.githubusercontent.com/u/1".into(),
        }
    }

    /// Every file under `dir`, recursively, as bytes.
    pub(crate) fn files_under(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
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

    #[test]
    fn stored_session_loads_signed_in() {
        let secrets = Secrets::memory();
        assert_eq!(Stored::load(&secrets), None);

        stored().save(&secrets).unwrap();
        let loaded = Stored::load(&secrets).expect("signed in from the store");
        assert_eq!(loaded, stored());
        assert_eq!(
            secrets.get("account", "session").as_deref(),
            Some("wai-session-token-1")
        );
        assert_eq!(
            secrets.get("account", "github").as_deref(),
            Some("gho_github-token-1")
        );

        // Without a session there is no account to load.
        secrets.delete("account", "session").unwrap();
        assert_eq!(Stored::load(&secrets), None);
    }

    #[test]
    fn tokens_never_written_under_config() {
        let config = tempfile::tempdir().unwrap();
        std::fs::write(config.path().join("settings.toml"), "[appearance]\n").unwrap();
        let secrets = Secrets::memory();
        let fake = crate::api::tests::server_fake();

        // A full sign-in finish: the server's session and key, kept by wai.
        let server = crate::api::tests::server(&fake);
        let done = crate::api::finish(&server, &secrets, "gho_scan_me").unwrap();

        assert_eq!(Stored::load(&secrets).as_ref(), Some(&done));
        let files = files_under(config.path());
        assert!(!files.is_empty());
        for (path, bytes) in files {
            let text = String::from_utf8_lossy(&bytes);
            for token in [&done.session, &done.github_token] {
                assert!(
                    !text.contains(token.as_str()),
                    "{} holds a token",
                    path.display()
                );
            }
        }
    }
}
