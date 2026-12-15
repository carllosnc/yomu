//! Background page source abstraction for image archives and PDFs.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{IntoElement, ParentElement, RenderImage, Styled, div};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{
    ImageArchiveReader, MediaFormat, PageLayout, PdfLink, PdfReader, PdfTextPage, ReadingDirection,
    Result, ZoomMode,
};
use yomu_shared::{ReaderTheme, ReadingPosition, ReadingProgress};

use crate::theme;

pub(super) fn zoom_label(zoom: ZoomMode) -> String {
    match zoom {
        ZoomMode::FitPage => "Fit".to_string(),
        ZoomMode::FitWidth => "Fit W".to_string(),
        ZoomMode::FitHeight => "Fit H".to_string(),
        ZoomMode::Original => "100%".to_string(),
        ZoomMode::Custom(s) => format!("{}%", (s * 100.0).round() as i32),
    }
}

pub(super) fn compute_draw_size_for_dims(
    raw_w: f32,
    raw_h: f32,
    viewport: (f32, f32),
    zoom: ZoomMode,
) -> (f32, f32) {
    let raw_w = raw_w.max(1.0);
    let raw_h = raw_h.max(1.0);
    let avail_w = (viewport.0 - 32.0).max(120.0);
    let avail_h = (viewport.1 - 32.0).max(120.0);
    let fit_scale = (avail_w / raw_w).min(avail_h / raw_h);
    let fit_w = raw_w * fit_scale;
    let fit_h = raw_h * fit_scale;

    match zoom {
        ZoomMode::FitPage | ZoomMode::FitHeight | ZoomMode::Original => (fit_w, fit_h),
        ZoomMode::FitWidth => (avail_w, raw_h * (avail_w / raw_w)),
        ZoomMode::Custom(s) => (fit_w * s, fit_h * s),
    }
}

pub(super) fn compute_page_draw_size(
    render_img: &RenderImage,
    viewport: (f32, f32),
    zoom: ZoomMode,
) -> (f32, f32) {
    let sz = render_img.size(0);
    compute_draw_size_for_dims(sz.width.0 as f32, sz.height.0 as f32, viewport, zoom)
}

pub(super) fn loading_page_placeholder(_index: usize) -> gpui::AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .px_3()
                .py_1p5()
                .rounded(theme::radius_md())
                .bg(theme::surface_low())
                .text_xs()
                .text_color(theme::text_muted())
                .child("Loading..."),
        )
        .into_any_element()
}

pub(super) fn build_image_progress(
    current_page: usize,
    total_pages: usize,
    direction: ReadingDirection,
    layout: PageLayout,
) -> ReadingProgress {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ReadingProgress {
        position: ReadingPosition::Page { page: current_page },
        total: total_pages,
        completed: total_pages > 0 && current_page + 1 >= total_pages,
        last_opened_unix: now,
        reading_direction: Some(direction),
        page_layout: Some(layout),
    }
}

#[derive(Clone)]
pub(super) enum PageSource {
    Archive(Arc<ImageArchiveReader>),
    Pdf(Arc<PdfReader>),
}

impl PageSource {
    pub(super) fn open(path: &Path, format: MediaFormat) -> Result<Self> {
        if format == MediaFormat::Pdf {
            PdfReader::open(path).map(|r| Self::Pdf(Arc::new(r)))
        } else {
            ImageArchiveReader::open(path).map(|r| Self::Archive(Arc::new(r)))
        }
    }

    pub(super) fn is_pdf(&self) -> bool {
        matches!(self, Self::Pdf(_))
    }

    pub(super) fn extract_text(&self, index: usize) -> Option<Arc<PdfTextPage>> {
        match self {
            Self::Archive(_) => None,
            Self::Pdf(reader) => reader.extract_text(index).ok().map(Arc::new),
        }
    }

    pub(super) fn extract_links(&self, index: usize) -> Option<Vec<PdfLink>> {
        match self {
            Self::Archive(_) => None,
            Self::Pdf(reader) => reader.extract_links(index).ok(),
        }
    }

    pub(super) fn page_count(&self) -> usize {
        match self {
            Self::Archive(r) => r.page_count(),
            Self::Pdf(r) => r.page_count(),
        }
    }

    pub(super) fn decode_page(
        &self,
        index: usize,
        pdf_theme: ReaderTheme,
    ) -> Option<Arc<RenderImage>> {
        self.decode_scaled(index, pdf_theme, Some((1920, 1920)), 2.0)
    }

    pub(super) fn decode_thumbnail(
        &self,
        index: usize,
        pdf_theme: ReaderTheme,
    ) -> Option<Arc<RenderImage>> {
        self.decode_scaled(index, pdf_theme, Some((240, 320)), 0.5)
    }

    fn decode_scaled(
        &self,
        index: usize,
        pdf_theme: ReaderTheme,
        thumb_bounds: Option<(u32, u32)>,
        pdf_scale: f32,
    ) -> Option<Arc<RenderImage>> {
        let rgba = match self {
            Self::Archive(reader) => {
                let bytes = reader.page_bytes(index).ok()?;
                let decoded = image::load_from_memory(&bytes).ok()?;
                let mut img = match thumb_bounds {
                    Some((w, h)) => decoded.thumbnail(w, h).into_rgba8(),
                    None => decoded.into_rgba8(),
                };
                swap_rb_in_place(&mut img);
                img
            }
            Self::Pdf(reader) => {
                let page = reader.render_page_rgba(index, pdf_scale).ok()?;
                let mut img = RgbaImage::from_raw(page.width, page.height, page.rgba)?;
                apply_pdf_theme_and_bgra(&mut img, pdf_theme, &page.image_rects);
                img
            }
        };
        Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])))
    }
}

