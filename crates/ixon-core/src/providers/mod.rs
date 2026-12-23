//! Icon search providers with in-memory page caching and next-page prefetch support.

pub mod icons8;
pub mod steamgriddb;
pub mod web;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;

use crate::config::ProviderKind;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// A single icon search result returned by any provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconResult {
    pub title: String,
    pub image_url: String,
    pub thumb_url: String,
    pub source: &'static str,
}

/// A paginated result page with metadata for instant Next/Previous state.
#[derive(Debug, Clone)]
pub struct SearchPage {
    pub results: Vec<IconResult>,
    pub page: usize,
    pub has_more: bool,
    pub total_hint: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PageKey {
    provider: ProviderKind,
    query: String,
    page: usize,
    limit: usize,
}

/// Thread-safe search orchestrator with persistent HTTP connection pool and page cache.
#[derive(Clone)]
pub struct SearchEngine {
    client: reqwest::blocking::Client,
    page_cache: Arc<Mutex<HashMap<PageKey, SearchPage>>>,
    sgdb_game_cache: Arc<Mutex<HashMap<String, Vec<u64>>>>,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    #[must_use]
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_millis(2500))
            .timeout(Duration::from_millis(7000))
            .pool_max_idle_per_host(24)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            client,
            page_cache: Arc::new(Mutex::new(HashMap::new())),
            sgdb_game_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Returns a cached page immediately with zero network latency if available.
    #[must_use]
    pub fn get_cached_page(
        &self,
        provider: ProviderKind,
        query: &str,
        page: usize,
        limit: usize,
    ) -> Option<SearchPage> {
        let key = PageKey {
            provider,
            query: query.trim().to_ascii_lowercase(),
            page: page.max(1),
            limit,
        };
        self.page_cache.lock().ok()?.get(&key).cloned()
    }

    /// Executes a search (returning cached results instantly when present).
    pub fn search(
        &self,
        provider: ProviderKind,
        query: &str,
        page: usize,
        limit: usize,
    ) -> Result<SearchPage> {
        let page = page.max(1);
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(SearchPage {
                results: Vec::new(),
                page,
                has_more: false,
                total_hint: Some(0),
            });
        }

        if let Some(cached) = self.get_cached_page(provider, trimmed, page, limit) {
            return Ok(cached);
        }

        let fetched = match provider {
            ProviderKind::Web => web::search(&self.client, trimmed, page, limit)?,
            ProviderKind::Icons8 => icons8::search(&self.client, trimmed, page, limit)?,
            ProviderKind::SteamGridDb => {
                steamgriddb::search(&self.client, &self.sgdb_game_cache, trimmed, page, limit)?
            }
        };

        let key = PageKey {
            provider,
            query: trimmed.to_ascii_lowercase(),
            page,
            limit,
        };
        if let Ok(mut cache) = self.page_cache.lock() {
            if cache.len() > 80 {
                cache.clear();
            }
            cache.insert(key, fetched.clone());
        }
        Ok(fetched)
    }

    /// Clears cached search pages (used on manual refresh).
    pub fn clear_cache(&self) {
        if let Ok(mut cache) = self.page_cache.lock() {
            cache.clear();
        }
    }
}

/// Strips generic icon-search noise words (`icon`, `png`, `transparent`, `ico`) for catalog APIs.
#[must_use]
pub fn strip_generic_terms(query: &str) -> String {
    let cleaned: Vec<&str> = query
        .split_whitespace()
        .filter(|tok| {
            !matches!(
                tok.to_ascii_lowercase().trim_matches(|c: char| !c.is_alphanumeric()),
                "icon" | "icons" | "png" | "transparent" | "ico" | "logo"
            )
        })
        .collect();
    if cleaned.is_empty() {
        query.trim().to_owned()
    } else {
        cleaned.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_generic_suffix_words() {
        assert_eq!(strip_generic_terms("Minecraft icon png"), "Minecraft");
        assert_eq!(strip_generic_terms("icon png"), "icon png");
    }

    #[test]
    #[ignore = "hits live internet endpoints"]
    fn live_providers_return_icons() {
        let engine = SearchEngine::new();
        let sgdb = engine
            .search(ProviderKind::SteamGridDb, "minecraft", 1, 10)
            .expect("steamgriddb search");
        assert!(!sgdb.results.is_empty(), "expected SteamGridDB results");
        assert!(sgdb.results[0].thumb_url.starts_with("http"));

        let i8 = engine
            .search(ProviderKind::Icons8, "folder", 1, 10)
            .expect("icons8 search");
        assert!(!i8.results.is_empty(), "expected Icons8 results");

        let web = engine
            .search(ProviderKind::Web, "folder icon png", 1, 10)
            .expect("web search");
        assert!(!web.results.is_empty(), "expected Web results");
    }
}
