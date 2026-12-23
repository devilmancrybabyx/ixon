//! Persistent JSON configuration stored under `%LOCALAPPDATA%\ixon`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "ixon";
pub const LEGACY_APP_NAME: &str = "IconChanger";
pub const DEFAULT_INSTALL_DIR: &str = r"C:\Program Files\ixon";
pub const DEFAULT_EXE_NAME: &str = "ixon.exe";

/// Supported icon search sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    #[serde(alias = "google")]
    Web,
    Icons8,
    #[serde(alias = "steam_grid_db", alias = "sgdb", alias = "google_api")]
    SteamGridDb,
}

impl ProviderKind {
    pub const ALL: [Self; 3] = [Self::Web, Self::Icons8, Self::SteamGridDb];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Web => "Google & Web",
            Self::Icons8 => "Icons8",
            Self::SteamGridDb => "SteamGridDB",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Web => "Web",
            Self::Icons8 => "Icons8",
            Self::SteamGridDb => "SGDB",
        }
    }
}

/// Output resolution preset for generated `.ico` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(try_from = "serde_json::Value", into = "serde_json::Value")]
pub enum IconResolution {
    #[default]
    Px256,
    Px128,
    Px96,
    Px64,
    Px48,
    Px32,
    Px16,
    Multi,
}

impl IconResolution {
    pub const ALL: [Self; 8] = [
        Self::Px256,
        Self::Px128,
        Self::Px96,
        Self::Px64,
        Self::Px48,
        Self::Px32,
        Self::Px16,
        Self::Multi,
    ];

    pub const STANDARD_SIZES: [u32; 8] = [16, 24, 32, 48, 64, 96, 128, 256];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Px256 => "256×256 (Extra Large)",
            Self::Px128 => "128×128 (Large)",
            Self::Px96 => "96×96 (Medium-Large)",
            Self::Px64 => "64×64 (Medium)",
            Self::Px48 => "48×48 (Standard)",
            Self::Px32 => "32×32 (Compact)",
            Self::Px16 => "16×16 (Small)",
            Self::Multi => "Multi-Size (All Views)",
        }
    }

    /// Returns sorted icon frame sizes to embed inside the generated `.ico`.
    #[must_use]
    pub fn ico_sizes(self) -> Vec<u32> {
        let max_px = match self {
            Self::Multi | Self::Px256 => return Self::STANDARD_SIZES.to_vec(),
            Self::Px128 => 128,
            Self::Px96 => 96,
            Self::Px64 => 64,
            Self::Px48 => 48,
            Self::Px32 => 32,
            Self::Px16 => 16,
        };
        Self::STANDARD_SIZES
            .into_iter()
            .filter(|&s| s <= max_px)
            .collect()
    }
}

impl TryFrom<serde_json::Value> for IconResolution {
    type Error = String;

    fn try_from(value: serde_json::Value) -> std::result::Result<Self, Self::Error> {
        if let Some(s) = value.as_str() {
            return match s.to_ascii_lowercase().as_str() {
                "multi" => Ok(Self::Multi),
                "256" => Ok(Self::Px256),
                "128" => Ok(Self::Px128),
                "96" => Ok(Self::Px96),
                "64" => Ok(Self::Px64),
                "48" => Ok(Self::Px48),
                "32" => Ok(Self::Px32),
                "16" => Ok(Self::Px16),
                _ => Ok(Self::Px256),
            };
        }
        match value.as_u64() {
            Some(128) => Ok(Self::Px128),
            Some(96) => Ok(Self::Px96),
            Some(64) => Ok(Self::Px64),
            Some(48) => Ok(Self::Px48),
            Some(32) => Ok(Self::Px32),
            Some(16) => Ok(Self::Px16),
            _ => Ok(Self::Px256),
        }
    }
}

impl From<IconResolution> for serde_json::Value {
    fn from(res: IconResolution) -> Self {
        match res {
            IconResolution::Multi => Self::String("multi".to_owned()),
            IconResolution::Px256 => Self::from(256),
            IconResolution::Px128 => Self::from(128),
            IconResolution::Px96 => Self::from(96),
            IconResolution::Px64 => Self::from(64),
            IconResolution::Px48 => Self::from(48),
            IconResolution::Px32 => Self::from(32),
            IconResolution::Px16 => Self::from(16),
        }
    }
}

