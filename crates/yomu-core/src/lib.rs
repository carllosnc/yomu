//! Pure domain models, errors, and state primitives for Yomu.
//!
//! This crate is strictly UI-agnostic and must never depend on `gpui` or OS windowing crates.

#![warn(missing_docs)]

/// Domain error types and `Result` alias.
pub mod error;
/// Core application state and language primitives.
pub mod state;

pub use error::{Result, YomuError};
pub use state::{AppInfo, AppState, Language, ThemeMode};
