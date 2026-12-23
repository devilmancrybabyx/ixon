//! Disk cache management and automatic pruning of unused icon/thumbnail files.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::config::{cache_dir, icons_dir};

/// Summary of storage currently used by ixon.
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheStats {
    pub saved_icons: usize,
    pub cached_files: usize,
    pub total_bytes: u64,
    pub icons_bytes: u64,
    pub cache_bytes: u64,
}

/// Result of an automatic or manual cache cleanup pass.
#[derive(Debug, Clone, Copy, Default)]
pub struct CleanupReport {
    pub removed_cache_files: usize,
    pub removed_unused_icons: usize,
    pub freed_bytes: u64,
}

#[must_use]
pub fn stats() -> CacheStats {
    let (saved_icons, icons_bytes) = dir_usage(&icons_dir(), Some("ico"));
    let (cached_files, cache_bytes) = dir_usage(&cache_dir(), None);
    CacheStats {
        saved_icons,
        cached_files,
        icons_bytes,
        cache_bytes,
        total_bytes: icons_bytes.saturating_add(cache_bytes),
    }
}

/// Automatically prunes stale downloaded thumbnails and unreferenced `.ico` files.
///
/// Safety rule: only removes `.ico` files that are NOT referenced in `active_icons`,
/// NOT referenced by `desktop.ini` when known via history, AND older than 24 hours
/// so freshly created icons are never deleted.
pub fn auto_prune(
    active_icons: &HashSet<PathBuf>,
    max_age_days: u64,
    max_cache_mb: u64,
) -> CleanupReport {
    let mut report = CleanupReport::default();
    let now = SystemTime::now();
    let max_age = Duration::from_secs(max_age_days.max(1).saturating_mul(86_400));
    let max_bytes = max_cache_mb.max(5).saturating_mul(1024 * 1024);

    // 1. Prune expired thumbnail cache files first.
    let mut remaining_cache: Vec<(PathBuf, SystemTime, u64)> = Vec::new();
    let mut cache_total: u64 = 0;

    if let Ok(entries) = fs::read_dir(cache_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modified = meta.modified().unwrap_or(now);
            let len = meta.len();
            let expired = now
                .duration_since(modified)
                .map(|age| age > max_age)
                .unwrap_or(false);
            if expired && fs::remove_file(&path).is_ok() {
                report.removed_cache_files += 1;
                report.freed_bytes = report.freed_bytes.saturating_add(len);
            } else {
                cache_total = cache_total.saturating_add(len);
                remaining_cache.push((path, modified, len));
            }
        }
    }

    // 2. Enforce LRU size cap on remaining thumbnail cache files.
    if cache_total > max_bytes {
        remaining_cache.sort_by_key(|(_, modified, _)| *modified);
        for (path, _, len) in remaining_cache {
            if cache_total <= max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                cache_total = cache_total.saturating_sub(len);
                report.removed_cache_files += 1;
                report.freed_bytes = report.freed_bytes.saturating_add(len);
            }
        }
    }

    // 3. Prune unreferenced `.ico` files older than 24 hours.
    let active_lower: HashSet<String> = active_icons
        .iter()
        .map(|p| p.to_string_lossy().to_ascii_lowercase())
        .collect();
    let orphan_grace = Duration::from_secs(86_400);

    if let Ok(entries) = fs::read_dir(icons_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_ico = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ico"));
            if !is_ico {
                continue;
            }
            let key = path.to_string_lossy().to_ascii_lowercase();
            if active_lower.contains(&key) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modified = meta.modified().unwrap_or(now);
            let old_enough = now
                .duration_since(modified)
                .map(|age| age > orphan_grace)
                .unwrap_or(false);
            if old_enough && fs::remove_file(&path).is_ok() {
                report.removed_unused_icons += 1;
                report.freed_bytes = report.freed_bytes.saturating_add(meta.len());
            }
        }
    }

    report
}

/// Immediately clears all cached thumbnail downloads (keeps applied `.ico` files safe).
pub fn clear_thumbnails() -> CleanupReport {
    let mut report = CleanupReport::default();
    if let Ok(entries) = fs::read_dir(cache_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&path).is_ok() {
                report.removed_cache_files += 1;
                report.freed_bytes = report.freed_bytes.saturating_add(len);
            }
        }
    }
    report
}

fn dir_usage(dir: &Path, ext_filter: Option<&str>) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(ext) = ext_filter {
            let matches = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext));
            if !matches {
                continue;
            }
        }
        count += 1;
        bytes = bytes.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
    }
    (count, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_usage_filters_extension_and_counts_bytes() {
        let dir = std::env::temp_dir().join("ixon_cache_unit_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("a.ico"), [1u8; 10]).expect("write ico");
        fs::write(dir.join("b.img"), [2u8; 25]).expect("write img");
        assert_eq!(dir_usage(&dir, Some("ico")), (1, 10));
        assert_eq!(dir_usage(&dir, None), (2, 35));
        let _ = fs::remove_dir_all(&dir);
    }
}
