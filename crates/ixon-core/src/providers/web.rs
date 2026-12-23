//! Direct web PNG/WebP/ICO transparent image search provider (no API key required).

use std::collections::HashSet;

use anyhow::{Context, Result};

use super::{IconResult, SearchPage};

const PRIORITY_DOMAINS: &[&str] = &[
    "steamgriddb.com",
    "flaticon.com",
    "icons8.com",
    "iconfinder.com",
    "vecteezy.com",
    "shareicon.net",
    "icon-icons.com",
    "wikimedia.org",
    "freepnglogos.com",
    "pngimg.com",
    "pngall.com",
    "iconbolt.com",
    "cleanpng.com",
    "toppng.com",
    "brandlogos.net",
    "emoji.gg",
    "pngrepo.com",
    "pngaaa.com",
];

const BLACKLIST_DOMAINS: &[&str] = &[
    "pngwing.com",
    "pngegg.com",
    "deviantart.net",
    "wixmp.com",
    "yastatic.net",
    "yandex.net",
    "avatars.mds",
    "gstatic.com",
    "doubleclick.net",
    "adsystem.com",
];

pub fn search(
    client: &reqwest::blocking::Client,
    query: &str,
    page: usize,
    limit: usize,
) -> Result<SearchPage> {
    let p_idx = page.saturating_sub(1);
    let mut search_term = query.trim().to_owned();
    let lower = search_term.to_ascii_lowercase();
    if !lower.contains("png") && !lower.contains("icon") {
        search_term.push_str(" icon png");
    }

    let url = format!(
        "https://yandex.com/images/search?text={}&itype=png&p={p_idx}",
        urlencoding::encode(&search_term)
    );

    let html = client
        .get(&url)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .context("web image search request failed")?
        .error_for_status()
        .context("web image search returned an error status")?
        .text()
        .context("failed to read web image search HTML")?;

    let unescaped = unescape_html_entities(&html);
    let results = extract_results(&unescaped, query, limit);
    let has_more = results.len() >= limit.min(18);

    Ok(SearchPage {
        results,
        page,
        has_more,
        total_hint: None,
    })
}

fn extract_results(text: &str, fallback_title: &str, limit: usize) -> Vec<IconResult> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut matches: Vec<(usize, IconResult)> = Vec::new();

    // Scan each `"img_href":"..."` marker and grab the closest preceding `"thumb":{"url":"..."`.
    let marker = "\"img_href\":\"";
    let thumb_marker = "\"thumb\":{\"url\":\"";
    let mut search_from = 0usize;

    while let Some(rel) = text[search_from..].find(marker) {
        let start = search_from + rel + marker.len();
        let Some(end_rel) = text[start..].find('"') else {
            break;
        };
        let raw_img = &text[start..start + end_rel];
        search_from = start + end_rel + 1;

        let decoded_img = urlencoding::decode(raw_img)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| raw_img.to_owned());
        let clean_path = decoded_img
            .split('?')
            .next()
            .unwrap_or(&decoded_img)
            .to_ascii_lowercase();

        if !has_transparent_ext(&clean_path) || is_blacklisted(&decoded_img) {
            continue;
        }
        if !seen.insert(clean_path) {
            continue;
        }

        let window_start = start.saturating_sub(1400);
        let window = &text[window_start..start];
        let thumb_url = window
            .rfind(thumb_marker)
            .and_then(|pos| {
                let ts = pos + thumb_marker.len();
                let te = window[ts..].find('"')?;
                let raw_t = &window[ts..ts + te];
                if raw_t.starts_with("//") {
                    Some(format!("https:{raw_t}"))
                } else {
                    Some(raw_t.to_owned())
                }
            })
            .unwrap_or_else(|| decoded_img.clone());

        let title = window
            .rfind("\"title\":\"")
            .and_then(|pos| {
                let ts = pos + 9;
                let te = window[ts..].find('"')?;
                let t = &window[ts..ts + te];
                (!t.is_empty() && t.len() <= 80).then(|| t.to_owned())
            })
            .unwrap_or_else(|| fallback_title.to_owned());

        let rank = domain_rank(&decoded_img);
        matches.push((
            rank,
            IconResult {
                title,
                image_url: decoded_img,
                thumb_url,
                source: "Web",
            },
        ));
    }

    // Fallback scan for bare https PNG links if structured markup changed.
    if matches.len() < 5 {
        for token in text.split(['"', '\'', '<', '>', ' ']) {
            if matches.len() >= limit {
                break;
            }
            if !token.starts_with("http") {
                continue;
            }
            let clean = token.split('?').next().unwrap_or(token).to_ascii_lowercase();
            if !clean.ends_with(".png") || is_blacklisted(token) || !seen.insert(clean) {
                continue;
            }
            matches.push((
                domain_rank(token),
                IconResult {
                    title: fallback_title.to_owned(),
                    image_url: token.to_owned(),
                    thumb_url: token.to_owned(),
                    source: "Web",
                },
            ));
        }
    }

    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().take(limit).map(|(_, r)| r).collect()
}

fn has_transparent_ext(path_lower: &str) -> bool {
    path_lower.ends_with(".png") || path_lower.ends_with(".webp") || path_lower.ends_with(".ico")
}

fn is_blacklisted(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    BLACKLIST_DOMAINS.iter().any(|bad| lower.contains(bad))
}

fn domain_rank(url: &str) -> usize {
    let lower = url.to_ascii_lowercase();
    PRIORITY_DOMAINS
        .iter()
        .position(|dom| lower.contains(dom))
        .unwrap_or(PRIORITY_DOMAINS.len() + 1)
}

fn unescape_html_entities(input: &str) -> String {
    input
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_escaped_web_image_results_and_filters_jpg() {
        let sample = r#"{"thumb":{"url":"//cdn.example.com/t1.png"},"title":"Cool Folder","img_href":"https://flaticon.com/a.png"}
                        {"thumb":{"url":"//cdn.example.com/t2.jpg"},"img_href":"https://bad.com/photo.jpg"}
                        {"thumb":{"url":"//cdn.example.com/t3.png"},"img_href":"https://pngwing.com/blocked.png"}"#;
        let out = extract_results(sample, "folder", 10);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].image_url, "https://flaticon.com/a.png");
        assert_eq!(out[0].thumb_url, "https://cdn.example.com/t1.png");
    }
}
