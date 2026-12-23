//! SteamGridDB icon search provider using the public web JSON endpoints (no API key needed).
//!
//! shortcut: uses SteamGridDB public autocomplete + /api/public/search/assets; switch to
//! /api/v2 with a user-supplied Bearer token if SteamGridDB ever locks down the public endpoint.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{IconResult, SearchPage, strip_generic_terms};

const REFERER: &str = "https://www.steamgriddb.com/search/icons";

#[derive(Deserialize)]
struct AutocompleteResp {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    data: Vec<GameStub>,
}

#[derive(Deserialize)]
struct GameStub {
    id: u64,
    #[serde(default)]
    name: String,
}

#[derive(Serialize)]
struct AssetsRequest {
    asset_type: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    game_id: Vec<u64>,
    styles: [&'static str; 1],
    languages: [&'static str; 1],
    dimensions: [&'static str; 1],
    formats: [&'static str; 1],
    order: &'static str,
    #[serde(rename = "static")]
    allow_static: bool,
    animated: bool,
    nsfw: bool,
    epilepsy: bool,
    humor: bool,
    untagged: bool,
    page: usize,
    limit: usize,
}

#[derive(Deserialize)]
struct AssetsResp {
    #[serde(default)]
    success: bool,
    data: Option<AssetsData>,
}

#[derive(Deserialize)]
struct AssetsData {
    #[serde(default)]
    total: Option<usize>,
    game: Option<GameStub>,
    #[serde(default)]
    assets: Vec<SgdbAsset>,
}

#[derive(Deserialize)]
struct SgdbAsset {
    #[serde(default)]
    url: String,
    #[serde(default)]
    thumb: String,
    #[serde(default)]
    style: String,
    game: Option<GameStub>,
}

pub fn search(
    client: &reqwest::blocking::Client,
    game_cache: &Arc<Mutex<HashMap<String, Vec<u64>>>>,
    query: &str,
    page: usize,
    limit: usize,
) -> Result<SearchPage> {
    let term = strip_generic_terms(query);
    let cache_key = term.to_ascii_lowercase();

    let game_ids = if let Some(cached) = game_cache.lock().ok().and_then(|m| m.get(&cache_key).cloned()) {
        cached
    } else {
        let ids = lookup_game_ids(client, &term)?;
        if let Ok(mut map) = game_cache.lock() {
            if map.len() > 200 {
                map.clear();
            }
            map.insert(cache_key, ids.clone());
        }
        ids
    };

    if game_ids.is_empty() {
        return Ok(SearchPage {
            results: Vec::new(),
            page,
            has_more: false,
            total_hint: Some(0),
        });
    }

    let api_page = page.saturating_sub(1);
    let req_body = AssetsRequest {
        asset_type: "icon",
        game_id: game_ids,
        styles: ["all"],
        languages: ["all"],
        dimensions: ["all"],
        formats: ["all"],
        order: "score_desc",
        allow_static: true,
        animated: false,
        nsfw: false,
        epilepsy: false,
        humor: true,
        untagged: true,
        page: api_page,
        limit,
    };

    let resp: AssetsResp = client
        .post("https://www.steamgriddb.com/api/public/search/assets")
        .header("Referer", REFERER)
        .header("Accept", "application/json")
        .json(&req_body)
        .send()
        .context("SteamGridDB asset search failed")?
        .error_for_status()
        .context("SteamGridDB returned an error status")?
        .json()
        .context("failed to parse SteamGridDB response")?;

    let Some(data) = resp.data.filter(|_| resp.success) else {
        return Ok(SearchPage {
            results: Vec::new(),
            page,
            has_more: false,
            total_hint: Some(0),
        });
    };

    let default_game_name = data.game.map(|g| g.name).unwrap_or_else(|| term.clone());
    let mut results = Vec::with_capacity(data.assets.len());
    for asset in data.assets {
        if asset.url.is_empty() && asset.thumb.is_empty() {
            continue;
        }
        let image_url = if !asset.url.is_empty() {
            asset.url.clone()
        } else {
            asset.thumb.clone()
        };
        let thumb_url = if !asset.thumb.is_empty() {
            asset.thumb
        } else {
            asset.url
        };
        let game_name = asset
            .game
            .map(|g| g.name)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| default_game_name.clone());
        let title = if asset.style.is_empty() {
            game_name
        } else {
            format!("{game_name} ({})", asset.style)
        };
        results.push(IconResult {
            title,
            image_url,
            thumb_url,
            source: "SteamGridDB",
        });
    }

    let fetched_so_far = api_page * limit + results.len();
    let has_more = data
        .total
        .map(|t| fetched_so_far < t)
        .unwrap_or(results.len() >= limit);

    Ok(SearchPage {
        results,
        page,
        has_more,
        total_hint: data.total,
    })
}

fn lookup_game_ids(client: &reqwest::blocking::Client, term: &str) -> Result<Vec<u64>> {
    let url = format!(
        "https://www.steamgriddb.com/api/public/search/autocomplete?term={}",
        urlencoding::encode(term)
    );
    let resp: AutocompleteResp = client
        .get(&url)
        .header("Referer", REFERER)
        .header("Accept", "application/json")
        .send()
        .context("SteamGridDB autocomplete request failed")?
        .error_for_status()
        .context("SteamGridDB autocomplete error")?
        .json()
        .context("failed to parse SteamGridDB autocomplete")?;

    if !resp.success || resp.data.is_empty() {
        return Ok(Vec::new());
    }

    let lower = term.to_ascii_lowercase();
    // Exact title match yields far cleaner results; otherwise search top 4 matching games.
    let exact: Vec<u64> = resp
        .data
        .iter()
        .filter(|g| g.name.eq_ignore_ascii_case(&lower))
        .map(|g| g.id)
        .collect();
    if !exact.is_empty() {
        return Ok(exact);
    }
    Ok(resp.data.into_iter().take(4).map(|g| g.id).collect())
}
