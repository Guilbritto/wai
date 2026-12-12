//! A small blocking HTTPS client: hyper + rustls on ring, one request per call, each on its own
//! current-thread runtime, within a timeout and a body limit. Shared by the update check, the
//! GitHub sign-in, the account server and the gist sync.

use std::time::Duration;

use anyhow::anyhow;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::Method;
use hyper::body::Bytes;
use hyper::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue, USER_AGENT};
use hyper_util::client::legacy::Client as Hyper;
use hyper_util::rt::TokioExecutor;
use serde::Serialize;
use serde::de::DeserializeOwned;

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BODY: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Client {
    https_only: bool,
    timeout: Duration,
    max_body: usize,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    /// HTTPS only, 30 s per request, answers up to 1 MB.
    pub fn new() -> Self {
        Self {
            https_only: true,
            timeout: TIMEOUT,
            max_body: MAX_BODY,
        }
    }

    /// Also speaks plain HTTP: only for tests against a local fake server.
    pub fn local_http() -> Self {
        Self {
            https_only: false,
            ..Self::new()
        }
    }

    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    /// An answer longer than `max_body` bytes is an error.
    pub fn with_limit(self, max_body: usize) -> Self {
        Self { max_body, ..self }
    }

    // ponytail: blocks the calling thread up to the timeout; callers run it off the UI thread.
    pub fn send(&self, request: Request) -> anyhow::Result<Response> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        // The timer needs the runtime: it is made inside it.
        let got = runtime
            .block_on(async { tokio::time::timeout(self.timeout, self.request(request)).await });
        // A DNS lookup still blocked past the timeout must not hold this thread.
        runtime.shutdown_background();
        got.map_err(|_| anyhow!("no answer in {} s", self.timeout.as_secs()))?
    }

    async fn request(&self, request: Request) -> anyhow::Result<Response> {
        // ponytail: the native roots (keychain, schannel) load synchronously, so the timer cannot
        // cut that short. If it ever stalls, load them in `spawn_blocking` inside the timer.
        // ponytail: the crypto provider is the one rustls' features pick (ring, the only one
        // built). Should anything also enable aws-lc-rs, this panics; then make it explicit with
        // `with_provider_and_native_roots(rustls::crypto::ring::default_provider())`.
        // ponytail: no `HTTPS_PROXY`: behind a proxy requests fail to connect. Upgrade:
        // hyper-util's `client-proxy` (`Tunnel`) built from the environment.
        let builder = hyper_rustls::HttpsConnectorBuilder::new().with_native_roots()?;
        let https = if self.https_only {
            builder.https_only().enable_http1().build()
        } else {
            builder.https_or_http().enable_http1().build()
        };
        let client = Hyper::builder(TokioExecutor::new()).build(https);
        let mut built = hyper::Request::builder()
            .method(request.method)
            .uri(&request.url)
            // GitHub refuses requests without a User-Agent.
            .header(USER_AGENT, concat!("wai/", env!("CARGO_PKG_VERSION")))
            .body(Full::new(Bytes::from(request.body)))?;
        for (name, mut value) in request.headers {
            value.set_sensitive(name == AUTHORIZATION);
            built.headers_mut().insert(name, value);
        }
        // ponytail: redirects are not followed; a 3xx is returned as it came.
        let response = client.request(built).await?;
        let status = response.status().as_u16();
        let body = Limited::new(response.into_body(), self.max_body)
            .collect()
            .await
            .map_err(|e| anyhow!("reading the answer: {e}"))?;
        Ok(Response {
            status,
            body: body.to_bytes().to_vec(),
        })
    }
}

#[derive(Debug)]
pub struct Request {
    method: Method,
    url: String,
    headers: Vec<(HeaderName, HeaderValue)>,
    body: Vec<u8>,
}

