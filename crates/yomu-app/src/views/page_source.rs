//! Background page source abstraction for image archives and PDFs.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{IntoElement, ParentElement, RenderImage, ScrollHandle, Styled, Task, div, px};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{
    ImageArchiveReader, MediaFormat, PageLayout, PdfLink, PdfReader, PdfTextPage, ReadingDirection,
    Result, ZoomMode,
};
use yomu_shared::{ReaderTheme, ReadingPosition, ReadingProgress};

use crate::theme;

pub(super) const ANIM_TICK_MS: u64 = 16;
const ZOOM_ANIM_DURATION: Duration = Duration::from_millis(140);
const SLIDE_ANIM_DURATION: Duration = Duration::from_millis(160);
const SCROLL_ANIM_DURATION: Duration = Duration::from_millis(140);

pub(super) fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    1.0 - (1.0 - clamped).powi(3)
}

#[derive(Clone, Copy)]
pub(super) struct ZoomAnim {
    from: f32,
    to: f32,
    started_at: Instant,
}

impl ZoomAnim {
    pub(super) fn new(from: f32, to: f32) -> Self {
        Self {
            from,
            to,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / ZOOM_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.from + (self.to - self.from) * eased, t >= 1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct SlideAnim {
    direction: f32,
    started_at: Instant,
}

impl SlideAnim {
    pub(super) fn new(direction: f32) -> Self {
        Self {
            direction,
            started_at: Instant::now(),
        }
    }

    pub(super) fn offset_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SLIDE_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.direction * 36.0 * (1.0 - eased), t >= 1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScrollAnim {
    from_y: f32,
    pub(super) to_y: f32,
    started_at: Instant,
}

impl ScrollAnim {
    pub(super) fn new(from_y: f32, to_y: f32) -> Self {
        Self {
            from_y,
            to_y,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SCROLL_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.from_y + (self.to_y - self.from_y) * eased, t >= 1.0)
    }
}

#[derive(Default)]
pub(super) struct ReaderAnims {
    pub(super) zoom: Option<ZoomAnim>,
    pub(super) slide: Option<SlideAnim>,
    pub(super) scroll: Option<ScrollAnim>,
    pub(super) task: Option<Task<()>>,
}

impl ReaderAnims {
    pub(super) fn is_active(&self) -> bool {
        self.zoom.is_some() || self.slide.is_some() || self.scroll.is_some()
    }

    pub(super) fn eval_zoom(&mut self, base: ZoomMode, now: Instant) -> ZoomMode {
        match self.zoom {
            Some(anim) => {
                let (val, done) = anim.value_at(now);
                if done {
                    self.zoom = None;
                }
                ZoomMode::Custom(val)
            }
            None => base,
        }
    }

    pub(super) fn eval_slide(&mut self, now: Instant) -> f32 {
        match self.slide {
            Some(anim) => {
                let (offset, done) = anim.offset_at(now);
                if done {
                    self.slide = None;
                }
                offset
            }
            None => 0.0,
        }
    }

    pub(super) fn eval_scroll(&mut self, handle: &ScrollHandle, now: Instant) {
        if let Some(anim) = self.scroll {
            let (y, done) = anim.value_at(now);
            let mut offset = handle.offset();
            offset.y = px(y);
            handle.set_offset(offset);
            if done {
                self.scroll = None;
            }
        }
    }
}

pub(super) fn zoom_label(zoom: ZoomMode) -> String {
    match zoom {
        ZoomMode::FitPage => "FIT".to_string(),
        ZoomMode::FitWidth => "FIT W".to_string(),
        ZoomMode::FitHeight => "FIT H".to_string(),
        ZoomMode::Original => "100%".to_string(),
        ZoomMode::Custom(s) => format!("{}%", (s * 100.0).round() as i32),
    }
}

pub(super) fn compute_page_draw_size(
    render_img: &RenderImage,
    viewport: (f32, f32),
    zoom: ZoomMode,
) -> (f32, f32) {
    let sz = render_img.size(0);
    let raw_w = (sz.width.0 as f32).max(1.0);
    let raw_h = (sz.height.0 as f32).max(1.0);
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
        let mut rgba = match self {
            Self::Archive(reader) => {
                let bytes = reader.page_bytes(index).ok()?;
                image::load_from_memory(&bytes).ok()?.into_rgba8()
            }
            Self::Pdf(reader) => {
                let page = reader.render_page_rgba(index, 2.0).ok()?;
                let mut img = RgbaImage::from_raw(page.width, page.height, page.rgba)?;
                apply_pdf_theme(&mut img, pdf_theme, &page.image_rects);
                img
            }
        };
        for px_bytes in rgba.as_chunks_mut::<4>().0 {
            px_bytes.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])))
    }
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
    for y in 0..h {
        let row_has_img = px_rects.iter().any(|r| y >= r[1] && y < r[3]);
        for x in 0..w {
            if row_has_img
                && px_rects
                    .iter()
                    .any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
            {
                continue;
            }
            let idx = ((y * w + x) * 4) as usize;
            let px_bytes = &mut raw[idx..idx + 3];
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_and_slide_animations_ease_to_target() {
        let t0 = Instant::now();
        let zoom = ZoomAnim {
            from: 1.0,
            to: 1.5,
            started_at: t0,
        };
        let (v0, done0) = zoom.value_at(t0);
        assert!((v0 - 1.0).abs() < 1e-4 && !done0);
        let (v1, done1) = zoom.value_at(t0 + ZOOM_ANIM_DURATION);
        assert!((v1 - 1.5).abs() < 1e-4 && done1);

        let slide = SlideAnim {
            direction: 1.0,
            started_at: t0,
        };
        let (s0, sdone0) = slide.offset_at(t0);
        assert!((s0 - 36.0).abs() < 1e-3 && !sdone0);
        let (s1, sdone1) = slide.offset_at(t0 + SLIDE_ANIM_DURATION);
        assert!(s1.abs() < 1e-4 && sdone1);

        let scroll = ScrollAnim {
            from_y: 0.0,
            to_y: -72.0,
            started_at: t0,
        };
        let (y0, ydone0) = scroll.value_at(t0);
        assert!(y0.abs() < 1e-4 && !ydone0);
        let (y1, ydone1) = scroll.value_at(t0 + SCROLL_ANIM_DURATION);
        assert!((y1 - (-72.0)).abs() < 1e-4 && ydone1);
    }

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
