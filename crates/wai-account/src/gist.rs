//! The secret gist `wai-sync` in the user's GitHub account, through GitHub's REST API with the
//! user's token (scope `gist`).

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::{Client, Request, Response};

/// The description that marks wai's gist among the user's.
pub const DESCRIPTION: &str = "wai-sync";

const API: &str = "https://api.github.com";
const PER_PAGE: usize = 100;
/// Every synced file in one answer: settings, the list and each extension's sealed data.
const MAX_BODY: usize = 16 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Error {
    /// GitHub refused the token (`401`): access was revoked.
    Revoked,
    /// The gist is gone (`404`).
    Missing,
    /// Rate limit, `403`, another status or no answer: try again later.
    Retry(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Revoked => f.write_str("GitHub refused the token"),
            Error::Missing => f.write_str("the wai-sync gist is gone"),
            Error::Retry(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// A gist's id and its files' contents by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Gist {
    pub id: String,
    pub files: BTreeMap<String, String>,
}

pub trait Gists {
    /// wai's gist with its files, or `None` when the account has none.
    fn find(&self) -> Result<Option<Gist>, Error>;
    /// A new gist `wai-sync` holding `files`; secret unless `public`.
    fn create(&self, files: &BTreeMap<String, String>, public: bool) -> Result<Gist, Error>;
    /// Writes each `Some` file and deletes each `None` one; other files stay.
    fn update(&self, id: &str, files: &BTreeMap<String, Option<String>>) -> Result<(), Error>;
    fn delete(&self, id: &str) -> Result<(), Error>;
}

pub struct GitHub {
    client: Client,
    base: String,
    token: String,
}

impl GitHub {
    pub fn new(token: &str) -> Self {
        Self::at(API, Client::new(), token)
    }

    /// GitHub's REST API at `base` (no trailing slash).
    pub fn at(base: &str, client: Client, token: &str) -> Self {
        Self {
            client: client.with_limit(MAX_BODY),
            base: base.to_string(),
            token: token.to_string(),
        }
    }

    fn send(&self, request: Request, want: u16) -> Result<Response, Error> {
        let request = request
            .accept("application/vnd.github+json")
            .bearer(&self.token);
        let response = self
            .client
            .send(request)
            .map_err(|e| Error::Retry(format!("{e:#}")))?;
        match response.status {
            status if status == want => Ok(response),
            401 => Err(Error::Revoked),
            404 => Err(Error::Missing),
            status => Err(Error::Retry(format!("GitHub answered HTTP {status}"))),
        }
    }

    fn json<T: for<'de> Deserialize<'de>>(response: &Response) -> Result<T, Error> {
        response
            .json()
            .map_err(|e| Error::Retry(format!("unreadable answer from GitHub: {e:#}")))
    }

    fn with_body(request: Request, body: &Value) -> Result<Request, Error> {
        request
            .json(body)
            .map_err(|e| Error::Retry(format!("{e:#}")))
    }

    fn get(&self, id: &str) -> Result<Gist, Error> {
        let response = self.send(Request::get(&format!("{}/gists/{id}", self.base)), 200)?;
        self.gist(Self::json(&response)?)
    }

    /// The gist with each file's whole content: GitHub's API cuts a file's `content` at 1 MB and
    /// marks it `truncated`; its `raw_url` serves all of it.
    fn gist(&self, full: Full) -> Result<Gist, Error> {
        let mut files = BTreeMap::new();
        for (name, file) in full.files {
            let content = match file.raw_url {
                Some(url) if file.truncated => {
                    let response = self.send(Request::get(&url), 200)?;
                    String::from_utf8(response.body).map_err(|_| {
                        Error::Retry(format!("{name} in the gist is not UTF-8 text"))
                    })?
                }
                _ => file.content,
            };
            files.insert(name, content);
        }
        Ok(Gist { id: full.id, files })
    }
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct Full {
    id: String,
    files: BTreeMap<String, FullFile>,
}

#[derive(Deserialize)]
struct FullFile {
    #[serde(default)]
    content: String,
    #[serde(default)]
    truncated: bool,
    raw_url: Option<String>,
}

impl Gists for GitHub {
    fn find(&self) -> Result<Option<Gist>, Error> {
        for page in 1.. {
            let url = format!("{}/gists?per_page={PER_PAGE}&page={page}", self.base);
            let listed: Vec<Listed> = Self::json(&self.send(Request::get(&url), 200)?)?;
            if let Some(found) = listed
                .iter()
                .find(|g| g.description.as_deref() == Some(DESCRIPTION))
            {
                // The list leaves the contents out.
                return self.get(&found.id).map(Some);
            }
            if listed.len() < PER_PAGE {
                break;
            }
        }
        Ok(None)
    }

    fn create(&self, files: &BTreeMap<String, String>, public: bool) -> Result<Gist, Error> {
        let files: BTreeMap<_, _> = (files.iter())
            .map(|(name, content)| (name, json!({"content": content})))
            .collect();
        let body = json!({"description": DESCRIPTION, "public": public, "files": files});
        let request = Self::with_body(Request::post(&format!("{}/gists", self.base)), &body)?;
        self.gist(Self::json(&self.send(request, 201)?)?)
    }

    fn update(&self, id: &str, files: &BTreeMap<String, Option<String>>) -> Result<(), Error> {
        let files: BTreeMap<_, _> = (files.iter())
            .map(|(name, content)| {
                let file = content.as_ref().map(|c| json!({"content": c}));
                (name, file.unwrap_or(Value::Null))
            })
            .collect();
        let url = format!("{}/gists/{id}", self.base);
        let request = Self::with_body(Request::patch(&url), &json!({"files": files}))?;
        self.send(request, 200).map(drop)
    }

    fn delete(&self, id: &str) -> Result<(), Error> {
        let url = format!("{}/gists/{id}", self.base);
        self.send(Request::delete(&url), 204).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use serde_json::json;

    use super::*;
    use crate::fake::{Fake, Recorded};

    fn github(fake: &Fake) -> GitHub {
        GitHub::at(&fake.url, Client::local_http(), "gho_token")
    }

    fn listed(from: usize, count: usize) -> Vec<Value> {
        (from..from + count)
            .map(|n| json!({"id": format!("g{n}"), "description": format!("notes {n}"), "files": {}}))
            .collect()
    }

    fn github_headers(r: &Recorded) {
        assert_eq!(r.header("authorization"), Some("Bearer gho_token"));
        assert_eq!(r.header("accept"), Some("application/vnd.github+json"));
    }

    #[test]
    fn find_pages_through_the_list_and_reads_the_wai_gist() {
        let fake = Fake::start(|r| match r.path.as_str() {
            "/gists?per_page=100&page=1" => (200, json!(listed(0, 100)).to_string()),
            "/gists?per_page=100&page=2" => {
                let mut page = listed(100, 3);
                page.push(json!({"id": "w1", "description": "wai-sync", "files": {}}));
                (200, json!(page).to_string())
            }
            "/gists/w1" => (
                200,
                json!({"id": "w1", "description": "wai-sync", "files": {
                    "manifest.json": {"filename": "manifest.json", "content": "{\"version\":1}"},
                    "settings.toml": {"filename": "settings.toml", "content": "[appearance]\n"}
                }})
                .to_string(),
            ),
            _ => (500, String::new()),
        });

        let found = github(&fake).find().unwrap().unwrap();
        assert_eq!(found.id, "w1");
        assert_eq!(
            found.files,
            BTreeMap::from([
                ("manifest.json".to_string(), "{\"version\":1}".to_string()),
                ("settings.toml".to_string(), "[appearance]\n".to_string()),
            ])
        );
        let seen = fake.requests();
        let lines: Vec<_> = seen
            .iter()
            .map(|r| (r.method.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("GET", "/gists?per_page=100&page=1"),
                ("GET", "/gists?per_page=100&page=2"),
                ("GET", "/gists/w1"),
            ]
        );
        seen.iter().for_each(github_headers);
    }

    #[test]
    fn truncated_file_is_read_from_raw_url() {
        // Past GitHub's 1 MB cut: the API's `content` holds only the start.
        let whole = "x".repeat(1024 * 1024 + 300);
        let served = whole.clone();
        let fake = Fake::start(move |r| match r.path.as_str() {
            "/gists?per_page=100&page=1" => (
                200,
                json!([{"id": "w1", "description": "wai-sync", "files": {}}]).to_string(),
            ),
            "/gists/w1" => {
                let raw = format!(
                    "{}/raw/w1/ext.wai-notes.bin",
                    r.header("host")
                        .map_or(String::new(), |h| format!("http://{h}"))
                );
                (
                    200,
                    json!({"id": "w1", "files": {
                        "ext.wai-notes.bin": {"content": &served[..1024 * 1024], "truncated": true, "raw_url": raw},
                        "settings.toml": {"content": "a = 1
", "truncated": false, "raw_url": "http://unused/raw"}
                    }})
                    .to_string(),
                )
            }
            "/raw/w1/ext.wai-notes.bin" => (200, served.clone()),
            _ => (500, String::new()),
        });

        let found = github(&fake).find().unwrap().unwrap();
        assert_eq!(found.files["ext.wai-notes.bin"], whole);
        assert_eq!(
            found.files["settings.toml"],
            "a = 1
"
        );
        let seen = fake.requests();
        let lines: Vec<_> = seen.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(
            lines,
            [
                "/gists?per_page=100&page=1",
                "/gists/w1",
                "/raw/w1/ext.wai-notes.bin"
            ]
        );
        // The raw read carries the user's token too.
        github_headers(&seen[2]);
    }

    #[test]
    fn find_without_a_wai_gist_is_none() {
        let fake = Fake::start(|r| match r.path.as_str() {
            "/gists?per_page=100&page=1" => (200, json!(listed(0, 100)).to_string()),
            "/gists?per_page=100&page=2" => (200, json!(listed(100, 2)).to_string()),
            _ => (500, String::new()),
        });
        assert_eq!(github(&fake).find(), Ok(None));
        assert_eq!(fake.requests().len(), 2);

        let empty = Fake::start(|_| (200, "[]".into()));
        assert_eq!(github(&empty).find(), Ok(None));
        assert_eq!(empty.requests().len(), 1);
    }

    #[test]
    fn create_posts_a_secret_wai_sync_gist() {
        let fake = Fake::start(|_| {
            (
                201,
                json!({"id": "new1", "files": {"settings.toml": {"content": "a = 1\n"}}})
                    .to_string(),
            )
        });
        let files = BTreeMap::from([
            ("settings.toml".to_string(), "a = 1\n".to_string()),
            ("extensions.json".to_string(), "[]".to_string()),
        ]);
        let made = github(&fake).create(&files, false).unwrap();
        assert_eq!(made.id, "new1");

        let seen = fake.requests();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/gists")
        );
        github_headers(&seen[0]);
        assert_eq!(seen[0].header("content-type"), Some("application/json"));
        assert_eq!(
            seen[0].json(),
            json!({
                "description": "wai-sync",
                "public": false,
                "files": {
                    "settings.toml": {"content": "a = 1\n"},
                    "extensions.json": {"content": "[]"}
                }
            })
        );
    }

    #[test]
    fn update_patches_and_deletes_files_and_delete_removes_the_gist() {
        let fake = Fake::start(|r| match r.method.as_str() {
            "PATCH" => (200, json!({"id": "w1", "files": {}}).to_string()),
            _ => (204, String::new()),
        });
        let files = BTreeMap::from([
            ("settings.toml".to_string(), Some("b = 2\n".to_string())),
            ("ext.wai-old.bin".to_string(), None),
        ]);
        github(&fake).update("w1", &files).unwrap();
        github(&fake).delete("w1").unwrap();

        let seen = fake.requests();
        let lines: Vec<_> = seen
            .iter()
            .map(|r| (r.method.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(lines, [("PATCH", "/gists/w1"), ("DELETE", "/gists/w1")]);
        seen.iter().for_each(github_headers);
        assert_eq!(
            seen[0].json(),
            json!({"files": {"settings.toml": {"content": "b = 2\n"}, "ext.wai-old.bin": null}})
        );
        assert_eq!(seen[1].body, "");
    }

    #[test]
    fn statuses_map_to_revoked_missing_and_retry() {
        let files = BTreeMap::from([("a".to_string(), "1".to_string())]);
        let changes = BTreeMap::from([("a".to_string(), Some("2".to_string()))]);
        for (status, want) in [
            (401, Some(Error::Revoked)),
            (404, Some(Error::Missing)),
            (403, None),
            (429, None),
        ] {
            let fake = Fake::start(move |_| (status, "{}".into()));
            let gh = github(&fake);
            let got = [
                gh.find().map(drop),
                gh.create(&files, false).map(drop),
                gh.update("w1", &changes),
                gh.delete("w1"),
            ];
            for result in got {
                let error = result.unwrap_err();
                match &want {
                    Some(want) => assert_eq!(&error, want, "HTTP {status}"),
                    None => assert!(
                        matches!(&error, Error::Retry(why) if why.contains(&status.to_string())),
                        "HTTP {status}: {error:?}"
                    ),
                }
            }
        }

        // No answer at all.
        let unreachable = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let gh = GitHub::at(&unreachable, Client::local_http(), "gho_token");
        assert!(matches!(gh.find(), Err(Error::Retry(_))));
        assert!(matches!(gh.delete("w1"), Err(Error::Retry(_))));
    }
}
