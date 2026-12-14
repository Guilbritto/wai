//! The wai account: GitHub sign-in, the account server's session and key, and settings sync.
//! No GPUI here; wai's views render the state this crate returns.

pub mod api;
pub mod crypto;
pub mod delete;
pub mod engine;
pub mod extdata;
pub mod extensions;
pub mod gist;
pub mod http;
pub mod plan;
pub mod settings;
pub mod signin;
pub mod store;
pub mod view;

/// The wai account server; `WAI_ACCOUNT_URL` at build time points a build at another one.
pub const ACCOUNT_URL: &str = match option_env!("WAI_ACCOUNT_URL") {
    Some(url) => url,
    None => "https://wai.dgadigital.com.br",
};

/// wai's GitHub OAuth app (device flow on, in the dga-digital organization);
/// `WAI_GITHUB_CLIENT_ID` at build time points a build at another one.
pub const GITHUB_CLIENT_ID: &str = match option_env!("WAI_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "Ov23liLunnDlWjCjL4zt",
};

/// The server's privacy page, linked before sign-in.
pub fn privacy_url() -> String {
    format!("{ACCOUNT_URL}/privacy")
}

#[cfg(test)]
mod fake;