fn swap_rb_in_place(rgba: &mut RgbaImage) {
    for px_bytes in rgba.as_chunks_mut::<4>().0 {
        px_bytes.swap(0, 2);
    }
}

fn apply_pdf_theme_and_bgra(rgba: &mut RgbaImage, theme: ReaderTheme, image_rects: &[[f32; 4]]) {
    apply_pdf_theme(rgba, theme, image_rects);
    swap_rb_in_place(rgba);
}

pub(super) fn apply_pdf_theme(rgba: &mut RgbaImage, theme: ReaderTheme, image_rects: &[[f32; 4]]) {
    if theme == ReaderTheme::Light {
        return;
    }
    let w = rgba.width();
    let h = rgba.height();
    if w == 0 || h == 0 {
        return;
    }
    let px_rects: Vec<[u32; 4]> = image_rects
        .iter()
        .map(|r| {
            [
                (r[0] * w as f32).floor() as u32,
                (r[1] * h as f32).floor() as u32,
                (r[2] * w as f32).ceil() as u32,
                (r[3] * h as f32).ceil() as u32,
            ]
        })
        .collect();

    let raw: &mut [u8] = rgba.as_mut();
    if px_rects.is_empty() {
        for px_bytes in raw.as_chunks_mut::<4>().0 {
            tint_pixel(&mut px_bytes[..3], theme);
        }
        return;
    }
    let row_bytes = (w as usize) * 4;
    let mut row_spans: Vec<(u32, u32)> = Vec::with_capacity(px_rects.len());
    for y in 0..h {
        row_spans.clear();
        for r in &px_rects {
            if y >= r[1] && y < r[3] {
                let x0 = r[0].min(w);
                let x1 = r[2].min(w);
                if x0 < x1 {
                    row_spans.push((x0, x1));
                }
            }
        }
        let row = &mut raw[(y as usize) * row_bytes..(y as usize + 1) * row_bytes];
        if row_spans.is_empty() {
            for px_bytes in row.as_chunks_mut::<4>().0 {
                tint_pixel(&mut px_bytes[..3], theme);
            }
            continue;
        }
        row_spans.sort_unstable_by_key(|s| s.0);
        let mut cursor = 0u32;
        for &(x0, x1) in &row_spans {
            if x0 > cursor {
                let slice = &mut row[(cursor as usize) * 4..(x0 as usize) * 4];
                for px_bytes in slice.as_chunks_mut::<4>().0 {
                    tint_pixel(&mut px_bytes[..3], theme);
                }
            }
            cursor = cursor.max(x1);
        }
        if cursor < w {
            let slice = &mut row[(cursor as usize) * 4..(w as usize) * 4];
            for px_bytes in slice.as_chunks_mut::<4>().0 {
                tint_pixel(&mut px_bytes[..3], theme);
            }
        }
    }
}

#[inline]
fn tint_pixel(px_bytes: &mut [u8], theme: ReaderTheme) {
    match theme {
        ReaderTheme::Light => {}
        ReaderTheme::Sepia => {
            px_bytes[0] = ((u16::from(px_bytes[0]) * 244) / 255) as u8;
            px_bytes[1] = ((u16::from(px_bytes[1]) * 236) / 255) as u8;
            px_bytes[2] = ((u16::from(px_bytes[2]) * 216) / 255) as u8;
        }
        ReaderTheme::Dark => {
            let r = i32::from(px_bytes[0]);
            let g = i32::from(px_bytes[1]);
            let b = i32::from(px_bytes[2]);
            let lum = (r + g + b) / 3;
            let target_lum = 30 + ((255 - lum) * 200) / 255;
            px_bytes[0] = (target_lum + (r - lum)).clamp(0, 255) as u8;
            px_bytes[1] = (target_lum + (g - lum)).clamp(0, 255) as u8;
            px_bytes[2] = (target_lum + (b - lum)).clamp(0, 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_pdf_theme_transforms_dark_and_sepia() {
        let mut img =
            RgbaImage::from_raw(2, 1, vec![255, 255, 255, 255, 0, 0, 0, 255]).expect("rgba");
        apply_pdf_theme(&mut img, ReaderTheme::Dark, &[]);
        let raw = img.as_raw();
        assert_eq!(&raw[0..3], &[30, 30, 30]);
        assert_eq!(&raw[4..7], &[230, 230, 230]);

        let mut sepia = RgbaImage::from_raw(1, 1, vec![255, 255, 255, 255]).expect("rgba");
        apply_pdf_theme(&mut sepia, ReaderTheme::Sepia, &[]);
        assert_eq!(&sepia.as_raw()[0..3], &[244, 236, 216]);

        // Pixels inside an embedded raster image rect must keep original colors.
        let mut with_photo =
            RgbaImage::from_raw(2, 1, vec![255, 255, 255, 255, 200, 100, 50, 255]).expect("rgba");
        apply_pdf_theme(&mut with_photo, ReaderTheme::Dark, &[[0.5, 0.0, 1.0, 1.0]]);
        assert_eq!(&with_photo.as_raw()[0..3], &[30, 30, 30]);
        assert_eq!(&with_photo.as_raw()[4..7], &[200, 100, 50]);
    }
}
