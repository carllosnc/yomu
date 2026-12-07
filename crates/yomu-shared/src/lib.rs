//! Shared infrastructure for Yomu: persistent settings and localization.

#![warn(missing_docs)]

/// Localized UI string tables.
pub mod i18n;
/// Persistent reading progress store.
pub mod progress;
/// Persistent TOML settings management.
pub mod settings;

pub use i18n::Strings;
pub use progress::{ProgressMap, ProgressStore, ReadingPosition, ReadingProgress, item_key};
pub use settings::{AppSettings, ReaderTheme, SettingsStore};
