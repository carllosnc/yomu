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
    draw_rounded_border, draw_rounded_rect, draw_text_line, fill_vertical_gradient,
    layout_quote_lines, measure_text, wrap_and_truncate,
};

/// Fixed output width in pixels for generated quote cards.
pub const QUOTE_CARD_WIDTH: u32 = 1080;
/// Fixed output height in pixels for generated quote cards.
pub const QUOTE_CARD_HEIGHT: u32 = 1350;

const CARD_MARGIN_X: i32 = 72;
const CARD_MARGIN_Y: i32 = 84;
const CARD_RADIUS: f32 = 32.0;
const CONTENT_INSET_X: f32 = 80.0;
pub(crate) const FONT_TIERS: [f32; 3] = [46.0, 38.0, 32.0];
pub(crate) const QUOTE_LINE_HEIGHT_RATIO: f32 = 1.42;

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
    bg_top: [u8; 4],
    bg_bottom: [u8; 4],
    card_bg: [u8; 4],
    card_border: [u8; 4],
    shadow: [u8; 4],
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
                bg_top: [9, 9, 11, 255],
                bg_bottom: [17, 17, 19, 255],
                card_bg: [24, 24, 27, 248],
                card_border: [255, 255, 255, 26],
                shadow: [0, 0, 0, 88],
                accent: [47, 229, 11, 255],
                quote_mark: [47, 229, 11, 78],
                text_primary: [244, 244, 245, 255],
                text_secondary: [161, 161, 170, 255],
                text_muted: [113, 113, 122, 255],
                divider: [255, 255, 255, 30],
            },
            QuoteCardStyle::Light => Self {
                bg_top: [244, 244, 245, 255],
                bg_bottom: [228, 228, 231, 255],
                card_bg: [250, 250, 249, 252],
                card_border: [24, 24, 27, 26],
                shadow: [24, 24, 27, 22],
                accent: [22, 163, 74, 255],
                quote_mark: [22, 163, 74, 60],
                text_primary: [24, 24, 27, 255],
                text_secondary: [82, 82, 91, 255],
                text_muted: [113, 113, 122, 255],
                divider: [24, 24, 27, 24],
            },
            QuoteCardStyle::Sepia => Self {
                bg_top: [235, 224, 198, 255],
                bg_bottom: [223, 209, 176, 255],
                card_bg: [244, 236, 216, 252],
                card_border: [59, 47, 30, 34],
                shadow: [59, 47, 30, 28],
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
    fill_vertical_gradient(&mut img, palette.bg_top, palette.bg_bottom);

    let card_x = CARD_MARGIN_X as f32;
    let card_y = CARD_MARGIN_Y as f32;
    let card_w = (QUOTE_CARD_WIDTH as i32 - CARD_MARGIN_X * 2) as f32;
    let card_h = (QUOTE_CARD_HEIGHT as i32 - CARD_MARGIN_Y * 2) as f32;

    draw_rounded_rect(
        &mut img,
        card_x,
        card_y + 16.0,
        card_w,
        card_h,
        CARD_RADIUS,
        palette.shadow,
    );
    draw_rounded_rect(
        &mut img,
        card_x,
        card_y,
        card_w,
        card_h,
        CARD_RADIUS,
        palette.card_bg,
    );
    draw_rounded_border(
        &mut img,
        card_x,
        card_y,
        card_w,
        card_h,
        CARD_RADIUS,
        palette.card_border,
    );

    let content_x = card_x + CONTENT_INSET_X;
    let content_w = card_w - CONTENT_INSET_X * 2.0;

    draw_rounded_rect(
        &mut img,
        content_x,
        card_y + 68.0,
        84.0,
        6.0,
        3.0,
        palette.accent,
    );

    let open_quote = if bold.glyph_id('\u{201C}') != GlyphId(0) {
        "\u{201C}"
    } else {
        "\""
    };
    draw_text_line(
        &mut img,
        &bold,
        104.0,
        open_quote,
        content_x - 4.0,
        card_y + 186.0,
        palette.quote_mark,
    );

    let quote_top = card_y + 236.0;
    let divider_y = card_y + card_h - 244.0;
    let quote_max_h = (divider_y - 36.0) - quote_top;
    let (quote_size, quote_lines) =
        layout_quote_lines(&regular, quote_trimmed, content_w, quote_max_h);
    let line_height = quote_size * QUOTE_LINE_HEIGHT_RATIO;
    let first_baseline = quote_top + regular.as_scaled(PxScale::from(quote_size)).ascent();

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

    let footer_w = content_w - 110.0;
    let title_lines = wrap_and_truncate(&bold, 28.0, input.book_title.trim(), footer_w, 2);
    let mut cursor_y = divider_y + 42.0 + bold.as_scaled(PxScale::from(28.0)).ascent();

    for line in &title_lines {
        draw_text_line(
            &mut img,
            &bold,
            28.0,
            line,
            content_x,
            cursor_y,
            palette.text_primary,
        );
        cursor_y += 36.0;
    }

    if let Some(author) = input
        .author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(line) = wrap_and_truncate(&regular, 22.0, author, footer_w, 1).first()
    {
        cursor_y += 4.0;
        draw_text_line(
            &mut img,
            &regular,
            22.0,
            line,
            content_x,
            cursor_y,
            palette.text_secondary,
        );
        cursor_y += 30.0;
    }

    if let Some(location_text) = format_location(&input.location)
        && let Some(line) = wrap_and_truncate(&regular, 19.0, &location_text, footer_w, 1).first()
    {
        cursor_y += 6.0;
        draw_text_line(
            &mut img,
            &regular,
            19.0,
            line,
            content_x,
            cursor_y,
            palette.text_muted,
        );
    }

    let brand = "Yomu";
    let brand_w = measure_text(&bold, 20.0, brand);
    draw_text_line(
        &mut img,
        &bold,
        20.0,
        brand,
        content_x + content_w - brand_w,
        card_y + card_h - 62.0,
        palette.text_muted,
    );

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
