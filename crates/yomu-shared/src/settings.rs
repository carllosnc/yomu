use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use yomu_core::{Language, PageLayout, ReadingDirection, Result, YomuError};

const APP_DIR_NAME: &str = "yomu";
const SETTINGS_FILE_NAME: &str = "settings.toml";

/// Color theme for text book reading mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReaderTheme {
    /// Dark background with light text (default).
    #[default]
    Dark,
    /// Light paper-white background.
    Light,
    /// Warm sepia background.
    Sepia,
}

/// Persistent user preferences stored as TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Preferred UI language.
    pub language: Language,
    /// Preferred color theme.
    pub theme: yomu_core::ThemeMode,
    /// Saved window X position in logical pixels.
    pub window_x: Option<f32>,
    /// Saved window Y position in logical pixels.
    pub window_y: Option<f32>,
    /// Saved window width in logical pixels.
    pub window_width: f32,
    /// Saved window height in logical pixels.
    pub window_height: f32,
    /// Configured OS library root directories.
    pub library_roots: Vec<PathBuf>,
    /// Default reading direction for comics/manga.
    pub default_reading_direction: ReadingDirection,
    /// Default page layout for comics/manga.
    pub default_page_layout: PageLayout,
    /// Font size in logical pixels for book reading.
    pub reader_font_size: f32,
    /// Line height multiplier for book reading.
    pub reader_line_height: f32,
    /// Color theme for book reading.
    pub reader_theme: ReaderTheme,
    /// Color theme for PDF reading.
    pub pdf_theme: ReaderTheme,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: yomu_core::ThemeMode::Dark,
            window_x: None,
            window_y: None,
            window_width: 960.0,
            window_height: 640.0,
            library_roots: Vec::new(),
            default_reading_direction: ReadingDirection::Ltr,
            default_page_layout: PageLayout::SinglePage,
            reader_font_size: 17.0,
            reader_line_height: 1.65,
            reader_theme: ReaderTheme::Dark,
            pdf_theme: ReaderTheme::Light,
        }
    }
}

/// Manages loading and saving [`AppSettings`] to a TOML file on disk.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// Creates a store targeting the OS standard config directory.
    pub fn default_location() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::at_path(base.join(APP_DIR_NAME).join(SETTINGS_FILE_NAME))
    }

    /// Creates a store targeting a specific file path (useful for tests).
    pub fn at_path(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the underlying configuration file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads settings from disk, returning [`AppSettings::default()`] if the file does not exist.
    pub fn load(&self) -> AppSettings {
        if !self.path.exists() {
            debug!(path = %self.path.display(), "Settings file not found, using defaults");
            return AppSettings::default();
        }

        match fs::read_to_string(&self.path) {
            Ok(contents) => match toml::from_str::<AppSettings>(&contents) {
                Ok(parsed) => parsed,
                Err(err) => {
                    warn!(
                        path = %self.path.display(),
                        error = %err,
                        "Failed to parse settings TOML; falling back to defaults"
                    );
                    AppSettings::default()
                }
            },
            Err(err) => {
                warn!(
                    path = %self.path.display(),
                    error = %err,
                    "Failed to read settings file; falling back to defaults"
                );
                AppSettings::default()
            }
        }
    }

    /// Persists settings to disk, creating parent directories if needed.
    pub fn save(&self, settings: &AppSettings) -> Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        let serialized = toml::to_string_pretty(settings)
            .map_err(|err| YomuError::Serialization(err.to_string()))?;
        fs::write(&self.path, serialized)?;
        debug!(path = %self.path.display(), "Saved settings");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_settings_path(name: &str) -> PathBuf {
        let unique = format!(
            "yomu_test_{}_{}_{}.toml",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        std::env::temp_dir().join("desk_rust_tests").join(unique)
    }

    #[test]
    fn load_missing_returns_defaults() {
        let path = temp_settings_path("missing");
        let store = SettingsStore::at_path(&path);
        assert_eq!(store.load(), AppSettings::default());
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = temp_settings_path("round_trip");
        let store = SettingsStore::at_path(&path);

        let custom = AppSettings {
            language: Language::Pt,
            theme: yomu_core::ThemeMode::Light,
            window_x: Some(120.0),
            window_y: Some(80.0),
            window_width: 1280.0,
            window_height: 720.0,
            library_roots: vec![PathBuf::from("D:/Books")],
            default_reading_direction: ReadingDirection::Rtl,
            default_page_layout: PageLayout::DoublePage,
            reader_font_size: 20.0,
            reader_line_height: 1.8,
            reader_theme: ReaderTheme::Sepia,
            pdf_theme: ReaderTheme::Dark,
        };

        store.save(&custom).expect("save should succeed");
        let loaded = store.load();
        assert_eq!(loaded, custom);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn corrupted_toml_falls_back_to_defaults() {
        let path = temp_settings_path("corrupted");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create temp dir");
        }
        fs::write(&path, "not = [valid toml").expect("write invalid toml");

        let store = SettingsStore::at_path(&path);
        assert_eq!(store.load(), AppSettings::default());

        let _ = fs::remove_file(&path);
    }
}
