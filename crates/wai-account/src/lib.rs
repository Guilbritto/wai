//! The wai account: GitHub sign-in, the account server's session and key, and settings sync.
//! No GPUI here; wai's views render the state this crate returns.

pub mod api;
pub mod crypto;
pub mod engine;
pub mod extdata;
pub mod extensions;
pub mod gist;
pub mod http;
pub mod plan;
pub mod settings;
pub mod signin;
pub mod store;

#[cfg(test)]
mod fake;
