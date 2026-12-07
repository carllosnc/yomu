//! Background page source abstraction for image archives and PDFs.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{IntoElement, ParentElement, Point, RenderImage, ScrollHandle, Styled, Task, div, px};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{
    ImageArchiveReader, MediaFormat, PageLayout, PanelRect, PdfReader, PdfTextPage,
    ReadingDirection, Result, ZoomMode, detect_panels,
};
use yomu_shared::{ReadingPosition, ReadingProgress};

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
    from_x: f32,
    from_y: f32,
    pub(super) to_x: f32,
    pub(super) to_y: f32,
    started_at: Instant,
}

impl ScrollAnim {
    pub(super) fn new(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> Self {
        Self {
            from_x,
            from_y,
            to_x,
            to_y,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> ((f32, f32), bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SCROLL_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        let x = self.from_x + (self.to_x - self.from_x) * eased;
        let y = self.from_y + (self.to_y - self.from_y) * eased;
        ((x, y), t >= 1.0)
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

    pub(super) fn current_zoom(&self, base_scale: f32, now: Instant) -> f32 {
        self.zoom.map(|a| a.value_at(now).0).unwrap_or(base_scale)
    }

    pub(super) fn current_scroll(&self, handle: &ScrollHandle, now: Instant) -> (f32, f32) {
        self.scroll.map(|a| a.value_at(now).0).unwrap_or_else(|| {
            let o = handle.offset();
            (f32::from(o.x), f32::from(o.y))
        })
    }

    pub(super) fn animate_camera(
        &mut self,
        from_zoom: f32,
        to_zoom: f32,
        from_pos: (f32, f32),
        to_pos: (f32, f32),
    ) {
        self.zoom = Some(ZoomAnim::new(from_zoom, to_zoom));
        self.scroll = Some(ScrollAnim::new(from_pos.0, from_pos.1, to_pos.0, to_pos.1));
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
            let ((x, y), done) = anim.value_at(now);
            handle.set_offset(Point::new(px(x), px(y)));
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

pub(super) fn compute_panel_camera(
    render_img: &RenderImage,
    viewport: (f32, f32),
    panel: PanelRect,
) -> (f32, f32, f32) {
    let (fit_w, fit_h) = compute_page_draw_size(render_img, viewport, ZoomMode::FitPage);
    let vw = viewport.0.max(120.0);
    let vh = viewport.1.max(120.0);
    let panel_w_1 = (panel.width * fit_w).max(16.0);
    let panel_h_1 = (panel.height * fit_h).max(16.0);
    let target_scale = ((vw * 0.88) / panel_w_1)
        .min((vh * 0.88) / panel_h_1)
        .clamp(1.0, 4.0);

    let pw = fit_w * target_scale;
    let ph = fit_h * target_scale;
    let pad_x = ((vw - pw) * 0.5).max(16.0);
    let pad_y = ((vh - ph) * 0.5).max(16.0);
    let cx = pad_x + (panel.x + panel.width * 0.5) * pw;
    let cy = pad_y + (panel.y + panel.height * 0.5) * ph;

    let max_x = (pw + pad_x + 16.0 - vw).max(0.0);
    let max_y = (ph + pad_y + 16.0 - vh).max(0.0);
    let target_x = -(cx - vw * 0.5).clamp(0.0, max_x);
    let target_y = -(cy - vh * 0.5).clamp(0.0, max_y);
    (target_scale, target_x, target_y)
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

    pub(super) fn page_count(&self) -> usize {
        match self {
            Self::Archive(r) => r.page_count(),
            Self::Pdf(r) => r.page_count(),
        }
    }

    pub(super) fn decode_page_with_panels(
        &self,
        index: usize,
        rtl: bool,
    ) -> (Option<Arc<RenderImage>>, Vec<PanelRect>) {
        let mut rgba = match self {
            Self::Archive(reader) => {
                let Ok(bytes) = reader.page_bytes(index) else {
                    return (None, Vec::new());
                };
                let Ok(img) = image::load_from_memory(&bytes) else {
                    return (None, Vec::new());
                };
                img.into_rgba8()
            }
            Self::Pdf(reader) => {
                let Ok(page) = reader.render_page_rgba(index, 2.0) else {
                    return (None, Vec::new());
                };
                let Some(img) = RgbaImage::from_raw(page.width, page.height, page.rgba) else {
                    return (None, Vec::new());
                };
                img
            }
        };
        let panels = detect_panels(rgba.width(), rgba.height(), rgba.as_raw(), rtl);
        for px_bytes in rgba.as_chunks_mut::<4>().0 {
            px_bytes.swap(0, 2);
        }
        (
            Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]))),
            panels,
        )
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
            from_x: 0.0,
            from_y: 0.0,
            to_x: 0.0,
            to_y: -72.0,
            started_at: t0,
        };
        let ((x0, y0), ydone0) = scroll.value_at(t0);
        assert!(x0.abs() < 1e-4 && y0.abs() < 1e-4 && !ydone0);
        let ((x1, y1), ydone1) = scroll.value_at(t0 + SCROLL_ANIM_DURATION);
        assert!(x1.abs() < 1e-4 && (y1 - (-72.0)).abs() < 1e-4 && ydone1);
    }
}
