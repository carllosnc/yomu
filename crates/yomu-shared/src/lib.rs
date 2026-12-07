//! Shared infrastructure for Yomu: persistent settings and localization.

#![warn(missing_docs)]

/// Localized UI string tables.
pub mod i18n;
/// Persistent TOML settings management.
pub mod settings;

pub use i18n::Strings;
pub use settings::{AppSettings, SettingsStore};
