//! Pure-Rust renderer for shareable 1080×1350 quote card images.

mod raster;
#[cfg(test)]
mod tests;

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::error::{Result, YomuError};
use raster::{
    draw_rounded_rect, draw_text_line, fill_solid, layout_quote_lines, measure_text,
    wrap_and_truncate,
};

/// Fixed output width in pixels for generated quote cards.
pub const QUOTE_CARD_WIDTH: u32 = 1080;
/// Fixed output height in pixels for generated quote cards.
pub const QUOTE_CARD_HEIGHT: u32 = 1350;

const PAD_X: f32 = 64.0;
const PAD_TOP: f32 = 52.0;
pub(crate) const FONT_TIERS: [f32; 7] = [60.0, 54.0, 48.0, 44.0, 40.0, 36.0, 32.0];
pub(crate) const QUOTE_LINE_HEIGHT_RATIO: f32 = 1.40;

/// Visual theme preset for a rendered quote card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuoteCardStyle {
    /// Bright paper surface with dark typography.
    Light,
    /// Deep zinc surface with crisp light typography and emerald accent.
    #[default]
    Dark,
    /// Warm parchment surface with espresso typography.
    Sepia,
}

/// Source location metadata displayed in the quote card footer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuoteLocation {
    /// Optional 1-based page number.
    pub page: Option<usize>,
    /// Optional chapter title or number.
    pub chapter: Option<String>,
    /// Localized label prefixed before the page number (e.g. `"Page"`).
    pub page_label: String,
    /// Localized label prefixed before the chapter name (e.g. `"Chapter"`).
    pub chapter_label: String,
}

/// Input payload describing the quote and attribution to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteCardInput {
    /// Highlighted quote text (must contain non-whitespace characters).
    pub quote: String,
    /// Title of the source book.
    pub book_title: String,
    /// Optional author name.
    pub author: Option<String>,
    /// Page and/or chapter attribution metadata.
    pub location: QuoteLocation,
    /// Selected visual card theme.
    pub style: QuoteCardStyle,
}

/// Rendered RGBA quote card image buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteCardImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Packed RGBA8 pixel data (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

impl QuoteCardImage {
    /// Encodes the RGBA pixel buffer into an in-memory PNG byte vector.
    pub fn encode_png(&self) -> Result<Vec<u8>> {
        let expected_len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| YomuError::InvalidState("quote card dimensions overflow".into()))?;
        if self.rgba.len() != expected_len {
            return Err(YomuError::InvalidState(format!(
                "invalid RGBA buffer length: expected {expected_len}, got {}",
                self.rgba.len()
            )));
        }

        let mut png_bytes = Vec::new();
        let encoder = PngEncoder::new(&mut png_bytes);
        encoder
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|err| YomuError::Parse(format!("failed to encode quote card PNG: {err}")))?;
        Ok(png_bytes)
    }
}

struct CardPalette {
    card_bg: [u8; 4],
    accent: [u8; 4],
    quote_mark: [u8; 4],
    text_primary: [u8; 4],
    text_secondary: [u8; 4],
    text_muted: [u8; 4],
    divider: [u8; 4],
}

impl CardPalette {
    fn for_style(style: QuoteCardStyle) -> Self {
        match style {
            QuoteCardStyle::Dark => Self {
                card_bg: [24, 24, 27, 255],
                accent: [47, 229, 11, 255],
                quote_mark: [47, 229, 11, 78],
                text_primary: [244, 244, 245, 255],
                text_secondary: [161, 161, 170, 255],
                text_muted: [113, 113, 122, 255],
                divider: [255, 255, 255, 30],
            },
            QuoteCardStyle::Light => Self {
                card_bg: [250, 250, 249, 255],
                accent: [22, 163, 74, 255],
                quote_mark: [22, 163, 74, 60],
                text_primary: [24, 24, 27, 255],
                text_secondary: [82, 82, 91, 255],
                text_muted: [113, 113, 122, 255],
                divider: [24, 24, 27, 24],
            },
            QuoteCardStyle::Sepia => Self {
                card_bg: [244, 236, 216, 255],
                accent: [154, 91, 37, 255],
                quote_mark: [154, 91, 37, 64],
                text_primary: [59, 47, 30, 255],
                text_secondary: [107, 89, 65, 255],
                text_muted: [124, 106, 81, 255],
                divider: [59, 47, 30, 34],
            },
        }
    }
}

