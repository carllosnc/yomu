//! Persistent automatic reading progress store.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use yomu_core::{PageLayout, ReadingDirection, Result, YomuError};

/// Current reading position inside an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReadingPosition {
    /// Zero-based page index for image media.
    Page {
        /// Current 0-based page index.
        page: usize,
    },
    /// Chapter index and scroll offset for text media.
    Chapter {
        /// Zero-based chapter index.
        chapter_index: usize,
        /// Vertical scroll offset in logical pixels.
        scroll_offset: f32,
    },
}

/// Stored progress and per-item reading overrides for a single library item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingProgress {
    /// Last saved position.
    pub position: ReadingPosition,
    /// Total pages or chapters.
    pub total: usize,
    /// Whether the user reached the end.
    pub completed: bool,
    /// Unix timestamp (seconds) of last open.
    pub last_opened_unix: u64,
    /// Optional per-item reading direction override.
    pub reading_direction: Option<ReadingDirection>,
    /// Optional per-item page layout override.
    pub page_layout: Option<PageLayout>,
}

impl Default for ReadingProgress {
    fn default() -> Self {
        Self {
            position: ReadingPosition::Page { page: 0 },
            total: 0,
            completed: false,
            last_opened_unix: 0,
            reading_direction: None,
            page_layout: None,
        }
    }
}

/// Map of item keys to [`ReadingProgress`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgressMap {
    /// Progress entries keyed by [`item_key`].
    pub items: HashMap<String, ReadingProgress>,
}

/// Computes a stable key for a library item, preferring a relative path under `root`.
pub fn item_key(root: Option<&Path>, item_path: &Path) -> String {
    let rel = root
        .and_then(|r| item_path.strip_prefix(r).ok())
        .unwrap_or(item_path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Manages loading and saving [`ProgressMap`] to a TOML file on disk.
#[derive(Debug, Clone)]
pub struct ProgressStore {
    path: PathBuf,
}

impl ProgressStore {
    /// Creates a store targeting the OS standard config directory.
    pub fn default_location() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::at_path(base.join("yomu").join("progress.toml"))
    }

    /// Creates a store targeting a specific file path (useful for tests).
    pub fn at_path(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the underlying progress file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads progress from disk, returning an empty [`ProgressMap`] if missing or invalid.
    pub fn load(&self) -> ProgressMap {
        if !self.path.exists() {
            debug!(path = %self.path.display(), "Progress file not found, using empty map");
            return ProgressMap::default();
        }
        match fs::read_to_string(&self.path) {
            Ok(contents) => match toml::from_str::<ProgressMap>(&contents) {
                Ok(parsed) => parsed,
                Err(err) => {
                    warn!(path = %self.path.display(), error = %err, "Failed to parse progress TOML");
                    ProgressMap::default()
                }
            },
            Err(err) => {
                warn!(path = %self.path.display(), error = %err, "Failed to read progress file");
                ProgressMap::default()
            }
        }
    }

    /// Persists progress to disk, creating parent directories if needed.
    pub fn save(&self, map: &ProgressMap) -> Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let serialized =
            toml::to_string_pretty(map).map_err(|err| YomuError::Serialization(err.to_string()))?;
        fs::write(&self.path, serialized)?;
        debug!(path = %self.path.display(), "Saved reading progress");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn progress_store_round_trip_and_corrupted_fallback() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("progress.toml");
        let store = ProgressStore::at_path(&path);

        assert!(store.load().items.is_empty());

        let mut map = ProgressMap::default();
        map.items.insert(
            "Mangas/Vol 01.cbz".to_string(),
            ReadingProgress {
                position: ReadingPosition::Page { page: 42 },
                total: 180,
                completed: false,
                last_opened_unix: 1_700_000_000,
                reading_direction: Some(ReadingDirection::Rtl),
                page_layout: Some(PageLayout::DoublePage),
            },
        );
        store.save(&map).expect("save");
        assert_eq!(store.load(), map);

        std::fs::write(&path, "not = [valid").expect("corrupt");
        assert!(store.load().items.is_empty());
    }

    #[test]
    fn item_key_uses_relative_path_when_under_root() {
        let root = Path::new("D:/Library");
        let item = Path::new("D:/Library/Mangas/Vol 01.cbz");
        assert_eq!(item_key(Some(root), item), "Mangas/Vol 01.cbz");
    }
}
