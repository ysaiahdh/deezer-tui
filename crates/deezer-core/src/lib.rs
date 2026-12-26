pub mod api;
pub mod blocklist;
pub mod config;
pub mod decrypt;
pub mod export_import;
pub mod offline;
pub mod player;
pub mod sort;
pub mod stats;

pub use config::{Config, Profile, SleepTimerMode, SortOrder};
pub use stats::StatsSummary;

/// Type alias for an HTTP client suitable for CDN downloads.
pub type CdnClient = reqwest::Client;