/// User configuration persisted to disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub search_suffix: String,
    pub search_template: String,
    pub default_provider: ProviderKind,
    pub icon_resolution: IconResolution,
    pub context_menu_label: String,
    pub max_results: usize,
    pub run_as_admin: bool,
    pub start_with_windows: bool,
    pub auto_clear_cache: bool,
    pub cache_max_age_days: u64,
    pub cache_max_mb: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            search_suffix: "icon png".to_owned(),
            search_template: "{name} {suffix}".to_owned(),
            default_provider: ProviderKind::Web,
            icon_resolution: IconResolution::Px256,
            context_menu_label: "Change Icon".to_owned(),
            max_results: 30,
            run_as_admin: false,
            start_with_windows: false,
            auto_clear_cache: true,
            cache_max_age_days: 7,
            cache_max_mb: 50,
        }
    }
}

impl AppConfig {
    /// Loads configuration from disk, creating defaults (or migrating legacy keys) if absent.
    pub fn load() -> Self {
        let _ = ensure_dirs();
        let path = config_file();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(cfg) = serde_json::from_str::<Self>(&raw)
        {
            return cfg;
        }
        // Check legacy IconChanger config once on upgrade.
        if let Some(legacy) = legacy_data_dir().map(|d| d.join("config.json"))
            && let Ok(raw) = fs::read_to_string(legacy)
            && let Ok(cfg) = serde_json::from_str::<Self>(&raw)
        {
            let _ = cfg.save();
            return cfg;
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    /// Saves configuration to disk atomically (write temp then rename).
    pub fn save(&self) -> Result<()> {
        ensure_dirs()?;
        let path = config_file();
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self).context("failed to serialize config")?;
        fs::write(&tmp, json).with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("failed to replace {}", path.display()))?;
        Ok(())
    }

    /// Builds a search query from a target name using the configured template and suffix.
    #[must_use]
    pub fn build_search_query(&self, target_name: &str) -> String {
        let suffix = self.search_suffix.trim();
        let tmpl = if self.search_template.trim().is_empty() {
            "{name} {suffix}"
        } else {
            self.search_template.trim()
        };
        tmpl.replace("{name}", target_name.trim())
            .replace("{suffix}", suffix)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Returns `%LOCALAPPDATA%\ixon`.
#[must_use]
pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_NAME)
}

fn legacy_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join(LEGACY_APP_NAME))
}

#[must_use]
pub fn config_file() -> PathBuf {
    app_data_dir().join("config.json")
}

#[must_use]
pub fn icons_dir() -> PathBuf {
    app_data_dir().join("icons")
}

#[must_use]
pub fn cache_dir() -> PathBuf {
    app_data_dir().join("cache")
}

#[must_use]
pub fn history_file() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn ensure_dirs() -> Result<()> {
    for dir in [app_data_dir(), icons_dir(), cache_dir()] {
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .with_context(|| format!("failed to create directory {}", dir.display()))?;
        }
    }
    Ok(())
}

/// Normalizes a raw CLI path argument from Windows Explorer.
#[must_use]
pub fn clean_cli_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == ' ' || c == '\t' || c == '\r' || c == '\n');
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.exists() {
        return p.canonicalize().ok().or_else(|| Some(p.to_path_buf()));
    }
    let no_slash = trimmed.trim_end_matches(['\\', '/']);
    let p2 = Path::new(no_slash);
    if !no_slash.is_empty() && p2.exists() {
        return p2.canonicalize().ok().or_else(|| Some(p2.to_path_buf()));
    }
    Some(p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_query_from_template() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.build_search_query("Games"), "Games icon png");
    }

    #[test]
    fn deserializes_legacy_provider_and_resolution() {
        let raw = r#"{"default_provider":"google_api","icon_resolution":"multi"}"#;
        let cfg: AppConfig = serde_json::from_str(raw).expect("valid config json");
        assert_eq!(cfg.default_provider, ProviderKind::SteamGridDb);
        assert_eq!(cfg.icon_resolution, IconResolution::Multi);
    }

    #[test]
    fn cleans_quoted_explorer_paths() {
        assert_eq!(
            clean_cli_path(r#" "C:\nonexistent\folder" "#),
            Some(PathBuf::from(r"C:\nonexistent\folder"))
        );
        assert_eq!(clean_cli_path("   "), None);
    }
}
