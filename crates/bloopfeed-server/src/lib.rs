pub mod api;
pub mod catalog;
pub mod cli;
pub mod mcp;
pub mod models;
pub mod oidc;
pub mod runtime;
pub mod service;
pub mod sync;
pub mod worker;

use chrono::{DateTime, Utc};

pub use api::{build_router, AppState};
pub use sync::{FeedFetcher, FetchedFeed};
pub use worker::Worker;

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
