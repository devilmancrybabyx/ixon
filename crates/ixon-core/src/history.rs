//! Tracks previously customized folders, shortcuts, and files.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::history_file;

const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub target_path: String,
    pub target_name: String,
    pub ico_path: String,
    pub title: String,
    pub is_dir: bool,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Default)]
pub struct HistoryStore {
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    /// Loads history from `%LOCALAPPDATA%\ixon\history.json`.
    pub fn load() -> Self {
        let path = history_file();
        if let Ok(raw) = fs::read_to_string(path)
            && let Ok(entries) = serde_json::from_str::<Vec<HistoryEntry>>(&raw)
        {
            return Self { entries };
        }
        Self::default()
    }

    pub fn save(&self) -> Result<()> {
        let path = history_file();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(&self.entries)
            .context("failed to serialize history")?;
        fs::write(&tmp, json).with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("failed to replace {}", path.display()))?;
        Ok(())
    }

    pub fn add_entry(&mut self, target_path: &Path, ico_path: &Path, title: &str) {
        let target_str = strip_verbatim(&target_path.to_string_lossy());
        let ico_str = strip_verbatim(&ico_path.to_string_lossy());
        self.entries
            .retain(|e| !e.target_path.eq_ignore_ascii_case(&target_str));

        let target_name = target_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| target_str.clone());
        let clean_title = if title.trim().is_empty() {
            target_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| target_name.clone())
        } else {
            title.trim().to_owned()
        };
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        self.entries.insert(
            0,
            HistoryEntry {
                target_path: target_str,
                target_name,
                ico_path: ico_str,
                title: clean_title,
                is_dir: target_path.is_dir(),
                timestamp,
            },
        );
        self.entries.truncate(MAX_HISTORY_ENTRIES);
        let _ = self.save();
    }

    pub fn remove_entry(&mut self, target_path: &str) {
        let target_clean = strip_verbatim(target_path);
        self.entries
            .retain(|e| !e.target_path.eq_ignore_ascii_case(&target_clean));
        let _ = self.save();
    }

    #[must_use]
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Returns lowercase canonical paths of all `.ico` files still tracked by history.
    #[must_use]
    pub fn referenced_icon_paths(&self) -> HashSet<PathBuf> {
        self.entries
            .iter()
            .map(|e| PathBuf::from(&e.ico_path))
            .collect()
    }
}

/// Strips Windows extended-length prefix (`\\?\`) so paths look clean in Explorer and UI.
#[must_use]
pub fn strip_verbatim(s: &str) -> String {
    s.strip_prefix(r"\\?\").unwrap_or(s).to_owned()
}
