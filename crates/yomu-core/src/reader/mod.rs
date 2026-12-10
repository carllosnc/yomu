//! Reader engines and shared reading preferences for Yomu.

use serde::{Deserialize, Serialize};

mod epub_blocks;
mod epub_parse;
mod epub_sanitize;
#[cfg(test)]
mod epub_tests;
mod epub_toc;
pub mod image_archive;
mod mobi_parse;
pub mod pdf;
pub mod pdf_links;
pub mod pdf_text;
pub mod text_book;

pub use image_archive::ImageArchiveReader;
pub use pdf::{PdfReader, RenderedPage};
pub use pdf_links::{PdfLink, PdfLinkTarget};
pub use pdf_text::{PdfGlyphBox, PdfTextPage};
pub use text_book::{
    BookMetadata, Chapter, InlineStyleKind, TextBlock, TextBookReader, TextSpan, TocEntry,
};

/// Reading direction for page-based media.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingDirection {
    /// Left-to-right (western comics).
    #[default]
    Ltr,
    /// Right-to-left (manga).
    Rtl,
    /// Top-to-bottom continuous vertical (webtoon).
    Vertical,
}

/// Page layout mode for image-based readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageLayout {
    /// Display a single page at a time.
    #[default]
    SinglePage,
    /// Display two pages side-by-side.
    DoublePage,
    /// Continuous vertical scrolling list.
    ContinuousScroll,
}

/// Zoom/fit strategy for image-based readers.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoomMode {
    /// Fit page width to viewport width.
    FitWidth,
    /// Fit page height to viewport height.
    FitHeight,
    /// Fit entire page inside viewport.
    #[default]
    FitPage,
    /// Render at original pixel dimensions (1:1).
    Original,
    /// Custom zoom multiplier (e.g. `1.25`).
    Custom(f32),
}
