//! Trade-site client: search, fetch, bulk exchange and the header-driven rate limiter.

pub mod api;
pub mod check;
pub mod client;
pub mod limiter;
pub mod query;
#[cfg(test)]
pub(crate) mod replay;
pub mod transport;
