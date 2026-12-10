//! Pure domain models, errors, and state primitives for Yomu.
//!
//! This crate is strictly UI-agnostic and must never depend on `gpui` or OS windowing crates.

#![warn(missing_docs)]

/// Domain error types and `Result` alias.
pub mod error;
/// Library domain models and OS-folder scanner.
pub mod library;
/// Natural (numeric-aware) string comparison.
pub mod natural_sort;
/// Pure-Rust quote card image renderer.
pub mod quote_card;
/// Media readers and reading preferences.
pub mod reader;
/// Core application state and language primitives.
pub mod state;

pub use error::{Result, YomuError};
pub use library::{CategoryNode, LibraryItem, LibraryScanner, LibraryTree, MediaFormat, MediaKind};
pub use natural_sort::natural_cmp;
pub use quote_card::{
    QuoteCardImage, QuoteCardInput, QuoteCardStyle, QuoteLocation, render_quote_card,
};
pub use reader::{
    BookMetadata, Chapter, ImageArchiveReader, InlineStyleKind, PageLayout, PdfGlyphBox, PdfLink,
    PdfLinkTarget, PdfReader, PdfTextPage, ReadingDirection, RenderedPage, TextBlock,
    TextBookReader, TextSpan, TocEntry, ZoomMode,
};
pub use state::{AppInfo, AppState, Language, ThemeMode};
