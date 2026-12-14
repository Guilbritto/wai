//! Deleting the wai account: the server's record, key and sessions first, then the gist. What
//! the confirm dialog asks and what wai says after are decided here.

use crate::api::{self, Server};
use crate::gist::{self, Gists};
use crate::store::Stored;

pub const CONFIRM_TITLE: &str = "Delete your wai account?";
pub const CONFIRM_BODY: &str = "This removes it from the wai server and deletes your synced settings from GitHub. Files on this computer stay.";
pub const CONFIRM: &str = "Delete";
pub const CANCEL: &str = "Cancel";
pub const GIST_LEFT: &str = "Your account was deleted, but the synced copy on GitHub could not be removed. Delete the gist named wai-sync on GitHub.";
pub const OPEN_GISTS: &str = "Open your gists";

/// The account server's deletion (`DELETE /v1/account`).
pub trait Accounts {
    fn delete_account(&self, session: &str) -> Result<(), api::Error>;
}

impl Accounts for Server {
    fn delete_account(&self, session: &str) -> Result<(), api::Error> {
        Server::delete_account(self, session)
    }
}

/// What wai shows after a deletion that did not go all the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// The link's label and address.
    pub link: Option<(String, String)>,
}

/// The confirm dialog's whole question.
pub fn confirm_text() -> String {
    format!("{CONFIRM_TITLE} {CONFIRM_BODY}")
}

/// Where `login`'s gists are listed on GitHub.
pub fn gists_url(login: &str) -> String {
    format!("https://gist.github.com/{login}")
}

/// Deletes `stored`'s account on the server, then its gist. The account is gone (and wai signs
/// out) unless this fails: then nothing changed and the notice says why. `Ok(Some)` is a gist
/// left behind.
pub fn delete(
    server: &dyn Accounts,
    gists: &dyn Gists,
    stored: &Stored,
) -> Result<Option<Notice>, Notice> {
    if let Err(e) = server.delete_account(&stored.session) {
        return Err(Notice {
            text: format!("Could not delete your wai account: {e}"),
            link: None,
        });
    }
    let removed = gists
        .find()
        .and_then(|found| found.map_or(Ok(()), |gist| gists.delete(&gist.id)));
    // A gist gone meanwhile is deleted too.
    Ok(removed
        .err()
        .filter(|e| *e != gist::Error::Missing)
        .map(|_| Notice {
            text: GIST_LEFT.into(),
            link: Some((OPEN_GISTS.into(), gists_url(&stored.login))),
        }))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::engine::tests::FakeGists;
    use crate::gist::Gist;

    #[derive(Clone, Default)]
    struct FakeAccounts {
        calls: Arc<Mutex<Vec<String>>>,
        fail: bool,
    }

    impl Accounts for FakeAccounts {
        fn delete_account(&self, session: &str) -> Result<(), api::Error> {
            self.calls.lock().unwrap().push(format!("delete {session}"));
            match self.fail {
                true => Err(api::Error::Status(500)),
                false => Ok(()),
            }
        }
    }

    fn stored() -> Stored {
        Stored {
            session: "s1".into(),
            github_token: "t".into(),
            key: [7; 32],
            login: "octocat".into(),
            avatar_url: "https://avatars.example/u/1".into(),
        }
    }

    fn with_gist(gists: &FakeGists) {
        gists.with().gist = Some(Gist {
            id: "w1".into(),
            files: Default::default(),
        });
    }

    #[test]
    fn delete_confirm_text() {
        assert_eq!(
            confirm_text(),
            "Delete your wai account? This removes it from the wai server and deletes your synced settings from GitHub. Files on this computer stay."
        );
        assert_eq!(CONFIRM, "Delete");
        assert_eq!(CANCEL, "Cancel");
    }

    #[test]
    fn delete_removes_server_account_then_gist() {
        let server = FakeAccounts::default();
        let gists = FakeGists::default();
        with_gist(&gists);
        assert_eq!(delete(&server, &gists, &stored()), Ok(None));
        assert_eq!(*server.calls.lock().unwrap(), ["delete s1"]);
        assert_eq!(gists.calls(), ["find", "delete w1"]);
        assert_eq!(gists.with().gist, None);

        // No gist to delete is a full deletion too.
        let gists = FakeGists::default();
        assert_eq!(delete(&server, &gists, &stored()), Ok(None));
        assert_eq!(gists.calls(), ["find"]);

        // The server refused: GitHub is not touched and the account stays.
        let refusing = FakeAccounts {
            fail: true,
            ..Default::default()
        };
        let gists = FakeGists::default();
        with_gist(&gists);
        let failed = delete(&refusing, &gists, &stored()).unwrap_err();
        assert!(failed.text.starts_with("Could not delete your wai account"));
        assert_eq!(failed.link, None);
        assert!(gists.calls().is_empty());
    }

    #[test]
    fn gist_delete_failure_shows_manual_message() {
        let left = Some(Notice {
            text: "Your account was deleted, but the synced copy on GitHub could not be removed. Delete the gist named wai-sync on GitHub.".into(),
            link: Some(("Open your gists".into(), "https://gist.github.com/octocat".into())),
        });
        for error in [
            gist::Error::Retry("rate limited".into()),
            gist::Error::Revoked,
        ] {
            let server = FakeAccounts::default();
            let gists = FakeGists::default();
            with_gist(&gists);
            gists.with().errors = vec![error];
            // The find fails.
            assert_eq!(delete(&server, &gists, &stored()), Ok(left.clone()));
            assert_eq!(*server.calls.lock().unwrap(), ["delete s1"]);
        }
        // The find works, the delete fails.
        let server = FakeAccounts::default();
        let gists = FakeGists::default();
        with_gist(&gists);
        let failing = FailingDelete(gists.clone());
        assert_eq!(delete(&server, &failing, &stored()), Ok(left));
        assert_eq!(gists.calls(), ["find"]);
    }

    /// Finds through `FakeGists`, then cannot delete.
    struct FailingDelete(FakeGists);

    impl Gists for FailingDelete {
        fn find(&self) -> Result<Option<Gist>, gist::Error> {
            self.0.find()
        }

        fn create(
            &self,
            files: &std::collections::BTreeMap<String, String>,
            public: bool,
        ) -> Result<Gist, gist::Error> {
            self.0.create(files, public)
        }

        fn update(
            &self,
            id: &str,
            files: &std::collections::BTreeMap<String, Option<String>>,
        ) -> Result<(), gist::Error> {
            self.0.update(id, files)
        }

        fn delete(&self, _: &str) -> Result<(), gist::Error> {
            Err(gist::Error::Retry("HTTP 403".into()))
        }
    }
}
