//! Core library for ixon — configuration, history, cache cleanup,
//! search providers (Web, Icons8, SteamGridDB), image/ICO engine,
//! and Windows shell integration.

pub mod applicator;
pub mod autostart;
pub mod cache;
pub mod config;
pub mod history;
pub mod icon_engine;
pub mod legal;
pub mod permissions;
pub mod providers;
pub mod shell;

pub use config::{AppConfig, IconResolution, ProviderKind, app_data_dir, cache_dir, icons_dir};
pub use history::{HistoryEntry, HistoryStore};
pub use providers::{IconResult, SearchEngine, SearchPage};