impl Request {
    fn new(method: Method, url: &str) -> Self {
        Self {
            method,
            url: url.to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn get(url: &str) -> Self {
        Self::new(Method::GET, url)
    }

    pub fn post(url: &str) -> Self {
        Self::new(Method::POST, url)
    }

    pub fn patch(url: &str) -> Self {
        Self::new(Method::PATCH, url)
    }

    pub fn delete(url: &str) -> Self {
        Self::new(Method::DELETE, url)
    }

    /// Replaces an earlier header of the same name. A value with control characters is dropped
    /// (tokens and URLs never hold them).
    pub fn header(mut self, name: HeaderName, value: &str) -> Self {
        if let Ok(value) = HeaderValue::from_str(value) {
            self.headers.retain(|(n, _)| *n != name);
            self.headers.push((name, value));
        }
        self
    }

    pub fn accept(self, value: &str) -> Self {
        self.header(ACCEPT, value)
    }

    pub fn bearer(self, token: &str) -> Self {
        self.header(AUTHORIZATION, &format!("Bearer {token}"))
    }

    pub fn basic(self, user: &str, password: &str) -> Self {
        let pair = STANDARD.encode(format!("{user}:{password}"));
        self.header(AUTHORIZATION, &format!("Basic {pair}"))
    }

    pub fn json(mut self, value: &impl Serialize) -> anyhow::Result<Self> {
        self.body = serde_json::to_vec(value)?;
        Ok(self.header(CONTENT_TYPE, "application/json"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json<T: DeserializeOwned>(&self) -> anyhow::Result<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fake::Fake;

    #[test]
    fn each_method_sends_its_request_line_headers_and_body() {
        let fake = Fake::start(|r| match r.method.as_str() {
            "GET" => (200, r#"{"got":true}"#.into()),
            "POST" => (201, r#"{"made":1}"#.into()),
            "PATCH" => (200, "patched".into()),
            _ => (204, String::new()),
        });
        let client = Client::local_http();
        let url = |path: &str| format!("{}{path}", fake.url);

        let got = client
            .send(Request::get(&url("/a?x=1")).accept("application/vnd.github+json"))
            .unwrap();
        assert_eq!(got.status, 200);
        assert_eq!(
            got.json::<serde_json::Value>().unwrap(),
            json!({"got": true})
        );

        let made = client
            .send(
                Request::post(&url("/b"))
                    .bearer("tok-1")
                    .json(&json!({"github_token": "g"}))
                    .unwrap(),
            )
            .unwrap();
        assert_eq!((made.status, made.body), (201, br#"{"made":1}"#.to_vec()));

        let patched = client
            .send(
                Request::patch(&url("/c"))
                    .basic("id", "secret")
                    .json(&json!({"files": {}}))
                    .unwrap(),
            )
            .unwrap();
        assert_eq!((patched.status, patched.body), (200, b"patched".to_vec()));

        let deleted = client
            .send(Request::delete(&url("/d")).bearer("tok-2"))
            .unwrap();
        assert_eq!((deleted.status, deleted.body), (204, Vec::new()));

        let seen = fake.requests();
        let lines: Vec<_> = seen
            .iter()
            .map(|r| (r.method.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("GET", "/a?x=1"),
                ("POST", "/b"),
                ("PATCH", "/c"),
                ("DELETE", "/d")
            ]
        );
        let ua = concat!("wai/", env!("CARGO_PKG_VERSION"));
        assert!(seen.iter().all(|r| r.header("user-agent") == Some(ua)));

        assert_eq!(
            seen[0].header("accept"),
            Some("application/vnd.github+json")
        );
        assert_eq!(seen[0].header("authorization"), None);
        assert_eq!(seen[0].body, "");

        assert_eq!(seen[1].header("authorization"), Some("Bearer tok-1"));
        assert_eq!(seen[1].header("content-type"), Some("application/json"));
        assert_eq!(seen[1].json(), json!({"github_token": "g"}));

        // base64("id:secret")
        assert_eq!(seen[2].header("authorization"), Some("Basic aWQ6c2VjcmV0"));
        assert_eq!(seen[2].json(), json!({"files": {}}));

        assert_eq!(seen[3].header("authorization"), Some("Bearer tok-2"));
        assert_eq!(seen[3].body, "");
    }

    #[test]
    fn body_over_limit_is_refused() {
        let fake = Fake::start(|_| (200, "x".repeat(101)));
        let client = Client::local_http().with_limit(100);
        let refused = client.send(Request::get(&fake.url)).unwrap_err();
        assert!(
            format!("{refused:#}").contains("reading the answer"),
            "{refused:#}"
        );

        let at_limit = Fake::start(|_| (200, "x".repeat(100)));
        let got = client.send(Request::get(&at_limit.url)).unwrap();
        assert_eq!(got.body.len(), 100);
    }

    /// A plain-HTTP URL is refused before any connection outside `local_http`.
    #[test]
    fn https_only_by_default() {
        let fake = Fake::start(|_| (200, String::new()));
        let refused = format!(
            "{:#}",
            Client::new().send(Request::get(&fake.url)).unwrap_err()
        );
        assert!(refused.ends_with("unsupported scheme http"), "{refused}");
        assert!(fake.requests().is_empty());
    }
}
