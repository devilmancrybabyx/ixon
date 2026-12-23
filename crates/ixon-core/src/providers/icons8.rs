//! Icons8 public v5 icon search provider with fast offset pagination.

use anyhow::{Context, Result};
use serde::Deserialize;

use super::{IconResult, SearchPage, strip_generic_terms};

#[derive(Deserialize)]
struct Icons8Response {
    #[serde(default)]
    icons: Vec<Icons8Item>,
    #[serde(default)]
    total: Option<usize>,
}

#[derive(Deserialize)]
struct Icons8Item {
    id: Option<String>,
    #[serde(default)]
    name: String,
}

pub fn search(
    client: &reqwest::blocking::Client,
    query: &str,
    page: usize,
    limit: usize,
) -> Result<SearchPage> {
    let term = strip_generic_terms(query);
    let offset = page.saturating_sub(1) * limit;
    let url = format!(
        "https://search.icons8.com/api/iconsets/v5/search?term={}&amount={limit}&offset={offset}",
        urlencoding::encode(&term)
    );

    let resp: Icons8Response = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .context("icons8 search request failed")?
        .error_for_status()
        .context("icons8 returned an error status")?
        .json()
        .context("failed to parse icons8 JSON")?;

    let mut results = Vec::with_capacity(resp.icons.len());
    for item in resp.icons {
        let Some(id) = item.id.filter(|s| !s.is_empty()) else {
            continue;
        };
        let title = if item.name.trim().is_empty() {
            term.clone()
        } else {
            item.name
        };
        results.push(IconResult {
            title,
            image_url: format!("https://img.icons8.com/?size=256&id={id}&format=png"),
            thumb_url: format!("https://img.icons8.com/?size=96&id={id}&format=png"),
            source: "Icons8",
        });
    }

    let has_more = resp
        .total
        .map(|t| offset + results.len() < t)
        .unwrap_or(results.len() >= limit);

    Ok(SearchPage {
        results,
        page,
        has_more,
        total_hint: resp.total,
    })
}