/// Renders a 1080×1350 quote card image from the supplied input and font slices.
pub fn render_quote_card(
    input: &QuoteCardInput,
    regular_font: &[u8],
    bold_font: &[u8],
) -> Result<QuoteCardImage> {
    let quote_trimmed = input.quote.trim();
    if quote_trimmed.is_empty() {
        return Err(YomuError::InvalidState(
            "quote text cannot be empty or whitespace".into(),
        ));
    }

    let regular = FontRef::try_from_slice(regular_font)
        .map_err(|err| YomuError::Parse(format!("invalid regular font data: {err}")))?;
    let bold = FontRef::try_from_slice(bold_font)
        .map_err(|err| YomuError::Parse(format!("invalid bold font data: {err}")))?;

    let palette = CardPalette::for_style(input.style);
    let mut img = RgbaImage::new(QUOTE_CARD_WIDTH, QUOTE_CARD_HEIGHT);
    fill_solid(&mut img, palette.card_bg);

    let content_x = PAD_X;
    let content_w = QUOTE_CARD_WIDTH as f32 - PAD_X * 2.0;

    draw_rounded_rect(&mut img, content_x, PAD_TOP, 84.0, 6.0, 3.0, palette.accent);

    let open_quote = if bold.glyph_id('\u{201C}') != GlyphId(0) {
        "\u{201C}"
    } else {
        "\""
    };
    let brand = "Yomu";
    let brand_w = measure_text(&bold, 34.0, brand);
    draw_text_line(
        &mut img,
        &bold,
        34.0,
        brand,
        content_x + content_w - brand_w,
        PAD_TOP + 24.0,
        palette.text_muted,
    );

    draw_text_line(
        &mut img,
        &bold,
        72.0,
        open_quote,
        content_x - 4.0,
        PAD_TOP + 72.0,
        palette.quote_mark,
    );

    let quote_top = PAD_TOP + 96.0;
    let divider_y = QUOTE_CARD_HEIGHT as f32 - 210.0;
    let quote_max_h = (divider_y - 28.0) - quote_top;
    let (quote_size, quote_lines) =
        layout_quote_lines(&regular, quote_trimmed, content_w, quote_max_h);
    let line_height = quote_size * QUOTE_LINE_HEIGHT_RATIO;
    let total_text_h = (quote_lines.len() as f32 - 1.0).max(0.0) * line_height + quote_size;
    let centered_top = quote_top + ((quote_max_h - total_text_h).max(0.0) * 0.40);
    let first_baseline = centered_top + regular.as_scaled(PxScale::from(quote_size)).ascent();

    for (idx, line) in quote_lines.iter().enumerate() {
        draw_text_line(
            &mut img,
            &regular,
            quote_size,
            line,
            content_x,
            first_baseline + (idx as f32) * line_height,
            palette.text_primary,
        );
    }

    draw_rounded_rect(
        &mut img,
        content_x,
        divider_y,
        content_w,
        2.0,
        1.0,
        palette.divider,
    );

    let footer_w = content_w;
    let title_lines = wrap_and_truncate(&bold, 36.0, input.book_title.trim(), footer_w, 2);
    let mut cursor_y = divider_y + 28.0 + bold.as_scaled(PxScale::from(36.0)).ascent();

    for line in &title_lines {
        draw_text_line(
            &mut img,
            &bold,
            36.0,
            line,
            content_x,
            cursor_y,
            palette.text_primary,
        );
        cursor_y += 44.0;
    }

    if let Some(author) = input
        .author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(line) = wrap_and_truncate(&regular, 28.0, author, footer_w, 1).first()
    {
        cursor_y += 4.0;
        draw_text_line(
            &mut img,
            &regular,
            28.0,
            line,
            content_x,
            cursor_y,
            palette.text_secondary,
        );
        cursor_y += 36.0;
    }

    if let Some(location_text) = format_location(&input.location)
        && let Some(line) = wrap_and_truncate(&regular, 32.0, &location_text, footer_w, 1).first()
    {
        cursor_y += 6.0;
        draw_text_line(
            &mut img,
            &regular,
            32.0,
            line,
            content_x,
            cursor_y,
            palette.text_muted,
        );
    }

    Ok(QuoteCardImage {
        width: QUOTE_CARD_WIDTH,
        height: QUOTE_CARD_HEIGHT,
        rgba: img.into_raw(),
    })
}

/// Formats optional page and chapter metadata without dangling separators.
pub(crate) fn format_location(location: &QuoteLocation) -> Option<String> {
    let page_part = location.page.map(|page| {
        let label = location.page_label.trim();
        if label.is_empty() {
            page.to_string()
        } else {
            format!("{label} {page}")
        }
    });

    let chapter_part = location
        .chapter
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|chapter| {
            let label = location.chapter_label.trim();
            if label.is_empty() || chapter.to_lowercase().starts_with(&label.to_lowercase()) {
                chapter.to_string()
            } else {
                format!("{label} {chapter}")
            }
        });

    match (page_part, chapter_part) {
        (Some(p), Some(c)) => Some(format!("{p} \u{2022} {c}")),
        (Some(p), None) => Some(p),
        (None, Some(c)) => Some(c),
        (None, None) => None,
    }
}
